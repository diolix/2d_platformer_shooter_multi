use bevy::prelude::*;
use bevy_hanabi::HanabiPlugin;

use crate::{
    camera::GameCameraPlugin,
    game::GamePlugin,
    input::{LocalInput, update_local_input},
    physics::PhysicsPlugin,
    profile::LocalPlayerProfile,
};

mod camera;
pub mod game;
mod input;
mod physics;
mod profile;
pub mod utils;

fn main() {
    App::new()
        .add_plugins((
            DefaultPlugins,
            HanabiPlugin,
            PhysicsPlugin {
                show_debug_gizmo: false,
            },
            GameCameraPlugin,
            GamePlugin,
        ))
        // `Time<Fixed>` est réglé sur `FIXED_DT` par `PhysicsPlugin` : un tick
        // fixe = un pas physique.
        .init_resource::<LocalInput>()
        .init_resource::<LocalPlayerProfile>()
        .add_systems(FixedPreUpdate, update_local_input)
        .run();
}
