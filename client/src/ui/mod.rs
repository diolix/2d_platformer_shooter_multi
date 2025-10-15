mod connection;
mod in_game;
mod in_lobby;
mod lobbies_selection;

use bevy::prelude::*;
use bevy_egui::EguiPlugin;

use crate::ui::{
    connection::ConnectionUiPlugin, in_game::InMatchUiPlugin, in_lobby::InLobbyUiPlugin,
    lobbies_selection::LobbySelectionUiPlugin,
};

pub struct GameUiPlugin;

impl Plugin for GameUiPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            EguiPlugin::default(),
            InMatchUiPlugin,
            InLobbyUiPlugin,
            ConnectionUiPlugin,
            LobbySelectionUiPlugin,
        ));
    }
}
