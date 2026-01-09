use std::f32::consts::PI;

use bevy::prelude::*;

use crate::game::{
    projectile::laser::ShootLaser,
    weapon::{Shoot, SpawnWeapon, WeaponEventHandler, WeaponVisual, WeaponsManager},
};

const PROJECTILE_SPEED: f32 = 50.;
pub const MUNITION: u32 = 100000;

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
    visual: Handle<Image>,
    shot_sound: Handle<AudioSource>,
}

impl FromWorld for WeaponAsset {
    fn from_world(world: &mut World) -> Self {
        let asset_server = world.resource_mut::<AssetServer>();
        let visual = asset_server.load("sprite/laser_gun.png");
        let shot_sound = asset_server.load("sound/laser.mp3");
        Self { visual, shot_sound }
    }
}

fn spawn_visual(
    event: On<SpawnWeapon>,
    q: Query<(Entity, &mut Transform, &WeaponVisual)>,
    asset: Res<WeaponAsset>,
    mut commands: Commands,
) {
    for (entity, mut transform, weapon_visual) in q {
        if weapon_visual.player_entity != event.player_entity {
            continue;
        }
        info!("spawn laser gun visual");
        transform.translation = vec3(50., -42., 0.);
        commands.entity(entity).insert((
            Name::new("Weapon visual"),
            Sprite::from_image(asset.visual.clone()),
        ));
    }
}

fn shoot(event: On<Shoot>, mut commands: Commands, asset: Res<WeaponAsset>) {
    let projectile_translation = event.rotor_pos + event.direction;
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
