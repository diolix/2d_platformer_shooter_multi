use anyhow::Result;
use clap::Parser;
use shared::ClientId;
use shared::ClientToServerMessage;
use shared::CustomSerialisation;
use shared::DatagramPacketClientReceived;
use shared::DatagramsPacketClientSend;
use shared::LobbyId;
use shared::Participant;
use shared::PlayerColor;
use shared::ServerToClientMessage;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;
use std::vec;
use tiny_id::ShortCodeGenerator;
use tokio::sync::mpsc;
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
use wyrand::WyRand;

use crate::client::Client;
use crate::client::Clients;
use crate::lobby::Lobbies;
use crate::lobby::Lobby;

mod client;
mod lobby;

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

/// Configuration du serveur WebTransport
#[derive(Parser, Debug)]
#[command(version, about, long_about = None)]
struct Args {
    /// Utiliser certificat Let's Encrypt (au lieu d'auto-signé)
    #[arg(long, default_value_t = false)]
    cert: bool,

    /// Chemin vers le certificat (fullchain.pem)
    #[arg(long, value_name = "PATH")]
    cert_path: Option<PathBuf>,

    /// Chemin vers la clé privée (privkey.pem)
    #[arg(long, value_name = "PATH")]
    key_path: Option<PathBuf>,
}

#[tokio::main]
async fn main() -> Result<()> {
    init_logging();

    let args = Args::parse();

    let identity = if args.cert {
        let cert_path = args
            .cert_path
            .expect("Missing --cert-path when --cert is set");
        let key_path = args
            .key_path
            .expect("Missing --key-path when --cert is set");

        Identity::load_pemfiles(cert_path, key_path).await.unwrap()
    } else {
        Identity::self_signed(["localhost"]).unwrap()
    };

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

    let mut clients: Clients = Clients::default();
    let mut lobbies: Lobbies = Lobbies {
        lobbies: Default::default(),
        code_generator: ShortCodeGenerator::new_alphanumeric(6),
    };

    let mut rng = WyRand::new(Default::default());

    loop {
        if let Ok(msg) = rx_create_client.try_recv() {
            create_client(msg, &mut clients, tx_received_stream.clone())?;
        }

        if let Ok(msg) = rx_received_stream.try_recv() {
            match ClientToServerMessage::deserialize(msg.value).0 {
                ClientToServerMessage::UpdateSelfClient { ready } => {
                    on_participant_update(&msg.client_id, ready, &mut clients, &mut lobbies)?;
                }
                ClientToServerMessage::CreateLobby { owner_pseudo } => {
                    on_create_lobby(
                        &msg.client_id,
                        owner_pseudo,
                        &mut clients,
                        &mut lobbies,
                        rng.rand(),
                    )?;
                }
                ClientToServerMessage::JoinLobby { lobby_id, pseudo } => {
                    on_joined_lobby(
                        &msg.client_id,
                        pseudo,
                        &lobby_id,
                        &mut clients,
                        &mut lobbies,
                    )?;
                }
                ClientToServerMessage::MatchFinished => {
                    on_match_finished(&msg.client_id, &mut clients, &mut lobbies)?;
                }
            }
        }
    }
}

fn create_client(
    msg: CreateClientAsyncMsg,
    clients: &mut Clients,
    tx_received_stream: mpsc::Sender<ReceivedStreamAsyncMsg>,
) -> Result<()> {
    let (tx_send_stream, rx_send_stream) = mpsc::channel::<SendStreamAsyncMsg>(32);

    let client_id = clients.insert(Client {
        connection: msg.connection,
        tx_send_stream: tx_send_stream.clone(),
        in_lobby: None,
        has_datagram_connection: false,
    });

    tokio::spawn(recv_stream_client(
        client_id.clone(),
        msg.recv_stream,
        tx_received_stream,
    ));

    tokio::spawn(send_stream_client(msg.send_stream, rx_send_stream));

    tx_send_stream.try_send(SendStreamAsyncMsg(
        ServerToClientMessage::Connected { client_id }.serialise(),
    ))?;

    Ok(())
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

fn on_participant_update(
    client_id: &ClientId,
    ready: bool,
    clients: &mut Clients,
    lobbies: &mut Lobbies,
) -> Result<()> {
    let lobby_id = clients
        .get(&client_id)
        .in_lobby
        .clone()
        .expect(&format!("client {client_id} is not in a lobby"));

    let lobby = lobbies.get_mut(&lobby_id);

    lobby
        .participants
        .iter_mut()
        .find(|participant| participant.client_id == *client_id)
        .unwrap()
        .ready = ready;

    info!("set client ready");

    lobby.update_clients_participants(clients)?;

    let all_client_ready = lobby.participants.iter().all(|p| p.ready);

    for participant in &lobby.participants {
        let participants = lobby.participants.clone();
        let other_clients: HashMap<ClientId, Connection> = participants
            .iter()
            .filter(|p| p.client_id != participant.client_id)
            .map(|p| {
                (
                    p.client_id.clone(),
                    clients.get(&p.client_id).connection.clone(),
                )
            })
            .collect();
        let client = clients.get_mut(&participant.client_id);
        if all_client_ready {
            client.tx_send_stream.try_send(SendStreamAsyncMsg(
                ServerToClientMessage::MatchStart.serialise(),
            ))?;
            if client.has_datagram_connection {
                continue;
            }
            client.has_datagram_connection = true;
            tokio::spawn(broad_cast_datagram(
                participant.client_id.clone(),
                client.connection.clone(),
                other_clients,
            ));
        }
    }

    Ok(())
}

fn on_create_lobby(
    client_id: &ClientId,
    owner_pseudo: String,
    clients: &mut Clients,
    lobbies: &mut Lobbies,
    seed: u64,
) -> Result<()> {
    let lobby = Lobby::new(client_id, owner_pseudo, seed);
    let participants = lobby.participants.clone();
    let lobby_id_created = lobbies.insert(lobby);

    let client = clients.get_mut(&client_id);
    client.in_lobby = Some(lobby_id_created.clone());
    client.tx_send_stream.try_send(SendStreamAsyncMsg(
        ServerToClientMessage::LobbyJoined {
            lobby_id: lobby_id_created.clone(),
            owner: client_id.clone(),
            seed,
        }
        .serialise(),
    ))?;

    client.tx_send_stream.try_send(SendStreamAsyncMsg(
        ServerToClientMessage::UpdateLobby { participants }.serialise(),
    ))?;

    Ok(())
}

fn on_joined_lobby(
    client_id: &ClientId,
    pseudo: String,
    lobby_id: &LobbyId,
    clients: &mut Clients,
    lobbies: &mut Lobbies,
) -> Result<()> {
    let client = clients.get_mut(client_id);
    let lobby = lobbies.get_mut(lobby_id);

    client.in_lobby = Some(lobby_id.clone());
    lobby.participants.push(Participant {
        client_id: client_id.clone(),
        ready: false,
        pseudo,
        color: PlayerColor::Red,
    });

    client.tx_send_stream.try_send(SendStreamAsyncMsg(
        ServerToClientMessage::LobbyJoined {
            lobby_id: lobby_id.clone(),
            owner: lobby.owner.clone(),
            seed: lobby.rand_seed,
        }
        .serialise(),
    ))?;

    clients
        .get(&client_id)
        .tx_send_stream
        .try_send(SendStreamAsyncMsg(
            ServerToClientMessage::LobbyJoined {
                lobby_id: lobby_id.clone(),
                owner: lobby.owner.clone(),
                seed: lobby.rand_seed,
            }
            .serialise(),
        ))?;

    lobby.update_clients_participants(clients)?;

    info!("join lobby");
    Ok(())
}

fn on_match_finished(
    client_id: &ClientId,
    clients: &mut Clients,
    lobbies: &mut Lobbies,
) -> Result<()> {
    let client = clients.get(&client_id);
    if let Some(lobby_id) = client.in_lobby.clone() {
        let lobby = lobbies.get_mut(&lobby_id);
        for participant in lobby.participants.iter_mut() {
            participant.ready = false;
        }

        for participant in lobby.participants.iter() {
            let client = clients.get(&participant.client_id);
            client.tx_send_stream.try_send(SendStreamAsyncMsg(
                ServerToClientMessage::MatchFinished.serialise(),
            ))?;
        }

        lobby.update_clients_participants(clients)?;
    }
    Ok(())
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

        match tx
            .send(ReceivedStreamAsyncMsg {
                client_id: client_id.clone(),
                value,
            })
            .await
        {
            Ok(_) => (),
            Err(e) => {
                error!("{e:?}");
                continue;
            }
        }
    }
}

async fn send_stream_client(
    mut send_stream: SendStream,
    mut rx: mpsc::Receiver<SendStreamAsyncMsg>,
) {
    loop {
        if rx.is_closed() {
            return;
        }
        if let Some(msg) = rx.recv().await {
            if let Err(e) = send_stream.write_all(&msg.0).await {
                eprintln!("Error sending data: {:?}", e);
                return;
            }
        }
    }
}

async fn broad_cast_datagram(
    client_id: ClientId,
    client: Connection,
    other_clients: HashMap<ClientId, Connection>,
) -> Result<()> {
    loop {
        let datagram = client.receive_datagram().await?;
        let mut slice = datagram.as_ref();
        while !slice.is_empty() {
            let (packet_received, bytes_read) =
                DatagramsPacketClientSend::deserialize(slice.to_vec());
            let packet_to_send = DatagramPacketClientReceived {
                from_client: client_id.clone(),
                ack: packet_received.ack,
                step: packet_received.step,
                inputs: packet_received.inputs,
            };
            let other_client = other_clients.get(&packet_received.to_client).unwrap();
            other_client.send_datagram(packet_to_send.serialise())?;
            slice = &slice[bytes_read..];
        }
    }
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
