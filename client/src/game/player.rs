use bevy::{platform::collections::HashMap, prelude::*};
use nalgebra::{Vector2, vector};
use rapier2d::prelude::{ColliderBuilder, InteractionGroups, RigidBodyBuilder};
use shared::{ClientId, PlayerColor};
use strum::IntoEnumIterator;

use crate::{
    PlayerClient, SendMessage, ValidInputSchedule,
    game::{PLAYER_COLLISION_GROUP, TERRAIN_COLLISION_GROUP, WEAPON_PICKUP_COLLISION_GROUP},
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
                    //handle_player_jump,
                    //handle_player_gravity,
                    handle_player_movement,
                    //handle_ejection_decceleration,
                    //handle_player_velocity,
                    handle_death_fall,
                    handle_dead_players,
                ),
            )
            .add_observer(on_player_spawn)
            .add_observer(on_player_take_damage);
    }
}

const PLAYER_ACCELERATION: f32 = 0.7;
const PLAYER_MAX_SPEED: f32 = 9.;
const PLAYER_DECELERATION: f32 = 0.7;
const PLAYER_RADIUS: f32 = 1.;
const PLAYER_HEIGHT: f32 = 2.;
const PLAYER_JUMP_IMPULSE: f32 = 20.;
const EJECTION_DECCELERATION: f32 = 1.;
const JUMP_TIMER: u8 = 10;
pub const PLAYER_MAX_HP: f32 = 50.;
const GRAVITY_FORCE: f32 = 0.2;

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

#[derive(Debug, Component, Deref, DerefMut, Default)]
struct PlayerMovementVelocity(Vector2<f32>);

#[derive(Debug, Component, Deref, DerefMut, Default)]
struct PlayerGravityVelocity(Vector2<f32>);

#[derive(Debug, Component, Deref, DerefMut, Default)]
pub struct PlayerEjectionVelocity(pub Vector2<f32>);

#[derive(Debug, Component, Deref, DerefMut, Default)]
pub struct PlayerJumpVelocity(pub Vector2<f32>);

#[derive(Debug, Resource)]
struct PlayerAsset {
    mesh: Handle<Mesh>,
    player_colors: HashMap<PlayerColor, Handle<ColorMaterial>>,
    jump_sound: Handle<AudioSource>,
    take_damage_sound: Handle<AudioSource>,
    death_sound: Handle<AudioSource>,
}

impl FromWorld for PlayerAsset {
    fn from_world(world: &mut World) -> Self {
        let mesh = world
            .resource_mut::<Assets<Mesh>>()
            .add(Capsule2d::new(PLAYER_RADIUS, PLAYER_HEIGHT));

        let jump_sound = world.resource_mut::<AssetServer>().load("sound/jump.mp3");

        let take_damage_sound = world
            .resource_mut::<AssetServer>()
            .load("sound/take_damage.mp3");

        let death_sound = world
            .resource_mut::<AssetServer>()
            .load("sound/player_death.mp3");

        let mut player_colors = HashMap::<PlayerColor, Handle<ColorMaterial>>::new();
        for player_color in PlayerColor::iter() {
            let color_materials = world
                .resource_mut::<Assets<ColorMaterial>>()
                .add(PlayerClient::player_color_to_bevy(player_color));
            player_colors.insert(player_color, color_materials);
        }

        Self {
            mesh,
            player_colors,
            jump_sound,
            take_damage_sound,
            death_sound,
        }
    }
}

#[derive(Debug, Event)]
pub struct SpawnPlayer {
    pub client_id: ClientId,
    pub translation: Vector2<f32>,
}

fn on_player_spawn(
    event: On<SpawnPlayer>,
    q: Query<&PlayerClient>,
    mut commands: Commands,
    assets: Res<PlayerAsset>,
    mut physics_state: ResMut<PhysicsStates>,
) {
    let player_client = q
        .iter()
        .find(|player_client| player_client.id == event.client_id)
        .unwrap();

    info!("spawn player {}", player_client.id);
    commands.spawn((
        Player::new(event.client_id),
        PlayerMovementVelocity::default(),
        PlayerGravityVelocity::default(),
        PlayerEjectionVelocity::default(),
        PlayerJumpVelocity::default(),
        Transform::from_translation(vec3(event.translation.x, event.translation.y, 0.)),
        Mesh2d(assets.mesh.clone()),
        MeshMaterial2d(
            assets
                .player_colors
                .get(&player_client.color)
                .unwrap()
                .clone(),
        ),
        PhysicPosition(event.translation),
        physics_state.register_rb(
            RigidBodyBuilder::dynamic()
                .translation(event.translation)
                .lock_rotations()
                .gravity_scale(1.)
                .build(),
            ColliderBuilder::capsule_y(PLAYER_HEIGHT / 2., PLAYER_RADIUS)
                .collision_groups(InteractionGroups::new(
                    PLAYER_COLLISION_GROUP,
                    TERRAIN_COLLISION_GROUP
                        | WEAPON_PICKUP_COLLISION_GROUP
                        | PLAYER_COLLISION_GROUP,
                ))
                .build(),
        ),
    ));
}

#[derive(Debug, Event)]
pub struct PlayerTakeDamage {
    pub client_id: ClientId,
    pub amount: f32,
}

fn on_player_take_damage(
    event: On<PlayerTakeDamage>,
    mut q: Query<(Entity, &mut Player)>,
    mut commands: Commands,
    assets: Res<PlayerAsset>,
) {
    let (player_entity, mut player) = q
        .iter_mut()
        .find(|(_, player)| player.id == event.client_id)
        .unwrap();

    player.hp -= event.amount;

    if player.hp <= 0.0 {
        commands.entity(player_entity).despawn();
        commands.spawn((
            AudioPlayer::new(assets.death_sound.clone()),
            PlaybackSettings::DESPAWN,
        ));
    } else {
        commands.spawn((
            AudioPlayer::new(assets.take_damage_sound.clone()),
            PlaybackSettings::DESPAWN,
        ));
    }
}

fn update_players_grounded(
    q: Query<(&PhysicPosition, &RigidBodyComp, &mut Player)>,
    physics_state: Res<PhysicsStates>,
) {
    for (player_pos, rb_c, mut player_state) in q {
        let ball = rapier2d::prelude::Ball::new(PLAYER_RADIUS);
        if let Some((collider_handle, _)) =
            physics_state.cast_shape(&ball, **player_pos, &vector![0., -1.], vec![rb_c.rb_handle])
        {
            let collider = &physics_state.colliders[collider_handle];
            player_state.is_grounded = collider
                .collision_groups()
                .memberships
                .contains(TERRAIN_COLLISION_GROUP);
        } else {
            player_state.is_grounded = false;
        }
    }
}

fn handle_player_jump(
    q: Query<(&mut Player, &mut PlayerJumpVelocity)>,
    step_inputs: Res<CurrentStepInputs>,
    mut commands: Commands,
    assets: Res<PlayerAsset>,
) {
    for (mut player, mut jump_velocity) in q {
        let mut jump_norm = jump_velocity.norm();
        if jump_velocity.norm() > 0.5 {
            jump_norm -= 0.4;
            **jump_velocity = jump_velocity.normalize() * jump_norm;
            continue;
        } else {
            **jump_velocity = Vector2::zeros();
        }

        if player.jump_step_timer > 0 {
            player.jump_step_timer -= 1;
            continue;
        }

        let input = step_inputs.get_input(&player.id);
        if !input.jump || !player.is_grounded {
            continue;
        }

        **jump_velocity = Vector2::new(0., PLAYER_JUMP_IMPULSE);
        player.jump_step_timer = JUMP_TIMER;
        commands.spawn((
            AudioPlayer::new(assets.jump_sound.clone()),
            PlaybackSettings::DESPAWN,
        ));
    }
}

fn handle_player_movement(
    q: Query<(&Player, &RigidBodyComp)>,
    mut physics: ResMut<PhysicsStates>,
    step_inputs: Res<CurrentStepInputs>,
) {
    for (player, rbc) in q {
        if !player.is_grounded {
            continue;
        }
        let input = step_inputs.get_input(&player.id);
        // 1. == right -1. == left
        let input_dir = if input.left {
            -1
        } else if input.right {
            1
        } else {
            0
        };

        info!("input dir {input_dir}");

        let rb = &mut physics.bodies[rbc.rb_handle];

        if rb.linvel().x > PLAYER_MAX_SPEED || rb.linvel().x < -PLAYER_MAX_SPEED {
            info!("lin vel x {}", rb.linvel().x);
            info!("apply speed limitation");
            let linvel_lenght = rb.linvel().norm();
            rb.set_linvel(
                rb.linvel().normalize() * (linvel_lenght - PLAYER_DECELERATION),
                true,
            );
        } else if input_dir == 0
            && (rb.linvel().x > 2. * PLAYER_DECELERATION
                || rb.linvel().x < 2. * -PLAYER_DECELERATION)
        {
            info!("apply deceleration");
            let linvel_lenght = rb.linvel().norm();
            rb.set_linvel(
                rb.linvel().normalize() * (linvel_lenght - PLAYER_DECELERATION),
                true,
            );
        } else if input_dir != 0 {
            info!("apply acceleration");
            rb.set_linvel(
                rb.linvel() + Vector2::new(input_dir as f32 * PLAYER_ACCELERATION, 0.),
                true,
            );
        }
    }
}

fn handle_player_gravity(q: Query<(&Player, &mut PlayerGravityVelocity)>) {
    for (player, mut gravity_velocity) in q {
        if player.is_grounded {
            **gravity_velocity = Vector2::zeros();
        } else {
            **gravity_velocity += Vector2::new(0., -GRAVITY_FORCE);
        }
    }
}

fn handle_ejection_decceleration(q: Query<&mut PlayerEjectionVelocity>) {
    for mut velocity in q {
        let norm = velocity.norm();
        if norm > EJECTION_DECCELERATION {
            **velocity = velocity.normalize() * (velocity.norm() - EJECTION_DECCELERATION);
        } else {
            **velocity = Vector2::zeros();
        }
    }
}

fn handle_player_velocity(
    q: Query<(
        &RigidBodyComp,
        &PlayerMovementVelocity,
        &PlayerEjectionVelocity,
        &PlayerGravityVelocity,
        &PlayerJumpVelocity,
    )>,
    mut physics: ResMut<PhysicsStates>,
) {
    for (rbc, movement_velocity, ejection_velocity, gravity_velocity, jump_velocity) in q {
        let rb = &mut physics.bodies[rbc.rb_handle];
        rb.set_linvel(
            **movement_velocity + **ejection_velocity + **gravity_velocity + **jump_velocity,
            true,
        );
    }
}

fn handle_death_fall(q: Query<(&PhysicPosition, &Player)>, mut commands: Commands) {
    for (pos, player) in q {
        if pos.y < -30. {
            commands.trigger(PlayerTakeDamage {
                client_id: player.id,
                amount: PLAYER_MAX_HP,
            });
        }
    }
}

fn handle_dead_players(mut commands: Commands, q: Query<(Entity, &Player)>) {
    if q.iter().filter(|(_, player)| player.hp > 0.).count() <= 1 {
        commands.trigger(SendMessage(shared::ClientToServerMessage::MatchFinished));
    }
}
