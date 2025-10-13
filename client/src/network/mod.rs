use std::collections::HashMap;

use bevy::{ecs::system::SystemId, prelude::*, window::PrimaryWindow};
use nalgebra::Vector2;
use shared::{CustomSerialisation, GAME_START_MSG, REMATCH_AGREE_MSG, REMATCH_VALIDATED_MSG};

use crate::{
    GlobalState, SelfRole,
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
            .init_resource::<ServerMessageSystems>()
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
            );

        app.add_systems(Update, (handle_messages,));
    }
}

#[derive(Debug, Resource, Deref)]
struct ServerMessageSystems(HashMap<u8, SystemId>);

impl FromWorld for ServerMessageSystems {
    fn from_world(world: &mut World) -> Self {
        let mut hash_map = HashMap::<u8, SystemId>::new();
        hash_map.insert(GAME_START_MSG, world.register_system(handle_start_match));
        hash_map.insert(
            REMATCH_VALIDATED_MSG,
            world.register_system(handle_rematch_start),
        );
        Self(hash_map)
    }
}

fn handle_messages(
    mut streams_received: ResMut<ReceivedStreams>,
    message_system: Res<ServerMessageSystems>,
    mut commands: Commands,
) {
    streams_received.drain(..).for_each(|bytes| {
        for byte in bytes {
            let system_id = message_system.get(&byte).unwrap();
            commands.run_system(*system_id);
        }
    });
}

fn handle_start_match(mut game_next_state: ResMut<NextState<GlobalState>>) {
    game_next_state.set(GlobalState::InMatch);
}

fn handle_rematch_start(
    mut game_next_state: ResMut<NextState<GlobalState>>,
    mut lock_step_state: ResMut<LockStepProtocolState>,
) {
    game_next_state.set(GlobalState::InMatch);
    *lock_step_state = LockStepProtocolState::default();
}

#[derive(Event)]
pub struct FinishedMatch;

fn on_finished_match(_: On<FinishedMatch>, mut game_state: ResMut<NextState<GlobalState>>) {
    game_state.set(GlobalState::InLobby);
}

#[derive(Event)]
pub struct AgreeRematch;

fn on_rematch(_: On<AgreeRematch>, mut streams_to_send: ResMut<StreamsToSend>) {
    streams_to_send.push(REMATCH_AGREE_MSG);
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
    self_role: Res<SelfRole>,
    q_player: Query<(&PhysicPosition, &Player)>,
    q_cam: Single<(&Camera, &GlobalTransform)>,
    q_window: Single<&Window, With<PrimaryWindow>>,
) {
    if state.playout_input_buffer.len() < PLAYOUT_INPUT_BUFFER_SIZE {
        state.input_step += 1;

        let mut player_pos = Vector2::new(0., 0.);
        for (pos, player) in q_player {
            if player.role == **self_role {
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
