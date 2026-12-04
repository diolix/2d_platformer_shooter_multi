//! Intégration d'Avian (physique 2D) dans la boucle de jeu.
//!
//! ## Un pas physique par `FixedUpdate`
//!
//! Par défaut, Avian avance dans `FixedPostUpdate` : il lit le delta de
//! l'horloge ambiante et fait son pas à son propre rythme. Ici on préfère
//! maîtriser le pas : Avian est installé dans un **schedule factice** que Bevy
//! n'exécute jamais, et `step_physics` déclenche `PhysicsSchedule` à la main
//! depuis `FixedUpdate`.
//!
//! ```text
//!   FixedUpdate
//!     ├── step_physics            (PhysicsStepSet : +FIXED_DT puis PhysicsSchedule)
//!     ├── update_pos / update_rotation
//!     └── systèmes de gameplay    (.after(PhysicsStepSet))
//! ```
//!
//! ## Le delta vient de `FIXED_DT`, jamais de l'horloge
//!
//! `step_physics` avance `Time<Physics>` de `FIXED_DT` puis exécute
//! `PhysicsSchedule`. `FIXED_DT` est la **seule** source de vérité du pas, et
//! `Time<Fixed>` est réglé sur la même valeur dans `main` : un pas fixe = un pas
//! physique.
//!
//! `FIXED_DT = 1/60` : la simulation tourne à 60 Hz. L'ancienne intégration
//! réseau utilisait `dt = 1/4` (pas imposé par le lockstep) ; les constantes de
//! gameplay ont été divisées par 15 pour conserver le même ressenti *par
//! seconde*, voir `game::player` et `game::weapon`.

use core::time::Duration;

use avian2d::prelude::*;
use bevy::prelude::*;

/// Pas de temps physique fixe, en secondes.
pub const FIXED_DT: f32 = 1. / 60.;

/// Label du **schedule factice** dans lequel Avian installe ses systèmes.
///
/// Personne ne l'exécute : c'est justement le but. `PhysicsPlugins::new`
/// y enregistre `run_physics_schedule`, et en choisissant un schedule que Bevy
/// n'exécute jamais, on garantit qu'Avian **ne peut pas** avancer tout seul :
/// seul `step_physics` le fait.
///
/// Le derive est importé par son chemin complet : `avian2d::prelude::*`
/// ré-exporte un type `ScheduleLabel` (le type, pas le derive) qui masque celui
/// de `bevy::prelude`.
#[derive(bevy::ecs::schedule::ScheduleLabel, Debug, Hash, PartialEq, Eq, Clone)]
pub struct AvianUnusedSchedule;

/// Ensemble de systèmes repérant le pas physique dans `FixedUpdate`.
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
            .add_systems(FixedUpdate, step_physics.in_set(PhysicsStepSet))
            .add_systems(
                FixedUpdate,
                (update_pos, update_rotation).after(PhysicsStepSet),
            )
            // L'interpolation visuelle tourne à la fréquence d'image, pas au pas
            // fixe : c'est elle qui lisse la simulation (60 Hz) à l'écran.
            .add_systems(Update, (sync_pos_with_transform, sync_rotation_with_transform));

        if self.show_debug_gizmo {
            // Rendu debug d'Avian : colliders, AABBs, contacts, joints.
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
#[allow(dead_code)]
pub fn finish_avian(app: &mut App) {
    app.finish();
}

/// Avance le monde physique d'**exactement un pas** de [`FIXED_DT`].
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
/// `sync_pos_with_transform`).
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

    /// Un appel à `step_physics` avance le monde d'**exactement** `FIXED_DT`.
    ///
    /// On lance un corps à vitesse constante, sans gravité, et on vérifie que sa
    /// position a avancé de `vitesse * FIXED_DT` après un seul pas. Si Avian
    /// avançait aussi de son côté (laissé dans `FixedPostUpdate`, par exemple),
    /// la position serait le double.
    #[test]
    fn one_step_is_exactly_one_fixed_dt() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).add_plugins(PhysicsPlugin {
            show_debug_gizmo: false,
        });
        finish_avian(&mut app);

        let speed = Vec2::new(3., 0.);
        let entity = app
            .world_mut()
            .spawn((
                RigidBody::Dynamic,
                Collider::circle(1.),
                Position::default(),
                Rotation::default(),
                LinearVelocity(speed),
            ))
            .id();

        step_physics(app.world_mut());

        let position = app.world().get::<Position>(entity).unwrap();
        let expected = speed * FIXED_DT;
        assert!(
            (position.0 - expected).length() < 1e-5,
            "position {:?}, attendu {:?}",
            position.0,
            expected
        );
    }
}
