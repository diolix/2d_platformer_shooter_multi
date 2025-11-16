use std::f32;

use bevy::{platform::collections::HashMap, prelude::*};
use bevy_svg::prelude::{Svg, Svg2d};
use nalgebra::Vector2;
use rapier2d::prelude::{ColliderBuilder, InteractionGroups, RigidBodyBuilder};
use shared::{ClientId, PlayerColor};
use strum::IntoEnumIterator;

use crate::{
    PlayerClient, SVG_SCALE, SendMessage, ValidInputSchedule,
    game::{
        GRAVITY_FIELD_COLLISION_GROUP, PLAYER_COLLISION_GROUP, TERRAIN_COLLISION_GROUP,
        WEAPON_PICKUP_COLLISION_GROUP, gravity::Orbiter,
    },
    network::CurrentStepInputs,
    physics::{PhysicPosition, PhysicRotation, PhysicsStates, RigidBodyComp},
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
                    y_flip,
                ),
            )
            .add_observer(on_player_spawn)
            .add_observer(on_player_take_damage);
    }
}

const GROUND_ACCELERATION: f32 = 0.5;
const GROUND_MAX_SPEED: f32 = 4.;
const GROUND_DECELERATION: f32 = 0.5;
const AIR_ACCELERATION: f32 = 0.5;
const AIR_MAX_SPEED: f32 = 4.;
const AIR_DECELERATION: f32 = 0.01;
const PLAYER_RADIUS: f32 = 1.;
const PLAYER_HEIGHT: f32 = 2.;
const PLAYER_JUMP_IMPULSE: f32 = 60.;
const JUMP_TIMER: u8 = 10;
pub const PLAYER_MAX_HP: f32 = 160.;

#[derive(Debug, Component, Clone)]
pub struct Player {
    pub id: ClientId,
    pub is_grounded: bool,
    pub hp: f32,
    pub jump_step_timer: u8,
    pub is_holding_jump_input: bool,
    pub can_double_jump: bool,
    pub face_right: bool,
}

#[derive(Debug, Component)]
struct PlayerVisual {
    player_entity: Entity,
}

impl Player {
    pub fn new(id: ClientId) -> Self {
        Self {
            id,
            is_grounded: false,
            jump_step_timer: 0,
            hp: PLAYER_MAX_HP,
            is_holding_jump_input: false,
            can_double_jump: false,
            face_right: true,
        }
    }
}

// #[derive(Debug, Component, Deref, DerefMut, Default)]
// pub struct PlayerEjectionVelocity(pub Vector2<f32>);

#[derive(Debug, Resource)]
struct PlayerAsset {
    svgs: HashMap<PlayerColor, Handle<Svg>>,
    jump_sound: Handle<AudioSource>,
    take_damage_sound: Handle<AudioSource>,
    death_sound: Handle<AudioSource>,
}

impl FromWorld for PlayerAsset {
    fn from_world(world: &mut World) -> Self {
        let asset_server = world.resource_mut::<AssetServer>();
        let svg_path = "sprite/players/player_".to_string();
        let mut svgs: HashMap<PlayerColor, Handle<Svg>> = HashMap::new();
        for player_color in PlayerColor::iter() {
            let color_string = player_color.to_string().to_lowercase();
            svgs.insert(
                player_color,
                asset_server.load(format!("{svg_path}{color_string}.svg")),
            );
        }

        let jump_sound = asset_server.load("sound/jump.mp3");
        let take_damage_sound = asset_server.load("sound/take_damage.mp3");
        let death_sound = asset_server.load("sound/player_death.mp3");

        let mut player_colors = HashMap::<PlayerColor, Handle<ColorMaterial>>::new();
        for player_color in PlayerColor::iter() {
            let color_materials = world
                .resource_mut::<Assets<ColorMaterial>>()
                .add(PlayerClient::player_color_to_bevy(player_color));
            player_colors.insert(player_color, color_materials);
        }

        Self {
            svgs,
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
    let player_entity = commands
        .spawn((
            Player::new(event.client_id),
            // PlayerEjectionVelocity::default(),
            Transform {
                translation: vec3(event.translation.x, event.translation.y, 0.),
                scale: vec3(SVG_SCALE, SVG_SCALE, 1.),
                ..default()
            },
            // Svg2d(assets.svgs[&player_client.color].clone()),
            PhysicPosition {
                visual_translation: event.translation,
                interpolation_factor: 20.,
                offset: Vector2::new(-1., 2.),
            },
            PhysicRotation {
                angle: 0.,
                interpolation_factor: 20.,
            },
            Orbiter::new(0.06),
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
                            | PLAYER_COLLISION_GROUP
                            | GRAVITY_FIELD_COLLISION_GROUP,
                    ))
                    .build(),
            ),
        ))
        .id();

    commands.spawn((
        Transform::default(),
        Svg2d(assets.svgs[&player_client.color].clone()),
        ChildOf(player_entity),
        PlayerVisual { player_entity },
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
    q: Query<(&RigidBodyComp, &mut Player)>,
    physics_state: Res<PhysicsStates>,
) {
    for (rb_c, mut player_state) in q {
        let ball = rapier2d::prelude::Ball::new(PLAYER_RADIUS);
        let rb = &physics_state.bodies[rb_c.rb_handle];
        let direction = rb.rotation() * Vector2::new(0., -1.);
        player_state.is_grounded = physics_state
            .cast_shape(
                &ball,
                *rb.translation(),
                &direction,
                0.6,
                vec![rb_c.rb_handle],
                InteractionGroups::new(PLAYER_COLLISION_GROUP, TERRAIN_COLLISION_GROUP),
            )
            .is_some();
    }
}

fn handle_player_jump(
    q: Query<(&mut Player, &RigidBodyComp)>,
    mut physics: ResMut<PhysicsStates>,
    step_inputs: Res<CurrentStepInputs>,
    mut commands: Commands,
    assets: Res<PlayerAsset>,
) {
    for (mut player, rbc) in q {
        let input = step_inputs.get_input(&player.id);

        if !input.jump && player.is_holding_jump_input {
            player.is_holding_jump_input = false;
            continue;
        }

        if !input.jump || player.is_holding_jump_input {
            continue;
        }

        if !player.is_grounded && !player.can_double_jump {
            continue;
        }

        if player.is_grounded {
            player.can_double_jump = true;
            info!("can double jump true");
        }

        if !player.is_grounded && player.can_double_jump {
            player.can_double_jump = false;
            info!("can double jump false");
        }

        player.is_holding_jump_input = true;
        let rb = &mut physics.bodies[rbc.rb_handle];
        let jump_direction = rb.rotation() * Vector2::new(0., PLAYER_JUMP_IMPULSE);
        rb.apply_impulse(jump_direction, true);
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
        let input = step_inputs.get_input(&player.id);

        let rb = &mut physics.bodies[rbc.rb_handle];

        let right = rb.rotation() * Vector2::new(1., 0.);
        let dot_product = rb.linvel().dot(&right);
        let rb_direction = if dot_product > 0. { right } else { -right };
        let input_dir = if input.left {
            -right
        } else if input.right {
            right
        } else {
            Vector2::zeros()
        };

        let (max_speed, deceleration, acceleration) = if player.is_grounded {
            (GROUND_MAX_SPEED, GROUND_DECELERATION, GROUND_ACCELERATION)
        } else {
            (AIR_MAX_SPEED, AIR_DECELERATION, AIR_ACCELERATION)
        };

        let linvel_norm = rb.linvel().norm();
        let relative_velocity = (rb.rotation().inverse()) * rb.linvel();

        if input_dir == Vector2::zeros() && relative_velocity.x > 2. * deceleration {
            rb.set_linvel(rb.linvel() - (rb_direction * deceleration), true);
        } else if input_dir != Vector2::zeros() {
            if rb_direction == input_dir && linvel_norm > max_speed {
                continue;
            }

            rb.set_linvel(rb.linvel() + (input_dir * acceleration), true);
        }
    }
}

fn y_flip(
    mut q_player: Query<(&mut Player, &RigidBodyComp)>,
    q_player_visuals: Query<(&mut Transform, &PlayerVisual)>,
    inputs: Res<CurrentStepInputs>,
    physics: Res<PhysicsStates>,
) {
    for (mut transform, player_visual) in q_player_visuals {
        let (mut player, rbc) = q_player.get_mut(player_visual.player_entity).unwrap();

        let mouse_pos = &inputs.get_input(&player.id).mouse_pos;
        let mouse_pos = Vector2::new(mouse_pos.x, mouse_pos.y);

        let rb = &physics.bodies[rbc.rb_handle];

        let up_direction = rb.rotation() * Vector2::x();
        let mouse_diretion = mouse_pos - rb.translation();
        let face_right = up_direction.dot(&mouse_diretion) > 0.;

        if face_right && !player.face_right {
            transform.rotate_axis(Dir3::Y, -f32::consts::PI);
            transform.translation = vec3(0., 0., 0.);
            player.face_right = true;
            info!("face right");
        } else if !face_right && player.face_right {
            transform.rotate_axis(Dir3::Y, f32::consts::PI);
            transform.translation = vec3(4., 0., 0.);
            player.face_right = false;
            info!("face left");
        }
    }
}

fn handle_dead_players(mut commands: Commands, q: Query<(Entity, &Player)>) {
    if q.iter().filter(|(_, player)| player.hp > 0.).count() <= 1 {
        commands.trigger(SendMessage(shared::ClientToServerMessage::MatchFinished));
    }
}
