use bevy::{color::palettes::tailwind::GREEN_400, prelude::*};
use nalgebra::Vector2;
use rapier2d::{parry::query::ShapeCastOptions, prelude::*};

use crate::{ValidInputSchedule, game::GRAVITY};

pub struct PhysicsPlugin {
    pub show_debug_gizmo: bool,
}

impl Plugin for PhysicsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PhysicsStates>()
            .add_systems(
                ValidInputSchedule,
                (do_physics_step, update_pos, update_rotation),
            )
            .add_systems(
                Update,
                (sync_pos_with_transform, sync_rotation_with_transform),
            )
            .add_observer(on_rigid_body_comp_despawn);

        if self.show_debug_gizmo {
            app.add_systems(Update, show_gizmos);
        }
    }
}

#[derive(Resource)]
pub struct PhysicsStates {
    pub islands: IslandManager,
    pub broad_phase: DefaultBroadPhase,
    pub narrow_phase: NarrowPhase,
    pub bodies: RigidBodySet,
    pub colliders: ColliderSet,
    pub impulse_joints: ImpulseJointSet,
    pub multibody_joints: MultibodyJointSet,
    pub ccd_solver: CCDSolver,
    pub integration_parameters: IntegrationParameters,
    pub gravity: Vector<f32>,
}

impl Default for PhysicsStates {
    fn default() -> Self {
        Self {
            islands: Default::default(),
            broad_phase: Default::default(),
            narrow_phase: Default::default(),
            bodies: Default::default(),
            colliders: Default::default(),
            impulse_joints: Default::default(),
            multibody_joints: Default::default(),
            ccd_solver: Default::default(),
            integration_parameters: IntegrationParameters {
                dt: 1. / 4.,
                ..default()
            },
            gravity: GRAVITY,
        }
    }
}

impl PhysicsStates {
    pub fn do_step(&mut self) {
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

    pub fn register_sensor(&mut self, mut collider: Collider) -> SensorComp {
        collider.set_sensor(true);
        let coll_handle = self.colliders.insert(collider);
        SensorComp { coll_handle }
    }

    pub fn register_sensor_with_parent(
        &mut self,
        mut collider: Collider,
        rb_handle: RigidBodyHandle,
    ) -> SensorComp {
        collider.set_sensor(true);
        let coll_handle = self
            .colliders
            .insert_with_parent(collider, rb_handle, &mut self.bodies);
        SensorComp { coll_handle }
    }

    pub fn remove_rb(&mut self, rb_handle: RigidBodyHandle) {
        self.bodies.remove(
            rb_handle,
            &mut self.islands,
            &mut self.colliders,
            &mut self.impulse_joints,
            &mut self.multibody_joints,
            true,
        );
    }

    pub fn remove_sensor(&mut self, coll_handle: ColliderHandle) {
        self.colliders
            .remove(coll_handle, &mut self.islands, &mut self.bodies, true);
    }

    pub fn cast_shape(
        &self,
        shape: &dyn Shape,
        pos: Vector2<f32>,
        dir: &Vector<f32>,
        distance: f32,
        excludes_rb: Vec<RigidBodyHandle>,
        collision_groups: InteractionGroups,
    ) -> Option<(ColliderHandle, ShapeCastHit)> {
        let shape_pos = Isometry::new(pos, 0.);
        let mut filter = QueryFilter::new();
        for rb in excludes_rb {
            filter = filter.exclude_rigid_body(rb).groups(collision_groups);
        }

        let query_pipeline = self.broad_phase.as_query_pipeline(
            self.narrow_phase.query_dispatcher(),
            &self.bodies,
            &self.colliders,
            filter,
        );

        let options = ShapeCastOptions {
            max_time_of_impact: 0.5,
            target_distance: distance,
            stop_at_penetration: false,
            compute_impact_geometry_on_penetration: false,
        };

        query_pipeline.cast_shape(&shape_pos, dir, shape, options)
    }

    pub fn intersection_shape(
        &self,
        shape: &dyn Shape,
        pos: Vector2<f32>,
        excludes_rb: Vec<RigidBodyHandle>,
    ) -> Vec<ColliderHandle> {
        let shape_pos = Isometry::new(pos, 0.);
        let mut filter = QueryFilter::new();
        for rb in excludes_rb {
            filter = filter.exclude_rigid_body(rb);
        }

        let query_pipeline = self.broad_phase.as_query_pipeline(
            self.narrow_phase.query_dispatcher(),
            &self.bodies,
            &self.colliders,
            filter,
        );

        query_pipeline
            .intersect_shape(shape_pos, shape)
            .map(|(coll_handle, _)| coll_handle.clone())
            .collect()
    }

    pub fn intersection_collider(&self, coll: ColliderHandle) -> Vec<ColliderHandle> {
        let mut res = Vec::<ColliderHandle>::new();
        for (c_1, c_2, intersecting) in self.narrow_phase.intersection_pairs_with(coll) {
            if !intersecting {
                continue;
            }

            let to_add = if c_1 == coll { c_2 } else { c_1 };
            res.push(to_add);
        }

        res
    }

    pub fn apply_impulse(
        &mut self,
        rb_handle: RigidBodyHandle,
        vec: Vector<rapier2d::prelude::Real>,
    ) {
        self.bodies[rb_handle].apply_impulse(vec, true);
    }
}

fn show_gizmos(physic: Res<PhysicsStates>, mut gizmos: Gizmos) {
    let color = Color::from(GREEN_400);
    for (_, collider) in physic.colliders.iter() {
        let translation = collider.position().translation;
        let translation = vec2(translation.x, translation.y);
        let rotation = Rot2::radians(collider.rotation().angle());
        let isometry = Isometry2d::new(translation, rotation);
        match collider.shape().as_typed_shape() {
            rapier2d::prelude::TypedShape::Ball(ball) => {
                gizmos.circle_2d(isometry, ball.radius, color);
            }
            rapier2d::prelude::TypedShape::Cuboid(cuboid) => {
                let half_extents = cuboid.half_extents;
                gizmos.rect_2d(
                    isometry,
                    vec2(half_extents.x * 2., half_extents.y * 2.),
                    color,
                );
            }
            rapier2d::prelude::TypedShape::Capsule(capsule) => {
                let radius = capsule.radius;
                let height = capsule.segment.b.y;

                let end_pos_rotated = collider.rotation() * Vector2::new(0., -height);
                let start_pos_rotated = collider.rotation() * Vector2::new(0., height);
                let translation = isometry.translation;
                gizmos.circle_2d(
                    Isometry2d::from_translation(
                        vec2(start_pos_rotated.x, start_pos_rotated.y) + translation,
                    ),
                    radius,
                    color,
                );

                let end_isometry = Isometry2d::from_translation(
                    vec2(end_pos_rotated.x, end_pos_rotated.y) + translation,
                );
                gizmos.circle_2d(end_isometry, radius, color);

                gizmos.rect_2d(isometry, vec2(radius * 2., height * 2.), color);
            }
            _ => (),
        }
    }
}

fn do_physics_step(mut physics_state: ResMut<PhysicsStates>) {
    physics_state.do_step();
}

#[derive(Component, Clone)]
#[require(PhysicPosition, PhysicRotation)]
pub struct RigidBodyComp {
    pub rb_handle: RigidBodyHandle,
    pub coll_handle: ColliderHandle,
}

#[derive(Component, Clone)]
pub struct SensorComp {
    pub coll_handle: ColliderHandle,
}

#[derive(Component, Default)]
pub struct PhysicPosition {
    pub visual_translation: Vector2<f32>,
    pub interpolation_factor: f32,
    pub offset: Vector2<f32>,
}

#[derive(Component, Default)]
pub struct PhysicRotation {
    pub angle: f32,
    pub interpolation_factor: f32,
}

fn on_rigid_body_comp_despawn(
    despawned: On<Despawn<RigidBodyComp>>,
    mut physics: ResMut<PhysicsStates>,
    q: Query<&RigidBodyComp>,
) {
    let rb_c = q.get(despawned.event_target()).unwrap();
    physics.remove_rb(rb_c.rb_handle);
}

fn update_pos(q: Query<(&mut PhysicPosition, &RigidBodyComp)>, physics_state: Res<PhysicsStates>) {
    for (mut physic_pos, rb_comp) in q {
        if let Some(rb) = physics_state.bodies.get(rb_comp.rb_handle) {
            physic_pos.visual_translation = rb.translation() + (rb.rotation() * physic_pos.offset);
        } else {
            warn!("rb {:?} not registered", rb_comp.rb_handle);
        }
    }
}

fn sync_pos_with_transform(q: Query<(&mut Transform, &PhysicPosition)>, time: Res<Time>) {
    for (mut transform, physic_pos) in q {
        // Conversion nalgebra -> bevy écrite à la main : la feature
        // `convert-glam030` de nalgebra a été retirée (voir `Cargo.toml`).
        let pos_as_vec2: Vec2 =
            Vec2::new(physic_pos.visual_translation.x, physic_pos.visual_translation.y);
        transform.translation = transform.translation.lerp(
            pos_as_vec2.extend(0.),
            physic_pos.interpolation_factor * time.delta_secs(),
        );
    }
}

fn update_rotation(
    q: Query<(&mut PhysicRotation, &RigidBodyComp)>,
    physics_state: Res<PhysicsStates>,
) {
    for (mut rot, rb_comp) in q {
        if let Some(rb) = physics_state.bodies.get(rb_comp.rb_handle) {
            rot.angle = rb.rotation().angle();
        } else {
            warn!("rb {:?} not registered", rb_comp.rb_handle);
        }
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
