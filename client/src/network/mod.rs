use bevy::prelude::*;
use shared::{CustomSerialisation, NetworkMessageType};

use crate::network::{
    input::{CurrentInputStep, INPUT_SIZE, Input, SelfPlayoutInputBuffer, feed_playout_buffer},
    io_layer::{ConnectionState, WebTransportPlugin},
    packet_reception::{MostRecentPacketReceived, OtherInputsHistory, handle_packet_received},
    packet_sending::send_packet,
};

mod config;
pub mod input;
mod io_layer;
mod packet_reception;
mod packet_sending;

pub struct NetworkPlugin;
impl Plugin for NetworkPlugin {
    fn build(&self, app: &mut App) {
        // init simulation ressources
        app.add_plugins(WebTransportPlugin);
        app.init_state::<GameState>();
        app.init_resource::<CurrentStep>()
            .init_resource::<LastValidatedStep>()
            .init_resource::<Simulation>()
            .add_event::<NextStepEvent>();

        app.init_resource::<MostRecentPacketReceived>()
            .init_resource::<OtherInputsHistory>();

        // init input ressources
        app.init_resource::<CurrentInputStep>()
            .init_resource::<SelfPlayoutInputBuffer>();

        app.add_systems(
            FixedUpdate,
            (
                feed_playout_buffer,
                handle_packet_received,
                handle_simulation,
                send_packet,
            )
                .in_set(NetworkSystemSet)
                .chain()
                .run_if(in_state(ConnectionState::ConnectionStarted)),
        );
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, States, Default)]
pub enum GameState {
    #[default]
    Waiting,
    InGame,
}

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct NetworkSystemSet;

#[derive(Event)]
pub struct NextStepEvent {
    pub step: Step,
    pub self_input: Input,
    pub other_input: Input,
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

#[derive(Resource, Deref, DerefMut)]
struct CurrentStep(pub Step);

impl Default for CurrentStep {
    fn default() -> Self {
        Self(1)
    }
}

#[derive(Resource, Deref, DerefMut, Default)]
struct LastValidatedStep(pub Step);

#[derive(Debug, Resource, Default, Deref, DerefMut)]
struct Simulation(Vec<(Step, Input, Input)>);

#[derive(Debug, PartialEq, Eq)]
pub enum Ack {
    None,
    Some(Step),
}

impl CustomSerialisation<Ack> for Ack {
    fn serialise(&self) -> Vec<u8> {
        match self {
            Ack::None => (0 as u32).to_be_bytes().to_vec(),
            Ack::Some(step) => step.to_be_bytes().to_vec(),
        }
    }

    fn deserialize(val: Vec<u8>) -> Self {
        let arr: [u8; 4] = val
            .as_slice()
            .try_into()
            .expect("slice with incorrect length");
        let val_u32 = u32::from_be_bytes(arr);
        if val_u32 == 0 {
            Self::None
        } else {
            Self::Some(val_u32)
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Packet {
    pub message_type: NetworkMessageType,
    pub ack: Ack,
    pub step: Step,
    pub inputs: Vec<Input>,
}

// first 4 bytes is ack containing the step of the last received packet or 0 for no received packet,
// then 4 next is step of the most recent input sent in this packet,
// then the rest is inputs, most left is for step specified in packet, then it's for step - 1 etc...
impl CustomSerialisation<Packet> for Packet {
    fn serialise(&self) -> Vec<u8> {
        let mut res = self.message_type.serialise();
        res.append(&mut self.ack.serialise());
        res.append(&mut serialise_step(self.step));
        let mut inputs: Vec<u8> = self
            .inputs
            .iter()
            .flat_map(|input| input.serialise())
            .collect();
        res.append(&mut inputs);
        res
    }

    fn deserialize(bytes: Vec<u8>) -> Packet {
        //assert!(bytes.len() >= 9, "Packet data too short");

        let (message_type_bytes, rest) = bytes.split_at(1);
        let message_type = NetworkMessageType::deserialize(message_type_bytes.to_vec());

        if message_type == NetworkMessageType::GameStart {
            return Packet {
                message_type,
                ack: Ack::None,
                inputs: vec![],
                step: 0,
            };
        }

        let (ack_bytes, rest) = rest.split_at(4);
        let ack = Ack::deserialize(ack_bytes.to_vec());

        // Les 4 octets suivants pour step, puis le reste pour inputs
        let (step_bytes, inputs_bytes) = rest.split_at(4);
        let step = deserialize_step(step_bytes.to_vec());

        // Désérialiser inputs depuis les octets restants.
        // Adapter cette partie à la façon dont Input::deserialize attend les données
        let inputs = inputs_bytes
            .chunks(INPUT_SIZE) // ex : taille d'un input, à définir précisément
            .map(|chunk| Input::deserialize(chunk.to_vec()))
            .collect();

        Packet {
            message_type: NetworkMessageType::Input,
            step,
            ack,
            inputs,
        }
    }
}

fn handle_simulation(
    mut commands: Commands,
    mut current_step: ResMut<CurrentStep>,
    mut last_validated_step: ResMut<LastValidatedStep>,
    most_recent_packet: Res<MostRecentPacketReceived>,
    mut other_input_history: ResMut<OtherInputsHistory>,
    mut playout_buffer: ResMut<SelfPlayoutInputBuffer>,
    //mut simulation: ResMut<Simulation>,
) {
    if let Some(packet) = &**most_recent_packet {
        if let Ack::Some(ack_step) = packet.ack {
            if ack_step > **last_validated_step {
                **last_validated_step = ack_step;
            }
        }

        for (index, input) in packet.inputs.iter().enumerate() {
            other_input_history.insert(packet.step - (index as u32), input.clone());
        }
    }

    if **current_step >= **last_validated_step
        || !playout_buffer.contains_key(&**current_step)
        || !other_input_history.contains_key(&**current_step)
    {
        return;
    }

    let self_input = playout_buffer.remove(&**current_step).unwrap();
    let other_input = other_input_history.remove(&**current_step).unwrap();
    commands.trigger(NextStepEvent {
        step: **current_step,
        self_input,
        other_input,
    });

    **current_step += 1;
}

#[test]
fn test() {
    let packet = Packet {
        message_type: NetworkMessageType::Input,
        ack: Ack::None,
        step: 4,
        inputs: vec![
            Input::new(true, true, true, true),
            Input::new(false, false, false, false),
        ],
    };

    let serialized_packet = packet.serialise();
    let deserialized_packet = Packet::deserialize(serialized_packet);

    assert_eq!(packet, deserialized_packet);
}
