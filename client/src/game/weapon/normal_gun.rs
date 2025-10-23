use bevy::prelude::*;
use bevy_svg::prelude::{Origin, Svg, Svg2d};

use crate::{
    SVG_SCALE,
    game::{
        projectile::bullet::ShootBullet,
        weapon::{Shoot, SpawnWeapon, WeaponEventHandler, WeaponsManager},
    },
};

pub struct NormalGunPlugin;

const GUN_LOCAL_X: f32 = -1.;
const GUN_LOCAL_Y: f32 = 2.5;
const PROJECTILE_SPAWN_DISTANCE: f32 = 2.;
const PROJECTILE_SPEED: f32 = 50.;

impl Plugin for NormalGunPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<NormalGunAsset>()
            .add_systems(Startup, setup);
    }
}

fn setup(mut commands: Commands, mut manager: ResMut<WeaponsManager>) {
    let on_spawn = commands.add_observer(spawn_visual).id();
    let on_shoot = commands.add_observer(shoot).id();
    manager.register_weapon(
        "normal gun".to_string(),
        WeaponEventHandler { on_spawn, on_shoot },
    );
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

fn spawn_visual(event: On<SpawnWeapon>, mut commands: Commands, asset: Res<NormalGunAsset>) {
    commands.spawn((
        Transform {
            translation: vec3(GUN_LOCAL_X, GUN_LOCAL_Y, 1.),
            scale: vec3(SVG_SCALE, SVG_SCALE, 1.),
            ..default()
        },
        ChildOf(event.weapon_rotor_entity),
        Svg2d(asset.visual.clone()),
        Origin::Center,
    ));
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
