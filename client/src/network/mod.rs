use std::collections::HashMap;

use bevy::{prelude::*, window::PrimaryWindow};
use nalgebra::Vector2;
use shared::{CustomSerialisation, ServerToClientMessage};

use crate::{
    GlobalState, ReceivedServerMessage, SelfId, SendMessage,
    gameplay::Player,
    network::{
        input::Input,
        io_layer::{
            DatagramToSend, ReceivedDatagrams, ReceivedStreams, StreamsToSend, WebTransportPlugin,
        },
        packet::Packet,
    },
    physics::PhysicPosition,
};

pub mod input;
mod io_layer;
mod packet;

pub const PLAYOUT_INPUT_BUFFER_SIZE: usize = 5;

pub struct NetworkPlugin;

impl Plugin for NetworkPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(WebTransportPlugin)
            .init_resource::<LockStepProtocolState>()
            .init_state::<ConnectionState>()
            .add_systems(
                FixedPreUpdate,
                (
                    feed_playout_input_buffer,
                    handle_received_packets,
                    handle_next_step,
                    send_packets,
                )
                    .in_set(NetworkSystemSet)
                    .run_if(in_state(GlobalState::InMatch)),
            )
            .add_systems(Update, handle_received_messages)
            .add_systems(
                OnEnter(ConnectionState::Connected),
                |mut next_global_state: ResMut<NextState<GlobalState>>| {
                    next_global_state.set(GlobalState::LobbySelection)
                },
            )
            .add_observer(on_send_messages);
    }
}

#[derive(Debug, States, Hash, Clone, Copy, PartialEq, Eq, Default)]
pub enum ConnectionState {
    #[default]
    NotConnected,
    Connected,
}

fn handle_received_messages(mut streams_received: ResMut<ReceivedStreams>, mut commands: Commands) {
    streams_received.drain(..).for_each(|bytes| {
        let mut slice = bytes.as_slice();
        while !slice.is_empty() {
            let (message, bytes_read) = ServerToClientMessage::deserialize(slice.to_vec());
            info!("{message:?}");
            info!("trigger received server message");
            commands.trigger(ReceivedServerMessage(message));
            slice = &slice[bytes_read..];
        }
    });
}

fn on_send_messages(send_message: On<SendMessage>, mut streams_to_send: ResMut<StreamsToSend>) {
    **streams_to_send = send_message.serialise();
}

fn handle_rematch_start(
    mut game_next_state: ResMut<NextState<GlobalState>>,
    mut lock_step_state: ResMut<LockStepProtocolState>,
) {
    game_next_state.set(GlobalState::InMatch);
    *lock_step_state = LockStepProtocolState::default();
}

#[derive(SystemSet, Hash, PartialEq, Eq, Clone, Debug)]
pub struct NetworkSystemSet;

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
struct LockStepProtocolState {
    input_step: Step,
    playout_input_buffer: HashMap<Step, Input>,
    other_inputs: HashMap<Step, Input>,
    current_step: Step,
    self_ack: Step,
    other_ack: Step,
}

impl Default for LockStepProtocolState {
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
    key_input_res: Res<ButtonInput<KeyCode>>,
    mouse_input_res: Res<ButtonInput<MouseButton>>,
    mut state: ResMut<LockStepProtocolState>,
    self_id: Res<SelfId>,
    q_player: Query<(&PhysicPosition, &Player)>,
    q_cam: Single<(&Camera, &GlobalTransform)>,
    q_window: Single<&Window, With<PrimaryWindow>>,
) {
    if state.playout_input_buffer.len() < PLAYOUT_INPUT_BUFFER_SIZE {
        state.input_step += 1;

        let mut player_pos = Vector2::new(0., 0.);
        for (pos, player) in q_player {
            if player.id == **self_id {
                player_pos = **pos;
                break;
            }
        }

        let cursor_pos = match q_window.cursor_position() {
            Some(cursor_viewport) => {
                let (cam, cam_t) = q_cam.into_inner();
                let cursor_pos = cam.viewport_to_world_2d(cam_t, cursor_viewport).unwrap();
                Vector2::from(cursor_pos)
            }
            None => Vector2::new(0., 0.),
        };

        let input = Input::new(&key_input_res, &mouse_input_res, &cursor_pos, &player_pos);
        let input_step = state.input_step;
        state.playout_input_buffer.insert(input_step, input);
    }
}

fn handle_received_packets(
    mut received_packets: ResMut<ReceivedDatagrams>,
    mut state: ResMut<LockStepProtocolState>,
) {
    if received_packets.len() > 0 {
        let mut packets_deserialized: Vec<Packet> = vec![];
        for packet_bytes in received_packets.drain(..) {
            packets_deserialized.push(Packet::deserialize(packet_bytes).0);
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

fn handle_next_step(mut state: ResMut<LockStepProtocolState>, mut commands: Commands) {
    while state.current_step < state.other_ack
        && state.playout_input_buffer.contains_key(&state.current_step)
        && state.other_inputs.contains_key(&state.current_step)
    {
        let current_state = state.current_step;
        let self_input = state.playout_input_buffer.remove(&current_state).unwrap();
        let other_input = state.other_inputs.remove(&current_state).unwrap();
        commands.trigger(NextStepEvent {
            step: current_state,
            self_input,
            other_input,
        });

        state.current_step += 1;
    }
    // if current_step < state.other_ack
    //     && state.playout_input_buffer.contains_key(&current_step)
    //     && state.other_inputs.contains_key(&current_step)
    // {
    //     let self_input = state.playout_input_buffer.remove(&current_step).unwrap();
    //     let other_input = state.other_inputs.remove(&current_step).unwrap();
    //     commands.trigger(NextStepEvent {
    //         step: current_step,
    //         self_input,
    //         other_input,
    //     });

    //     state.current_step += 1;
    // } else {
    //     //info!("skip frame");
    // }
}

fn send_packets(
    mut datagram_to_send: ResMut<DatagramToSend>,
    state: ResMut<LockStepProtocolState>,
) {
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
