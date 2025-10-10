use bevy::{ecs::system::SystemId, prelude::*};
use nalgebra::{Vector2, vector};
use rapier2d::prelude::{ColliderBuilder, RigidBodyBuilder};

use crate::{
    CurrentStepInputs, PlayerRole, SelfRole,
    physics::{PhysicPosition, PhysicsStates, RigidBodyComp},
};

pub const GRAVITY: Vector2<f32> = Vector2::new(0., -9.81);

//Players
pub const PLAYER_GROUND_ACCELERATION: f32 = 2.;
pub const PLAYER_GROUND_MAX_SPEED: f32 = 10.;
pub const PLAYER_GROUND_DECELERATION: f32 = 3.;
const SPACE_BETWEEN_PLAYERS: f32 = 30.;
const PLAYER_Y_POS: f32 = 0.;
pub const PLAYER_RADIUS: f32 = 1.;
pub const PLAYER_HEIGHT: f32 = 2.;
const PLAYER_JUMP_FORCE: f32 = 100.;
const JUMP_TIMER: u8 = 10;

#[derive(Debug, Component)]
pub struct Player {
    pub role: PlayerRole,
    pub is_grounded: bool,
    pub jump_step_timer: u8,
}

impl Player {
    fn new(role: PlayerRole) -> Self {
        Self {
            role,
            is_grounded: false,
            jump_step_timer: 0,
        }
    }
}

//Walls
pub const WALL_POS: Vector2<f32> = Vector2::new(0., -20.);
pub const WALL_HEIGHT: f32 = 4.;
pub const WALL_WIDTH: f32 = 110.;

#[derive(Debug, Component)]
pub struct Wall {
    pub width: f32,
    pub height: f32,
}

pub fn gameplay_systems(world: &mut World) -> Vec<SystemId> {
    vec![
        world.register_system(update_players_grounded),
        world.register_system(handle_player_jump),
        world.register_system(handle_player_movement),
    ]
}

pub fn setup_level(mut commands: Commands, mut physics_state: ResMut<PhysicsStates>) {
    //spawn player
    let position_left = Vector2::new(-SPACE_BETWEEN_PLAYERS, PLAYER_Y_POS);
    commands.spawn((
        Transform::from_translation(vec3(-SPACE_BETWEEN_PLAYERS, PLAYER_Y_POS, 0.)),
        PhysicPosition(position_left),
        Player::new(PlayerRole::Left),
        physics_state.register_rb(
            RigidBodyBuilder::dynamic()
                .translation(position_left)
                .lock_rotations()
                .gravity_scale(1.)
                .build(),
            ColliderBuilder::capsule_y(PLAYER_HEIGHT / 2., PLAYER_RADIUS).build(),
        ),
    ));

    let position_right = Vector2::new(SPACE_BETWEEN_PLAYERS, PLAYER_Y_POS);
    commands.spawn((
        Transform::from_translation(vec3(SPACE_BETWEEN_PLAYERS, PLAYER_Y_POS, 0.)),
        PhysicPosition(position_right),
        Player::new(PlayerRole::Right),
        physics_state.register_rb(
            RigidBodyBuilder::dynamic()
                .translation(position_right)
                .lock_rotations()
                .gravity_scale(1.)
                .build(),
            ColliderBuilder::capsule_y(PLAYER_HEIGHT / 2., PLAYER_RADIUS).build(),
        ),
    ));

    //spawn wall
    commands.spawn((
        Transform::from_translation(vec3(WALL_POS.x, WALL_POS.y, 0.)),
        physics_state.register_rb(
            RigidBodyBuilder::fixed().translation(WALL_POS).build(),
            ColliderBuilder::cuboid(WALL_WIDTH / 2., WALL_HEIGHT / 2.).build(),
        ),
        Wall {
            height: WALL_HEIGHT,
            width: WALL_WIDTH,
        },
    ));
}

fn update_players_grounded(
    q: Query<(&PhysicPosition, &mut Player)>,
    physics_state: Res<PhysicsStates>,
) {
    for (player_pos, mut player_state) in q {
        let ball = rapier2d::prelude::Ball::new(PLAYER_RADIUS);
        player_state.is_grounded = physics_state
            .cast_shape(&ball, **player_pos, &vector![0., -1.], vec![])
            .is_some();
    }
}

fn handle_player_jump(
    q: Query<(&mut Player, &RigidBodyComp)>,
    mut physics: ResMut<PhysicsStates>,
    step_inputs: Res<CurrentStepInputs>,
    self_role: Res<SelfRole>,
) {
    for (mut player, rb_c) in q {
        if player.jump_step_timer > 0 {
            player.jump_step_timer -= 1;
            return;
        }

        let input = if player.role == **self_role {
            step_inputs.self_input.clone()
        } else {
            step_inputs.other_input.clone()
        };

        if !input.jump || !player.is_grounded {
            return;
        }

        info!("add jump force");
        physics.apply_impulse(rb_c.rb_handle, Vector2::new(0., PLAYER_JUMP_FORCE));
        player.jump_step_timer = JUMP_TIMER;
    }
}

fn handle_player_movement(
    q: Query<(&Player, &RigidBodyComp)>,
    mut physics: ResMut<PhysicsStates>,
    step_inputs: Res<CurrentStepInputs>,
    self_role: Res<SelfRole>,
) {
    for (player, rb_c) in q {
        let input = if player.role == **self_role {
            step_inputs.self_input.clone()
        } else {
            step_inputs.other_input.clone()
        };

        // 1. == right -1. == left
        let player_vel = &physics.bodies[rb_c.rb_handle].linvel();
        let input_dir = if input.left {
            -1
        } else if input.right {
            1
        } else {
            0
        };
        let player_dir = if player_vel.x > 0. { 1. } else { -1. };

        let mut player_vel = vec2(player_vel.x, player_vel.y);
        if player_vel.x.abs() > PLAYER_GROUND_MAX_SPEED {
            player_vel.x = PLAYER_GROUND_MAX_SPEED * player_dir;
        } else if player_vel.x.abs() <= PLAYER_GROUND_DECELERATION && input_dir == 0 {
            player_vel.x = 0.;
        } else if input_dir == 0 {
            player_vel.x += PLAYER_GROUND_DECELERATION * -player_dir
        } else {
            player_vel.x += PLAYER_GROUND_ACCELERATION * (input_dir as f32);
        }

        physics.bodies[rb_c.rb_handle].set_linvel(player_vel.into(), false);
    }
}
