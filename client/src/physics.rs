//! Intégration d'Avian (physique 2D) dans le **pas lockstep**.
//!
//! ## Le problème
//!
//! Par défaut, Avian avance dans `FixedPostUpdate` : il lit le delta de l'horloge
//! ambiante et fait son pas à son propre rythme. C'est exactement ce qui ne doit
//! **pas** arriver ici. Dans ce projet, le monde ne doit avancer que lorsqu'un pas
//! lockstep est *valide*, c'est-à-dire quand les inputs de **tous** les
//! participants sont connus (`ValidInputSchedule`). Un pas physique en trop, ou
//! un en moins, et les clients divergent — sans que rien ne le signale, puisque
//! aucun état de monde ne circule.
//!
//! La solution tient en une phrase : **donner à Avian un schedule que Bevy
//! n'exécute jamais**, et déclencher `PhysicsSchedule` à la main depuis
//! `ValidInputSchedule`.
//!
//! ```text
//!   FixedUpdate
//!     └── valid_input_schedule_runner
//!           └── ValidInputSchedule            <- seulement si le pas est valide
//!                 ├── (inputs -> LinearVelocity / ConstantForce / Rotation)
//!                 └── step_physics            (world.run_schedule(PhysicsSchedule))
//! ```
//!
//! ## Le delta vient de `FIXED_DT`, jamais de l'horloge
//!
//! Avian calcule son `timestep` depuis l'horloge ambiante puis avance
//! `Time<Physics>`. Ici on ne s'en sert pas : `step_physics` avance
//! `Time<Physics>` lui-même de `FIXED_DT`, puis déclenche `PhysicsSchedule`.
//! `FIXED_DT` est la **seule** source de vérité du pas de temps.
//!
//! `FIXED_DT = 1/4` n'est pas un choix esthétique : l'ancienne intégration
//! rapier utilisait `IntegrationParameters { dt: 1. / 4., .. }`. Conserver cette
//! valeur garde le *ressenti* du jeu (les vitesses ont été réglées pour ce pas).
//! La conséquence vérifiée : **une** exécution de `ValidInputSchedule` produit
//! **exactement un** pas physique de `FIXED_DT`.
//!
//! ## Déterminisme
//!
//! `avian2d` est compilé avec la feature `enhanced-determinism` (voir
//! `client/Cargo.toml`). Sans elle, Avian utilise les flottants/libm de la
//! plateforme, dont les résultats peuvent différer entre architectures — la
//! seule divergence que le lockstep ne sait pas absorber.

use core::time::Duration;

use avian2d::prelude::*;
use bevy::prelude::*;

use crate::ValidInputSchedule;

/// Pas de temps physique fixe, en secondes.
///
/// Voir l'en-tête du module : `1/4` reproduit le `dt` de l'ancienne intégration
/// rapier, donc les constantes de gameplay (impulsions, accélérations, vitesse
/// des projectiles) restent valides.
pub const FIXED_DT: f32 = 1. / 4.;

/// Label du **schedule factice** dans lequel Avian installe ses systèmes.
///
/// Personne ne l'exécute : c'est justement le but. `PhysicsPlugins::new`
/// y enregistre `run_physics_schedule` (le système qui avance `Time<Physics>`
/// puis exécute `PhysicsSchedule`), et en choisissant un schedule que Bevy
/// n'exécute jamais, on garantit qu'Avian **ne peut pas** avancer tout seul.
///
/// Le derive est importé par son chemin complet : `avian2d::prelude::*`
/// ré-exporte un type `ScheduleLabel` (le type, pas le derive) qui masque celui
/// de `bevy::prelude`.
#[derive(bevy::ecs::schedule::ScheduleLabel, Debug, Hash, PartialEq, Eq, Clone)]
pub struct AvianUnusedSchedule;

/// Ensemble de systèmes repérant le pas physique dans `ValidInputSchedule`.
///
/// Tous les autres systèmes de jeu s'ordonnent `.after(PhysicsStepSet)` : la
/// physique avance d'abord, puis le jeu lit son état. Sans cette contrainte
/// explicite, un système exclusif comme `step_physics` (qui prend `&mut World`)
/// n'a aucune arête de conflit de données et le scheduler pourrait le placer
/// n'importe où.
#[derive(SystemSet, Debug, Hash, PartialEq, Eq, Clone)]
pub struct PhysicsStepSet;

pub struct PhysicsPlugin {
    pub show_debug_gizmo: bool,
}

impl Plugin for PhysicsPlugin {
    fn build(&self, app: &mut App) {
        // Le schedule factice doit exister avant que `PhysicsPlugins` y
        // configure ses system sets, sinon Avian panique.
        app.add_schedule(Schedule::new(AvianUnusedSchedule))
            .add_plugins(PhysicsPlugins::new(AvianUnusedSchedule))
            // Rapier avait une gravité globale nulle ; on reproduit ce réglage
            // pour que la seule gravité soit celle des planètes (voir
            // `game::gravity`).
            .insert_resource(Gravity(Vec2::ZERO))
            .add_systems(ValidInputSchedule, step_physics.in_set(PhysicsStepSet))
            .add_systems(
                ValidInputSchedule,
                (update_pos, update_rotation).after(PhysicsStepSet),
            );

        if self.show_debug_gizmo {
            // Rendu debug d'Avian : colliders, AABBs, contacts, joints. Ajouté
            // après `DefaultPlugins` (donc après `GizmoPlugin`) par l'ordre des
            // plugins dans `main`.
            app.add_plugins(PhysicsDebugPlugin);
        }
    }
}

/// Contraint Avian à finir son initialisation pour un `App` piloté **à la main**.
///
/// Certaines ressources Avian sont créées dans `Plugin::finish`, appelé par
/// `App::finish()`, que la boucle événementielle (winit) invoque une fois tous
/// les plugins installés. Un jeu fenêtré ne voit donc jamais le problème, mais
/// tout usage **headless** (les tests) qui pilote le schedule directement et
/// n'appelle pas `App::finish()` fait exploser le monde physique au premier pas.
///
/// `App::finish` est idempotent : l'appeler ici puis à nouveau depuis la boucle
/// événementielle n'a aucun effet de bord.
pub fn finish_avian(app: &mut App) {
    app.finish();
}

/// Avance le monde physique d'**exactement un pas**, et seulement sur un pas valide.
///
/// Système exclusif (`&mut World`) : `run_schedule` exige un accès complet au
/// monde. C'est acceptable, la simulation est de toute façon mono-threadée.
///
/// Le pas est [`FIXED_DT`] et **rien d'autre** : ni `Time<Fixed>`, ni `Time`, ni
/// un delta d'horloge.
pub fn step_physics(world: &mut World) {
    world
        .resource_mut::<Time<Physics>>()
        .advance_by(Duration::from_secs_f32(FIXED_DT));

    // Un pas, une exécution. `PhysicsSchedule` n'est lancé nulle part ailleurs.
    world.run_schedule(PhysicsSchedule);
}

/// Position *visuelle* d'une entité physique, découplée de sa position simulée.
///
/// Le rendu interpole `Transform` vers `visual_translation` (voir
/// `sync_pos_with_transform`) pour lisser le pas physique, qui est grossier
/// (`FIXED_DT = 1/4`).
#[derive(Component, Default)]
pub struct PhysicPosition {
    pub visual_translation: Vec2,
    pub interpolation_factor: f32,
    pub offset: Vec2,
}

#[derive(Component, Default)]
pub struct PhysicRotation {
    pub angle: f32,
    pub interpolation_factor: f32,
}

/// Copie la position simulée d'Avian dans `PhysicPosition`.
fn update_pos(q: Query<(&mut PhysicPosition, &Position, &Rotation)>) {
    for (mut physic_pos, position, rotation) in q {
        physic_pos.visual_translation = position.0 + (*rotation * physic_pos.offset);
    }
}

fn sync_pos_with_transform(q: Query<(&mut Transform, &PhysicPosition)>, time: Res<Time>) {
    for (mut transform, physic_pos) in q {
        transform.translation = transform.translation.lerp(
            physic_pos.visual_translation.extend(0.),
            physic_pos.interpolation_factor * time.delta_secs(),
        );
    }
}

/// Copie l'orientation simulée d'Avian dans `PhysicRotation`.
fn update_rotation(q: Query<(&mut PhysicRotation, &Rotation)>) {
    for (mut rot, rotation) in q {
        rot.angle = rotation.as_radians();
    }
}

fn sync_rotation_with_transform(q: Query<(&mut Transform, &PhysicRotation)>, time: Res<Time>) {
    for (mut transform, rot) in q {
        transform.rotation = transform.rotation.slerp(
            Quat::from_rotation_z(rot.angle),
            time.delta_secs() * rot.interpolation_factor,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Critère de fini du Lot B : **une** exécution de `ValidInputSchedule`
    /// produit **exactement un** pas physique de `FIXED_DT`.
    ///
    /// On lance un corps à vitesse constante, sans gravité, et on vérifie que sa
    /// position a avancé de `vitesse * FIXED_DT` après une seule exécution du
    /// schedule. Si un deuxième pas avait lieu (Avian laissé dans
    /// `FixedPostUpdate`, par exemple), la position serait le double.
    #[test]
    fn one_valid_step_is_exactly_one_physics_step() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_schedule(Schedule::new(ValidInputSchedule))
            .add_plugins(PhysicsPlugin {
                show_debug_gizmo: false,
            });

        let speed = Vec2::new(3., 0.);
        let entity = app
            .world_mut()
            .spawn((
                RigidBody::Dynamic,
                Collider::circle(1.),
                Position::default(),
                Rotation::default(),
                LinearVelocity(speed),
                // Un corps dynamique s'endort au repos ; un pas suffit ici, mais
                // on désactive explicitement le sommeil pour que le test reste
                // vrai si on en ajoute d'autres.
                SleepingDisabled,
            ))
            .id();

        // Les ressources créées dans `Plugin::finish` (diagnostics Avian) ne
        // sont pas là sans cet appel, et le premier pas paniquerait.
        finish_avian(&mut app);

        app.world_mut().run_schedule(ValidInputSchedule);

        let position = app.world().get::<Position>(entity).unwrap().0;
        let expected = speed * FIXED_DT;
        assert!(
            (position - expected).length() < 1e-3,
            "après un pas : position = {position:?}, attendu {expected:?}"
        );

        // Deuxième exécution : encore un pas. La linéarité est la vraie preuve
        // qu'on n'a ni zéro ni deux pas par exécution.
        app.world_mut().run_schedule(ValidInputSchedule);
        let position = app.world().get::<Position>(entity).unwrap().0;
        let expected = speed * FIXED_DT * 2.;
        assert!(
            (position - expected).length() < 1e-3,
            "après deux pas : position = {position:?}, attendu {expected:?}"
        );
    }
}
