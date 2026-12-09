//! Montage du monde : un soleil, deux planètes et une lune, plus le joueur.
//!
//! Les valeurs sont des **propositions de départ**, non validées visuellement
//! (règle du projet : un agent ne juge pas un rendu). Le propriétaire les règle
//! en jeu ; toute la géométrie et tous les champs vivent dans ce fichier.
//!
//! Réglage : `gravity_field` prend l'accélération **au sol** ; `mu` est dérivé
//! (`mu = a_surf · R_surf^p`) pour que la courbe soit continue à la surface. Un
//! `field_radius` très supérieur à `R_surf` rend négligeable la petite marche
//! `mu/field_radius^p` au bord du volume.

use avian2d::prelude::*;
use bevy::prelude::*;

use super::{
    CelestialBody, GravityReceiver, RailOrbit, PLAYER_GROUP, SOLID_GROUP, Spin,
    player::{PLAYER_RADIUS, SandboxPlayer},
    ship::{SHIP_WIDTH, flame_bundle, ship_bundle},
    transport::GroundProbe,
};

// --- Soleil ------------------------------------------------------------------
pub(crate) const SUN_RADIUS: f32 = 1_600.;
pub(crate) const SUN_FIELD_RADIUS: f32 = 60_000.;
pub(crate) const SUN_SURFACE_ACCELERATION: f32 = 40.;

// --- Planète A (celle du spawn) ---------------------------------------------
// Rayon ×2 par rapport au montage d'origine. Le rayon et la portée de champ
// grandissent ensemble (le champ est une propriété du corps : un corps deux fois
// plus gros porte un champ deux fois plus large), mais **pas** l'orbite : on
// agrandit les planètes, pas le système. Conséquence assumée : la gravité au
// sol ne change pas (`a_surf` est constant), mais le champ *à distance* est ×4
// (`mu = a_surf · R^p`), donc la planète attire plus fort de loin — un corps
// plus gros est un corps plus massif.
//
// Les orbites n'ont **pas** bougé : à `R = 1200`, la lune (orbite `2000`) passe
// encore à `440 u` du sol de A, et les deux planètes restent à `6 720 u` l'une
// de l'autre. Les invariants du montage le vérifient (§ tests).
pub(crate) const PLANET_A_RADIUS: f32 = 1_200.;
pub(crate) const PLANET_A_FIELD_RADIUS: f32 = 64_000.;
pub(crate) const PLANET_A_SURFACE_ACCELERATION: f32 = 700.;
pub(crate) const PLANET_A_ORBIT_RADIUS: f32 = 12_000.;
pub(crate) const PLANET_A_PERIOD: f32 = 360.;
pub(crate) const PLANET_A_SPIN: f32 = 0.1;

// --- Planète B ---------------------------------------------------------------
// Rayon ×2 (voir le commentaire de la planète A).
pub(crate) const PLANET_B_RADIUS: f32 = 880.;
pub(crate) const PLANET_B_FIELD_RADIUS: f32 = 48_000.;
pub(crate) const PLANET_B_SURFACE_ACCELERATION: f32 = 600.;
pub(crate) const PLANET_B_ORBIT_RADIUS: f32 = 20_800.;
pub(crate) const PLANET_B_PERIOD: f32 = 600.;
pub(crate) const PLANET_B_SPIN: f32 = -0.075;

// --- Lune de la planète A ----------------------------------------------------
// Rayon ×2 comme les planètes : la lune reste plus petite que sa planète, mais
// elle grandit avec elle, sinon le rapport serait cassé.
pub(crate) const MOON_RADIUS: f32 = 360.;
pub(crate) const MOON_FIELD_RADIUS: f32 = 8_000.;
pub(crate) const MOON_SURFACE_ACCELERATION: f32 = 260.;
pub(crate) const MOON_ORBIT_RADIUS: f32 = 2_000.;
pub(crate) const MOON_PERIOD: f32 = 48.;
pub(crate) const MOON_SPIN: f32 = -0.2;

// --- Vaisseau ----------------------------------------------------------------

/// Décalage du vaisseau par rapport au spawn du joueur, en unités.
///
/// Choisi **dans** la portée d'entrée du vaisseau
/// (`ship::board_reach`), pour que le propriétaire puisse monter à bord dès le
/// premier appui sur `F` — sans quoi la fonctionnalité semblerait cassée.
const SHIP_SPAWN_OFFSET_X: f32 = 50.;

fn solid_layers() -> CollisionLayers {
    CollisionLayers::from_bits(SOLID_GROUP, SOLID_GROUP | PLAYER_GROUP)
}

/// Champ de gravité OW : `a_surf` au sol, décroissance en `1/r²` au-delà,
/// fondu sous la surface, portée `field_radius`.
pub(crate) fn gravity_field(
    surface_acceleration: f32,
    surface_radius: f32,
    field_radius: f32,
    depth: u8,
) -> CelestialBody {
    CelestialBody {
        surface_acceleration,
        upper_surface_radius: surface_radius,
        lower_surface_radius: surface_radius * 0.8,
        cutoff_radius: surface_radius * 0.3,
        cutoff_acceleration: 0.,
        field_radius,
        falloff_exponent: 2.,
        depth,
    }
}

/// Composants communs d'un corps céleste : solide, cinématique, non intégré par
/// Avian (la position vient du rail), plus son disque coloré.
fn body_bundle(
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<ColorMaterial>,
    radius: f32,
    color: Color,
) -> impl Bundle {
    (
        RigidBody::Kinematic,
        Collider::circle(radius),
        solid_layers(),
        Mesh2d(meshes.add(Circle::new(radius))),
        MeshMaterial2d(materials.add(ColorMaterial::from(color))),
        // Avian n'intègre pas la position de ces corps : `advance_orbits`
        // l'écrit depuis le temps fixe (voir `orbit`).
        CustomPositionIntegration,
        LinearVelocity::ZERO,
        AngularVelocity(0.),
    )
}

/// Monte le monde une fois la caméra et le canvas en place.
pub fn setup_world(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    // Soleil, fixe à l'origine.
    let sun = commands
        .spawn((
            gravity_field(
                SUN_SURFACE_ACCELERATION,
                SUN_RADIUS,
                SUN_FIELD_RADIUS,
                0,
            ),
            Position(Vec2::ZERO),
            Rotation::IDENTITY,
            body_bundle(
                &mut meshes,
                &mut materials,
                SUN_RADIUS,
                Color::srgb(1.0, 0.85, 0.3),
            ),
        ))
        .id();

    // Planète A.
    let planet_a = commands
        .spawn((
            gravity_field(
                PLANET_A_SURFACE_ACCELERATION,
                PLANET_A_RADIUS,
                PLANET_A_FIELD_RADIUS,
                1,
            ),
            RailOrbit {
                parent: sun,
                orbit_radius: PLANET_A_ORBIT_RADIUS,
                period: PLANET_A_PERIOD,
                phase0: 0.,
            },
            Spin {
                angular_velocity: PLANET_A_SPIN,
                angle0: 0.,
            },
            Position(Vec2::new(PLANET_A_ORBIT_RADIUS, 0.)),
            Rotation::IDENTITY,
            body_bundle(
                &mut meshes,
                &mut materials,
                PLANET_A_RADIUS,
                Color::srgb(0.30, 0.60, 0.90),
            ),
        ))
        .id();

    // Planète B.
    commands.spawn((
        gravity_field(
            PLANET_B_SURFACE_ACCELERATION,
            PLANET_B_RADIUS,
            PLANET_B_FIELD_RADIUS,
            1,
        ),
        RailOrbit {
            parent: sun,
            orbit_radius: PLANET_B_ORBIT_RADIUS,
            period: PLANET_B_PERIOD,
            phase0: std::f32::consts::PI,
        },
        Spin {
            angular_velocity: PLANET_B_SPIN,
            angle0: 0.,
        },
        Position(Vec2::new(-PLANET_B_ORBIT_RADIUS, 0.)),
        Rotation::IDENTITY,
        body_bundle(
            &mut meshes,
            &mut materials,
            PLANET_B_RADIUS,
            Color::srgb(0.55, 0.45, 0.80),
        ),
    ));

    // Lune de la planète A.
    commands.spawn((
        gravity_field(
            MOON_SURFACE_ACCELERATION,
            MOON_RADIUS,
            MOON_FIELD_RADIUS,
            2,
        ),
        RailOrbit {
            parent: planet_a,
            orbit_radius: MOON_ORBIT_RADIUS,
            period: MOON_PERIOD,
            phase0: 0.,
        },
        Spin {
            angular_velocity: MOON_SPIN,
            angle0: 0.,
        },
        Position(Vec2::new(PLANET_A_ORBIT_RADIUS + MOON_ORBIT_RADIUS, 0.)),
        Rotation::IDENTITY,
        body_bundle(
            &mut meshes,
            &mut materials,
            MOON_RADIUS,
            Color::srgb(0.75, 0.75, 0.78),
        ),
    ));

    // Joueur, posé au-dessus de la surface de la planète A (position initiale
    // de son rail, `phase0 = 0`).
    commands.spawn((
        SandboxPlayer::default(),
        GravityReceiver::default(),
        super::GroundContact::default(),
        GroundProbe::new(PLAYER_RADIUS),
        RigidBody::Dynamic,
        Collider::circle(PLAYER_RADIUS),
        CollisionLayers::from_bits(PLAYER_GROUP, SOLID_GROUP | PLAYER_GROUP),
        Position(Vec2::new(PLANET_A_ORBIT_RADIUS, PLANET_A_RADIUS + PLAYER_RADIUS + 4.)),
        Rotation::IDENTITY,
        LinearVelocity::ZERO,
        // La rotation est pilotée par `orient_player` (verticale locale), pas par
        // le solveur.
        LockedAxes::ROTATION_LOCKED,
        Mesh2d(meshes.add(Circle::new(PLAYER_RADIUS))),
        MeshMaterial2d(materials.add(ColorMaterial::from(Color::srgb(0.95, 0.95, 0.95)))),
    ));

    // Vaisseau, posé à côté du joueur sur la planète A. Son `+Y` local est la
    // verticale locale ; `orient_ship` l'y aligne dès les premiers ticks.
    commands
        .spawn((
            ship_bundle(&mut meshes, &mut materials),
            Position(Vec2::new(
                PLANET_A_ORBIT_RADIUS + SHIP_SPAWN_OFFSET_X,
                PLANET_A_RADIUS + SHIP_WIDTH / 2. + 4.,
            )),
            Rotation::IDENTITY,
        ))
        .with_child(flame_bundle(&mut meshes, &mut materials));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sandbox::ship::{SHIP_LENGTH, board_reach};

    /// Le vaisseau démarre **à portée** du joueur : `F` fonctionne dès le
    /// premier appui. Sinon la fonctionnalité semblerait cassée au lancement.
    #[test]
    fn ship_spawns_within_boarding_reach() {
        let player = Vec2::new(
            PLANET_A_ORBIT_RADIUS,
            PLANET_A_RADIUS + PLAYER_RADIUS + 4.,
        );
        let ship = Vec2::new(
            PLANET_A_ORBIT_RADIUS + SHIP_SPAWN_OFFSET_X,
            PLANET_A_RADIUS + SHIP_WIDTH / 2. + 4.,
        );
        let distance = player.distance(ship);
        assert!(
            distance <= board_reach(),
            "vaisseau à {distance} u du joueur, portée {}",
            board_reach()
        );
    }

    /// Le vaisseau ne chevauche pas le joueur au montage (sinon les deux
    /// colliders se repousseraient violemment dès le premier tick).
    #[test]
    fn ship_spawn_does_not_overlap_the_player() {
        assert!(
            SHIP_SPAWN_OFFSET_X > SHIP_LENGTH / 2. + PLAYER_RADIUS,
            "le vaisseau chevauche le joueur au montage"
        );
    }

    /// La lune orbite **hors** de la planète A (elle ne rentre jamais dans son
    /// sol). Invariant géométrique du montage.
    #[test]
    fn moon_orbit_clears_planet_a() {
        assert!(
            MOON_ORBIT_RADIUS > PLANET_A_RADIUS + MOON_RADIUS,
            "lune ({MOON_RADIUS}) trop proche de la planète A ({PLANET_A_RADIUS})"
        );
    }

    /// La lune ne plonge pas dans le soleil au point le plus proche de son rail.
    #[test]
    fn moon_stays_out_of_the_sun() {
        let closest = PLANET_A_ORBIT_RADIUS - MOON_ORBIT_RADIUS;
        assert!(
            closest > SUN_RADIUS + MOON_RADIUS,
            "lune à {closest} du soleil (rayon {SUN_RADIUS})"
        );
    }

    /// Les deux planètes ne se croisent pas.
    #[test]
    fn planets_do_not_cross() {
        let gap = PLANET_B_ORBIT_RADIUS - PLANET_A_ORBIT_RADIUS;
        assert!(
            gap > PLANET_A_RADIUS + PLANET_B_RADIUS,
            "orbites trop proches ({gap})"
        );
    }

    /// La marche d'accélération au bord de chaque champ reste **négligeable**
    /// devant `a_surf` (c'est la condition `field_radius >> surface_radius`).
    #[test]
    fn field_boundary_step_is_negligible() {
        for (accel, radius, field) in [
            (SUN_SURFACE_ACCELERATION, SUN_RADIUS, SUN_FIELD_RADIUS),
            (
                PLANET_A_SURFACE_ACCELERATION,
                PLANET_A_RADIUS,
                PLANET_A_FIELD_RADIUS,
            ),
            (
                PLANET_B_SURFACE_ACCELERATION,
                PLANET_B_RADIUS,
                PLANET_B_FIELD_RADIUS,
            ),
            (
                MOON_SURFACE_ACCELERATION,
                MOON_RADIUS,
                MOON_FIELD_RADIUS,
            ),
        ] {
            let edge = accel * (radius / field).powi(2);
            assert!(
                edge < accel * 0.01,
                "marche de {edge} u/s² au bord (a_surf = {accel})"
            );
        }
    }
}
