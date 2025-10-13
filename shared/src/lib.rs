pub const GAME_START_MSG: u8 = 1;
pub const MATCH_FINISHED_MSG: u8 = 2;
pub const REMATCH_AGREE_MSG: u8 = 3;
pub const REMATCH_VALIDATED_MSG: u8 = 4;

pub enum Message {
    GameStart,
    MatchFinished,
    RematchAgree,
    RematchValidated,
    CreateLobby,
    JoinLobby,
}

impl CustomSerialisation<Self> for Message {
    fn serialise(&self) -> Vec<u8> {
        vec![match self {
            Message::GameStart => 1,
            Message::MatchFinished => 2,
            Message::RematchAgree => 3,
            Message::RematchValidated => 4,
            Message::CreateLobby => 5,
            Message::JoinLobby => 6,
        }]
    }

    fn deserialize(mut val: Vec<u8>) -> Self {
        let byte = val.pop().unwrap();
        match byte {
            1 => Message::GameStart,
            2 => Message::MatchFinished,
            3 => Message::RematchAgree,
            4 => Message::RematchValidated,
            5 => Message::CreateLobby,
            6 => Message::JoinLobby,
            _ => panic!("Unknown message {}", byte),
        }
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
    fn deserialize(val: Vec<u8>) -> T;
}
