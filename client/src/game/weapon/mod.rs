use std::{collections::HashMap, f32};

use avian2d::prelude::*;
use bevy::prelude::*;
use bevy_rand::prelude::WyRand;
// rand_core 0.10 déplace `next_u32` sur le trait `Rng` : `RngCore` n'est plus
// qu'un squelette déprécié, et l'importer ne met plus la méthode en portée.
use rand_core::Rng;

use crate::{
    ValidInputSchedule,
    game::{
        PLAYER_COLLISION_GROUP, Player, WEAPON_PICKUP_COLLISION_GROUP,
        weapon::{grenade_launcher::register_normal_gun, laser_gun::register_laser_gun},
    },
    network::CurrentStepInputs,
    physics::{PhysicPosition, PhysicsStepSet},
};

mod grenade_launcher;
mod laser_gun;

const SHOOT_TIMER: u8 = 60;
const WEAPON_LOCAL_Y: f32 = 0.;
const WEAPON_LOCAL_X: f32 = 0.;
const WEAPON_PICKUP_TIMER: u64 = 400;
const NO_WEAPON_ID: &'static str = "no weapon";

pub struct WeaponPlugin;

impl Plugin for WeaponPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, (register_laser_gun, register_normal_gun))
            .init_resource::<WeaponsManager>()
            .init_resource::<WeaponPickupAsset>()
            .add_systems(
                ValidInputSchedule,
                (
                    handle_weapon_translation_and_rotation,
                    handle_shoot,
                    handle_weapon_pickup_by_player,
                )
                    .after(PhysicsStepSet),
            )
            .add_systems(Update, interpolate_weapon_transform)
            .add_observer(on_player_spawn)
            .add_observer(on_spawn_weapon_pickup)
            .add_observer(on_player_despawn);
    }
}

pub type WeaponId = String;

#[derive(Debug)]
pub struct WeaponEventHandler {
    pub on_spawn: Entity,
    pub on_shoot: Entity,
}

#[derive(Debug, Resource)]
pub struct WeaponsManager {
    weapons: HashMap<WeaponId, (u32, WeaponEventHandler)>,
}

impl Default for WeaponsManager {
    fn default() -> Self {
        let mut weapons = HashMap::<WeaponId, WeaponEventHandler>::new();
        weapons.insert(
            NO_WEAPON_ID.to_string(),
            WeaponEventHandler {
                on_spawn: Entity::PLACEHOLDER,
                on_shoot: Entity::PLACEHOLDER,
            },
        );
        Self {
            weapons: Default::default(),
        }
    }
}

impl WeaponsManager {
    pub fn register_weapon(
        &mut self,
        id: String,
        munition: u32,
        events_handler: WeaponEventHandler,
    ) {
        self.weapons.insert(id, (munition, events_handler));
    }
}

#[derive(Debug, Resource)]
struct WeaponPickupAsset {
    available_visual: Handle<Image>,
    loading_visual: Handle<Image>,
}

impl FromWorld for WeaponPickupAsset {
    fn from_world(world: &mut World) -> Self {
        let asset_server = world.resource_mut::<AssetServer>();
        let available_visual = asset_server.load("sprite/weapon_pickup.png");
        let loading_visual = asset_server.load("sprite/weapon_pickup_loading.png");
        Self {
            available_visual,
            loading_visual,
        }
    }
}

#[derive(Debug, Component)]
struct PlayerWeapon {
    id: WeaponId,
    shoot_step_timer: u8,
    munition: u32,
}

impl Default for PlayerWeapon {
    fn default() -> Self {
        Self {
            id: NO_WEAPON_ID.to_string(),
            shoot_step_timer: Default::default(),
            munition: Default::default(),
        }
    }
}

#[derive(Debug, Component)]
pub struct WeaponVisual {
    player_entity: Entity,
}

#[derive(Debug, Component)]
pub struct WeaponRotor {
    angle: f32,
    translation: Vec2,
    player_entity: Entity,
}

#[derive(Debug, EntityEvent)]
pub struct SpawnWeapon {
    #[event_target]
    pub entity: Entity,
    pub player_entity: Entity,
}

#[derive(Debug, EntityEvent)]
pub struct Shoot {
    pub entity: Entity,
    pub rotor_pos: Vec2,
    pub direction: Vec2,
    /// Entité du joueur tireur (son collider, qui est aussi son `RigidBody`).
    pub player_coll: Entity,
}

fn on_player_spawn(event: On<Add<Player>>, mut commands: Commands) {
    commands
        .entity(event.event_target())
        .insert(PlayerWeapon::default());

    let rotor_entity = commands
        .spawn((
            WeaponRotor {
                angle: 0.,
                translation: Vec2::ZERO,
                player_entity: event.event_target(),
            },
            Transform::default(),
        ))
        .id();

    commands.spawn((
        WeaponVisual {
            player_entity: event.event_target(),
        },
        ChildOf(rotor_entity),
        Transform { ..default() },
    ));
}

fn on_player_despawn(
    event: On<Despawn<Player>>,
    q: Query<(Entity, &WeaponVisual)>,
    mut commands: Commands,
) {
    let (entity, _) = q
        .iter()
        .find(|(_, weapon_visual)| weapon_visual.player_entity == event.event_target())
        .unwrap();

    commands.entity(entity).despawn();
}

fn handle_weapon_translation_and_rotation(
    q_player: Query<(&Player, &Rotation, &Position)>,
    q_rotor: Query<&mut WeaponRotor>,
    inputs: Res<CurrentStepInputs>,
) {
    for mut weapon_rotor in q_rotor {
        let (player, rotation, position) = match q_player.get(weapon_rotor.player_entity) {
            Ok(player) => player,
            Err(_) => continue,
        };
        let input = inputs.get_input(&player.id);
        weapon_rotor.translation =
            *rotation * Vec2::new(WEAPON_LOCAL_X, WEAPON_LOCAL_Y) + position.0;

        let weapon_direction =
            Vec2::new(input.mouse_pos.x, input.mouse_pos.y) - weapon_rotor.translation;
        weapon_rotor.angle = weapon_direction.y.atan2(weapon_direction.x);
    }
}

fn interpolate_weapon_transform(
    time: Res<Time>,
    q_weapon_rotor: Query<(&mut Transform, &WeaponRotor)>,
) {
    let interpolation_factor = time.delta_secs() * 20.;
    for (mut transform, rotor) in q_weapon_rotor {
        transform.translation = transform.translation.lerp(
            vec3(rotor.translation.x, rotor.translation.y, 1.),
            interpolation_factor,
        );
        transform.rotation = Quat::from_rotation_z(rotor.angle);
    }
}

fn handle_shoot(
    inputs: Res<CurrentStepInputs>,
    mut q_player: Query<(&Player, &mut PlayerWeapon, &PhysicPosition)>,
    q_weapon: Query<(Entity, &WeaponVisual)>,
    q_rotor: Query<&WeaponRotor>,
    mut commands: Commands,
    manager: Res<WeaponsManager>,
) {
    for (weapon_entity, weapon_visual) in q_weapon {
        let (player, mut player_weapon, player_pos) =
            match q_player.get_mut(weapon_visual.player_entity) {
                Ok(player) => player,
                Err(_) => continue,
            };
        if player_weapon.id == NO_WEAPON_ID.to_string() {
            continue;
        }

        if player_weapon.shoot_step_timer > 0 {
            player_weapon.shoot_step_timer -= 1;
            continue;
        }

        let input = inputs.get_input(&player.id);
        if !input.shoot {
            continue;
        }

        if let Some((_, shoot_events)) = manager.weapons.get(&player_weapon.id) {
            player_weapon.munition -= 1;

            let shoot_event_entity = shoot_events.on_shoot;
            player_weapon.shoot_step_timer = SHOOT_TIMER;

            let rotor = q_rotor
                .iter()
                .find(|rotor| rotor.player_entity == weapon_visual.player_entity)
                .unwrap();

            let direction = Vec2::new(rotor.angle.cos(), rotor.angle.sin());
            let rotor_pos = rotor.translation + (direction * 10.);

            commands.trigger(Shoot {
                entity: shoot_event_entity,
                rotor_pos,
                direction,
                player_coll: weapon_visual.player_entity,
            });

            if player_weapon.munition == 0 {
                commands.entity(weapon_entity).remove::<Sprite>();
                player_weapon.id = NO_WEAPON_ID.to_string();
            }
        }
    }
}

#[derive(Debug, Component, Default)]
struct WeaponPickUp {
    timer: u64,
}

impl WeaponPickUp {
    fn new() -> Self {
        Self { timer: 0 }
    }
}

#[derive(Debug, Component, Event)]
pub struct SpawnWeaponPickup {
    pub pos: Vec2,
}

fn on_spawn_weapon_pickup(
    event: On<SpawnWeaponPickup>,
    mut commands: Commands,
    assets: Res<WeaponPickupAsset>,
) {
    commands.spawn((
        Sprite::from_image(assets.available_visual.clone()),
        WeaponPickUp::new(),
        Transform {
            translation: vec3(event.pos.x, event.pos.y, -1.),
            ..default()
        },
        PhysicPosition {
            visual_translation: event.pos,
            interpolation_factor: 100.,
            ..default()
        },
        Collider::circle(1.),
        Sensor,
        CollisionLayers::from_bits(WEAPON_PICKUP_COLLISION_GROUP, PLAYER_COLLISION_GROUP),
        Position(event.pos),
        CollidingEntities::default(),
    ));
}

fn handle_weapon_pickup_by_player(
    q_pickup: Query<(&mut WeaponPickUp, &CollidingEntities, &mut Sprite)>,
    mut q_player: Query<(Entity, &mut PlayerWeapon)>,
    mut commands: Commands,
    manager: Res<WeaponsManager>,
    weapon_pickup_asset: Res<WeaponPickupAsset>,
    mut rand: Single<&mut WyRand>,
) {
    for (mut weapon_pick_up, pickup_colliding, mut sprite) in q_pickup {
        if weapon_pick_up.timer > 0 {
            sprite.image = weapon_pickup_asset.loading_visual.clone();
            weapon_pick_up.timer -= 1;
            continue;
        }

        sprite.image = weapon_pickup_asset.available_visual.clone();

        for player_entity in pickup_colliding.0.iter().copied() {
            let (player_entity, mut weapon) = match q_player.get_mut(player_entity) {
                Ok(player) => player,
                Err(_) => continue,
            };

            info!("weapon_id: {}", weapon.id);
            if weapon.id != NO_WEAPON_ID.to_string() {
                continue;
            }

            let mut weapon_id_vec: Vec<&WeaponId> = manager.weapons.keys().collect();
            weapon_id_vec.sort_by(|a, b| a.cmp(b));
            let weapon_id_index = (rand.next_u32() % ((weapon_id_vec.len()) as u32)) as usize;
            let weapon_id = &weapon_id_vec[weapon_id_index];
            if let Some((munition, events_handler)) = manager.weapons.get(*weapon_id) {
                weapon.id = weapon_id.to_string();
                commands.trigger(SpawnWeapon {
                    entity: events_handler.on_spawn,
                    player_entity,
                });
                weapon.munition = *munition;
                weapon.shoot_step_timer = 0;
                weapon_pick_up.timer = WEAPON_PICKUP_TIMER;
            }
        }
    }
}
