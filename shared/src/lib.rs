use bincode::{Decode, Encode, config, decode_from_slice};
use strum_macros::{Display, EnumIter};

pub type ClientId = String;
pub type LobbyId = String;

#[derive(Debug, PartialEq, Encode, Decode, Clone)]
pub struct Participant {
    pub client_id: ClientId,
    pub ready: bool,
    pub pseudo: String,
    pub color: PlayerColor,
}

#[derive(Debug, PartialEq, Eq, Encode, Decode, Clone, Copy, EnumIter, Hash, Display)]
pub enum PlayerColor {
    Blue,
    Green,
    Red,
    Yellow,
}

#[derive(Debug, PartialEq, Encode, Decode, Clone)]
pub enum ServerToClientMessage {
    Connected {
        client_id: ClientId,
    },
    MatchStart,
    MatchFinished,
    LobbyJoined {
        lobby_id: LobbyId,
        seed: u64,
        owner: ClientId,
    },
    UpdateLobby {
        participants: Vec<Participant>,
    },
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
    UpdateSelfClient { ready: bool },
    CreateLobby { owner_pseudo: String },
    JoinLobby { lobby_id: LobbyId, pseudo: String },
    MatchFinished,
}

impl CustomSerialisation<Self> for ClientToServerMessage {
    fn serialise(&self) -> Vec<u8> {
        bincode::encode_to_vec(self.clone(), config::standard()).unwrap()
    }

    fn deserialize(val: Vec<u8>) -> (Self, usize) {
        decode_from_slice(&val, config::standard()).unwrap()
    }
}

pub type Step = u32;

#[derive(Debug, Encode, Decode)]
pub struct DatagramsPacketClientSend {
    pub to_client: ClientId,
    pub ack: Step,
    pub step: Step,
    pub inputs: Vec<Input>,
}

impl CustomSerialisation<DatagramsPacketClientSend> for DatagramsPacketClientSend {
    fn serialise(&self) -> Vec<u8> {
        bincode::encode_to_vec(self, config::standard()).unwrap()
    }

    fn deserialize(bytes: Vec<u8>) -> (Self, usize) {
        bincode::decode_from_slice(&bytes, config::standard()).unwrap()
    }
}

#[derive(Debug, Encode, Decode)]
pub struct DatagramPacketClientReceived {
    pub from_client: ClientId,
    pub ack: Step,
    pub step: Step,
    pub inputs: Vec<Input>,
}

impl CustomSerialisation<DatagramPacketClientReceived> for DatagramPacketClientReceived {
    fn serialise(&self) -> Vec<u8> {
        bincode::encode_to_vec(self, config::standard()).unwrap()
    }

    fn deserialize(bytes: Vec<u8>) -> (Self, usize) {
        bincode::decode_from_slice(&bytes, config::standard()).unwrap()
    }
}

#[derive(Debug, Default, Decode, Encode, Clone, PartialEq)]
pub struct SerializedVector2 {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Default, Decode, Encode, Clone, PartialEq)]
pub struct Input {
    pub left: bool,
    pub right: bool,
    pub jump: bool,
    pub shoot: bool,
    pub mouse_pos: SerializedVector2,
}

impl CustomSerialisation<Input> for Input {
    fn serialise(&self) -> Vec<u8> {
        bincode::encode_to_vec(self, config::standard()).unwrap()
    }

    fn deserialize(bytes: Vec<u8>) -> (Self, usize) {
        bincode::decode_from_slice(&bytes, config::standard()).unwrap()
    }
}

pub trait CustomSerialisation<T> {
    fn serialise(&self) -> Vec<u8>;
    fn deserialize(val: Vec<u8>) -> (T, usize);
}
