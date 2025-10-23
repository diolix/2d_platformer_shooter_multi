use std::collections::HashMap;

use bevy::prelude::*;
use bevy_rand::prelude::WyRand;
use bevy_svg::prelude::{Origin, Svg2d};
use nalgebra::Vector2;
use rand_core::RngCore;
use rapier2d::prelude::{ColliderBuilder, ColliderHandle};
use shared::ClientId;

use crate::{
    SVG_SCALE, ValidInputSchedule,
    game::{Player, weapon::normal_gun::NormalGunPlugin},
    network::CurrentStepInputs,
    physics::{PhysicPosition, PhysicsStates, RigidBodyComp, SensorComp},
};

mod laser_gun;
mod normal_gun;

const SHOOT_TIMER: u8 = 60;
const ROTOR_LOCAL_Y: f32 = 0.5;

pub struct WeaponPlugin;

impl Plugin for WeaponPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(NormalGunPlugin)
            .init_resource::<WeaponsManager>()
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

#[derive(Debug, Resource, Default)]
pub struct WeaponsManager {
    weapons: HashMap<WeaponId, WeaponEventHandler>,
}

impl WeaponsManager {
    pub fn register_weapon(&mut self, id: String, events_handler: WeaponEventHandler) {
        self.weapons.insert(id, events_handler);
    }
}

#[derive(Debug, Component, Default)]
struct PlayerWeapon {
    id: WeaponId,
    rotor: f32,
    shoot_step_timer: u8,
}

#[derive(Component)]
struct WeaponRotor {
    player_client_id: ClientId,
}

#[derive(Debug, EntityEvent)]
pub struct SpawnWeapon {
    #[event_target]
    pub entity: Entity,
    pub weapon_rotor_entity: Entity,
}

#[derive(Debug, EntityEvent)]
pub struct Shoot {
    pub entity: Entity,
    pub rotor_pos: Vector2<f32>,
    pub direction: Vector2<f32>,
    pub player_coll: ColliderHandle,
}

fn on_player_spawn(event: On<Add, Player>, mut commands: Commands, q: Query<&Player>) {
    commands
        .entity(event.entity)
        .insert(PlayerWeapon::default());

    let player_client_id = q.get(event.entity).unwrap().id;

    commands.spawn((
        Transform::from_translation(vec3(0., ROTOR_LOCAL_Y, 0.)),
        WeaponRotor { player_client_id },
        ChildOf(event.entity),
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
    mut commands: Commands,
    manager: Res<WeaponsManager>,
    mut rand: Single<&mut WyRand>,
) {
    for (player, mut weapon, physic_pos, rbc) in q_player {
        if weapon.shoot_step_timer > 0 {
            weapon.shoot_step_timer -= 1;
            continue;
        }

        let input = inputs.get_input(&player.id);
        if !input.shoot {
            continue;
        }

        let shoot_event_entity = manager.weapons.get(&weapon.id).unwrap().on_shoot;
        info!("rand number {}", rand.next_u64());

        weapon.shoot_step_timer = SHOOT_TIMER;

        let rotor_pos = Vector2::new(physic_pos.x, physic_pos.y + ROTOR_LOCAL_Y);
        let direction = Vector2::new(weapon.rotor.cos(), weapon.rotor.sin());

        commands.trigger(Shoot {
            entity: shoot_event_entity,
            rotor_pos,
            direction,
            player_coll: rbc.coll_handle,
        });
    }
}

#[derive(Debug, Component, Default)]
struct WeaponPickUp {
    timer: u64,
    weapon_id: WeaponId,
}

impl WeaponPickUp {
    fn new(id: WeaponId) -> Self {
        Self {
            timer: 0,
            weapon_id: id,
        }
    }
}

#[derive(Debug, Component, Event)]
pub struct SpawnWeaponPickup {
    pub pos: Vector2<f32>,
}

fn on_spawn_weapon_pickup(
    event: On<SpawnWeaponPickup>,
    mut commands: Commands,
    manager: Res<WeaponsManager>,
    asset_server: Res<AssetServer>,
    mut physics: ResMut<PhysicsStates>,
) {
    let id: &String = manager.weapons.iter().next().unwrap().0;
    commands.spawn((
        Svg2d(asset_server.load("sprite/bullet.svg")),
        Origin::Center,
        WeaponPickUp::new(id.to_string()),
        Transform {
            translation: vec3(event.pos.x, event.pos.y, 0.),
            scale: vec3(SVG_SCALE, SVG_SCALE, 1.),
            ..default()
        },
        PhysicPosition(event.pos),
        physics.register_sensor(
            ColliderBuilder::ball(1.)
                .sensor(true)
                .position(event.pos.into())
                .build(),
        ),
    ));
}

fn handle_weapon_pickup_by_player(
    q_pickup: Query<(&mut WeaponPickUp, &SensorComp)>,
    mut q_player: Query<(&Player, &RigidBodyComp, &mut PlayerWeapon)>,
    q_rotor: Query<(Entity, &WeaponRotor)>,
    physics: Res<PhysicsStates>,
    mut commands: Commands,
    manager: Res<WeaponsManager>,
) {
    for (mut weapon_pick_up, pickup_sensor) in q_pickup {
        if weapon_pick_up.timer > 0 {
            weapon_pick_up.timer -= 1;
        }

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
                let (weapon_rotor_entity, _) = q_rotor
                    .iter()
                    .find(|(_, rotor)| rotor.player_client_id == player.id)
                    .unwrap();

                if let Some(events_handler) = manager.weapons.get(&weapon_pick_up.weapon_id) {
                    weapon.id = weapon_pick_up.weapon_id.clone();
                    commands.trigger(SpawnWeapon {
                        entity: events_handler.on_spawn,
                        weapon_rotor_entity,
                    });
                }
            }
        }
    }
}
