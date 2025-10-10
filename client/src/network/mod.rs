use std::collections::HashMap;

use bevy::prelude::*;
use shared::{CustomSerialisation, GAME_START_MSG};

use crate::network::{
    input::Input,
    io_layer::{DatagramToSend, ReceivedDatagrams, ReceivedStreams, WebTransportPlugin},
    packet::Packet,
};

pub mod input;
mod io_layer;
mod packet;

pub const PLAYOUT_INPUT_BUFFER_SIZE: usize = 5;

pub struct NetworkPlugin;

impl Plugin for NetworkPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(WebTransportPlugin)
            .init_state::<GameState>()
            .init_resource::<ProtocolState>()
            .add_systems(
                FixedPreUpdate,
                (
                    feed_playout_input_buffer,
                    handle_received_packets,
                    handle_next_step,
                    send_packets,
                )
                    .in_set(NetworkSystemSet)
                    .run_if(in_state(GameState::InGame)),
            );

        app.add_systems(
            Update,
            handle_start_game.run_if(in_state(GameState::Waiting)),
        );
    }
}

fn handle_start_game(
    mut streams_received: ResMut<ReceivedStreams>,
    mut game_next_state: ResMut<NextState<GameState>>,
) {
    streams_received.drain(..).for_each(|bytes| {
        if bytes.iter().any(|byte| *byte == GAME_START_MSG) {
            info!("start game");
            game_next_state.set(GameState::InGame);
        }
    });
}

#[derive(SystemSet, Hash, PartialEq, Eq, Clone, Debug)]
pub struct NetworkSystemSet;

#[derive(Debug, Clone, PartialEq, Eq, Hash, States, Default)]
pub enum GameState {
    #[default]
    Waiting,
    InGame,
}

pub type Step = u32;
pub fn serialise_step(val: Step) -> Vec<u8> {
    val.to_be_bytes().to_vec()
}
pub fn deserialize_step(bytes: Vec<u8>) -> Step {
    let arr: [u8; 4] = bytes
        .as_slice()
        .try_into()
        .expect("slice with incorrect length");
    u32::from_be_bytes(arr)
}

#[derive(Event)]
pub struct NextStepEvent {
    pub step: Step,
    pub self_input: Input,
    pub other_input: Input,
}

#[derive(Debug, Resource)]
struct ProtocolState {
    input_step: Step,
    playout_input_buffer: HashMap<Step, Input>,
    other_inputs: HashMap<Step, Input>,
    current_step: Step,
    self_ack: Step,
    other_ack: Step,
}

impl Default for ProtocolState {
    fn default() -> Self {
        Self {
            input_step: Default::default(),
            playout_input_buffer: Default::default(),
            other_inputs: Default::default(),
            current_step: 1,
            self_ack: Default::default(),
            other_ack: Default::default(),
        }
    }
}

fn feed_playout_input_buffer(
    input_res: Res<ButtonInput<KeyCode>>,
    mut state: ResMut<ProtocolState>,
) {
    if state.playout_input_buffer.len() < PLAYOUT_INPUT_BUFFER_SIZE {
        state.input_step += 1;
        let input = Input::from_button_input(&input_res);
        let input_step = state.input_step;
        state.playout_input_buffer.insert(input_step, input);
    }
}

fn handle_received_packets(
    mut received_packets: ResMut<ReceivedDatagrams>,
    mut state: ResMut<ProtocolState>,
) {
    if received_packets.len() > 0 {
        let mut packets_deserialized: Vec<Packet> = vec![];
        for packet_bytes in received_packets.drain(..) {
            packets_deserialized.push(Packet::deserialize(packet_bytes));
        }

        packets_deserialized.sort_by(|a, b| a.step.cmp(&b.step));
        let packet = packets_deserialized.get(0).unwrap();

        if packet.step > state.self_ack {
            state.self_ack = packet.step;
        }

        if packet.ack > state.other_ack {
            state.other_ack = packet.ack
        }

        for (index, input) in packet.inputs.iter().enumerate() {
            state
                .other_inputs
                .insert(packet.step - (index as u32), input.clone());
        }
    }
}

fn handle_next_step(mut state: ResMut<ProtocolState>, mut commands: Commands) {
    let current_step = state.current_step;
    if current_step < state.other_ack
        && state.playout_input_buffer.contains_key(&current_step)
        && state.other_inputs.contains_key(&current_step)
    {
        let self_input = state.playout_input_buffer.remove(&current_step).unwrap();
        let other_input = state.other_inputs.remove(&current_step).unwrap();
        commands.trigger(NextStepEvent {
            step: current_step,
            self_input,
            other_input,
        });

        state.current_step += 1;
    } else {
        //info!("skip frame");
    }
}

fn send_packets(mut datagram_to_send: ResMut<DatagramToSend>, state: ResMut<ProtocolState>) {
    if !state.playout_input_buffer.is_empty() {
        let mut inputs_vec: Vec<(&u32, &Input)> = state.playout_input_buffer.iter().collect();
        inputs_vec.sort_by(|(a_step, _), (b_step, _)| b_step.cmp(a_step));
        let most_recent_input_step = inputs_vec.get(0).unwrap().0;

        let inputs_vec: Vec<Input> = inputs_vec
            .iter()
            .map(|(_, input)| (*input).clone())
            .collect();

        let packet_to_send = Packet {
            ack: state.self_ack,
            step: *most_recent_input_step,
            inputs: inputs_vec,
        };

        **datagram_to_send = packet_to_send.serialise();
    }
}
