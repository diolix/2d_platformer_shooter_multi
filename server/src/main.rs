use anyhow::Result;
use shared::Colors;
use std::collections::HashMap;
use std::time::Duration;
use std::vec;
use tokio::sync::mpsc;
use tokio::time;
use tracing::error;
use tracing::info;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::filter::LevelFilter;
use wtransport::Connection;
use wtransport::Endpoint;
use wtransport::Identity;
use wtransport::RecvStream;
use wtransport::SendStream;
use wtransport::ServerConfig;
use wtransport::endpoint::endpoint_side::Server;

type ClientId = usize;
struct Client {
    id: ClientId,
    connection: Connection,
    in_lobby: Option<InLobby>,
    tx_send_stream: mpsc::Sender<SendStreamAsyncMsg>,
}

type LobbyId = usize;
struct InLobby {
    ready: bool,
    color: Colors,
}

struct Lobby {
    id: LobbyId,
    in_match: bool,
    owner: ClientId,
    participants: Vec<ClientId>,
}

struct ReceivedStreamAsyncMsg {
    client_id: ClientId,
    value: Vec<u8>,
}

struct SendStreamAsyncMsg(Vec<u8>);

struct CreateClientAsyncMsg {
    connection: Connection,
    send_stream: SendStream,
    recv_stream: RecvStream,
}

#[tokio::main]
async fn main() -> Result<()> {
    init_logging();

    let identity = Identity::self_signed(["localhost"]).unwrap();

    let cert_digest = identity.certificate_chain().as_slice()[0].hash();

    info!(
        "Server certificate SHA-256: {:?}",
        cert_digest.fmt(wtransport::tls::Sha256DigestFmt::BytesArray)
    );

    let config = ServerConfig::builder()
        .with_bind_default(4433)
        .with_identity(identity)
        .keep_alive_interval(Some(Duration::from_secs(3)))
        .build();

    let server = Endpoint::server(config)?;
    info!("server running");

    let (tx_received_stream, mut rx_received_stream) = mpsc::channel::<ReceivedStreamAsyncMsg>(64);
    let (tx_create_client, mut rx_create_client) = mpsc::channel::<CreateClientAsyncMsg>(32);
    tokio::spawn(handle_new_connection(tx_create_client, server));

    let mut clients: HashMap<ClientId, Client> = HashMap::new();
    let mut next_client_id: ClientId = 1;

    let mut lobbies: HashMap<LobbyId, Lobby> = HashMap::new();
    let mut next_lobby_id: LobbyId = 1;

    loop {
        if let Ok(msg) = rx_create_client.try_recv() {
            let (tx_send_stream, rx_send_stream) = mpsc::channel::<SendStreamAsyncMsg>(32);

            tokio::spawn(recv_stream_client(
                next_client_id,
                msg.recv_stream,
                tx_received_stream.clone(),
            ));

            let client = Client {
                id: next_client_id,
                connection: msg.connection,
                in_lobby: None,
                tx_send_stream,
            };

            info!("client created");
            clients.insert(next_client_id, client);
            next_client_id += 1;
        }

        if let Ok(msg) = rx_received_stream.try_recv() {
            info!(
                "received stream msg from client {:?} msg: {:?}",
                msg.client_id, msg.value
            );
        }
    }
}

async fn handle_new_connection(
    tx: mpsc::Sender<CreateClientAsyncMsg>,
    server: Endpoint<Server>,
) -> Result<()> {
    loop {
        let incoming_session = server.accept().await;
        info!("Waiting for session request...");

        let connection = incoming_session.await?.accept().await?;

        info!("Accept request, connected");

        let (send_stream, recv_stream) = connection.open_bi().await?.await?;
        info!("Stream oppened");

        tx.send(CreateClientAsyncMsg {
            connection,
            recv_stream,
            send_stream,
        })
        .await?;
    }
}

async fn recv_stream_client(
    client_id: ClientId,
    mut recv_stream: RecvStream,
    tx: mpsc::Sender<ReceivedStreamAsyncMsg>,
) {
    let mut buffer = vec![0; 65536].into_boxed_slice();
    loop {
        if tx.is_closed() {
            return;
        }

        let option_len = match recv_stream.read(&mut buffer).await {
            Ok(v) => v,
            Err(e) => {
                error!("{e:?}");
                return;
            }
        };

        let len = match option_len {
            Some(len) => len,
            None => continue,
        };

        let value = buffer[..len].to_vec();

        match tx.send(ReceivedStreamAsyncMsg { client_id, value }).await {
            Ok(_) => (),
            Err(e) => {
                error!("{e:?}");
                continue;
            }
        }
    }
}

async fn send_stream_client(mut send_stream: SendStream, mut rx: mpsc::Receiver<Vec<u8>>) {
    let mut interval = time::interval(Duration::from_millis(100));

    loop {
        interval.tick().await;

        if rx.is_closed() {
            return;
        }

        while let Ok(value) = rx.try_recv() {
            // Il faut await l'écriture asynchrone
            if let Err(e) = send_stream.write_all(&value).await {
                eprintln!("Error sending data: {:?}", e);
                return;
            }
        }
    }
}

async fn relay_datagrams2(client_1: Connection, client_2: Connection) {
    let relay_1_to_2 = async || {
        loop {
            match client_1.receive_datagram().await {
                Ok(datagram) => {
                    if let Err(e) = client_2.send_datagram(datagram.as_ref()) {
                        error!("Error relaying datagram from client 1 to 2: {:?}", e);
                    }
                }
                Err(e) => {
                    error!("Error receiving datagram from client 1: {:?}", e);
                    break;
                }
            }
        }
    };

    let relay_2_to_1 = async || {
        loop {
            match client_2.receive_datagram().await {
                Ok(datagram) => {
                    if let Err(e) = client_1.send_datagram(datagram.as_ref()) {
                        error!("Error relaying datagram from client 2 to 1: {:?}", e);
                    }
                }
                Err(e) => {
                    error!("Error receiving datagram from client 2: {:?}", e);
                    break;
                }
            }
        }
    };

    tokio::join!(relay_1_to_2(), relay_2_to_1());
}

fn init_logging() {
    let env_filter = EnvFilter::builder()
        .with_default_directive(LevelFilter::INFO.into())
        .from_env_lossy();

    tracing_subscriber::fmt()
        .with_target(true)
        .with_level(true)
        .with_env_filter(env_filter)
        .init();
}
