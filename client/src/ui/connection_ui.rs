use bevy::prelude::*;
use bevy_egui::{EguiContexts, EguiPlugin, EguiPrimaryContextPass, egui};
use bevy_inspector_egui::quick::WorldInspectorPlugin;

use crate::{PlayerRole, SelfRole, StartConnection, TestGamePlay};

pub struct ConnectionUiPlugin;

impl Plugin for ConnectionUiPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((EguiPlugin::default(), WorldInspectorPlugin::new()))
            .insert_resource(ConnectionUiState {
                cert_digest: "".to_string(),
                player_role: PlayerRole::Left,
                url: "https://[::1]:4433".to_string(),
            })
            .add_systems(EguiPrimaryContextPass, connection_ui);
    }
}

#[derive(Resource)]
struct ConnectionUiState {
    player_role: PlayerRole,
    cert_digest: String,
    url: String,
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

                // Choix entre Left et Right
                egui::ComboBox::from_label("Role")
                    .selected_text(format!("{:?}", connection_state.player_role))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut connection_state.player_role,
                            PlayerRole::Left,
                            "Gauche",
                        );
                        ui.selectable_value(
                            &mut connection_state.player_role,
                            PlayerRole::Right,
                            "Droite",
                        );
                    });

                ui.label("Entrer url :");
                ui.text_edit_singleline(&mut connection_state.url);
                ui.label("Entrer le certificiat digest :");
                ui.text_edit_singleline(&mut connection_state.cert_digest);

                if ui.button("Start").clicked() {
                    let cert_digest = match parse_vec_u8(&connection_state.cert_digest) {
                        Some(bytes) => bytes,
                        None => vec![],
                    };

                    commands.trigger(StartConnection {
                        cert_digest,
                        ip_adress: connection_state.url.clone(),
                    });
                    commands.insert_resource(SelfRole(connection_state.player_role.clone()));
                }
                if ui.button("Test gameplay").clicked() {
                    commands.insert_resource(SelfRole(connection_state.player_role.clone()));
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
