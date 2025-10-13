mod connection;
mod in_game;
mod in_lobby;

use bevy::prelude::*;
use bevy_egui::EguiPlugin;

use crate::ui::game_ui::{
    connection::ConnectionUiPlugin, in_game::InMatchUiPlugin, in_lobby::InLobbyUiPlugin,
};

pub struct GameUiPlugin;

impl Plugin for GameUiPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            EguiPlugin::default(),
            InMatchUiPlugin,
            InLobbyUiPlugin,
            ConnectionUiPlugin,
        ));
    }
}
