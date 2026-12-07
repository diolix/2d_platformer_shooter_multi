use avian2d::prelude::*;
use bevy::prelude::*;

use crate::utils::lerp_angle;

pub struct GravityPlugin;
impl Plugin for GravityPlugin {
    fn build(&self, app: &mut App) {
        app.register_type::<Orbit>()
            .register_type::<LocalGravity>()
            .add_systems(
                // Avant le pas : `handle_gravity` écrit `ConstantForce`, que le
                // moteur consomme dans `FixedPostUpdate` du même tick. Chaînés
                // explicitement : `handle_local_gravity` **ajoute** à la force
                // que `handle_gravity` vient de remettre à zéro, et
                // `handle_orbiter_orientation` lit l'orbite que `handle_gravity`
                // vient d'écrire.
                FixedUpdate,
                (handle_gravity, handle_local_gravity, handle_orbiter_orientation).chain(),
            );
    }
}

/// Champ de gravité d'une planète.
///
/// Avant, la portée du champ vivait sur un collider *sensor* séparé, et
/// `handle_gravity` demandait au moteur quels sensors intersectaient l'orbiteur.
/// On calcule désormais ce champ géométriquement : c'est strictement équivalent
/// (les sensors étaient de grands disques centrés sur la planète) et cela
/// supprime une entité par planète, donc un handle à suivre.
#[derive(Debug, Component, Reflect)]
#[reflect(Component)]
pub struct Orbit {
    pub force_intensity: f32,
    pub distance_modifier: f32,
    /// Rayon au-delà duquel la planète n'attire plus.
    pub field_radius: f32,
}

#[derive(Debug, Component)]
// `ConstantForce` est le canal par lequel `handle_gravity` applique l'attraction.
// Avian ne l'ajoute **pas** tout seul (contrairement à `ExternalForce` de
// bevy_rapier, qui était requis par son `RigidBody`) : sans cette ligne,
// l'entité n'est jamais attirée et le jeu paraît figé. Le `require` garantit
// que tout `Orbiter` porte le composant.
#[require(ConstantForce)]
pub struct Orbiter {
    in_orbit_around: Option<Entity>,
    has_changed_orbit: bool,
    prev_orbit_angle: f32,
    lerp_amount: f32,
    lerp_speed: f32,
    /// Facteur appliqué à l'attraction de la planète. `1.` = gravité pleine
    /// (le défaut) ; `0.` = insensible au champ. Sert à alléger la chute d'un
    /// corps sans le sortir complètement de la gravité (ex. la grenade).
    gravity_scale: f32,
}

impl Orbiter {
    pub fn new(lerp_speed: f32) -> Self {
        Orbiter {
            in_orbit_around: None,
            has_changed_orbit: false,
            prev_orbit_angle: 0.,
            lerp_amount: 0.,
            lerp_speed,
            gravity_scale: 1.,
        }
    }

    /// Règle l'échelle de gravité de l'orbiteur (voir [`Orbiter::gravity_scale`]).
    pub fn with_gravity_scale(mut self, gravity_scale: f32) -> Self {
        self.gravity_scale = gravity_scale;
        self
    }

    /// Détache l'orbiteur de son orbite courante.
    ///
    /// `handle_orbiter_orientation` ne touche plus à la `Rotation` d'un orbiteur
    /// sans orbite : c'est ce qui permet au joueur téléporté dans le vaisseau de
    /// rester droit au lieu de continuer à pivoter vers une planète lointaine.
    pub fn leave_orbit(&mut self) {
        self.in_orbit_around = None;
        self.has_changed_orbit = false;
    }
}

/// Gravité **locale** d'une structure : un rectangle du monde dans lequel les
/// orbiteurs qui s'y trouvent sont tirés dans une direction fixe.
///
/// C'est la gravité du vaisseau : la planète attire en `1/r²` depuis son centre
/// (`Orbit`), alors qu'une salle veut une chute **uniforme**, dans une direction
/// donnée, sans centre d'attraction. Les deux champs n'entrent jamais en
/// concurrence (le vaisseau est hors du champ de la planète).
#[derive(Debug, Component, Reflect)]
#[reflect(Component)]
pub struct LocalGravity {
    /// Sens de la chute, en repère **monde** (ex. `Vec2::NEG_Y`).
    pub direction: Vec2,
    /// Force appliquée, mêmes unités que [`Orbit::force_intensity`].
    pub force_intensity: f32,
    /// Demi-tailles du rectangle d'influence, autour de la `Position` porteuse.
    pub half_extents: Vec2,
}

/// Applique l'attraction de la planète la plus proche à chaque orbiteur.
///
/// `ConstantForce` persiste tant qu'on ne l'efface pas : on la remet à zéro à
/// chaque pas (l'équivalent du `reset_forces` de rapier), puis on l'écrit pour
/// les orbiteurs effectivement dans un champ.
fn handle_gravity(
    q_orbit: Query<(Entity, &Orbit, &Position)>,
    mut q_orbiter: Query<(&Position, &mut Orbiter, &mut ConstantForce)>,
) {
    for (_, _, mut force) in &mut q_orbiter {
        force.0 = Vec2::ZERO;
    }

    for (orbiter_pos, mut orbiter, mut force) in &mut q_orbiter {
        let mut orbits: Vec<(Entity, f32)> = vec![];

        for (orbit_entity, orbit, orbit_pos) in q_orbit.iter() {
            let raw_distance = (orbit_pos.0 - orbiter_pos.0).length();
            if raw_distance <= orbit.field_radius {
                orbits.push((orbit_entity, raw_distance + orbit.distance_modifier));
            }
        }

        if orbits.is_empty() {
            continue;
        }

        orbits.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
        let (closest_orbit_entity, _) = orbits[0];
        let (_, orbit, orbit_pos) = q_orbit.get(closest_orbit_entity).unwrap();

        let direction = (orbit_pos.0 - orbiter_pos.0).normalize_or_zero();
        force.0 = direction * orbit.force_intensity * orbiter.gravity_scale;

        orbiter.has_changed_orbit = orbiter.in_orbit_around != Some(closest_orbit_entity);
        orbiter.in_orbit_around = Some(closest_orbit_entity);
    }
}

/// Applique la gravité **locale** d'une structure (le vaisseau) aux orbiteurs
/// présents dans son rectangle d'influence.
///
/// Se greffe après [`handle_gravity`] : celui-ci remet `ConstantForce` à zéro
/// pour **tous** les orbiteurs, donc une gravité locale écrite avant lui serait
/// aussitôt effacée. Les champs de la planète et du vaisseau sont disjoints, les
/// deux contributions s'additionnent sans se marcher dessus.
fn handle_local_gravity(
    q_local: Query<(&LocalGravity, &Position)>,
    mut q_orbiter: Query<(&Position, &Orbiter, &mut ConstantForce)>,
) {
    for (orbiter_pos, orbiter, mut force) in &mut q_orbiter {
        for (local, local_pos) in &q_local {
            let delta = (orbiter_pos.0 - local_pos.0).abs();
            if delta.x <= local.half_extents.x && delta.y <= local.half_extents.y {
                force.0 += local.direction * local.force_intensity * orbiter.gravity_scale;
            }
        }
    }
}

/// Oriente progressivement l'orbiteur pour qu'il « regarde » sa planète.
fn handle_orbiter_orientation(
    mut q_orbiter: Query<(&Position, &mut Rotation, &mut Orbiter)>,
    q_orbit: Query<&Position, With<Orbit>>,
) {
    for (translation_orbiter, mut rotation, mut orbiter) in &mut q_orbiter {
        if orbiter.lerp_speed <= 0. {
            continue;
        }

        let orbit_entity = match orbiter.in_orbit_around {
            Some(o) => o,
            None => continue,
        };

        let translation_orbit = q_orbit.get(orbit_entity).unwrap().0;

        let direction = (translation_orbit - translation_orbiter.0).normalize_or_zero();
        let angle = direction.y.atan2(direction.x);
        // Le sprite est dessiné « vers le haut » : on ajoute 90° pour que son
        // axe des ordonnées pointe vers la planète.
        let target_angle = angle + std::f32::consts::FRAC_PI_2;

        if orbiter.has_changed_orbit {
            orbiter.prev_orbit_angle = rotation.as_radians();
            orbiter.lerp_amount = 1.;

            info!(
                "prev angle : {}, target angle : {}",
                orbiter.prev_orbit_angle, target_angle
            );
        }

        if orbiter.lerp_amount > 0. {
            orbiter.lerp_amount -= orbiter.lerp_speed;
            let angle = lerp_angle(target_angle, orbiter.prev_orbit_angle, orbiter.lerp_amount);
            *rotation = Rotation::radians(angle);
        } else {
            *rotation = Rotation::radians(target_angle);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::physics::{PhysicsPlugin, finish_avian, fixed_step};

    /// `Orbiter` doit insérer `ConstantForce` : c'est le seul canal par lequel
    /// `handle_gravity` applique l'attraction, et Avian ne l'ajoute pas tout
    /// seul. Sans ce composant, le `Query<..., &mut ConstantForce>` ne matche
    /// rien et le corps reste immobile.
    #[test]
    fn orbiter_requires_constant_force() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);

        let entity = app.world_mut().spawn(Orbiter::new(0.)).id();

        assert!(
            app.world().get::<ConstantForce>(entity).is_some(),
            "un `Orbiter` doit porter `ConstantForce`"
        );
    }

    /// Avec une planète dans le champ, l'orbiteur gagne de la vitesse vers elle.
    #[test]
    fn orbiter_is_pulled_toward_planet() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(PhysicsPlugin {
                show_debug_gizmo: false,
            })
            .add_plugins(GravityPlugin);
        finish_avian(&mut app);

        let orbiter = app
            .world_mut()
            .spawn((
                RigidBody::Dynamic,
                Collider::circle(1.),
                Position(Vec2::new(100., 0.)),
                Rotation::default(),
                Orbiter::new(0.),
            ))
            .id();
        app.world_mut().spawn((
            Orbit {
                force_intensity: 1000.,
                distance_modifier: 0.,
                field_radius: 1000.,
            },
            Position(Vec2::ZERO),
        ));

        // Un tick fixe fait tourner `handle_gravity` (FixedUpdate) *puis* le
        // pas physique (FixedPostUpdate) : la force écrite agit dans la foulée.
        for _ in 0..4 {
            fixed_step(&mut app);
        }

        let velocity = app.world().get::<LinearVelocity>(orbiter).unwrap().0;
        assert!(
            velocity.x < 0.,
            "l'orbiteur doit être tiré vers la planète, vitesse = {velocity:?}"
        );
    }

    /// `gravity_scale` réduit proportionnellement l'attraction subie.
    #[test]
    fn gravity_scale_scales_the_pull() {
        fn final_velocity(scale: f32) -> Vec2 {
            let mut app = App::new();
            app.add_plugins(MinimalPlugins)
                .add_plugins(PhysicsPlugin {
                    show_debug_gizmo: false,
                })
                .add_plugins(GravityPlugin);
            finish_avian(&mut app);

            let orbiter = app
                .world_mut()
                .spawn((
                    RigidBody::Dynamic,
                    Collider::circle(1.),
                    Position(Vec2::new(0., 1e7)),
                    Rotation::default(),
                    Orbiter::new(0.).with_gravity_scale(scale),
                ))
                .id();
            app.world_mut().spawn((
                Orbit {
                    force_intensity: 2025000.,
                    distance_modifier: 0.,
                    field_radius: 1e8,
                },
                Position(Vec2::ZERO),
            ));

            for _ in 0..60 {
                fixed_step(&mut app);
            }

            app.world().get::<LinearVelocity>(orbiter).unwrap().0
        }

        let full = final_velocity(1.);
        let half = final_velocity(0.5);
        assert!(
            (half.length() - full.length() * 0.5).abs() < full.length() * 1e-3,
            "la moitié d'échelle doit donner la moitié de vitesse, full = {full:?}, half = {half:?}"
        );
    }

    /// Une seconde simulée de gravité ajoute `force / masse` à la vitesse.
    ///
    /// La force est intégrée `F/m × dt` à chaque tick ; sur 60 ticks de
    /// `1/60 s`, la somme vaut exactement `F/m`. Ce test lie la valeur réelle de
    /// `gravity_intensity` (×225) au pas de temps : une échelle oubliée quelque
    /// part le fait échouer.
    #[test]
    fn one_second_of_gravity_adds_force_over_mass() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(PhysicsPlugin {
                show_debug_gizmo: false,
            })
            .add_plugins(GravityPlugin);
        finish_avian(&mut app);

        // Valeur réellement utilisée par la planète 1 (`game::mod`).
        let force = 2025000.;
        let orbiter = app
            .world_mut()
            .spawn((
                RigidBody::Dynamic,
                Collider::circle(1.),
                Position(Vec2::ZERO),
                Rotation::default(),
                Orbiter::new(0.),
            ))
            .id();
        // Planète très loin : le champ conserve la même direction et l'orbiteur
        // accélère en ligne droite sans jamais la dépasser (le test porterait sur
        // un régime d'oscillation sinon).
        app.world_mut().spawn((
            Orbit {
                force_intensity: force,
                distance_modifier: 0.,
                field_radius: 1e8,
            },
            Position(Vec2::new(0., 1e7)),
        ));

        for _ in 0..60 {
            fixed_step(&mut app);
        }

        let inverse_mass = app.world().get::<ComputedMass>(orbiter).unwrap().inverse();
        let velocity = app.world().get::<LinearVelocity>(orbiter).unwrap().0;
        let expected = force * inverse_mass;
        assert!(
            (velocity.length() - expected).abs() < expected * 1e-3,
            "vitesse {:?}, attendu {:?}",
            velocity.length(),
            expected
        );
    }

    /// Un orbiteur posé dans le rectangle d'une gravité locale tombe dans la
    /// direction de celle-ci (ici vers le bas), sans qu'aucune planète ne
    /// l'attire.
    #[test]
    fn local_gravity_pulls_orbiter_down_inside_the_region() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(PhysicsPlugin {
                show_debug_gizmo: false,
            })
            .add_plugins(GravityPlugin);
        finish_avian(&mut app);

        let orbiter = app
            .world_mut()
            .spawn((
                RigidBody::Dynamic,
                Collider::circle(1.),
                Position(Vec2::ZERO),
                Rotation::default(),
                Orbiter::new(0.),
            ))
            .id();

        app.world_mut().spawn((
            LocalGravity {
                direction: Vec2::NEG_Y,
                force_intensity: 2025000.,
                half_extents: Vec2::new(500., 300.),
            },
            Position(Vec2::ZERO),
        ));

        for _ in 0..60 {
            fixed_step(&mut app);
        }

        let velocity = app.world().get::<LinearVelocity>(orbiter).unwrap().0;
        assert!(
            velocity.y < 0.,
            "l'orbiteur doit chuter dans la direction locale : {velocity:?}"
        );
    }

    /// Un orbiteur **hors** du rectangle n'est pas attiré : la gravité locale est
    /// bornée, ce qui est tout l'intérêt d'une salle.
    #[test]
    fn local_gravity_ignores_orbiter_outside_the_region() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(PhysicsPlugin {
                show_debug_gizmo: false,
            })
            .add_plugins(GravityPlugin);
        finish_avian(&mut app);

        let orbiter = app
            .world_mut()
            .spawn((
                RigidBody::Dynamic,
                Collider::circle(1.),
                Position(Vec2::new(0., 1000.)),
                Rotation::default(),
                Orbiter::new(0.),
            ))
            .id();

        app.world_mut().spawn((
            LocalGravity {
                direction: Vec2::NEG_Y,
                force_intensity: 2025000.,
                half_extents: Vec2::new(500., 300.),
            },
            Position(Vec2::ZERO),
        ));

        for _ in 0..60 {
            fixed_step(&mut app);
        }

        let velocity = app.world().get::<LinearVelocity>(orbiter).unwrap().0;
        assert!(
            velocity.length() < 1e-3,
            "hors du rectangle, aucune gravité locale ne doit s'appliquer : {velocity:?}"
        );
    }
}
