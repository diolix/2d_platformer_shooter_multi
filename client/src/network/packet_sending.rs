use bevy::prelude::*;
use shared::{CustomSerialisation, NetworkMessageType};

use crate::network::{
    Ack, Packet,
    input::{Input, SelfPlayoutInputBuffer},
    io_layer::PacketsToSend,
    packet_reception::MostRecentPacketReceived,
};

pub fn send_packet(
    mut packets_to_send: ResMut<PacketsToSend>,
    playout_buffer: Res<SelfPlayoutInputBuffer>,
    packet_received: Res<MostRecentPacketReceived>,
) {
    if playout_buffer.len() == 0 {
        return;
    }

    let mut inputs_vec: Vec<(&u32, &Input)> = playout_buffer.iter().collect();
    inputs_vec.sort_by(|(a_step, _), (b_step, _)| b_step.cmp(a_step));
    let most_recent_input_step = inputs_vec.get(0).unwrap().0;

    let inputs_vec: Vec<Input> = inputs_vec
        .iter()
        .map(|(_, input)| (*input).clone())
        .collect();

    let ack = if let Some(packet) = &**packet_received {
        Ack::Some(packet.step)
    } else {
        Ack::None
    };

    let packet_to_send = Packet {
        message_type: NetworkMessageType::Input,
        ack,
        step: *most_recent_input_step,
        inputs: inputs_vec,
    };

    info!("push data to packets to send");
    packets_to_send.push(packet_to_send.serialise());
}
