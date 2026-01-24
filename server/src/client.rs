use std::collections::HashMap;

use crate::SendStreamAsyncMsg;
use shared::{ClientId, LobbyId};
use tokio::sync::mpsc;
use uuid::Uuid;
use wtransport::Connection;

pub struct Client {
    pub connection: Connection,
    pub has_datagram_connection: bool,
    pub tx_send_stream: mpsc::Sender<SendStreamAsyncMsg>,
    pub in_lobby: Option<LobbyId>,
}
#[derive(Default)]
pub struct Clients {
    clients: HashMap<ClientId, Client>,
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
        let id_client_inserted: ClientId = Uuid::new_v4().into();
        self.clients.insert(id_client_inserted.clone(), client);
        id_client_inserted
    }
}
