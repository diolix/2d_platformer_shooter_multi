use bincode::{Decode, Encode, config, decode_from_slice};

use crate::lobby::Participant;

pub type ClientId = u8;
pub type LobbyId = u8;

pub mod lobby;

#[derive(Debug, PartialEq, Encode, Decode, Clone)]
pub enum ServerToClientMessage {
    Connected { client_id: ClientId },
    GameStart,
    LobbyJoined { lobby_id: LobbyId, owner: ClientId },
    UpdateLobby { participants: Vec<Participant> },
    RematchValidated,
}

impl CustomSerialisation<Self> for ServerToClientMessage {
    fn serialise(&self) -> Vec<u8> {
        bincode::encode_to_vec(self.clone(), config::standard()).unwrap()
    }

    fn deserialize(val: Vec<u8>) -> (Self, usize) {
        decode_from_slice(&val, config::standard()).unwrap()
    }
}

#[derive(Debug, PartialEq, Encode, Decode, Clone)]
pub enum ClientToServerMessage {
    Ready { lobby_id: LobbyId },
    CreateLobby,
    JoinLobby { lobby_id: LobbyId },
}

impl CustomSerialisation<Self> for ClientToServerMessage {
    fn serialise(&self) -> Vec<u8> {
        bincode::encode_to_vec(self.clone(), config::standard()).unwrap()
    }

    fn deserialize(val: Vec<u8>) -> (Self, usize) {
        decode_from_slice(&val, config::standard()).unwrap()
    }
}

pub enum Colors {
    Red,
    Blue,
    Green,
    Yellow,
}

pub trait CustomSerialisation<T> {
    fn serialise(&self) -> Vec<u8>;
    fn deserialize(val: Vec<u8>) -> (T, usize);
}
