use std::collections::HashMap;

use crate::SendStreamAsyncMsg;
use shared::{ClientId, LobbyId};
use tokio::sync::mpsc;
use wtransport::Connection;

pub struct Client {
    pub connection: Connection,
    pub has_datagram_connection: bool,
    pub tx_send_stream: mpsc::Sender<SendStreamAsyncMsg>,
    pub in_lobby: Option<LobbyId>,
}

pub struct Clients {
    clients: HashMap<ClientId, Client>,
    next_client_id: ClientId,
}

impl Default for Clients {
    fn default() -> Self {
        Self {
            clients: Default::default(),
            next_client_id: 1,
        }
    }
}

impl Clients {
    pub fn get(&self, id: &ClientId) -> &Client {
        self.clients.get(id).expect(&format!("client {id} unknown"))
    }
    pub fn get_mut(&mut self, id: &ClientId) -> &mut Client {
        self.clients
            .get_mut(id)
            .expect(&format!("client {id} unknown"))
    }
    pub fn insert(&mut self, client: Client) -> ClientId {
        self.clients.insert(self.next_client_id, client);
        let id_client_inserted = self.next_client_id;
        self.next_client_id += 1;
        id_client_inserted
    }
}
