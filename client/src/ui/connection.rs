use bevy::prelude::*;
use bevy_egui::{EguiContexts, EguiPrimaryContextPass, egui};

use crate::{GlobalState, StartConnection, TestGamePlay};

pub struct ConnectionUiPlugin;

impl Plugin for ConnectionUiPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(ConnectionUiState {
            cert_digest: "".to_string(),
            ip: "[::1]".to_string(),
        })
        .add_systems(
            EguiPrimaryContextPass,
            connection_ui.run_if(in_state(GlobalState::NotConnected)),
        );
    }
}

#[derive(Resource)]
struct ConnectionUiState {
    cert_digest: String,
    ip: String,
}

fn connection_ui(
    mut contexts: EguiContexts,
    mut connection_state: ResMut<ConnectionUiState>,
    mut commands: Commands,
) {
    match contexts.ctx_mut() {
        Ok(contexts) => {
            egui::Window::new("Connection").show(contexts, |ui| {
                ui.label("Sélectionnez votre rôle :");

                ui.label("Entrer url :");
                ui.text_edit_singleline(&mut connection_state.ip);
                ui.label("Entrer le certificiat digest :");
                ui.text_edit_singleline(&mut connection_state.cert_digest);

                if ui.button("Start").clicked() {
                    let cert_digest = match parse_vec_u8(&connection_state.cert_digest) {
                        Some(bytes) => bytes,
                        None => vec![],
                    };

                    commands.trigger(StartConnection {
                        cert_digest,
                        ip_adress: connection_state.ip.clone(),
                    });
                }
                if ui.button("Test gameplay").clicked() {
                    commands.trigger(TestGamePlay);
                }
            });
        }
        Err(e) => warn!("{:?}", e),
    }
}

fn parse_vec_u8(input: &str) -> Option<Vec<u8>> {
    let trimmed = input.trim_matches(|c| c == '[' || c == ']');
    let result = trimmed
        .split(',')
        .map(|s| s.trim().parse::<u8>())
        .collect::<Result<Vec<u8>, _>>();
    result.ok()
}
