use bincode::{Decode, Encode};

use crate::{ClientId, LobbyId};

#[derive(Debug, PartialEq, Encode, Decode, Clone)]
pub struct Lobby {
    pub id: LobbyId,
    pub first_match: bool,
    pub owner: ClientId,
    pub participants: Vec<Participant>,
}

#[derive(Debug, PartialEq, Encode, Decode, Clone)]
pub struct Participant {
    pub client_id: ClientId,
    pub ready: bool,
}
