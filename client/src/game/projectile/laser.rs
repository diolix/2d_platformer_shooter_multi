use bevy::prelude::*;
use bevy_svg::prelude::{Origin, Svg, Svg2d};
use nalgebra::Vector2;
use rapier2d::prelude::{ColliderBuilder, ColliderHandle, RigidBodyBuilder};

use crate::{
    SVG_SCALE, ValidInputSchedule,
    game::projectile::Projectile,
    physics::{PhysicPosition, PhysicsStates},
};

pub struct LaserPlugin;

const LASER_DAMAGE: u8 = 10;
const LASER_RADIUS: f32 = 0.5;
const BULLET_LIFETIME: u8 = 120;

impl Plugin for LaserPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LaserAsset>()
            .add_observer(spawn_laser)
            .add_systems(ValidInputSchedule, handle_laser_lifetime);
    }
}

#[derive(Debug, Resource)]
struct LaserAsset {
    visual: Handle<Svg>,
    sound: Handle<AudioSource>,
}

impl FromWorld for LaserAsset {
    fn from_world(world: &mut World) -> Self {
        let asset_server = world.resource_mut::<AssetServer>();
        let visual = asset_server.load("sprite/laser.svg");
        let sound = asset_server.load("sound/laser.mp3");
        Self { visual, sound }
    }
}

#[derive(Debug, Event)]
pub struct ShootLaser {
    pub translation: Vector2<f32>,
    pub lin_vel: Vector2<f32>,
    pub ignore: Vec<ColliderHandle>,
}

#[derive(Debug, Component)]
struct LaserLifeTime {
    time: u8,
}

fn spawn_laser(
    shoot_projectile: On<ShootLaser>,
    asset: Res<LaserAsset>,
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
            damage: LASER_DAMAGE,
            lifetime: BULLET_LIFETIME,
        },
        physics.register_rb(
            RigidBodyBuilder::dynamic()
                .translation(shoot_projectile.translation)
                .linvel(shoot_projectile.lin_vel)
                .gravity_scale(0.)
                .lock_rotations()
                .build(),
            ColliderBuilder::ball(LASER_RADIUS).build(),
        ),
    ));

    commands.spawn((
        AudioPlayer::new(asset.sound.clone()),
        PlaybackSettings::DESPAWN,
    ));
}

fn handle_laser_lifetime(q: Query<(Entity, &mut LaserLifeTime)>, mut commands: Commands) {
    for (entity, mut laser_life_time) in q {
        laser_life_time.time -= 1;

        if laser_life_time.time <= 0 {
            commands.entity(entity).despawn();
        }
    }
}
