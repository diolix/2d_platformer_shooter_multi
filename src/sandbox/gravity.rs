//! Gravité subie : on **somme** les champs de **tous** les corps célestes.
//!
//! Chaque corps contribue `mu/d^p` (loi de puissance, voir
//! [`CelestialBody::acceleration_at`]), donc la résultante **glisse** continûment
//! d'un corps à l'autre : pas de bascule de « dominant », pas d'hystérésis.
//! C'est la différence de fond avec la v2 du plan, qui produisait un à-coup en
//! entrant dans le champ de la lune.
//!
//! Le canal est `ConstantLinearAcceleration` (une accélération, donc
//! indépendante de la masse). Avian ne l'ajoute pas tout seul : [`GravityReceiver`]
//! l'exige. Sa valeur **persiste** d'un tick à l'autre — `apply_gravity` l'écrit
//! (et l'écrit à zéro quand plus aucun champ ne porte).

use avian2d::prelude::*;
use bevy::prelude::*;

use super::{CelestialBody, SandboxSet};

pub struct SandboxGravityPlugin;

impl Plugin for SandboxGravityPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(FixedUpdate, apply_gravity.in_set(SandboxSet::Gravity));
    }
}

/// Marqueur d'un corps **dynamique** soumis à la gravité des corps célestes.
///
/// `ConstantLinearAcceleration` est le canal par lequel `apply_gravity` applique
/// la somme des champs ; le `require` garantit que tout receveur le porte.
#[derive(Component, Debug, Default)]
#[require(ConstantLinearAcceleration)]
pub struct GravityReceiver {
    /// Accélération **nette** écrite ce tick (copie de
    /// `ConstantLinearAcceleration`), pour que l'alignement du joueur n'ait pas à
    /// dépendre d'un type Avian.
    pub net: Vec2,
}

/// Écrit la **somme** des champs sur chaque receveur.
fn apply_gravity(
    bodies: Query<(&CelestialBody, &Position)>,
    mut receivers: Query<
        (
            &Position,
            &mut GravityReceiver,
            &mut ConstantLinearAcceleration,
        ),
        Without<CelestialBody>,
    >,
) {
    let fields: Vec<(CelestialBody, Vec2)> = bodies
        .iter()
        .map(|(body, position)| (*body, position.0))
        .collect();

    for (position, mut receiver, mut acceleration) in &mut receivers {
        let mut net = Vec2::ZERO;
        for (body, center) in &fields {
            net += body.acceleration_at(*center, position.0);
        }
        // Écriture **inconditionnelle** : hors de tout champ, `net` vaut zéro et
        // la composante est donc remise à zéro (elle persiste sinon d'un tick à
        // l'autre, cf. piège du plan).
        acceleration.0 = net;
        receiver.net = net;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Corps d'essai `1/r²` : `surface_acceleration` au sol, `field_radius` de
    /// portée, pas de bande constante (fondu direct vers zéro sous la surface).
    fn body(surface_acceleration: f32, radius: f32, field_radius: f32) -> CelestialBody {
        CelestialBody {
            surface_acceleration,
            upper_surface_radius: radius,
            lower_surface_radius: radius,
            cutoff_radius: radius * 0.3,
            cutoff_acceleration: 0.,
            field_radius,
            falloff_exponent: 2.,
            depth: 0,
        }
    }

    fn net_at(bodies: &[(CelestialBody, Vec2)], point: Vec2) -> Vec2 {
        bodies
            .iter()
            .map(|(body, center)| body.acceleration_at(*center, point))
            .sum()
    }

    /// Le **montage réel** : la planète A à l'origine, la lune sur son rail.
    ///
    /// Les corps viennent des constantes de [`crate::sandbox::setup`], **pas** de
    /// valeurs recopiées : un réglage du montage (par exemple un rayon doublé) se
    /// propage dans ces tests au lieu de les laisser décrire un monde qui n'existe
    /// plus.
    fn montage() -> [(CelestialBody, Vec2); 2] {
        use crate::sandbox::setup::{
            MOON_FIELD_RADIUS, MOON_ORBIT_RADIUS, MOON_RADIUS, MOON_SURFACE_ACCELERATION,
            PLANET_A_FIELD_RADIUS, PLANET_A_RADIUS, PLANET_A_SURFACE_ACCELERATION,
            gravity_field,
        };
        [
            (
                gravity_field(
                    PLANET_A_SURFACE_ACCELERATION,
                    PLANET_A_RADIUS,
                    PLANET_A_FIELD_RADIUS,
                    1,
                ),
                Vec2::ZERO,
            ),
            (
                gravity_field(
                    MOON_SURFACE_ACCELERATION,
                    MOON_RADIUS,
                    MOON_FIELD_RADIUS,
                    2,
                ),
                Vec2::new(MOON_ORBIT_RADIUS, 0.),
            ),
        ]
    }

    /// Deux corps symétriques de même force : la somme s'annule exactement.
    #[test]
    fn symmetric_fields_cancel() {
        let a = body(100., 10., 1_000.);
        let net = a.acceleration_at(Vec2::new(-200., 0.), Vec2::ZERO)
            + a.acceleration_at(Vec2::new(200., 0.), Vec2::ZERO);
        assert!(net.length() < 1e-6, "devrait s'annuler : {net:?}");
    }

    /// Traverser le bord du champ de la lune ne produit **aucun saut** : c'est
    /// précisément ce que la v2 (dominant + hystérésis) ratait.
    ///
    /// On marche par pas de `1 u` de la surface de la planète A jusqu'à la
    /// surface de la lune ; chaque pas doit faire varier l'accélération de moins
    /// de `20 u/s²` (la v2 bondirait de ~`260`).
    #[test]
    fn summed_acceleration_has_no_step() {
        use crate::sandbox::setup::{MOON_ORBIT_RADIUS, MOON_RADIUS, PLANET_A_RADIUS};

        let bodies = montage();
        // De sous la surface de la planète A jusqu'au-delà de celle de la lune.
        let mut x = PLANET_A_RADIUS * 0.5;
        let end = MOON_ORBIT_RADIUS + MOON_RADIUS * 2.;
        let mut previous = net_at(&bodies, Vec2::new(x, 0.));
        while x <= end {
            x += 1.;
            let net = net_at(&bodies, Vec2::new(x, 0.));
            let jump = (net - previous).length();
            assert!(jump < 20., "saut de {jump} u/s² à x={x}");
            previous = net;
        }
    }

    /// L'accélération nette pointe vers le corps **le plus proche** quand il
    /// domine nettement.
    #[test]
    fn net_points_to_the_nearest_body() {
        use crate::sandbox::setup::{MOON_ORBIT_RADIUS, MOON_RADIUS};

        let bodies = montage();
        // Juste au-dessus de la surface de la lune : la lune domine.
        let net = net_at(&bodies, Vec2::new(MOON_ORBIT_RADIUS, MOON_RADIUS + 1.));
        assert!(net.y < 0., "attiré vers la lune : {net:?}");
    }

    /// **Régression** : avec les valeurs réelles de `setup`, un joueur posé sur
    /// la planète A, lune au zénith, reste **collé** à la planète. La v2
    /// (dominant + hystérésis) l'en décollait : le `field_radius` de la lune
    /// couvre la planète A tout entière, donc elle prenait la main et inversait
    /// l'accélération.
    #[test]
    fn player_on_the_planet_is_not_yanked_by_the_moon() {
        use crate::sandbox::setup::{MOON_ORBIT_RADIUS, PLANET_A_RADIUS};

        let bodies = montage();
        // Joueur juste au-dessus de la surface de la planète A, lune au zénith.
        let player = Vec2::new(0., PLANET_A_RADIUS + 1.);
        let (planet, moon) = (bodies[0], bodies[1]);
        let net = planet.0.acceleration_at(planet.1, player)
            + moon.0.acceleration_at(Vec2::new(0., MOON_ORBIT_RADIUS), player);
        assert!(
            net.y < -100.,
            "la lune arrache le joueur de la planète : {net:?}"
        );
    }

    /// La composante Avian est bien écrite puis remise à zéro hors de tout
    /// champ.
    #[test]
    fn acceleration_is_written_then_reset() {
        use crate::physics::{PhysicsPlugin, finish_avian, fixed_step};

        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(PhysicsPlugin {
                show_debug_gizmo: false,
            })
            .add_plugins(SandboxGravityPlugin);
        finish_avian(&mut app);

        app.world_mut().spawn((
            body(300., 10., 100.),
            RigidBody::Static,
            Position(Vec2::ZERO),
        ));

        let receiver = app
            .world_mut()
            .spawn((
                GravityReceiver::default(),
                RigidBody::Dynamic,
                Collider::circle(1.),
                Position(Vec2::new(50., 0.)),
                Rotation::IDENTITY,
                LinearVelocity::ZERO,
            ))
            .id();

        fixed_step(&mut app);
        let net = app.world().get::<GravityReceiver>(receiver).unwrap().net;
        assert!(net.x < 0. && net.length() > 0., "attiré : {net:?}");

        // On sort de tous les champs : la composante est remise à zéro.
        app.world_mut().get_mut::<Position>(receiver).unwrap().0 = Vec2::new(5_000., 0.);
        fixed_step(&mut app);
        let net = app.world().get::<GravityReceiver>(receiver).unwrap().net;
        assert_eq!(net, Vec2::ZERO, "hors champ = nulle");
        let raw = app
            .world()
            .get::<ConstantLinearAcceleration>(receiver)
            .unwrap()
            .0;
        assert_eq!(raw, Vec2::ZERO, "canal Avian remis à zéro");
    }
}
