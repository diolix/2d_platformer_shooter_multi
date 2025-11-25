use bevy::prelude::*;
use rapier2d::prelude::{ColliderBuilder, RigidBodyBuilder};

use crate::physics::PhysicsStates;

pub struct TestSpritePlugin;

impl Plugin for TestSpritePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, startup);
    }
}

fn startup(
    asset_server: Res<AssetServer>,
    mut physic: ResMut<PhysicsStates>,
    mut commands: Commands,
) {
    // let img = asset_server.load("sprite/test/test_square_1024.png");
    // commands.spawn((
    //     Sprite::from_image(img),
    //     Transform::default(),
    //     physic.register_rb(
    //         RigidBodyBuilder::fixed().build(),
    //         ColliderBuilder::cuboid(512., 512.).build(),
    //     ),
    // ));

    // let img = asset_server.load("sprite/planets/planet00.png");
    // commands.spawn((
    //     Sprite::from_image(img),
    //     Transform::default(),
    //     physic.register_rb(
    //         RigidBodyBuilder::fixed().build(),
    //         ColliderBuilder::ball(512.).build(),
    //     ),
    // ));
    //
    physic.register_rb(
        RigidBodyBuilder::fixed().build(),
        ColliderBuilder::capsule_y(20., 10.).build(),
    );
}
