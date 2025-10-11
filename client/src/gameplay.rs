use bevy::{
    ecs::system::{SystemId, command},
    prelude::*,
};
use nalgebra::{Vector2, vector};
use rapier2d::prelude::{ColliderBuilder, RigidBodyBuilder};

use crate::{
    CurrentStepInputs, PlayerRole,
    physics::{PhysicPosition, PhysicsStates, RigidBodyComp},
};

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

#[derive(Debug, Component)]
pub struct Player {
    pub role: PlayerRole,
    pub is_grounded: bool,
    pub jump_step_timer: u8,
    pub shoot_step_timer: u8,
    pub gun_rotor: f32,
}

impl Player {
    fn new(role: PlayerRole) -> Self {
        Self {
            role,
            is_grounded: false,
            jump_step_timer: 0,
            shoot_step_timer: 0,
            gun_rotor: 0.,
        }
    }
}

// Gun
pub const GUN_WIDTH: f32 = 1.5;
pub const GUN_HEIGHT: f32 = 0.5;
pub const GUN_LOCAL_Y: f32 = 0.5;
pub const GUN_LOCAL_X: f32 = 1.;
const SHOOT_TIMER: u8 = 60;

// Projectile
pub const PROJECTILE_RADIUS: f32 = 0.5;
const PROJECTILE_SPAWN_DISTANCE: f32 = 2.;
const PROJECTILE_SPEED: f32 = 100.;

#[derive(Debug, Component)]
pub struct Projectile {
    from_player: PlayerRole,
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
        world.register_system(apply_gun_rotation),
        world.register_system(handle_shoot),
        world.register_system(projectile_contact),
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
                .can_sleep(false)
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
                .can_sleep(false)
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
) {
    for (mut player, rb_c) in q {
        if player.jump_step_timer > 0 {
            player.jump_step_timer -= 1;
            continue;
        }

        let input = step_inputs.get_input(&player.role);
        if !input.jump || !player.is_grounded {
            continue;
        }

        physics.apply_impulse(rb_c.rb_handle, Vector2::new(0., PLAYER_JUMP_FORCE));
        player.jump_step_timer = JUMP_TIMER;
    }
}

fn handle_player_movement(
    q: Query<(&Player, &RigidBodyComp)>,
    mut physics: ResMut<PhysicsStates>,
    step_inputs: Res<CurrentStepInputs>,
) {
    for (player, rb_c) in q {
        let input = step_inputs.get_input(&player.role);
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
        let input = inputs.get_input(&player.role);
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

        let input = inputs.get_input(&player.role);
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
                from_player: player.role,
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
    }
}

fn projectile_contact(
    q_projectile: Query<(Entity, &RigidBodyComp, &Projectile), Without<Player>>,
    q_player: Query<(&RigidBodyComp, &Player)>,
    mut physics_state: ResMut<PhysicsStates>,
    mut commands: Commands,
) {
    for (entity, rb_c, projectile) in q_projectile {
        let (player_rbc, _) = q_player
            .iter()
            .find(|(_, player)| player.role == projectile.from_player)
            .unwrap();

        if physics_state
            .narrow_phase
            .contact_pairs()
            .any(|contact_pair| {
                (contact_pair.collider1 == rb_c.coll_handle
                    || contact_pair.collider2 == rb_c.coll_handle)
                    && contact_pair.collider1 != player_rbc.coll_handle
                    && contact_pair.collider2 != player_rbc.coll_handle
            })
        {
            commands.entity(entity).despawn();
            physics_state.remove_rb(rb_c.rb_handle);
        }
    }
}
