use std::f32::consts::PI;

use bevy::prelude::*;

use crate::game::{
    projectile::grenade::ShootGrenade,
    visuals::{GRENADE_LAUNCHER_COLOR, Visuals},
    weapon::{Shoot, SpawnWeapon, WeaponEventHandler, WeaponVisual, WeaponsManager},
};

// Vitesse ×15 : voir le commentaire des constantes dans `game::player`.
const PROJECTILE_SPEED: f32 = 2250.;
const MUNITION: u32 = 10;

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
}

fn spawn_visual(
    event: On<SpawnWeapon>,
    q: Query<(Entity, &mut Transform, &WeaponVisual)>,
    visuals: Res<Visuals>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    mut commands: Commands,
) {
    for (entity, mut transform, weapon_visual) in q {
        if weapon_visual.player_entity != event.player_entity {
            continue;
        }
        transform.translation = vec3(50., -42., 1.);
        transform.rotation = Quat::from_rotation_z(2. * PI);
        commands.entity(entity).insert((
            Mesh2d(visuals.gun_mesh.clone()),
            MeshMaterial2d(materials.add(ColorMaterial::from(GRENADE_LAUNCHER_COLOR))),
        ));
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
