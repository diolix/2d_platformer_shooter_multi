use anyhow::Result;
use std::collections::HashMap;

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
    pub next_lobby_id: LobbyId,
}

impl Default for Lobbies {
    fn default() -> Self {
        Self {
            lobbies: Default::default(),
            next_lobby_id: 1,
        }
    }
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
        self.lobbies.insert(self.next_lobby_id, lobby);
        let id_lobby_inserted = self.next_lobby_id;
        self.next_lobby_id += 1;
        id_lobby_inserted
    }
}
