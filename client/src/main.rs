use bevy::prelude::*;
use bevy_hanabi::HanabiPlugin;
use bevy_rand::{plugin::EntropyPlugin, prelude::WyRand};

use crate::{
    camera::GameCameraPlugin,
    game::GamePlugin,
    input::{LocalInput, update_local_input},
    physics::PhysicsPlugin,
    profile::LocalPlayerProfile,
    ui::GameUiPlugin,
};

mod camera;
pub mod game;
mod input;
mod physics;
mod profile;
mod ui;
pub mod utils;

fn main() {
    App::new()
        .add_plugins((
            DefaultPlugins,
            HanabiPlugin,
            EntropyPlugin::<WyRand>::default(),
            PhysicsPlugin {
                show_debug_gizmo: false,
            },
            GameUiPlugin,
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
