use std::collections::HashMap;

use bevy::prelude::*;
use nalgebra::Vector2;
use rapier2d::prelude::RigidBodyHandle;

use crate::{
    ValidInputSchedule,
    physics::{PhysicsStates, RigidBodyComp, SensorComp},
};

pub struct GravityPlugin;
impl Plugin for GravityPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(ValidInputSchedule, handle_gravity);
    }
}

#[derive(Debug, Component)]
pub enum Orbit {
    Linear(Vector2<f32>),
    Sphere(f32),
}

#[derive(Debug, Component, Default)]
pub struct Orbiter {
    in_orbit: bool,
}

fn handle_gravity(
    q_orbit: Query<(&Orbit, &SensorComp, Option<&RigidBodyComp>)>,
    mut q_orbiter: Query<(&RigidBodyComp, &mut Orbiter)>,
    mut physics: ResMut<PhysicsStates>,
) {
    let mut orbiter_map: HashMap<RigidBodyHandle, Mut<Orbiter>> = q_orbiter
        .iter_mut()
        .map(|(rb, orbiter)| (rb.rb_handle, orbiter))
        .collect();

    orbiter_map.iter_mut().for_each(|(rb_handle, orbiter)| {
        orbiter.in_orbit = false;
        physics.bodies[*rb_handle].reset_forces(true);
    });

    for (orbit, sensor_comp, opt_orbit_rbc) in q_orbit {
        for other_coll_handle in physics.intersection_collider(sensor_comp.coll_handle) {
            let orbiter_rb_handle = match physics.colliders[other_coll_handle].parent() {
                Some(rb) => rb,
                None => continue,
            };

            let orbiter = orbiter_map.get_mut(&orbiter_rb_handle).unwrap();

            if orbiter.in_orbit {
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

                    let direction = (orbiter_translation - orbit_translation).normalize();
                    force_to_apply = direction * (*force_intencity);
                }
            }

            physics.bodies[orbiter_rb_handle].add_force(force_to_apply, true);
            orbiter.in_orbit = true;
        }
    }
}

fn handle_orbiter_orientation() {}
