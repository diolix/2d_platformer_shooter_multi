use std::{collections::HashMap, f32};

use bevy::prelude::*;
use bevy_rand::prelude::WyRand;
use bevy_svg::prelude::{Origin, Svg, Svg2d};
use nalgebra::{ComplexField, RealField, Vector2};
use rand_core::RngCore;
use rapier2d::prelude::{ColliderBuilder, ColliderHandle, InteractionGroups, RigidBody};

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
const WEAPON_LOCAL_Y: f32 = 0.;
const WEAPON_LOCAL_X: f32 = 0.;
const WEAPON_LOCAL_FRONT_OFFSET: f32 = 0.5;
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
                ),
            )
            .add_systems(Update, (interpolate_weapon_transform, y_flip))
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
    shoot_step_timer: u8,
    munition: u8,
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
    translation: Vector2<f32>,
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
    pub rotor_pos: Vector2<f32>,
    pub direction: Vector2<f32>,
    pub player_coll: ColliderHandle,
}

fn on_player_spawn(event: On<Add, Player>, mut commands: Commands, asset_server: Res<AssetServer>) {
    commands
        .entity(event.entity)
        .insert(PlayerWeapon::default());

    let rotor_entity = commands
        .spawn((
            WeaponRotor {
                angle: 0.,
                translation: Vector2::zeros(),
                player_entity: event.entity,
            },
            Transform::default(),
        ))
        .id();

    commands.spawn((
        WeaponVisual {
            player_entity: event.entity,
        },
        ChildOf(rotor_entity),
        Transform {
            scale: vec3(SVG_SCALE, SVG_SCALE, 1.),
            ..default()
        },
        Svg2d(asset_server.load("sprite/empty.svg")),
        Origin::Center,
    ));
}

fn on_player_despawn(
    event: On<Despawn, Player>,
    q: Query<(Entity, &WeaponVisual)>,
    mut commands: Commands,
) {
    let (entity, _) = q
        .iter()
        .find(|(_, weapon_visual)| weapon_visual.player_entity == event.entity)
        .unwrap();

    commands.entity(entity).despawn();
}

fn handle_weapon_translation_and_rotation(
    q_player: Query<(&Player, &RigidBodyComp)>,
    q_rotor: Query<&mut WeaponRotor>,
    inputs: Res<CurrentStepInputs>,
    physics: Res<PhysicsStates>,
) {
    for mut weapon_rotor in q_rotor {
        let (player, rbc) = match q_player.get(weapon_rotor.player_entity) {
            Ok(player) => player,
            Err(_) => continue,
        };
        let input = inputs.get_input(&player.id);
        //let mouse_pos = Vector2::new(input.mouse_pos.x, input.mouse_pos.y);
        let rb: &RigidBody = &physics.bodies[rbc.rb_handle];
        weapon_rotor.translation =
            rb.rotation() * Vector2::new(WEAPON_LOCAL_X, WEAPON_LOCAL_Y) + rb.translation();
        // transform.translation = vec3(translation.x, translation.y, 1.);

        let weapon_direction =
            Vector2::new(input.mouse_pos.x, input.mouse_pos.y) - weapon_rotor.translation;
        let angle = RealField::atan2(weapon_direction.y, weapon_direction.x);
        // transform.rotation = Quat::from_rotation_z(angle);
        weapon_rotor.angle = angle;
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
    mut q_player: Query<(&Player, &mut PlayerWeapon, &RigidBodyComp, &PhysicPosition)>,
    q_weapon: Query<(&WeaponVisual, &mut Svg2d)>,
    q_rotor: Query<&WeaponRotor>,
    mut commands: Commands,
    manager: Res<WeaponsManager>,
    asset_server: Res<AssetServer>,
) {
    for (weapon_visual, mut svg) in q_weapon {
        let (player, mut player_weapon, player_rbc, player_pos) =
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

            let rotor_pos = Vector2::new(rotor.translation.x, rotor.translation.y);
            let direction = Vector2::new(
                ComplexField::cos(rotor.angle),
                ComplexField::sin(rotor.angle),
            );
            commands.trigger(Shoot {
                entity: shoot_event_entity,
                rotor_pos,
                direction,
                player_coll: player_rbc.coll_handle,
            });

            if player_weapon.munition == 0 {
                svg.0 = asset_server.load("sprite/empty.svg");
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
        PhysicPosition {
            visual_translation: event.pos,
            interpolation_factor: 100.,
            ..default()
        },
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
    mut q_player: Query<(Entity, &RigidBodyComp, &mut PlayerWeapon)>,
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

            if let Some((player_entity, _, mut weapon)) = opt_player {
                info!("weapon_id: {}", weapon.id);
                if weapon.id != NO_WEAPON_ID.to_string() {
                    continue;
                }

                let mut weapon_id_vec: Vec<&WeaponId> = manager.weapons.keys().collect();
                weapon_id_vec.sort_by(|a, b| a.cmp(b));
                let weapon_id_index = (rand.next_u32() % ((weapon_id_vec.len()) as u32)) as usize;
                let weapon_id = &weapon_id_vec[weapon_id_index];
                //let weapon_id = &&"grenade launcher".to_string();
                if let Some((munition, events_handler)) = manager.weapons.get(*weapon_id) {
                    weapon.id = weapon_id.to_string();
                    commands.trigger(SpawnWeapon {
                        entity: events_handler.on_spawn,
                        player_entity: player_entity,
                    });
                    weapon.munition = *munition;
                    weapon_pick_up.timer = WEAPON_PICKUP_TIMER;
                }
            }
        }
    }
}

fn y_flip(q_weapon_visual: Query<(&mut Transform, &WeaponVisual)>, q_player: Query<&Player>) {
    for (mut transform, weapon_visual) in q_weapon_visual {
        let player = q_player.get(weapon_visual.player_entity).unwrap();
        if player.face_right {
            transform.rotation = Quat::from_rotation_x(f32::consts::PI);
        } else {
            transform.rotation = Quat::default();
        }
    }
}
