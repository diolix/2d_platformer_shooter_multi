use shared::CustomSerialisation;

use crate::network::{
    input::{INPUT_SIZE, Input},
    {Step, deserialize_step, serialise_step},
};

#[derive(Debug, PartialEq)]
pub struct Packet {
    pub ack: Step,
    pub step: Step,
    pub inputs: Vec<Input>,
}

// first 4 bytes is ack containing the step of the last received packet or 0 for no received packet,
// then 4 next is step of the most recent input sent in this packet,
// then the rest is inputs, most left is for step specified in packet, then it's for step - 1 etc...
impl CustomSerialisation<Packet> for Packet {
    fn serialise(&self) -> Vec<u8> {
        let mut res = serialise_step(self.ack);
        res.append(&mut serialise_step(self.step));
        let mut inputs: Vec<u8> = self
            .inputs
            .iter()
            .flat_map(|input| input.serialise())
            .collect();
        res.append(&mut inputs);
        res
    }

    fn deserialize(bytes: Vec<u8>) -> (Self, usize) {
        let (ack_bytes, rest) = bytes.split_at(4);
        let ack = deserialize_step(ack_bytes.to_vec());

        // Les 4 octets suivants pour step, puis le reste pour inputs
        let (step_bytes, inputs_bytes) = rest.split_at(4);
        let step = deserialize_step(step_bytes.to_vec());

        // Désérialiser inputs depuis les octets restants.
        // Adapter cette partie à la façon dont Input::deserialize attend les données
        let inputs = inputs_bytes
            .chunks(INPUT_SIZE) // ex : taille d'un input, à définir précisément
            .map(|chunk| Input::deserialize(chunk.to_vec()).0)
            .collect();

        (Packet { step, ack, inputs }, 0)
    }
}

#[test]
fn test_packet_serialization() {
    let packet = Packet {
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
