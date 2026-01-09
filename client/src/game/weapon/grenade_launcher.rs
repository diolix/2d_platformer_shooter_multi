use std::f32::consts::PI;

use bevy::prelude::*;

use crate::game::{
    projectile::grenade::ShootGrenade,
    weapon::{Shoot, SpawnWeapon, WeaponEventHandler, WeaponVisual, WeaponsManager},
};

const PROJECTILE_SPEED: f32 = 150.;
const MUNITION: u32 = 100;

pub fn register_normal_gun(mut commands: Commands, mut manager: ResMut<WeaponsManager>) {
    let on_spawn = commands.spawn(()).id();
    let on_shoot = commands.spawn(()).id();
    commands.entity(on_spawn).observe(spawn_visual);
    commands.entity(on_shoot).observe(shoot);

    manager.register_weapon(
        "grenade launcher".to_string(),
        MUNITION,
        WeaponEventHandler { on_spawn, on_shoot },
    );

    commands.init_resource::<NormalGunAsset>();
}

#[derive(Debug, Resource)]
struct NormalGunAsset {
    visual: Handle<Image>,
}

impl FromWorld for NormalGunAsset {
    fn from_world(world: &mut World) -> Self {
        let asset_server = world.resource_mut::<AssetServer>();
        let visual = asset_server.load("sprite/normal_gun.png");
        Self { visual }
    }
}

fn spawn_visual(
    event: On<SpawnWeapon>,
    q: Query<(Entity, &mut Transform, &WeaponVisual)>,
    asset: Res<NormalGunAsset>,
    mut commands: Commands,
) {
    for (entity, mut transform, weapon_visual) in q {
        if weapon_visual.player_entity != event.player_entity {
            continue;
        }
        transform.translation = vec3(50., -42., 1.);
        transform.rotation = Quat::from_rotation_z(2. * PI);
        commands
            .entity(entity)
            .insert(Sprite::from_image(asset.visual.clone()));
    }
}

fn shoot(event: On<Shoot>, mut commands: Commands) {
    let projectile_translation = event.rotor_pos + event.direction;
    let lin_vel = event.direction * PROJECTILE_SPEED;

    commands.trigger(ShootGrenade {
        translation: projectile_translation,
        lin_vel,
        ignore: vec![event.player_coll],
    });
}
