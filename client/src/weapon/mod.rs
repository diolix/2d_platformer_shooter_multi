use bevy::{platform::collections::HashMap, prelude::*};
use bevy_svg::prelude::Svg;
use rapier2d::prelude::ColliderHandle;

use crate::weapon::normal_gun::NormalGunPlugin;

mod normal_gun;

pub struct WeaponsPlugin;

impl Plugin for WeaponsPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(NormalGunPlugin)
            .init_resource::<WeaponsRes>();
    }
}

#[derive(Debug, SystemSet, Hash, PartialEq, Eq, Clone)]
pub struct SetupWeaponsSet;

#[derive(Component)]
pub struct WeaponInMatchState {
    pub ammunition: u8,
    pub shoot_step_timer: u8,
}

pub type WeaponId = String;

#[derive(Debug)]
pub struct Weapon {
    pub sprite: Handle<Svg>,
    pub sound: Handle<AudioSource>,
    pub max_ammunition: u8,
}

#[derive(Debug, Event)]
pub struct PlayerGetWeapon {
    pub player_entity: Entity,
    pub weapon_pickup_entity: Entity,
}

#[derive(Debug, Component)]
pub struct PickupItem {
    pub coll_handle: ColliderHandle,
    pub weapon: WeaponId,
}

#[derive(Debug, Resource, Default)]
pub struct WeaponsRes {
    pub weapons: HashMap<WeaponId, Weapon>,
}

impl WeaponsRes {
    pub fn add_weapon(&mut self, id: WeaponId, weapon: Weapon) {
        self.weapons.insert(id, weapon);
    }
}

// impl FromWorld for WeaponsRes {
//     fn from_world(world: &mut World) -> Self {
//         let asset_server = world.resource_mut::<AssetServer>();
//         let mut weapons = HashMap::<WeaponId, Weapon>::new();

//         let normal_gun_sprite = asset_server.load("sprite/dessin.svg");
//         let normal_gun_sound = asset_server.load("sound/gun_shot");

//         let normal_gun = Weapon {
//             sprite: normal_gun_sprite,
//             sound: normal_gun_sound,
//             max_ammunition: 10,
//         };

//         weapons.insert("normal gun".to_string(), normal_gun);
//         Self { weapons: weapons }
//     }
// }
