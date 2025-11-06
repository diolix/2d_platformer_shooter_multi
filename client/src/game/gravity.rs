use std::collections::HashMap;

use bevy::prelude::*;
use nalgebra::{RealField, Rotation2, UnitComplex, Vector2};
use rapier2d::prelude::RigidBodyHandle;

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

#[derive(Debug, Component, Default)]
pub struct Orbiter {
    in_orbit_around: Option<Entity>,
}

fn handle_gravity(
    q_orbit: Query<(Entity, &Orbit, &SensorComp, Option<&RigidBodyComp>)>,
    mut q_orbiter: Query<(&RigidBodyComp, &mut Orbiter)>,
    mut physics: ResMut<PhysicsStates>,
) {
    let mut orbiter_map: HashMap<RigidBodyHandle, Mut<Orbiter>> = q_orbiter
        .iter_mut()
        .map(|(rb, orbiter)| (rb.rb_handle, orbiter))
        .collect();

    orbiter_map.iter_mut().for_each(|(rb_handle, orbiter)| {
        orbiter.in_orbit_around = None;
        physics.bodies[*rb_handle].reset_forces(true);
    });

    for (orbit_entity, orbit, sensor_comp, opt_orbit_rbc) in q_orbit {
        for other_coll_handle in physics.intersection_collider(sensor_comp.coll_handle) {
            let orbiter_rb_handle = match physics.colliders.get(other_coll_handle) {
                Some(collider) => match collider.parent() {
                    Some(rb) => rb,
                    None => continue,
                },
                None => continue,
            };

            let orbiter = match orbiter_map.get_mut(&orbiter_rb_handle) {
                Some(o) => o,
                None => continue,
            };

            if orbiter.in_orbit_around.is_some() {
                continue;
            }

            let force_to_apply;
            match orbit {
                Orbit::Linear(vector) => {
                    force_to_apply = *vector;
                }
                Orbit::Sphere(force_intencity) => {
                    let orbit_translation = *(physics
                        .bodies
                        .get(opt_orbit_rbc.unwrap().rb_handle)
                        .unwrap()
                        .translation());

                    let orbiter_translation =
                        *(physics.bodies.get(orbiter_rb_handle).unwrap().translation());

                    let direction = (orbit_translation - orbiter_translation).normalize();
                    force_to_apply = direction * (*force_intencity);
                }
            }

            physics.bodies[orbiter_rb_handle].add_force(force_to_apply, true);
            orbiter.in_orbit_around = Some(orbit_entity);
        }
    }
}

fn handle_orbiter_orientation(
    q_orbiter: Query<(&RigidBodyComp, &Orbiter)>,
    q_orbit: Query<(&RigidBodyComp, &Orbit)>,
    mut physics: ResMut<PhysicsStates>,
) {
    for (rbc_orbiter, orbiter) in q_orbiter {
        let orbit_entity = match orbiter.in_orbit_around {
            Some(o) => o,
            None => continue,
        };

        let (rbc_orbit, orbit) = q_orbit.get(orbit_entity).unwrap();

        match orbit {
            Orbit::Linear(vector) => {
                let angle = RealField::atan2(vector.y, vector.x);
                physics.bodies[rbc_orbiter.rb_handle].set_rotation(UnitComplex::new(angle), true);
            }
            Orbit::Sphere(_) => {
                let translation_orbiter = physics.bodies[rbc_orbiter.rb_handle].translation();
                let translation_orbit = physics.bodies[rbc_orbit.rb_handle].translation();
                let direction = (translation_orbit - translation_orbiter).normalize();
                let angle = RealField::atan2(direction.y, direction.x);
                let mut rotation = Rotation2::new(angle);
                let ninety_deg = std::f32::consts::FRAC_PI_2;
                let ninety_rot = Rotation2::new(ninety_deg);
                rotation *= ninety_rot;
                physics.bodies[rbc_orbiter.rb_handle].set_rotation(rotation.into(), true);
            }
        }
    }
}
