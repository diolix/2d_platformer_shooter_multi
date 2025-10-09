use bevy::prelude::*;

use crate::{
    network::NetworkPlugin, physics::PhysicsPlugin, rendering::CustomRenderPlugin,
    ui::CustomUiPlugin,
};

mod network;
mod physics;
mod rendering;
mod ui;

fn main() {
    App::new()
        .add_plugins((
            DefaultPlugins,
            NetworkPlugin,
            PhysicsPlugin,
            CustomRenderPlugin,
            CustomUiPlugin,
        ))
        .run();
}

#[derive(Debug, PartialEq, Eq, Clone, Component)]
pub enum PlayerRole {
    Left,
    Right,
}

#[derive(Debug, PartialEq, Eq, Clone, Resource)]
struct SelfRole(PlayerRole);

#[derive(Debug, Event)]
pub struct StartConnection {
    pub cert_digest: Vec<u8>,
}
