use anyhow::Result;
use std::collections::HashMap;
use tiny_id::ShortCodeGenerator;

use shared::{ClientId, CustomSerialisation, LobbyId, Participant, ServerToClientMessage};

use crate::client::Clients;

#[derive(Debug, PartialEq, Clone)]
pub struct Lobby {
    pub first_match: bool,
    pub owner: ClientId,
    pub participants: Vec<Participant>,
    pub rand_seed: u64,
}

impl Lobby {
    pub fn new(owner_client_id: &ClientId, owner_pseudo: String, rand_seed: u64) -> Self {
        Lobby {
            first_match: false,
            owner: owner_client_id.clone(),
            participants: vec![Participant {
                client_id: owner_client_id.clone(),
                ready: false,
                pseudo: owner_pseudo,
                color: shared::PlayerColor::Blue,
            }],
            rand_seed,
        }
    }
}

impl Lobby {
    pub fn update_clients_participants(&self, clients: &Clients) -> Result<()> {
        for participant in self.participants.iter() {
            let client = clients.get(&participant.client_id);
            client.tx_send_stream.try_send(crate::SendStreamAsyncMsg(
                ServerToClientMessage::UpdateLobby {
                    participants: self.participants.clone(),
                }
                .serialise(),
            ))?;
        }
        Ok(())
    }
}

#[derive(Debug)]
pub struct Lobbies {
    pub lobbies: HashMap<LobbyId, Lobby>,
    pub code_generator: ShortCodeGenerator<char>,
}

impl Lobbies {
    pub fn get(&self, id: &LobbyId) -> &Lobby {
        self.lobbies.get(id).expect(&format!("lobby {id} unknown"))
    }
    pub fn get_mut(&mut self, id: &LobbyId) -> &mut Lobby {
        self.lobbies
            .get_mut(id)
            .expect(&format!("lobby {id} unknown"))
    }
    pub fn insert(&mut self, lobby: Lobby) -> LobbyId {
        let id_lobby_inserted = self.code_generator.next_string();
        self.lobbies.insert(id_lobby_inserted.clone(), lobby);
        id_lobby_inserted
    }
}
