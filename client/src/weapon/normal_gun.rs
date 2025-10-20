use bevy::prelude::*;

use crate::weapon::{SetupWeaponsSet, WeaponsRes};

pub struct NormalGunPlugin;

impl Plugin for NormalGunPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup.in_set(SetupWeaponsSet));
    }
}

fn setup(asset_server: ResMut<AssetServer>, mut weapons_res: ResMut<WeaponsRes>) {
    let sprite = asset_server.load("sprite/dessin.svg");
    let sound = asset_server.load("sound/gun_shot");
    weapons_res.add_weapon(
        "normal gun".to_string(),
        super::Weapon {
            sprite,
            sound,
            max_ammunition: 10,
        },
    );
}
