use std::collections::HashMap;

use bevy::prelude::*;
use bevy_rand::prelude::WyRand;
use bevy_svg::prelude::{Origin, Svg, Svg2d};
use nalgebra::Vector2;
use rand_core::RngCore;
use rapier2d::prelude::{ColliderBuilder, ColliderHandle, InteractionGroups};
use shared::ClientId;

use crate::{
    SVG_SCALE, ValidInputSchedule,
    game::{
        PLAYER_COLLISION_GROUP, Player, WEAPON_PICKUP_COLLISION_GROUP,
        weapon::{grenade_launcher::register_normal_gun, laser_gun::register_laser_gun},
    },
    network::CurrentStepInputs,
    physics::{PhysicPosition, PhysicsStates, RigidBodyComp, SensorComp},
};

mod grenade_launcher;
mod laser_gun;

const SHOOT_TIMER: u8 = 60;
const ROTOR_LOCAL_Y: f32 = 0.5;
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
                    apply_gun_rotation,
                    handle_shoot,
                    handle_weapon_pickup_by_player,
                ),
            )
            .add_systems(Update, sync_rotor_rotation_with_transform)
            .add_observer(on_player_spawn)
            .add_observer(on_spawn_weapon_pickup);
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
    weapons: HashMap<WeaponId, (u8, WeaponEventHandler)>,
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
        munition: u8,
        events_handler: WeaponEventHandler,
    ) {
        self.weapons.insert(id, (munition, events_handler));
    }
}

#[derive(Debug, Resource)]
struct WeaponPickupAsset {
    available_visual: Handle<Svg>,
    loading_visual: Handle<Svg>,
}

impl FromWorld for WeaponPickupAsset {
    fn from_world(world: &mut World) -> Self {
        let asset_server = world.resource_mut::<AssetServer>();
        let available_visual = asset_server.load("sprite/weapon_pickup.svg");
        let loading_visual = asset_server.load("sprite/weapon_pickup_loading.svg");
        Self {
            available_visual,
            loading_visual,
        }
    }
}

#[derive(Debug, Component)]
struct PlayerWeapon {
    id: WeaponId,
    rotor: f32,
    shoot_step_timer: u8,
    munition: u8,
}

impl Default for PlayerWeapon {
    fn default() -> Self {
        Self {
            id: NO_WEAPON_ID.to_string(),
            rotor: Default::default(),
            shoot_step_timer: Default::default(),
            munition: Default::default(),
        }
    }
}

#[derive(Debug, Component)]
pub struct WeaponVisual {
    client_id: ClientId,
}

#[derive(Component)]
struct WeaponRotor {
    player_client_id: ClientId,
}

#[derive(Debug, EntityEvent)]
pub struct SpawnWeapon {
    #[event_target]
    pub entity: Entity,
    pub client_id: ClientId,
}

#[derive(Debug, EntityEvent)]
pub struct Shoot {
    pub entity: Entity,
    pub rotor_pos: Vector2<f32>,
    pub direction: Vector2<f32>,
    pub player_coll: ColliderHandle,
}

fn on_player_spawn(
    event: On<Add, Player>,
    mut commands: Commands,
    q: Query<&Player>,
    asset_server: Res<AssetServer>,
) {
    commands
        .entity(event.entity)
        .insert(PlayerWeapon::default());

    let player_client_id = q.get(event.entity).unwrap().id;

    let rotor_id = commands
        .spawn((
            Transform::from_translation(vec3(0., ROTOR_LOCAL_Y, 0.)),
            WeaponRotor { player_client_id },
            ChildOf(event.entity),
        ))
        .id();

    commands.spawn((
        WeaponVisual {
            client_id: player_client_id,
        },
        Transform::from_scale(vec3(SVG_SCALE, SVG_SCALE, 1.)),
        Svg2d(asset_server.load("sprite/empty.svg")),
        Origin::Center,
        ChildOf(rotor_id),
    ));
}

fn sync_rotor_rotation_with_transform(
    mut q_rotor: Query<(&mut Transform, &ChildOf), (Without<Player>, With<WeaponRotor>)>,
    q_player: Query<(Entity, &PlayerWeapon)>,
) {
    for (entity, weapon) in q_player {
        if let Some((mut transform, _)) = q_rotor
            .iter_mut()
            .find(|(_, child_of)| child_of.parent() == entity)
        {
            transform.rotation = Quat::from_rotation_z(weapon.rotor);
        }
    }
}

fn apply_gun_rotation(
    q_player: Query<(&mut PlayerWeapon, &Player)>,
    inputs: Res<CurrentStepInputs>,
) {
    for (mut weapon, player) in q_player {
        let input = inputs.get_input(&player.id);
        weapon.rotor = input.gun_rotation;
    }
}

fn handle_shoot(
    inputs: Res<CurrentStepInputs>,
    q_player: Query<(&Player, &mut PlayerWeapon, &PhysicPosition, &RigidBodyComp)>,
    mut q_visuals: Query<(&WeaponVisual, &mut Svg2d)>,
    mut commands: Commands,
    manager: Res<WeaponsManager>,
    asset_server: Res<AssetServer>,
) {
    for (player, mut weapon, physic_pos, rbc) in q_player {
        if weapon.id == NO_WEAPON_ID.to_string() {
            continue;
        }

        if weapon.shoot_step_timer > 0 {
            weapon.shoot_step_timer -= 1;
            continue;
        }

        let input = inputs.get_input(&player.id);
        if !input.shoot {
            continue;
        }

        if let Some((_, shoot_events)) = manager.weapons.get(&weapon.id) {
            weapon.munition -= 1;

            let shoot_event_entity = shoot_events.on_shoot;
            weapon.shoot_step_timer = SHOOT_TIMER;

            let rotor_pos = Vector2::new(physic_pos.x, physic_pos.y + ROTOR_LOCAL_Y);
            let direction = Vector2::new(weapon.rotor.cos(), weapon.rotor.sin());

            commands.trigger(Shoot {
                entity: shoot_event_entity,
                rotor_pos,
                direction,
                player_coll: rbc.coll_handle,
            });

            if weapon.munition == 0 {
                let (_, mut svg) = q_visuals
                    .iter_mut()
                    .find(|(weapon_visual, _)| weapon_visual.client_id == player.id)
                    .unwrap();
                svg.0 = asset_server.load("sprite/empty.svg");
                weapon.id = NO_WEAPON_ID.to_string();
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
    pub pos: Vector2<f32>,
}

fn on_spawn_weapon_pickup(
    event: On<SpawnWeaponPickup>,
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut physics: ResMut<PhysicsStates>,
) {
    commands.spawn((
        Svg2d(asset_server.load("sprite/weapon_pickup.svg")),
        Origin::Center,
        WeaponPickUp::new(),
        Transform {
            translation: vec3(event.pos.x, event.pos.y, -1.),
            scale: vec3(SVG_SCALE, SVG_SCALE, 1.),
            ..default()
        },
        PhysicPosition(event.pos),
        physics.register_sensor(
            ColliderBuilder::ball(1.)
                .sensor(true)
                .collision_groups(InteractionGroups::new(
                    WEAPON_PICKUP_COLLISION_GROUP,
                    PLAYER_COLLISION_GROUP,
                ))
                .position(event.pos.into())
                .build(),
        ),
    ));
}

fn handle_weapon_pickup_by_player(
    q_pickup: Query<(&mut WeaponPickUp, &SensorComp, &mut Svg2d)>,
    mut q_player: Query<(&Player, &RigidBodyComp, &mut PlayerWeapon)>,
    physics: Res<PhysicsStates>,
    mut commands: Commands,
    manager: Res<WeaponsManager>,
    weapon_pickup_asset: Res<WeaponPickupAsset>,
    mut rand: Single<&mut WyRand>,
) {
    for (mut weapon_pick_up, pickup_sensor, mut svg_2d) in q_pickup {
        if weapon_pick_up.timer > 0 {
            svg_2d.0 = weapon_pickup_asset.loading_visual.clone();
            weapon_pick_up.timer -= 1;
            continue;
        }

        svg_2d.0 = weapon_pickup_asset.available_visual.clone();

        let narrow_phase = &physics.narrow_phase;

        for (collider_1, collider_2, intersecting) in
            narrow_phase.intersection_pairs_with(pickup_sensor.coll_handle)
        {
            if !intersecting {
                continue;
            }

            let opt_player = q_player.iter_mut().find(|(_, player_rbc, _)| {
                collider_1 == player_rbc.coll_handle || collider_2 == player_rbc.coll_handle
            });

            if let Some((player, _, mut weapon)) = opt_player {
                info!("weapon_id: {}", weapon.id);
                if weapon.id != NO_WEAPON_ID.to_string() {
                    continue;
                }

                let mut weapon_id_vec: Vec<&WeaponId> = manager.weapons.keys().collect();
                weapon_id_vec.sort_by(|a, b| a.cmp(b));
                let weapon_id_index = (rand.next_u32() % ((weapon_id_vec.len()) as u32)) as usize;
                let weapon_id = weapon_id_vec.get(weapon_id_index).unwrap();
                let weapon_id = &&"grenade launcher".to_string();
                if let Some((munition, events_handler)) = manager.weapons.get(*weapon_id) {
                    weapon.id = weapon_id.to_string();
                    commands.trigger(SpawnWeapon {
                        entity: events_handler.on_spawn,
                        client_id: player.id,
                    });
                    weapon.munition = *munition;
                    weapon_pick_up.timer = WEAPON_PICKUP_TIMER;
                }
            }
        }
    }
}
