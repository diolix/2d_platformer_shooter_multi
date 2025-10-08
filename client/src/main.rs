use bevy::prelude::*;
use bevy_egui::{EguiContexts, EguiPlugin, EguiPrimaryContextPass, egui};

use crate::network::NetworkPlugin;

mod network;

fn main() {
    App::new()
        .add_plugins((DefaultPlugins, EguiPlugin::default(), NetworkPlugin))
        .insert_resource(ConnectionUiState {
            cert_digest: "".to_string(),
            player_role: PlayerRole::Left,
        })
        .add_systems(Startup, startup)
        .add_systems(EguiPrimaryContextPass, connection_ui)
        .run();
}

#[derive(Debug, PartialEq, Eq, Clone)]
enum PlayerRole {
    Left,
    Right,
}

#[derive(Debug, Event)]
pub struct StartConnection {
    pub player_role: PlayerRole,
    pub cert_digest: Vec<u8>,
}

#[derive(Resource)]
struct ConnectionUiState {
    player_role: PlayerRole,
    cert_digest: String,
}

fn startup(mut commands: Commands) {
    info!("spawn camera");
    commands.spawn(Camera2d);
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

                ui.label("Entrer le certificiat digest :");
                ui.text_edit_singleline(&mut connection_state.cert_digest);

                if ui.button("Start").clicked() {
                    let cert_digest_string = connection_state.cert_digest.clone();

                    commands.trigger(StartConnection {
                        cert_digest: parse_vec_u8(&cert_digest_string).unwrap(),
                        player_role: connection_state.player_role.clone(),
                    });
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
