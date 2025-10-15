use crate::SendStreamAsyncMsg;
use shared::ClientId;
use tokio::sync::mpsc;
use wtransport::Connection;

pub struct Client {
    pub id: ClientId,
    pub connection: Connection,
    pub tx_send_stream: mpsc::Sender<SendStreamAsyncMsg>,
}
