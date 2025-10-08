//#[cfg(target_family = "wasm")]
mod wasm_web_transport;

//#[cfg(target_family = "wasm")]
use crate::network::io_layer::wasm_web_transport::WasmWebtransportPlugin;

use bevy::{
    app::Plugin,
    ecs::resource::Resource,
    prelude::{Deref, DerefMut},
    state::{app::AppExtStates, state::States},
};

pub struct WebTransportPlugin;

impl Plugin for WebTransportPlugin {
    fn build(&self, app: &mut bevy::app::App) {
        app.init_state::<ConnectionState>()
            .init_resource::<PacketsToSend>()
            .init_resource::<ReceivedPackets>();
        //#[cfg(target_family = "wasm")]
        app.add_plugins(WasmWebtransportPlugin);
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, States, Default)]
pub enum ConnectionState {
    ConnectionStarted,
    #[default]
    NotConnected,
}

#[derive(Debug, Default, Resource, Clone, Deref, DerefMut)]
pub struct PacketsToSend(pub Vec<Vec<u8>>);

#[derive(Debug, Default, Resource, Clone, Deref, DerefMut)]
pub struct ReceivedPackets(pub Vec<Vec<u8>>);
