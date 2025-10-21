use bevy::{color::palettes::css::LIGHT_GRAY, prelude::*};
use nalgebra::{Vector2, vector};
use rapier2d::prelude::{ColliderBuilder, RigidBodyBuilder};
use shared::ClientId;

use crate::{
    SendMessage, ValidInputSchedule,
    audio::{PlaySound, Sounds},
    network::CurrentStepInputs,
    physics::{PhysicPosition, PhysicsStates, RigidBodyComp},
};

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PlayerAsset>()
            .add_systems(
                ValidInputSchedule,
                (
                    update_players_grounded,
                    handle_player_jump,
                    handle_player_movement,
                    handle_dead_players,
                ),
            )
            .add_observer(on_player_spawn);
    }
}

const PLAYER_ACCELERATION: f32 = 2.;
const PLAYER_MAX_SPEED: f32 = 10.;
const PLAYER_DECELERATION: f32 = 3.;
const PLAYER_RADIUS: f32 = 1.;
const PLAYER_HEIGHT: f32 = 2.;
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
    pub fn new(id: ClientId) -> Self {
        Self {
            id,
            is_grounded: false,
            jump_step_timer: 0,
            hp: PLAYER_MAX_HP,
        }
    }
}

#[derive(Debug, Resource)]
struct PlayerAsset {
    mesh: Handle<Mesh>,
    mat: Handle<ColorMaterial>,
}

impl FromWorld for PlayerAsset {
    fn from_world(world: &mut World) -> Self {
        let mesh = world
            .resource_mut::<Assets<Mesh>>()
            .add(Capsule2d::new(PLAYER_RADIUS, PLAYER_HEIGHT));
        let mat = world
            .resource_mut::<Assets<ColorMaterial>>()
            .add(Color::from(LIGHT_GRAY));

        Self { mesh, mat }
    }
}

#[derive(Debug, Event)]
pub struct SpawnPlayer {
    pub client_id: ClientId,
    pub translation: Vector2<f32>,
}

fn on_player_spawn(
    event: On<SpawnPlayer>,
    mut commands: Commands,
    assets: Res<PlayerAsset>,
    mut physics_state: ResMut<PhysicsStates>,
) {
    commands.spawn((
        Player::new(event.client_id),
        Transform::from_translation(vec3(event.translation.x, event.translation.y, 0.)),
        Mesh2d(assets.mesh.clone()),
        MeshMaterial2d(assets.mat.clone()),
        PhysicPosition(event.translation),
        physics_state.register_rb(
            RigidBodyBuilder::dynamic()
                .translation(event.translation)
                .lock_rotations()
                .can_sleep(false)
                .build(),
            ColliderBuilder::capsule_y(PLAYER_HEIGHT / 2., PLAYER_RADIUS).build(),
        ),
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
