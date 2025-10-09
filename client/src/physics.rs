use bevy::{ecs::system::SystemId, prelude::*};
use nalgebra::Vector2;
use rapier2d::prelude::*;

pub struct PhysicsPlugin;

impl Plugin for PhysicsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PhysicsStates>();
    }
}

pub fn physics_systems(world: &mut World) -> Vec<SystemId> {
    vec![
        world.register_system(sync_vel),
        world.register_system(do_physics_step),
        world.register_system(sync_pos),
    ]
}

#[derive(Resource, Default)]
pub struct PhysicsStates {
    islands: IslandManager,
    broad_phase: DefaultBroadPhase,
    narrow_phase: NarrowPhase,
    bodies: RigidBodySet,
    colliders: ColliderSet,
    impulse_joints: ImpulseJointSet,
    multibody_joints: MultibodyJointSet,
    ccd_solver: CCDSolver,
    integration_parameters: IntegrationParameters,
    gravity: Vector<f32>,
}

impl PhysicsStates {
    fn do_step(&mut self) {
        let physics_hooks = ();
        let event_handler = ();
        PhysicsPipeline::new().step(
            &mut self.gravity,
            &mut self.integration_parameters,
            &mut self.islands,
            &mut self.broad_phase,
            &mut self.narrow_phase,
            &mut self.bodies,
            &mut self.colliders,
            &mut self.impulse_joints,
            &mut self.multibody_joints,
            &mut self.ccd_solver,
            &physics_hooks,
            &event_handler,
        );
    }

    pub fn register_rb(&mut self, rb: RigidBody, collider: Collider) -> RigidBodyComp {
        let rb_handle = self.bodies.insert(rb);
        let coll_handle = self
            .colliders
            .insert_with_parent(collider, rb_handle, &mut self.bodies);
        RigidBodyComp {
            rb_handle,
            coll_handle,
        }
    }
}

fn do_physics_step(mut physics_state: ResMut<PhysicsStates>) {
    physics_state.do_step();
}

#[derive(Component)]
pub struct RigidBodyComp {
    rb_handle: RigidBodyHandle,
    coll_handle: ColliderHandle,
}

#[derive(Component, Deref, DerefMut, Default)]
pub struct Velocity(pub Vector2<f32>);

fn sync_vel(q_vel: Query<(&Velocity, &RigidBodyComp)>, mut physics_state: ResMut<PhysicsStates>) {
    for (vel, rb_comp) in q_vel {
        if let Some(rb) = physics_state.bodies.get_mut(rb_comp.rb_handle) {
            //info!("sync_vel");
            rb.set_linvel(**vel, true);
        } else {
            warn!("rb {:?} not registered", rb_comp.rb_handle);
        }
    }
}

#[derive(Component, Deref, DerefMut)]
pub struct PhysicPosition(pub Vector2<f32>);

fn sync_pos(q: Query<(&mut PhysicPosition, &RigidBodyComp)>, physics_state: Res<PhysicsStates>) {
    for (mut pos, rb_comp) in q {
        if let Some(rb) = physics_state.bodies.get(rb_comp.rb_handle) {
            //info!("sync_pos");
            **pos = rb.position().translation.vector;
        } else {
            warn!("rb {:?} not registered", rb_comp.rb_handle);
        }
    }
}
