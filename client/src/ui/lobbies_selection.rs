use bevy::prelude::*;
use bevy_egui::{EguiContexts, EguiPrimaryContextPass, egui};
use shared::ClientToServerMessage;

use crate::{GlobalState, SendMessage};
pub struct LobbySelectionUiPlugin;

impl Plugin for LobbySelectionUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<UiState>().add_systems(
            EguiPrimaryContextPass,
            ui.run_if(in_state(GlobalState::LobbySelection)),
        );
    }
}

#[derive(Debug, Resource, Default)]
struct UiState {
    lobby_id: String,
    pseudo: String,
}

fn ui(mut contexts: EguiContexts, mut commands: Commands, mut ui_state: ResMut<UiState>) {
    match contexts.ctx_mut() {
        Ok(contexts) => {
            egui::Window::new("Connection").show(contexts, |ui| {
                ui.label("Pseudo");
                ui.text_edit_singleline(&mut ui_state.pseudo);

                if ui.button("Create Lobby").clicked() {
                    commands.trigger(SendMessage(ClientToServerMessage::CreateLobby {
                        owner_pseudo: ui_state.pseudo.clone(),
                    }));
                }

                ui.label("Entrer lobby id");
                ui.text_edit_singleline(&mut ui_state.lobby_id);

                if ui.button("Join Lobby").clicked() {
                    let lobby_id = ui_state.lobby_id.parse::<u8>().unwrap();
                    commands.trigger(SendMessage(ClientToServerMessage::JoinLobby {
                        lobby_id,
                        pseudo: ui_state.pseudo.clone(),
                    }));
                }
            });
        }
        Err(e) => warn!("{:?}", e),
    }
}
