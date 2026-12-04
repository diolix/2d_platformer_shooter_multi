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
//!   PostUpdate            <- Avian interpole `Transform` (interpolate_all)
//! ```
//!
//! Les systèmes qui **injectent** dans la simulation (écrire une force, une
//! vitesse, déclencher un spawn) tournent donc dans `FixedUpdate` ; ceux qui
//! **lisent** les résultats du pas (collisions, compteurs de durée de vie)
//! tournent dans `FixedPostUpdate`, après `PhysicsSystems::StepSimulation`.
//!
//! ## Le `Transform` appartient à Avian
//!
//! Avian écrit `Transform` depuis `Position` / `Rotation`
//! (`PhysicsTransformConfig::position_to_transform`, actif par défaut) et
//! `PhysicsInterpolationPlugin::interpolate_all()` lisse `Transform` à la
//! fréquence d'image. Le jeu ne touche donc plus au `Transform` des corps
//! physiques : il lit `Position` / `Rotation` pour le gameplay et écrit ses
//! intentions dans les composants Avian (force, vitesse, spawn).
//!
//! ## Le pas vient de `Time<Fixed>`, jamais d'un compteur maison
//!
//! [`FIXED_DT`] est la **seule** source de vérité du pas : le plugin règle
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
        app.add_plugins(
            PhysicsPlugins::default().set(PhysicsInterpolationPlugin::interpolate_all()),
        )
            // `FIXED_DT` est la seule source du pas : le plugin règle lui-même
            // `Time<Fixed>` (Bevy vaut `1/64` par défaut), pour que la config et
            // les tests headless partagent exactement la même cadence.
            .insert_resource(Time::<Fixed>::from_seconds(FIXED_DT as f64))
            // Rapier avait une gravité globale nulle ; on reproduit ce réglage
            // pour que la seule gravité soit celle des planètes (voir
            // `game::gravity`).
            .insert_resource(Gravity(Vec2::ZERO));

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

    /// 60 ticks fixes = 1 seconde simulée.
    ///
    /// Un corps libre de vitesse `v` parcourt donc exactement `v` unités en
    /// 60 ticks. C'est l'invariant de cadence : il échouerait si Avian faisait
    /// plus d'un pas par tick, ou si le pas n'était pas `FIXED_DT`.
    #[test]
    fn sixty_ticks_is_one_simulated_second() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).add_plugins(PhysicsPlugin {
            show_debug_gizmo: false,
        });
        finish_avian(&mut app);

        let speed = Vec2::new(60., 0.);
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

        for _ in 0..60 {
            fixed_step(&mut app);
        }

        let position = app.world().get::<Position>(entity).unwrap();
        assert!(
            (position.0 - speed).length() < 1e-3,
            "déplacement {:?}, attendu {:?}",
            position.0,
            speed
        );
    }
}
