use bevy::prelude::*;
use bevy_svg::prelude::{Origin, Svg, Svg2d};
use nalgebra::Vector2;
use rapier2d::prelude::{ColliderBuilder, ColliderHandle, RigidBodyBuilder};

use crate::{
    SVG_SCALE,
    game::projectile::Projectile,
    physics::{PhysicPosition, PhysicsStates},
};

const BULLET_DAMAGE: u8 = 10;
const BULLET_RADIUS: f32 = 0.5;
const BULLET_LIFE_TIME: u8 = 120;

pub struct BulletPlugin;

impl Plugin for BulletPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BulletAsset>()
            .add_observer(spawn_bullet);
    }
}

#[derive(Debug, Resource)]
struct BulletAsset {
    visual: Handle<Svg>,
    sound: Handle<AudioSource>,
}

impl FromWorld for BulletAsset {
    fn from_world(world: &mut World) -> Self {
        let asset_server = world.resource_mut::<AssetServer>();
        let visual = asset_server.load("sprite/bullet.svg");
        let sound = asset_server.load("sound/gun_shot.mp3");
        Self { visual, sound }
    }
}

#[derive(Debug, Event)]
pub struct ShootBullet {
    pub translation: Vector2<f32>,
    pub lin_vel: Vector2<f32>,
    pub ignore: Vec<ColliderHandle>,
}

fn spawn_bullet(
    shoot_projectile: On<ShootBullet>,
    asset: Res<BulletAsset>,
    mut commands: Commands,
    mut physics: ResMut<PhysicsStates>,
) {
    commands.spawn((
        Svg2d(asset.visual.clone()),
        Origin::Center,
        PhysicPosition(shoot_projectile.translation),
        Transform {
            translation: vec3(
                shoot_projectile.translation.x,
                shoot_projectile.translation.y,
                2.,
            ),
            scale: vec3(SVG_SCALE, SVG_SCALE, 1.),
            ..default()
        },
        Projectile {
            ignore_coll: shoot_projectile.ignore.clone(),
            damage: BULLET_DAMAGE,
            lifetime: BULLET_LIFE_TIME,
        },
        physics.register_rb(
            RigidBodyBuilder::dynamic()
                .translation(shoot_projectile.translation)
                .linvel(shoot_projectile.lin_vel)
                .lock_rotations()
                .build(),
            ColliderBuilder::ball(BULLET_RADIUS).build(),
        ),
    ));

    commands.spawn((
        AudioPlayer::new(asset.sound.clone()),
        PlaybackSettings::DESPAWN,
    ));
}
