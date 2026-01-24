use bevy::prelude::*;
use bevy_egui::{EguiContexts, EguiPrimaryContextPass, egui};
use shared::ClientToServerMessage;

use crate::{CurrentLobby, GlobalState, PlayerClient, SelfId, SendMessage};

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
    self_id: Res<SelfId>,
    mut commands: Commands,
    current_lobby: Res<CurrentLobby>,
) {
    match contexts.ctx_mut() {
        Ok(contexts) => {
            egui::Window::new(format!("Lobby - Code: {}", current_lobby.id)).show(contexts, |ui| {
                // Liste de tous les joueurs
                for player in q_player.iter() {
                    // Détermine le label selon le rôle

                    let label = player.pseudo.clone();
                    let color = match player.color {
                        shared::PlayerColor::Blue => egui::Color32::BLUE,
                        shared::PlayerColor::Green => egui::Color32::GREEN,
                        shared::PlayerColor::Red => egui::Color32::RED,
                        shared::PlayerColor::Yellow => egui::Color32::YELLOW,
                    };

                    // Affiche le label et le status de ready
                    ui.horizontal(|ui| {
                        ui.label(label);

                        let (rect, _response) =
                            ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
                        ui.painter().rect_filled(rect, 3.0, color);

                        let ready_text = if player.ready { "ready" } else { "not ready" };
                        ui.label(ready_text);
                    });
                }

                let self_client = q_player
                    .iter()
                    .find(|player_client| player_client.id == **self_id)
                    .unwrap();

                if ui.button("Ready").clicked() {
                    commands.trigger(SendMessage(ClientToServerMessage::UpdateSelfClient {
                        ready: !self_client.ready,
                    }));
                }
            });
        }
        Err(e) => warn!("{:?}", e),
    }
}
