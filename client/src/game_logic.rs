use bevy::prelude::*;
use nalgebra::{Vector2, vector};
use rapier2d::prelude::{ColliderBuilder, ContactPair, RigidBodyBuilder};
use shared::ClientId;

use crate::{
    CurrentStepInputs, GlobalState, PlayerClient, SendMessage,
    audio::{PlaySound, Sounds},
    current_step_inputs_valid,
    physics::{PhysicPosition, PhysicsStates, RigidBodyComp},
};

pub struct GameLogicPlugin;

impl Plugin for GameLogicPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(GlobalState::InMatch), setup_level)
            .add_systems(OnEnter(GlobalState::InLocalTesting), setup_level)
            .add_systems(OnExit(GlobalState::InMatch), despawn_level)
            .add_systems(
                FixedUpdate,
                (
                    apply_gun_rotation,
                    handle_shoot,
                    projectile_contact,
                    update_players_grounded,
                    handle_player_jump,
                    handle_player_movement,
                    handle_dead_players,
                    print_fps,
                )
                    .in_set(GameLogicSet)
                    .chain()
                    .run_if(
                        in_state(GlobalState::InMatch)
                            .or(in_state(GlobalState::InLocalTesting))
                            .and(current_step_inputs_valid),
                    ),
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
pub const PLAYER_MAX_HP: f32 = 120.;

#[derive(Debug, Component, Clone)]
pub struct Player {
    pub id: ClientId,
    pub is_grounded: bool,
    pub hp: f32,
    pub jump_step_timer: u8,
    pub shoot_step_timer: u8,
    pub gun_rotor: f32,
}

impl Player {
    fn new(id: ClientId) -> Self {
        Self {
            id,
            is_grounded: false,
            jump_step_timer: 0,
            shoot_step_timer: 0,
            gun_rotor: 0.,
            hp: PLAYER_MAX_HP,
        }
    }
}

#[derive(Component)]
pub struct PlayerDead;

// Gun
pub const GUN_WIDTH: f32 = 1.5;
pub const GUN_HEIGHT: f32 = 0.5;
pub const GUN_LOCAL_Y: f32 = 0.5;
pub const GUN_LOCAL_X: f32 = 1.;
const SHOOT_TIMER: u8 = 60;

// Projectile
pub const PROJECTILE_RADIUS: f32 = 0.5;
const PROJECTILE_SPAWN_DISTANCE: f32 = 2.;
const PROJECTILE_SPEED: f32 = 50.;
const PROJECTILE_DAMAGE: f32 = 10.;

#[derive(Debug, Component)]
pub struct Projectile {
    from_player: ClientId,
    damage: f32,
}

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

fn apply_gun_rotation(q_player: Query<&mut Player>, inputs: Res<CurrentStepInputs>) {
    for mut player in q_player {
        let input = inputs.get_input(&player.id);
        player.gun_rotor = input.gun_rotation;
    }
}

fn handle_shoot(
    inputs: Res<CurrentStepInputs>,
    q_player: Query<(&mut Player, &PhysicPosition)>,
    mut physics: ResMut<PhysicsStates>,
    mut commands: Commands,
) {
    for (mut player, physic_pos) in q_player {
        if player.shoot_step_timer > 0 {
            player.shoot_step_timer -= 1;
            continue;
        }

        let input = inputs.get_input(&player.id);
        if !input.shoot {
            continue;
        }

        player.shoot_step_timer = SHOOT_TIMER;

        let rotor_pos = Vector2::new(physic_pos.x, physic_pos.y + GUN_LOCAL_Y);
        let direction = Vector2::new(player.gun_rotor.cos(), player.gun_rotor.sin());
        let projectile_pos = rotor_pos + direction * PROJECTILE_SPAWN_DISTANCE;
        let lin_vel = direction * PROJECTILE_SPEED;

        commands.spawn((
            Transform::from_translation(vec3(projectile_pos.x, projectile_pos.y, 2.)),
            PhysicPosition(projectile_pos),
            Projectile {
                from_player: player.id,
                damage: PROJECTILE_DAMAGE,
            },
            physics.register_rb(
                RigidBodyBuilder::dynamic()
                    .translation(projectile_pos)
                    .linvel(lin_vel)
                    .lock_rotations()
                    .build(),
                ColliderBuilder::ball(PROJECTILE_RADIUS).build(),
            ),
        ));

        commands.trigger(PlaySound(Sounds::GunShot));
    }
}

fn projectile_contact(
    q_projectile: Query<(Entity, &RigidBodyComp, &Projectile), Without<Player>>,
    mut q_player: Query<(&RigidBodyComp, &mut Player)>,
    mut physics_state: ResMut<PhysicsStates>,
    mut commands: Commands,
) {
    let contact_pairs: Vec<ContactPair> = physics_state
        .narrow_phase
        .contact_pairs()
        .cloned()
        .collect();

    for contact_pair in contact_pairs.iter() {
        if !contact_pair.has_any_active_contact {
            return;
        }
        for (projectile_entity, projectile_rbc, projectile) in q_projectile {
            if contact_pair.collider1 != projectile_rbc.coll_handle
                && contact_pair.collider2 != projectile_rbc.coll_handle
            {
                continue;
            }

            let rbc_owner = q_player
                .iter()
                .find(|(_, player)| player.id == projectile.from_player)
                .map(|(rbc, _)| rbc.clone())
                .unwrap();

            if contact_pair.collider1 == rbc_owner.coll_handle
                || contact_pair.collider2 == rbc_owner.coll_handle
            {
                continue;
            }

            commands.entity(projectile_entity).despawn();
            physics_state.remove_rb(projectile_rbc.rb_handle);

            for (rbc_player, mut player) in q_player.iter_mut() {
                if rbc_player.rb_handle == rbc_owner.rb_handle {
                    continue;
                }

                if contact_pair.collider1 == rbc_player.coll_handle
                    || contact_pair.collider2 == rbc_player.coll_handle
                {
                    player.hp -= projectile.damage;
                    commands.trigger(PlaySound(Sounds::PlayerHit));
                    break;
                }
            }
        }
    }
}

fn handle_dead_players(
    mut commands: Commands,
    mut physic: ResMut<PhysicsStates>,
    q: Query<(Entity, &Player, &RigidBodyComp)>,
) {
    for (entity, player, rbc) in q {
        if player.hp <= 0. {
            commands.entity(entity).despawn();
            physic.remove_rb(rbc.rb_handle);
            commands.trigger(PlaySound(Sounds::PlayerDeath));
        }
    }
    if q.iter().filter(|(_, player, _)| player.hp > 0.).count() <= 1 {
        commands.trigger(SendMessage(shared::ClientToServerMessage::MatchFinished));
    }
}

#[derive(Debug, Resource)]
pub struct FpsRes {
    last_time: f32,
    all_fps: Vec<f32>,
    print_each_nb_tick: u64,
    frame_count: u64,
}

impl Default for FpsRes {
    fn default() -> Self {
        Self {
            last_time: Default::default(),
            all_fps: Default::default(),
            print_each_nb_tick: 100,
            frame_count: Default::default(),
        }
    }
}

fn print_fps(time: Res<Time>, mut state: ResMut<FpsRes>) {
    let now = time.elapsed_secs();
    let delta = now - state.last_time;
    state.last_time = now;
    state.frame_count += 1;
    if delta > 0.00001 {
        state.all_fps.push(1. / delta);
    }
    if state.frame_count % state.print_each_nb_tick == 0 {
        let mean = state.all_fps.iter().copied().sum::<f32>() / state.all_fps.len() as f32;
        state.all_fps.clear();
        info!("sum fps for {} frames: {}", state.print_each_nb_tick, mean);
    }
}
