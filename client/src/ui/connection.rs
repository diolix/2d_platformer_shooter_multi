use bevy::prelude::*;
use bevy_egui::{EguiContexts, EguiPrimaryContextPass, egui};

use crate::{DOMAIN_NAME, GlobalState, StartConnection, TestGamePlay};

pub struct ConnectionUiPlugin;

impl Plugin for ConnectionUiPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            EguiPrimaryContextPass,
            connection_ui.run_if(in_state(GlobalState::NotConnected)),
        );
    }
}

pub struct UiState {
    pub ip: String,
    pub secure_connection: bool,
    pub port: u16,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            ip: DOMAIN_NAME.into(),
            secure_connection: true,
            port: 4433,
        }
    }
}

fn connection_ui(mut contexts: EguiContexts, mut commands: Commands, mut state: Local<UiState>) {
    match contexts.ctx_mut() {
        Ok(contexts) => {
            egui::Window::new("Connection").show(contexts, |ui| {
                ui.label("ip adresse or domaine");
                ui.text_edit_singleline(&mut state.ip);

                ui.horizontal(|ui| {
                    ui.label("port");
                    ui.add(egui::DragValue::new(&mut state.port).clamp_range(1..=65535));
                });

                ui.checkbox(&mut state.secure_connection, "secure connection");

                if ui.button("Connect").clicked() {
                    commands.trigger(StartConnection {
                        ip: state.ip.clone(),
                        port: state.port,
                        secure_connection: state.secure_connection,
                    });
                }

                if ui.button("Test local gameplay").clicked() {
                    commands.trigger(TestGamePlay);
                }
            });
        }
        Err(e) => warn!("{:?}", e),
    }
}
