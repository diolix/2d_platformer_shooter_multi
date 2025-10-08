use bevy::{platform::collections::HashMap, prelude::*};
use shared::CustomSerialisation;

use crate::network::{Packet, Step, input::Input, io_layer::ReceivedDatagrams};

#[derive(Resource, Deref, DerefMut, Default)]
pub struct OtherInputsHistory(pub HashMap<Step, Input>);

#[derive(Resource, Deref, DerefMut, Default)]
pub struct MostRecentPacketReceived(pub Option<Packet>);

pub fn handle_packet_received(
    mut received_packets: ResMut<ReceivedDatagrams>,
    mut most_recent_inputs: ResMut<MostRecentPacketReceived>,
) {
    let mut packets_deserialized: Vec<Packet> = vec![];
    for packet_bytes in received_packets.drain(..) {
        info!("raw packets received {packet_bytes:?}");
        packets_deserialized.push(Packet::deserialize(packet_bytes));
    }

    packets_deserialized.sort_by(|a, b| a.step.cmp(&b.step));

    if !packets_deserialized.is_empty() {
        let packet = packets_deserialized.remove(0);
        info!("packet received for step {:?}", packet.step);
        info!("packet ack {:?}", packet.ack);
        **most_recent_inputs = Some(packet);
    } else {
        **most_recent_inputs = None;
    }
}
