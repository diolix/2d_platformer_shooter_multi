use avian2d::prelude::*;
use bevy::prelude::*;

use crate::{physics::PhysicsStepSet, utils::lerp_angle};

pub struct GravityPlugin;
impl Plugin for GravityPlugin {
    fn build(&self, app: &mut App) {
        app.register_type::<Orbit>().add_systems(
            FixedUpdate,
            (handle_gravity, handle_orbiter_orientation).after(PhysicsStepSet),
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
}

impl Orbiter {
    pub fn new(lerp_speed: f32) -> Self {
        Orbiter {
            in_orbit_around: None,
            has_changed_orbit: false,
            prev_orbit_angle: 0.,
            lerp_amount: 0.,
            lerp_speed,
        }
    }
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
        force.0 = direction * orbit.force_intensity;

        orbiter.has_changed_orbit = orbiter.in_orbit_around != Some(closest_orbit_entity);
        orbiter.in_orbit_around = Some(closest_orbit_entity);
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
    use bevy::ecs::system::RunSystemOnce;

    use crate::physics::{PhysicsPlugin, finish_avian, step_physics};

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

        // Le pas physique tourne **avant** les systèmes de gameplay : la force
        // écrite à un tour n'agit qu'au pas suivant, d'où la boucle.
        for _ in 0..4 {
            step_physics(app.world_mut());
            app.world_mut().run_system_once(handle_gravity).unwrap();
            app.world_mut()
                .run_system_once(handle_orbiter_orientation)
                .unwrap();
        }

        let velocity = app.world().get::<LinearVelocity>(orbiter).unwrap().0;
        assert!(
            velocity.x < 0.,
            "l'orbiteur doit être tiré vers la planète, vitesse = {velocity:?}"
        );
    }
}
