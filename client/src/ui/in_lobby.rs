use bevy::prelude::*;
use bevy_egui::{EguiContexts, EguiPrimaryContextPass, egui};
use shared::ClientToServerMessage;

use crate::{CurrentLobby, GlobalState, PlayerClient, SendMessage};

pub struct InLobbyUiPlugin;

impl Plugin for InLobbyUiPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            EguiPrimaryContextPass,
            ui.run_if(in_state(GlobalState::InLobby)),
        );
    }
}

fn ui(
    mut contexts: EguiContexts,
    q_player: Query<&PlayerClient>,
    mut commands: Commands,
    current_lobby: Res<CurrentLobby>,
) {
    match contexts.ctx_mut() {
        Ok(contexts) => {
            egui::Window::new("Lobby").show(contexts, |ui| {
                // Liste de tous les joueurs
                for player in q_player.iter() {
                    // Détermine le label selon le rôle
                    let label = player.id.to_string();

                    // Affiche le label et le status de ready
                    ui.horizontal(|ui| {
                        ui.label(label);
                        let ready_text = if player.ready { "ready" } else { "not ready" };
                        ui.label(ready_text);
                    });
                }

                if ui.button("Ready").clicked() {
                    commands.trigger(SendMessage(ClientToServerMessage::Ready {
                        lobby_id: current_lobby.id,
                    }));
                }
            });
        }
        Err(e) => warn!("{:?}", e),
    }
}
