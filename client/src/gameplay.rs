use bevy::{ecs::system::SystemId, prelude::*};
use nalgebra::{Vector2, vector};
use rapier2d::prelude::{ColliderBuilder, RigidBodyBuilder};

use crate::{
    CurrentStepInputs, PlayerRole, SelfRole,
    physics::{PhysicPosition, PhysicsStates, Velocity},
};

pub const GRAVITY: Vector2<f32> = Vector2::new(0., -9.81);

//Players
const PLAYER_GROUND_MAX_SPEED: f32 = 2.;
const SPACE_BETWEEN_PLAYERS: f32 = 30.;
const PLAYER_Y_POS: f32 = 0.;
pub const PLAYER_RADIUS: f32 = 1.;
pub const PLAYER_HEIGHT: f32 = 2.;

#[derive(Debug, Component)]
pub struct Player {
    pub role: PlayerRole,
    pub is_grounded: bool,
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
        world.register_system(handle_player_movements),
    ]
}

pub fn setup_level(mut commands: Commands, mut physics_state: ResMut<PhysicsStates>) {
    //spawn player
    let position_left = Vector2::new(-SPACE_BETWEEN_PLAYERS, PLAYER_Y_POS);
    commands.spawn((
        Transform::from_translation(vec3(-SPACE_BETWEEN_PLAYERS, PLAYER_Y_POS, 0.)),
        PhysicPosition(position_left),
        Player {
            role: PlayerRole::Left,
            is_grounded: false,
        },
        physics_state.register_rb(
            RigidBodyBuilder::dynamic()
                .translation(position_left)
                .lock_rotations()
                .gravity_scale(1.)
                .build(),
            ColliderBuilder::capsule_y(PLAYER_HEIGHT / 2., PLAYER_RADIUS).build(),
        ),
        Velocity::default(),
    ));

    let position_right = Vector2::new(SPACE_BETWEEN_PLAYERS, PLAYER_Y_POS);
    commands.spawn((
        Transform::from_translation(vec3(SPACE_BETWEEN_PLAYERS, PLAYER_Y_POS, 0.)),
        PhysicPosition(position_right),
        Player {
            role: PlayerRole::Right,
            is_grounded: false,
        },
        physics_state.register_rb(
            RigidBodyBuilder::dynamic()
                .translation(position_right)
                .lock_rotations()
                .gravity_scale(1.)
                .build(),
            ColliderBuilder::capsule_y(PLAYER_HEIGHT / 2., PLAYER_RADIUS).build(),
        ),
        Velocity::default(),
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

pub fn update_players_grounded(
    q: Query<(&PhysicPosition, &mut Player)>,
    physics_state: Res<PhysicsStates>,
) {
    for (player_pos, mut player_state) in q {
        let ball = rapier2d::prelude::Ball::new(PLAYER_RADIUS);
        player_state.is_grounded = physics_state
            .cast_shape(&ball, **player_pos, &vector![0., -1.], vec![])
            .is_some();
        let role = &player_state.role;
        let grounded = &player_state.is_grounded;
        info!("player {role:?} grounded {grounded}");
    }
}

pub fn handle_player_movements(
    q: Query<(&mut Velocity, &Player)>,
    step_inputs: Res<CurrentStepInputs>,
    self_role: Res<SelfRole>,
) {
    for (mut velocity, player_state) in q {
        let input = if player_state.role == **self_role {
            step_inputs.self_input.clone()
        } else {
            step_inputs.other_input.clone()
        };
    }
}
