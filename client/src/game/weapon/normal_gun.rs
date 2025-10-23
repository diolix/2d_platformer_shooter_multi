use bevy::prelude::*;
use bevy_svg::prelude::{Origin, Svg, Svg2d};

use crate::game::{
    projectile::bullet::ShootBullet,
    weapon::{Shoot, SpawnWeapon, WeaponEventHandler, WeaponVisual, WeaponsManager},
};

const GUN_LOCAL_X: f32 = -1.;
const GUN_LOCAL_Y: f32 = 2.5;
const PROJECTILE_SPAWN_DISTANCE: f32 = 2.;
const PROJECTILE_SPEED: f32 = 50.;

pub fn register_normal_gun(mut commands: Commands, mut manager: ResMut<WeaponsManager>) {
    let on_spawn = commands.spawn(()).id();
    let on_shoot = commands.spawn(()).id();
    commands.entity(on_spawn).observe(spawn_visual);
    commands.entity(on_shoot).observe(shoot);

    manager.register_weapon(
        "normal gun".to_string(),
        WeaponEventHandler { on_spawn, on_shoot },
    );

    commands.init_resource::<NormalGunAsset>();
}

#[derive(Debug, Resource)]
struct NormalGunAsset {
    visual: Handle<Svg>,
}

impl FromWorld for NormalGunAsset {
    fn from_world(world: &mut World) -> Self {
        let asset_server = world.resource_mut::<AssetServer>();
        let visual = asset_server.load("sprite/normal_gun.svg");
        Self { visual }
    }
}

fn spawn_visual(
    event: On<SpawnWeapon>,
    q: Query<(&mut Svg2d, &mut Origin, &mut Transform, &WeaponVisual)>,
    asset: Res<NormalGunAsset>,
) {
    for (mut svg, mut origin, mut transform, weapon_visual) in q {
        if weapon_visual.client_id != event.client_id {
            continue;
        }
        info!("spawn normal gun visual");
        *svg = Svg2d(asset.visual.clone());
        *origin = Origin::Center;
        transform.translation = vec3(GUN_LOCAL_X, GUN_LOCAL_Y, 1.);
    }
}

fn shoot(event: On<Shoot>, mut commands: Commands) {
    let projectile_translation = event.rotor_pos + event.direction * PROJECTILE_SPAWN_DISTANCE;
    let lin_vel = event.direction * PROJECTILE_SPEED;

    commands.trigger(ShootBullet {
        translation: projectile_translation,
        lin_vel,
        ignore: vec![event.player_coll],
    });
}
