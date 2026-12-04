use std::f32;

use avian2d::prelude::*;
use bevy::{platform::collections::HashMap, prelude::*};
use strum::IntoEnumIterator;

use crate::{
    game::{
        PLAYER_COLLISION_GROUP, PROJECTILE_COLLISION_GROUP, TERRAIN_COLLISION_GROUP,
        WEAPON_PICKUP_COLLISION_GROUP, RespawnPoint,
        gravity::Orbiter,
    },
    input::LocalInput,
    physics::{PhysicPosition, PhysicRotation, PhysicsStepSet},
    profile::{LocalPlayerProfile, PlayerColor},
};

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PlayerAsset>()
            .init_resource::<PlayerRespawn>()
            .add_systems(
                FixedUpdate,
                (
                    update_players_grounded,
                    handle_player_jump,
                    handle_player_movement,
                    handle_player_respawn,
                    y_flip,
                )
                    .after(PhysicsStepSet),
            )
            .add_observer(on_player_spawn)
            .add_observer(on_player_take_damage);
    }
}

// Constantes réglées pour un pas de `1/60 s`.
//
// L'ancienne intégration réseau avançait à `dt = 1/4 s` : les accélérations
// ci-dessous sont donc les anciennes divisées par `(1/4) / (1/60) = 15`, afin de
// conserver le même ressenti *par seconde* (une accélération est un delta de
// vitesse par pas). Les vitesses maximales, elles, ne dépendent pas du pas et
// restent inchangées ; les impulsions (saut) sont instantanées, donc également
// inchangées.
const GROUND_ACCELERATION: f32 = 3. / 15.;
const GROUND_MAX_SPEED: f32 = 30.;
const GROUND_DECELERATION: f32 = 3. / 15.;
const AIR_ACCELERATION: f32 = 3. / 15.;
const AIR_MAX_SPEED: f32 = 30.;
const AIR_DECELERATION: f32 = 0.1 / 15.;
const PLAYER_RADIUS: f32 = 20.;
const PLAYER_HEIGHT: f32 = 40.;
const PLAYER_JUMP_IMPULSE: f32 = 60000.;
pub const PLAYER_MAX_HP: f32 = 160.;

/// Délai avant réapparition après une mort, en pas fixes (1.5 s à 60 Hz).
const RESPAWN_DELAY_TICKS: u32 = 90;

#[derive(Debug, Component, Clone)]
pub struct Player {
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
    pub fn new() -> Self {
        Self {
            is_grounded: false,
            jump_step_timer: 0,
            hp: PLAYER_MAX_HP,
            is_holding_jump_input: false,
            can_double_jump: false,
            face_right: true,
        }
    }
}

impl Default for Player {
    fn default() -> Self {
        Player::new()
    }
}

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

        Self {
            images,
            jump_sound,
            take_damage_sound,
            death_sound,
        }
    }
}

/// Consomme `SpawnPlayer` et crée le joueur (corps physique + visuel).
#[derive(Debug, Event)]
pub struct SpawnPlayer {
    pub translation: Vec2,
}

/// Compteur de réapparition : `timer > 0` = attente avant respawn.
#[derive(Debug, Default, Resource)]
pub struct PlayerRespawn {
    pub timer: u32,
}

fn on_player_spawn(
    event: On<SpawnPlayer>,
    profile: Res<LocalPlayerProfile>,
    mut commands: Commands,
    assets: Res<PlayerAsset>,
) {
    let player_entity = commands
        .spawn((
            Player::new(),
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
        Sprite::from_image(assets.images[&profile.color].clone()),
        PlayerVisual { player_entity },
    ));
}

/// Dégâts infligés au joueur qui porte l'entité `entity`.
#[derive(Debug, Event)]
pub struct PlayerTakeDamage {
    pub entity: Entity,
    pub amount: f32,
}

fn on_player_take_damage(
    event: On<PlayerTakeDamage>,
    mut q: Query<&mut Player>,
    mut respawn: ResMut<PlayerRespawn>,
    mut commands: Commands,
    assets: Res<PlayerAsset>,
) {
    let Ok(mut player) = q.get_mut(event.entity) else {
        return;
    };

    player.hp -= event.amount;

    if player.hp <= 0.0 {
        commands.entity(event.entity).despawn();
        respawn.timer = RESPAWN_DELAY_TICKS;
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

/// Réapparition du joueur après sa mort.
///
/// Remplace l'ancien `MatchFinished` envoyé au serveur : en solo, mourir ne
/// renvoie pas dans un lobby, on réapparaît au point de départ.
fn handle_player_respawn(
    mut respawn: ResMut<PlayerRespawn>,
    respawn_point: Res<RespawnPoint>,
    q_player: Query<(), With<Player>>,
    mut commands: Commands,
) {
    if respawn.timer == 0 {
        return;
    }

    respawn.timer -= 1;

    if respawn.timer == 0 && q_player.is_empty() {
        info!("respawn player");
        commands.trigger(SpawnPlayer {
            translation: respawn_point.0,
        });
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
    local_input: Res<LocalInput>,
    mut commands: Commands,
    assets: Res<PlayerAsset>,
) {
    let input = &local_input.0;

    for (mut player, rotation, mass, mut linvel) in &mut q {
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
    local_input: Res<LocalInput>,
) {
    let input = &local_input.0;

    for (player, rotation, mut linvel) in q {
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
    local_input: Res<LocalInput>,
) {
    let mouse_pos = local_input.0.mouse_pos;

    for (mut transform, player_visual) in q_player_visuals {
        let Ok((mut player, position, rotation)) = q_player.get_mut(player_visual.player_entity)
        else {
            continue;
        };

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
