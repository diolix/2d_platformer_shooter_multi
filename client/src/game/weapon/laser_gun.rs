use bevy::prelude::*;
use bevy_svg::prelude::{Origin, Svg, Svg2d};

use crate::game::{
    projectile::laser::ShootLaser,
    weapon::{Shoot, SpawnWeapon, WeaponEventHandler, WeaponVisual, WeaponsManager},
};

const GUN_LOCAL_X: f32 = -1.;
const GUN_LOCAL_Y: f32 = 2.5;
const PROJECTILE_SPAWN_DISTANCE: f32 = 2.;
const PROJECTILE_SPEED: f32 = 50.;
pub const MUNITION: u8 = 10;

pub fn register_laser_gun(mut commands: Commands, mut manager: ResMut<WeaponsManager>) {
    let on_spawn = commands.spawn(()).id();
    let on_shoot = commands.spawn(()).id();
    commands.entity(on_spawn).observe(spawn_visual);
    commands.entity(on_shoot).observe(shoot);

    manager.register_weapon(
        "laser gun".to_string(),
        MUNITION,
        WeaponEventHandler { on_spawn, on_shoot },
    );

    commands.init_resource::<WeaponAsset>();
}

#[derive(Debug, Resource)]
struct WeaponAsset {
    visual: Handle<Svg>,
    shot_sound: Handle<AudioSource>,
}

impl FromWorld for WeaponAsset {
    fn from_world(world: &mut World) -> Self {
        let asset_server = world.resource_mut::<AssetServer>();
        let visual = asset_server.load("sprite/laser_gun.svg");
        let shot_sound = asset_server.load("sound/laser.mp3");
        Self { visual, shot_sound }
    }
}

fn spawn_visual(
    event: On<SpawnWeapon>,
    q: Query<(&mut Svg2d, &mut Origin, &mut Transform, &WeaponVisual)>,
    asset: Res<WeaponAsset>,
) {
    for (mut svg, mut origin, mut transform, weapon_visual) in q {
        if weapon_visual.player_entity != event.player_entity {
            continue;
        }
        info!("spawn laser gun visual");
        *svg = Svg2d(asset.visual.clone());
        *origin = Origin::Center;
        transform.translation = vec3(GUN_LOCAL_X, GUN_LOCAL_Y, 1.);
    }
}

fn shoot(event: On<Shoot>, mut commands: Commands, asset: Res<WeaponAsset>) {
    let projectile_translation = event.rotor_pos + event.direction * PROJECTILE_SPAWN_DISTANCE;
    let lin_vel = event.direction * PROJECTILE_SPEED;

    commands.trigger(ShootLaser {
        translation: projectile_translation,
        lin_vel,
        ignore: vec![event.player_coll],
    });

    commands.spawn((
        AudioPlayer::new(asset.shot_sound.clone()),
        PlaybackSettings::DESPAWN,
    ));
}
