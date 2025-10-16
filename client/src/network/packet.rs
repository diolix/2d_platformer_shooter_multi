use bincode::{Decode, Encode, config};
use shared::{ClientId, CustomSerialisation};

use crate::network::{Step, input::Input};

#[derive(Debug, PartialEq, Encode, Decode)]
pub struct Packet {
    pub client_id: ClientId,
    pub ack: Step,
    pub step: Step,
    pub inputs: Vec<Input>,
}

// first 4 bytes is ack containing the step of the last received packet or 0 for no received packet,
// then 4 next is step of the most recent input sent in this packet,
// then the rest is inputs, most left is for step specified in packet, then it's for step - 1 etc...
impl CustomSerialisation<Packet> for Packet {
    fn serialise(&self) -> Vec<u8> {
        bincode::encode_to_vec(self, config::standard()).unwrap()
    }

    fn deserialize(bytes: Vec<u8>) -> (Self, usize) {
        bincode::decode_from_slice(&bytes, config::standard()).unwrap()
    }
}

#[test]
fn test_packet_serialization() {
    let packet = Packet {
        client_id: 4,
        step: 28,
        ack: 13,
        inputs: vec![
            Input {
                left: false,
                right: true,
                jump: false,
                shoot: true,
                gun_rotation: 21.342,
            },
            Input {
                left: true,
                right: false,
                jump: true,
                shoot: false,
                gun_rotation: 111.3,
            },
        ],
    };

    let serialized = packet.serialise();
    assert_eq!(packet, Packet::deserialize(serialized).0);
}
