use bevy::prelude::*;
use nalgebra::{Vector2, vector};
use rapier2d::prelude::{ColliderBuilder, RigidBodyBuilder};
use shared::ClientId;

use crate::{
    CurrentStepInputs, GlobalState, PlayerClient, SendMessage, ValidInputSchedule,
    audio::{PlaySound, Sounds},
    game::{projectile::ProjectilePlugin, weapon::WeaponPlugin},
    physics::{PhysicPosition, PhysicsStates, RigidBodyComp},
};

mod projectile;
mod weapon;

pub struct GamePlugin;

impl Plugin for GamePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((WeaponPlugin, ProjectilePlugin))
            .add_systems(OnEnter(GlobalState::InMatch), setup_level)
            .add_systems(OnEnter(GlobalState::InLocalTesting), setup_level)
            .add_systems(OnExit(GlobalState::InMatch), despawn_level)
            .add_systems(
                ValidInputSchedule,
                (
                    update_players_grounded,
                    handle_player_jump,
                    handle_player_movement,
                    handle_dead_players,
                )
                    .in_set(GameLogicSet),
            );
    }
}

#[derive(Debug, SystemSet, Hash, Clone, PartialEq, Eq)]
pub struct GameLogicSet;

pub const GRAVITY: Vector2<f32> = Vector2::new(0., -9.81);

//Players
pub const PLAYER_ACCELERATION: f32 = 2.;
pub const PLAYER_MAX_SPEED: f32 = 10.;
pub const PLAYER_DECELERATION: f32 = 3.;
const SPACE_BETWEEN_PLAYERS: f32 = 30.;
const PLAYER_Y_POS: f32 = 0.;
pub const PLAYER_RADIUS: f32 = 1.;
pub const PLAYER_HEIGHT: f32 = 2.;
const PLAYER_JUMP_FORCE: f32 = 100.;
const JUMP_TIMER: u8 = 10;
pub const PLAYER_MAX_HP: f32 = 20.;

#[derive(Debug, Component, Clone)]
pub struct Player {
    pub id: ClientId,
    pub is_grounded: bool,
    pub hp: f32,
    pub jump_step_timer: u8,
}

impl Player {
    fn new(id: ClientId) -> Self {
        Self {
            id,
            is_grounded: false,
            jump_step_timer: 0,
            hp: PLAYER_MAX_HP,
        }
    }
}

#[derive(Component)]
pub struct PlayerDead;

// Explosion
pub const EXPLOSION_RADIUS: f32 = 2.;
pub const EXPLOSION_FORCE: f32 = 10.;

#[derive(Debug, Component)]
pub struct Explosion {
    pub radius: f32,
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

pub fn despawn_level(
    mut commands: Commands,
    mut physics_state: ResMut<PhysicsStates>,
    q_rb: Query<(Entity, &RigidBodyComp)>,
) {
    for (entity, rbc) in q_rb {
        commands.entity(entity).despawn();
        physics_state.remove_rb(rbc.rb_handle);
    }
}

pub fn setup_level(
    mut commands: Commands,
    mut physics_state: ResMut<PhysicsStates>,
    q: Query<&PlayerClient>,
) {
    info!("setup level");
    let mut position = Vector2::new(-SPACE_BETWEEN_PLAYERS, PLAYER_Y_POS);
    for player_client in q.iter() {
        info!("spawn player {}", player_client.id);
        commands.spawn((
            Player::new(player_client.id),
            Transform::from_translation(vec3(-SPACE_BETWEEN_PLAYERS, PLAYER_Y_POS, 0.)),
            PhysicPosition(position),
            physics_state.register_rb(
                RigidBodyBuilder::dynamic()
                    .translation(position)
                    .lock_rotations()
                    .can_sleep(false)
                    .build(),
                ColliderBuilder::capsule_y(PLAYER_HEIGHT / 2., PLAYER_RADIUS).build(),
            ),
        ));
        position.x += SPACE_BETWEEN_PLAYERS;
    }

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
    q: Query<(&PhysicPosition, &RigidBodyComp, &mut Player)>,
    physics_state: Res<PhysicsStates>,
) {
    for (player_pos, rb_c, mut player_state) in q {
        let ball = rapier2d::prelude::Ball::new(PLAYER_RADIUS);
        player_state.is_grounded = physics_state
            .cast_shape(&ball, **player_pos, &vector![0., -1.], vec![rb_c.rb_handle])
            .is_some();
    }
}

fn handle_player_jump(
    q: Query<(&mut Player, &RigidBodyComp)>,
    mut physics: ResMut<PhysicsStates>,
    step_inputs: Res<CurrentStepInputs>,
    mut commands: Commands,
) {
    for (mut player, rb_c) in q {
        if player.jump_step_timer > 0 {
            player.jump_step_timer -= 1;
            continue;
        }

        let input = step_inputs.get_input(&player.id);
        if !input.jump || !player.is_grounded {
            continue;
        }

        physics.apply_impulse(rb_c.rb_handle, Vector2::new(0., PLAYER_JUMP_FORCE));
        player.jump_step_timer = JUMP_TIMER;
        commands.trigger(PlaySound(Sounds::Jump));
    }
}

fn handle_player_movement(
    q: Query<(&RigidBodyComp, &Player)>,
    mut physics: ResMut<PhysicsStates>,
    step_inputs: Res<CurrentStepInputs>,
) {
    for (rb_c, player) in q {
        let input = step_inputs.get_input(&player.id);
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
        if player_vel.x.abs() > PLAYER_MAX_SPEED {
            player_vel.x = PLAYER_MAX_SPEED * player_dir;
        } else if player_vel.x.abs() <= PLAYER_DECELERATION && input_dir == 0 {
            player_vel.x = 0.;
        } else if input_dir == 0 {
            player_vel.x += PLAYER_DECELERATION * -player_dir
        } else {
            player_vel.x += PLAYER_ACCELERATION * (input_dir as f32);
        }

        physics.bodies[rb_c.rb_handle].set_linvel(player_vel.into(), false);
    }
}

fn handle_dead_players(mut commands: Commands, q: Query<(Entity, &Player)>) {
    for (entity, player) in q {
        if player.hp <= 0. {
            info!("despawn player entity");
            commands.entity(entity).despawn();
            commands.trigger(PlaySound(Sounds::PlayerDeath));
        }
    }
    if q.iter().filter(|(_, player)| player.hp > 0.).count() <= 1 {
        commands.trigger(SendMessage(shared::ClientToServerMessage::MatchFinished));
    }
}
