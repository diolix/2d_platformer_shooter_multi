use std::collections::HashMap;

use bevy::{prelude::*, window::PrimaryWindow};
use nalgebra::Vector2;
use shared::{
    ClientId, CustomSerialisation, DatagramPacketClientReceived, DatagramsPacketClientSend, Input,
    ServerToClientMessage, Step,
};

use crate::{
    GlobalState, PlayerClient, ReceivedServerMessage, SelfId, SendMessage,
    game_logic::Player,
    network::{
        input::create_input_for_local_player,
        io_layer::{
            DatagramToSend, ReceivedDatagrams, ReceivedStreams, StreamsToSend, WebTransportPlugin,
        },
    },
    physics::PhysicPosition,
};

pub mod input;
mod io_layer;

pub const PLAYOUT_INPUT_BUFFER_SIZE: usize = 5;

pub struct NetworkPlugin;

impl Plugin for NetworkPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(WebTransportPlugin)
            .init_resource::<LockStepProtocolState>()
            .init_resource::<CurrentStepInputs>()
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
            .add_systems(OnEnter(GlobalState::InMatch), setup_lockstep_state)
            .add_systems(
                Update,
                handle_received_messages.run_if(in_state(ConnectionState::Connected)),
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
            commands.trigger(ReceivedServerMessage(message));
            slice = &slice[bytes_read..];
        }
    });
}

fn on_send_messages(send_message: On<SendMessage>, mut streams_to_send: ResMut<StreamsToSend>) {
    **streams_to_send = send_message.serialise();
}

fn setup_lockstep_state(
    mut lock_step_state: ResMut<LockStepProtocolState>,
    mut current_step_input: ResMut<CurrentStepInputs>,
    q: Query<&PlayerClient>,
    self_id: Res<SelfId>,
) {
    info!("setup lock step state");
    let mut other_clients: HashMap<ClientId, OtherClientState> = HashMap::new();

    for client in q {
        if client.id == **self_id {
            continue;
        }
        info!("create input buffer for client {}", client.id);
        other_clients.insert(client.id, OtherClientState::default());
    }

    *lock_step_state = LockStepProtocolState {
        other_clients,
        ..Default::default()
    };

    info!("set current_step_input_valid to false");
    current_step_input.is_valid = false;
}

#[derive(SystemSet, Hash, PartialEq, Eq, Clone, Debug)]
pub struct NetworkSystemSet;

#[derive(Default, Debug, Resource)]
pub struct CurrentStepInputs {
    pub is_valid: bool,
    pub step_inputs: StepInputs,
}

impl CurrentStepInputs {
    pub fn get_input(&self, client_id: &ClientId) -> &Input {
        if !self.is_valid {
            panic!("try to get for {client_id} input when CurrentStepInputs is not valid");
        }
        info!("inputs {:?}", self.step_inputs);
        self.step_inputs
            .inputs
            .get(&*client_id)
            .expect(&format!("try to get input for unknown client {client_id}"))
    }
}

#[derive(Debug, Default)]
pub struct StepInputs {
    pub step: Step,
    pub inputs: HashMap<ClientId, Input>,
}

#[derive(Debug, Resource)]
struct LockStepProtocolState {
    input_step: Step,
    playout_input_buffer: HashMap<Step, Input>,
    current_step: Step,
    validated_step: Step,
    other_clients: HashMap<ClientId, OtherClientState>,
}

#[derive(Debug, Default)]
struct OtherClientState {
    inputs: HashMap<Step, Input>,
    self_ack: Step,
    other_ack: Step,
}

impl Default for LockStepProtocolState {
    fn default() -> Self {
        Self {
            input_step: Step::default(),
            playout_input_buffer: HashMap::default(),
            current_step: 1,
            validated_step: Step::default(),
            other_clients: HashMap::default(),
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

        let input = create_input_for_local_player(
            &key_input_res,
            &mouse_input_res,
            &cursor_pos,
            &player_pos,
        );
        let input_step = state.input_step;
        state.playout_input_buffer.insert(input_step, input);
    }
}

fn handle_received_packets(
    mut received_packets: ResMut<ReceivedDatagrams>,
    mut state: ResMut<LockStepProtocolState>,
) {
    if received_packets.len() == 0 {
        return;
    }

    let mut packets_deserialized: HashMap<ClientId, Vec<DatagramPacketClientReceived>> =
        HashMap::new();

    for other_client_id in state.other_clients.keys() {
        packets_deserialized.insert(*other_client_id, vec![]);
    }

    for packet_bytes in received_packets.drain(..) {
        let mut slice = packet_bytes.as_slice();
        while !slice.is_empty() {
            let (packet, bytes_read) = DatagramPacketClientReceived::deserialize(slice.to_vec());
            packets_deserialized
                .get_mut(&packet.from_client)
                .unwrap()
                .push(packet);
            slice = &slice[bytes_read..];
        }
    }

    for (other_client_id, mut packets) in packets_deserialized {
        if packets.is_empty() {
            continue;
        }
        packets.sort_by(|a, b| a.step.cmp(&b.step));
        let packet = packets.get(0).unwrap();

        let other_client_state = state.other_clients.get_mut(&other_client_id).unwrap();

        if packet.step > other_client_state.self_ack {
            other_client_state.self_ack = packet.step;
        }

        if packet.ack > other_client_state.other_ack {
            other_client_state.other_ack = packet.ack
        }

        for (index, input) in packet.inputs.iter().enumerate() {
            other_client_state
                .inputs
                .insert(packet.step - (index as u32), input.clone());
        }
    }

    state.validated_step = state
        .other_clients
        .iter()
        .map(|(_, other_client)| other_client.other_ack)
        .min()
        .unwrap();
}

fn handle_next_step(
    mut state: ResMut<LockStepProtocolState>,
    mut current_step_inputs: ResMut<CurrentStepInputs>,
    self_id: Res<SelfId>,
) {
    if state.current_step < state.validated_step
        && state.playout_input_buffer.contains_key(&state.current_step)
        && state.other_clients.iter().all(|(_, other_client_state)| {
            other_client_state.inputs.contains_key(&state.current_step)
        })
    {
        let current_step = state.current_step;

        let mut step_inputs: HashMap<ClientId, Input> = HashMap::new();
        let self_input = state.playout_input_buffer.remove(&current_step).unwrap();
        step_inputs.insert(**self_id, self_input);

        for (client_id, other_client) in state.other_clients.iter_mut() {
            let input = other_client.inputs.remove(&current_step).unwrap();
            step_inputs.insert(*client_id, input);
        }

        info!("set current step input {step_inputs:?}");
        current_step_inputs.step_inputs = StepInputs {
            step: current_step,
            inputs: step_inputs,
        };
        current_step_inputs.is_valid = true;

        state.current_step += 1;
    } else {
        current_step_inputs.is_valid = false;
    }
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

        for (client_id, client_state) in &state.other_clients {
            let packet = DatagramsPacketClientSend {
                to_client: *client_id,
                ack: client_state.self_ack,
                step: *most_recent_input_step,
                inputs: inputs_vec.clone(),
            };
            datagram_to_send.push(packet.serialise());
        }
    }
}
