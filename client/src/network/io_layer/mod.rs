#[cfg(target_family = "wasm")]
mod wasm_web_transport;

#[cfg(not(target_family = "wasm"))]
use crate::network::io_layer::native_web_transport::NativeWebtransportPlugin;
#[cfg(target_family = "wasm")]
use crate::network::io_layer::wasm_web_transport::WasmWebtransportPlugin;

#[cfg(not(target_family = "wasm"))]
mod native_web_transport;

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
            .init_resource::<DatagramsToSend>()
            .init_resource::<ReceivedDatagrams>()
            .init_resource::<ReceivedStreams>()
            .init_resource::<StreamsToSend>();

        #[cfg(target_family = "wasm")]
        app.add_plugins(WasmWebtransportPlugin);

        #[cfg(not(target_family = "wasm"))]
        app.add_plugins(NativeWebtransportPlugin);
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, States, Default)]
pub enum ConnectionState {
    ConnectionStarted,
    #[default]
    NotConnected,
}

#[derive(Debug, Default, Resource, Clone, Deref, DerefMut)]
pub struct DatagramsToSend(pub Vec<Vec<u8>>);

#[derive(Debug, Default, Resource, Clone, Deref, DerefMut)]
pub struct ReceivedDatagrams(pub Vec<Vec<u8>>);

#[derive(Debug, Default, Resource, Clone, Deref, DerefMut)]
pub struct StreamsToSend(pub Vec<Vec<u8>>);

#[derive(Debug, Default, Resource, Clone, Deref, DerefMut)]
pub struct ReceivedStreams(pub Vec<Vec<u8>>);
