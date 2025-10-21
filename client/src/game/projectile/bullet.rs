use bevy::prelude::*;
use bevy_svg::prelude::{Origin, Svg, Svg2d};
use rapier2d::prelude::{ColliderBuilder, RigidBodyBuilder};

use crate::{
    audio::{PlaySound, Sounds},
    game::projectile::{Projectile, ShootProjectile},
    physics::{PhysicPosition, PhysicsStates},
};

const BULLET_DAMAGE: u8 = 10;
const BULLET_RADIUS: f32 = 0.5;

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
}

impl FromWorld for BulletAsset {
    fn from_world(world: &mut World) -> Self {
        let visual = world
            .resource_mut::<AssetServer>()
            .load("sprite/bullet.svg");
        Self { visual }
    }
}

fn spawn_bullet(
    shoot_projectile: On<ShootProjectile>,
    asset: Res<BulletAsset>,
    mut commands: Commands,
    mut physics: ResMut<PhysicsStates>,
) {
    commands.spawn((
        Svg2d(asset.visual.clone()),
        Origin::Center,
        Transform::from_translation(vec3(
            shoot_projectile.translation.x,
            shoot_projectile.translation.y,
            2.,
        )),
        PhysicPosition(shoot_projectile.translation),
        Projectile {
            ignore_coll: shoot_projectile.ignore.clone(),
            damage: BULLET_DAMAGE,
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

    commands.trigger(PlaySound(Sounds::GunShot));
}
