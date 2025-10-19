use bevy::{platform::collections::HashMap, prelude::*};
use bevy_svg::prelude::Svg;

use crate::{audio::Sounds, weapons};

pub struct WeaponsPlugin;

impl Plugin for WeaponsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WeaponsRes>();
    }
}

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

#[derive(Debug, Resource)]
pub struct WeaponsRes {
    pub weapons: HashMap<WeaponId, Weapon>,
}

impl FromWorld for WeaponsRes {
    fn from_world(world: &mut World) -> Self {
        let asset_server = world.resource_mut::<AssetServer>();
        let mut weapons = HashMap::<WeaponId, Weapon>::new();

        let normal_gun_sprite = asset_server.load("sprite/dessin.svg");
        let normal_gun_sound = asset_server.load("sound/gun_shot");

        let normal_gun = Weapon {
            sprite: normal_gun_sprite,
            sound: normal_gun_sound,
            max_ammunition: 10,
        };

        weapons.insert("normal gun".to_string(), normal_gun);
        Self { weapons: weapons }
    }
}
