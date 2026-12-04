//! Intégration d'Avian (physique 2D) dans la boucle de jeu.
//!
//! ## Avian avance tout seul dans `FixedPostUpdate`
//!
//! `PhysicsPlugins::default()` installe `run_physics_schedule` dans
//! `FixedPostUpdate` (ensemble `PhysicsSystems::StepSimulation`). À chaque tick
//! fixe, Avian lit le delta de l'horloge ambiante — `Time<Fixed>`, car `FixedMain`
//! remplace `Time` par `Time<Fixed>` le temps de son exécution —, l'écrit dans
//! `Time<Physics>` et fait exactement un pas.
//!
//! ```text
//!   FixedUpdate           <- le gameplay écrit ses intentions (forces, vitesse, spawns)
//!   FixedPostUpdate
//!     ├── PhysicsSystems::Prepare
//!     ├── PhysicsSystems::StepSimulation   (run_physics_schedule : Position / Rotation)
//!     ├── PhysicsSystems::Writeback        (Position / Rotation -> Transform)
//!     └── systèmes de lecture              (.after(PhysicsSystems::StepSimulation))
//!   Update                <- interpolation visuelle, caméra, UI
//! ```
//!
//! Les systèmes qui **injectent** dans la simulation (écrire une force, une
//! vitesse, déclencher un spawn) tournent donc dans `FixedUpdate` ; ceux qui
//! **lisent** les résultats du pas (collisions, compteurs de durée de vie)
//! tournent dans `FixedPostUpdate`, après `PhysicsSystems::StepSimulation`.
//!
//! ## Le pas vient de `Time<Fixed>`, jamais d'un compteur maison
//!
//! [`FIXED_DT`] est la **seule** source de vérité du pas : `main` règle
//! `Time<Fixed>` dessus, et Avian en déduit `Time<Physics>`. Un tick fixe = un
//! pas physique, quel que soit le nombre de systèmes de gameplay qui tournent
//! autour.

use core::time::Duration;

use avian2d::prelude::*;
use bevy::prelude::*;

/// Pas de temps physique fixe, en secondes.
pub const FIXED_DT: f32 = 1. / 60.;

pub struct PhysicsPlugin {
    pub show_debug_gizmo: bool,
}

impl Plugin for PhysicsPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(PhysicsPlugins::default())
            // `FIXED_DT` est la seule source du pas : le plugin règle lui-même
            // `Time<Fixed>` (Bevy vaut `1/64` par défaut), pour que la config et
            // les tests headless partagent exactement la même cadence.
            .insert_resource(Time::<Fixed>::from_seconds(FIXED_DT as f64))
            // Rapier avait une gravité globale nulle ; on reproduit ce réglage
            // pour que la seule gravité soit celle des planètes (voir
            // `game::gravity`).
            .insert_resource(Gravity(Vec2::ZERO))
            // Position / Rotation simulées -> `PhysicPosition` / `PhysicRotation`
            // visuelles, une fois le pas terminé.
            .add_systems(
                FixedPostUpdate,
                (update_pos, update_rotation).after(PhysicsSystems::StepSimulation),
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
/// tout usage **headless** (les tests) qui n'appelle pas `App::finish()` fait
/// exploser le monde physique au premier pas.
///
/// `App::finish` est idempotent : l'appeler ici puis à nouveau depuis la boucle
/// événementielle n'a aucun effet de bord.
#[allow(dead_code)]
pub fn finish_avian(app: &mut App) {
    app.finish();
}

/// Avance la boucle fixe de Bevy d'**exactement un pas** de [`FIXED_DT`].
///
/// Bevy ne « fait » un tick fixe que si `Time<Virtual>` a accumulé un pas : on
/// lui ajoute [`FIXED_DT`], puis on invoque `run_fixed_main_schedule`, le système
/// que la vraie boucle appelle en tête de `RunFixedMainLoop`. Avian, installé
/// dans `FixedPostUpdate`, avance alors d'un seul pas.
///
/// Utilisé par les tests headless, qui ne lancent pas la boucle `App::run`.
#[allow(dead_code)]
pub fn fixed_step(app: &mut App) {
    app.world_mut()
        .resource_mut::<Time<Virtual>>()
        .advance_by(Duration::from_secs_f32(FIXED_DT));
    bevy::time::run_fixed_main_schedule(app.world_mut());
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

    /// Un tick fixe avance le monde d'**exactement** `FIXED_DT`.
    ///
    /// On lance un corps à vitesse constante, sans gravité, et on vérifie que sa
    /// position a avancé de `vitesse * FIXED_DT` après un seul tick fixe. Si
    /// Avian faisait plus d'un pas par tick (deux exécutions de
    /// `run_physics_schedule`, par exemple), la position serait le double.
    #[test]
    fn one_tick_is_exactly_one_fixed_dt() {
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

        fixed_step(&mut app);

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
