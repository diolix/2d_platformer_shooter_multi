use std::collections::HashMap;

use bevy::prelude::*;
use bevy_svg::prelude::Svg;
use strum::IntoEnumIterator;
use strum_macros::EnumIter;

pub struct ProjectilePlugin;

impl Plugin for ProjectilePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ProjectileAssets>();
    }
}

#[derive(Debug, Component, EnumIter, Hash, PartialEq, Eq)]
pub enum Projectile {
    Bullet,
}

#[derive(Debug, Resource)]
struct ProjectileAssets {
    visuals: HashMap<Projectile, Handle<Svg>>,
}

impl FromWorld for ProjectileAssets {
    fn from_world(world: &mut World) -> Self {
        let mut visuals = HashMap::<Projectile, Handle<Svg>>::new();
        let asset_server = world.resource_mut::<AssetServer>();

        for projectile in Projectile::iter() {
            match projectile {
                Projectile::Bullet => {
                    visuals.insert(projectile, asset_server.load("sprite/bullet"));
                }
            }
        }

        Self { visuals }
    }
}
