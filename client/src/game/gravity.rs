use crate::game::GRAVITY_FIELD_COLLISION_GROUP;
use bevy::prelude::*;
use nalgebra::{RealField, Rotation2, UnitComplex, Vector2};

use crate::{
    ValidInputSchedule,
    physics::{PhysicsStates, RigidBodyComp, SensorComp},
};

pub struct GravityPlugin;
impl Plugin for GravityPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            ValidInputSchedule,
            (handle_gravity, handle_orbiter_orientation),
        );
    }
}

#[derive(Debug, Component)]
pub enum Orbit {
    Linear(Vector2<f32>),
    Sphere(f32),
}

#[derive(Debug, Component)]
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

fn handle_gravity(
    q_orbit: Query<(Entity, &Orbit, &SensorComp, &RigidBodyComp)>,
    mut q_orbiter: Query<(&RigidBodyComp, &mut Orbiter)>,
    mut physics: ResMut<PhysicsStates>,
) {
    q_orbiter.iter_mut().for_each(|(rbc, mut orbiter)| {
        physics.bodies[rbc.rb_handle].reset_forces(true);
    });

    for (orbiter_rbc, mut orbiter) in q_orbiter {
        let orbiter_translation = physics.bodies[orbiter_rbc.rb_handle].translation();

        let mut orbits: Vec<(Entity, f32)> = vec![];

        for intersecting_coll_handle in physics.intersection_collider(orbiter_rbc.coll_handle) {
            let intersecting_coll = &physics.colliders[intersecting_coll_handle];
            if intersecting_coll
                .collision_groups()
                .memberships
                .contains(GRAVITY_FIELD_COLLISION_GROUP)
            {
                let (orbit_entity, _, _, orbit_rbc) = q_orbit
                    .iter()
                    .find(|(_, _, sensor, _)| sensor.coll_handle == intersecting_coll_handle)
                    .unwrap();
                let distance = (physics.bodies[orbit_rbc.rb_handle].translation()
                    - orbiter_translation)
                    .norm();
                orbits.push((orbit_entity, distance));
            }
        }

        if orbits.is_empty() {
            continue;
        }

        orbits.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
        let (closest_orbit_enity, _) = orbits[0];
        let (_, orbit, _, orbit_rbc) = q_orbit.get(closest_orbit_enity).unwrap();

        let force_to_apply;
        match orbit {
            Orbit::Linear(vector) => {
                force_to_apply = *vector;
            }
            Orbit::Sphere(force_intencity) => {
                let orbit_translation = physics.bodies[orbit_rbc.rb_handle].translation();

                let direction = (orbit_translation - orbiter_translation).normalize();
                force_to_apply = direction * (*force_intencity);
            }
        }

        physics.bodies[orbiter_rbc.rb_handle].add_force(force_to_apply, true);
        orbiter.has_changed_orbit = orbiter.in_orbit_around != Some(closest_orbit_enity);
        orbiter.in_orbit_around = Some(closest_orbit_enity);
    }
}

fn handle_orbiter_orientation(
    q_orbiter: Query<(&RigidBodyComp, &mut Orbiter)>,
    q_orbit: Query<(&RigidBodyComp, &Orbit)>,
    mut physics: ResMut<PhysicsStates>,
) {
    for (rbc_orbiter, mut orbiter) in q_orbiter {
        if orbiter.lerp_speed <= 0. {
            continue;
        }

        let orbit_entity = match orbiter.in_orbit_around {
            Some(o) => o,
            None => continue,
        };

        let (rbc_orbit, orbit) = q_orbit.get(orbit_entity).unwrap();

        let target_angle: f32 = match orbit {
            Orbit::Linear(vector) => RealField::atan2(vector.y, vector.x),
            Orbit::Sphere(_) => {
                let translation_orbiter = physics.bodies[rbc_orbiter.rb_handle].translation();
                let translation_orbit = physics.bodies[rbc_orbit.rb_handle].translation();
                let direction = (translation_orbit - translation_orbiter).normalize();
                let angle = RealField::atan2(direction.y, direction.x);
                let mut rotation = Rotation2::new(angle);
                let ninety_deg = std::f32::consts::FRAC_PI_2;
                let ninety_rot = Rotation2::new(ninety_deg);
                rotation *= ninety_rot;
                rotation.angle()
            }
        };

        if orbiter.has_changed_orbit {
            orbiter.prev_orbit_angle = physics.bodies[rbc_orbiter.rb_handle].rotation().angle();
            orbiter.lerp_amount = 1.;
        }

        if orbiter.lerp_amount > 0. {
            orbiter.lerp_amount -= orbiter.lerp_speed;
            let angle = target_angle.lerp(orbiter.prev_orbit_angle, orbiter.lerp_amount);
            physics.bodies[rbc_orbiter.rb_handle].set_rotation(UnitComplex::new(angle), true);
        } else {
            physics.bodies[rbc_orbiter.rb_handle]
                .set_rotation(UnitComplex::new(target_angle), true);
        }
    }
}
