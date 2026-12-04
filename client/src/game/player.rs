use std::f32;

use avian2d::prelude::*;
use bevy::{platform::collections::HashMap, prelude::*};
use shared::{ClientId, PlayerColor};
use strum::IntoEnumIterator;

use crate::{
    PlayerClient, SendMessage, ValidInputSchedule,
    game::{
        PLAYER_COLLISION_GROUP, PROJECTILE_COLLISION_GROUP, TERRAIN_COLLISION_GROUP,
        WEAPON_PICKUP_COLLISION_GROUP, gravity::Orbiter,
    },
    network::CurrentStepInputs,
    physics::{PhysicPosition, PhysicRotation, PhysicsStepSet},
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
                )
                    .after(PhysicsStepSet),
            )
            .add_observer(on_player_spawn)
            .add_observer(on_player_take_damage);
    }
}

const GROUND_ACCELERATION: f32 = 3.;
const GROUND_MAX_SPEED: f32 = 30.;
const GROUND_DECELERATION: f32 = 3.;
const AIR_ACCELERATION: f32 = 3.;
const AIR_MAX_SPEED: f32 = 30.;
const AIR_DECELERATION: f32 = 0.1;
const PLAYER_RADIUS: f32 = 20.;
const PLAYER_HEIGHT: f32 = 40.;
const PLAYER_JUMP_IMPULSE: f32 = 60000.;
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
pub struct PlayerVisual {
    pub player_entity: Entity,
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
    images: HashMap<PlayerColor, Handle<Image>>,
    jump_sound: Handle<AudioSource>,
    take_damage_sound: Handle<AudioSource>,
    death_sound: Handle<AudioSource>,
}

impl FromWorld for PlayerAsset {
    fn from_world(world: &mut World) -> Self {
        let asset_server = world.resource_mut::<AssetServer>();
        let image_path = "sprite/players/player_".to_string();
        let mut images: HashMap<PlayerColor, Handle<Image>> = HashMap::new();
        for player_color in PlayerColor::iter() {
            let color_string = player_color.to_string().to_lowercase();
            images.insert(
                player_color,
                asset_server.load(format!("{image_path}{color_string}.png")),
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
            images,
            jump_sound,
            take_damage_sound,
            death_sound,
        }
    }
}

#[derive(Debug, Event)]
pub struct SpawnPlayer {
    pub client_id: ClientId,
    pub translation: Vec2,
}

fn on_player_spawn(
    event: On<SpawnPlayer>,
    q: Query<&PlayerClient>,
    mut commands: Commands,
    assets: Res<PlayerAsset>,
) {
    let player_client = q
        .iter()
        .find(|player_client| player_client.id == event.client_id)
        .unwrap();

    let player_entity = commands
        .spawn((
            Player::new(event.client_id.clone()),
            Transform {
                translation: vec3(event.translation.x, event.translation.y, 0.),
                ..default()
            },
            PhysicPosition {
                visual_translation: event.translation,
                interpolation_factor: 20.,
                offset: Vec2::new(-1., 2.),
            },
            PhysicRotation {
                angle: 0.,
                interpolation_factor: 20.,
            },
            Orbiter::new(0.06),
            RigidBody::Dynamic,
            Collider::capsule(PLAYER_RADIUS, PLAYER_HEIGHT),
            CollisionLayers::from_bits(
                PLAYER_COLLISION_GROUP,
                TERRAIN_COLLISION_GROUP
                    | WEAPON_PICKUP_COLLISION_GROUP
                    | PLAYER_COLLISION_GROUP
                    | PROJECTILE_COLLISION_GROUP,
            ),
            LockedAxes::ROTATION_LOCKED,
            Position(event.translation),
        ))
        .id();

    commands.spawn((
        Transform::from_scale(Vec3::splat(0.20)),
        ChildOf(player_entity),
        Sprite::from_image(assets.images[&player_client.color].clone()),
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
    q: Query<(Entity, &Position, &Rotation, &mut Player)>,
    spatial_query: SpatialQuery,
) {
    for (entity, position, rotation, mut player_state) in q {
        let ball = Collider::circle(PLAYER_RADIUS);
        let direction = *rotation * Vec2::NEG_Y;
        let filter = SpatialQueryFilter::from_mask(TERRAIN_COLLISION_GROUP)
            .with_excluded_entities([entity]);

        player_state.is_grounded = Dir2::new(direction)
            .ok()
            .and_then(|dir| {
                spatial_query.cast_shape(
                    &ball,
                    position.0,
                    *rotation,
                    dir,
                    // `target_distance: 20.` = « au sol si le terrain est à moins
                    // de 20 unités », la sémantique de l'ancien appel rapier.
                    &ShapeCastConfig {
                        max_distance: 0.5,
                        target_distance: 20.,
                        ..default()
                    },
                    &filter,
                )
            })
            .is_some();
    }
}

fn handle_player_jump(
    mut q: Query<(&mut Player, &Rotation, &ComputedMass, &mut LinearVelocity)>,
    step_inputs: Res<CurrentStepInputs>,
    mut commands: Commands,
    assets: Res<PlayerAsset>,
) {
    for (mut player, rotation, mass, mut linvel) in &mut q {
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
        }

        if !player.is_grounded && player.can_double_jump {
            player.can_double_jump = false;
        }

        player.is_holding_jump_input = true;
        // Impulsion -> variation de vitesse : `impulsion * (1/masse)`, ce que
        // rapier faisait en interne. Avian n'a pas d'`apply_impulse`, on écrit
        // donc directement `LinearVelocity`.
        let jump_direction = *rotation * Vec2::new(0., PLAYER_JUMP_IMPULSE);
        linvel.0 += jump_direction * mass.inverse();
        commands.spawn((
            AudioPlayer::new(assets.jump_sound.clone()),
            PlaybackSettings::DESPAWN,
        ));
    }
}

fn handle_player_movement(
    q: Query<(&Player, &Rotation, &mut LinearVelocity)>,
    step_inputs: Res<CurrentStepInputs>,
) {
    for (player, rotation, mut linvel) in q {
        let input = step_inputs.get_input(&player.id);

        let right = *rotation * Vec2::X;
        let dot_product = linvel.0.dot(right);
        let rb_direction = if dot_product > 0. { right } else { -right };
        let input_dir = if input.left {
            -right
        } else if input.right {
            right
        } else {
            Vec2::ZERO
        };

        let (max_speed, deceleration, acceleration) = if player.is_grounded {
            (GROUND_MAX_SPEED, GROUND_DECELERATION, GROUND_ACCELERATION)
        } else {
            (AIR_MAX_SPEED, AIR_DECELERATION, AIR_ACCELERATION)
        };

        // Ancien `(rb.rotation().inverse() * rb.linvel()).x` : la composante
        // longitudinale de la vitesse dans le repère local du corps.
        let relative_velocity_x = right.dot(linvel.0);

        if input_dir == Vec2::ZERO && relative_velocity_x.abs() > 2. * deceleration {
            linvel.0 -= rb_direction * deceleration;
        } else if input_dir != Vec2::ZERO {
            if rb_direction == input_dir && relative_velocity_x.abs() > max_speed {
                continue;
            }

            linvel.0 += input_dir * acceleration;
        }
    }
}

fn y_flip(
    mut q_player: Query<(&mut Player, &Position, &Rotation)>,
    q_player_visuals: Query<(&mut Transform, &PlayerVisual)>,
    inputs: Res<CurrentStepInputs>,
) {
    for (mut transform, player_visual) in q_player_visuals {
        let (mut player, position, rotation) = q_player.get_mut(player_visual.player_entity).unwrap();

        let mouse_pos = &inputs.get_input(&player.id).mouse_pos;
        let mouse_pos = Vec2::new(mouse_pos.x, mouse_pos.y);

        let up_direction = *rotation * Vec2::X;
        let mouse_diretion = mouse_pos - position.0;
        let face_right = up_direction.dot(mouse_diretion) > 0.;

        if face_right && !player.face_right {
            transform.rotate_axis(Dir3::Y, -f32::consts::PI);
            transform.translation = vec3(0., 0., 0.);
            player.face_right = true;
        } else if !face_right && player.face_right {
            transform.rotate_axis(Dir3::Y, f32::consts::PI);
            transform.translation = vec3(4., 0., 0.);
            player.face_right = false;
        }
    }
}

fn handle_dead_players(mut commands: Commands, q: Query<(Entity, &Player)>) {
    if q.iter().filter(|(_, player)| player.hp > 0.).count() <= 1 {
        commands.trigger(SendMessage(shared::ClientToServerMessage::MatchFinished));
    }
}
