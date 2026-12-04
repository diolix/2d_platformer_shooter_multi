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
        // Pas fixe unique de tout le jeu : la physique Avian avance d'exactement
        // `FIXED_DT` par exécution de `FixedUpdate`, et les systèmes de gameplay
        // tournent dans le même schedule.
        .insert_resource(Time::<Fixed>::from_seconds(crate::physics::FIXED_DT as f64))
        .init_resource::<LocalInput>()
        .init_resource::<LocalPlayerProfile>()
        .add_systems(FixedPreUpdate, update_local_input)
        .run();
}
