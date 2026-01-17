mod connection;
mod in_lobby;
mod in_match;
mod lobbies_selection;

use bevy::prelude::*;
use bevy_egui::EguiPlugin;
//use bevy_inspector_egui::quick::WorldInspectorPlugin;

use crate::ui::{
    connection::ConnectionUiPlugin, in_lobby::InLobbyUiPlugin, in_match::InMatchUiPlugin,
    lobbies_selection::LobbySelectionUiPlugin,
};

pub struct GameUiPlugin;

impl Plugin for GameUiPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            EguiPlugin::default(),
            //WorldInspectorPlugin::new(),
            InMatchUiPlugin,
            InLobbyUiPlugin,
            ConnectionUiPlugin,
            LobbySelectionUiPlugin,
        ));
    }
}
