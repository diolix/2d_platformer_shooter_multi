use anyhow::Result;
use shared::ClientId;
use shared::ClientToServerMessage;
use shared::CustomSerialisation;
use shared::DatagramPacketClientReceived;
use shared::DatagramsPacketClientSend;
use shared::LobbyId;
use shared::ServerToClientMessage;
use shared::lobby::Lobby;
use shared::lobby::Participant;
use std::collections::HashMap;
use std::time::Duration;
use std::vec;
use tokio::sync::mpsc;
use tokio::time::sleep;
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

use crate::client::Client;

mod client;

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
            tokio::spawn(send_stream_client(msg.send_stream, rx_send_stream));

            let client = Client {
                id: next_client_id,
                connection: msg.connection,
                tx_send_stream: tx_send_stream.clone(),
                has_datagram_connection: false,
            };

            info!("client created");
            clients.insert(next_client_id, client);

            tx_send_stream.try_send(SendStreamAsyncMsg(
                ServerToClientMessage::Connected {
                    client_id: next_client_id,
                }
                .serialise(),
            ))?;

            next_client_id += 1;
        }

        if let Ok(msg) = rx_received_stream.try_recv() {
            match ClientToServerMessage::deserialize(msg.value).0 {
                ClientToServerMessage::Ready { lobby_id } => {
                    info!("lobby id {lobby_id}");
                    let lobby = lobbies.get_mut(&lobby_id).unwrap();

                    lobby
                        .participants
                        .iter_mut()
                        .find(|participant| participant.client_id == msg.client_id)
                        .unwrap()
                        .ready = true;

                    info!("set client ready");

                    let all_client_ready = lobby.participants.iter().all(|p| p.ready);

                    for participant in &lobby.participants {
                        let participants = lobby.participants.clone();
                        let other_clients: HashMap<ClientId, Connection> = participants
                            .iter()
                            .filter(|p| p.client_id != participant.client_id)
                            .map(|p| {
                                (
                                    p.client_id.clone(),
                                    clients.get(&p.client_id).unwrap().connection.clone(),
                                )
                            })
                            .collect();
                        let client = clients.get_mut(&participant.client_id).unwrap();
                        if all_client_ready {
                            client.tx_send_stream.try_send(SendStreamAsyncMsg(
                                ServerToClientMessage::MatchStart.serialise(),
                            ))?;
                            if client.has_datagram_connection {
                                continue;
                            }
                            client.has_datagram_connection = true;
                            tokio::spawn(broad_cast_datagram(
                                participant.client_id,
                                client.connection.clone(),
                                other_clients,
                            ));
                        } else {
                            client.tx_send_stream.try_send(SendStreamAsyncMsg(
                                ServerToClientMessage::UpdateLobby { participants }.serialise(),
                            ))?;
                        }
                    }
                }
                ClientToServerMessage::CreateLobby => {
                    let lobby = Lobby {
                        id: next_lobby_id,
                        first_match: false,
                        owner: msg.client_id,
                        participants: vec![Participant {
                            client_id: msg.client_id,
                            ready: false,
                        }],
                    };
                    info!("create lobby {next_lobby_id}");
                    let participants = lobby.participants.clone();
                    lobbies.insert(next_lobby_id, lobby);

                    let client = clients.get(&msg.client_id).unwrap();
                    client.tx_send_stream.try_send(SendStreamAsyncMsg(
                        ServerToClientMessage::LobbyJoined {
                            lobby_id: next_lobby_id,
                            owner: msg.client_id,
                        }
                        .serialise(),
                    ))?;

                    client.tx_send_stream.try_send(SendStreamAsyncMsg(
                        ServerToClientMessage::UpdateLobby { participants }.serialise(),
                    ))?;

                    next_lobby_id += 1;
                }
                ClientToServerMessage::JoinLobby { lobby_id } => {
                    info!("{lobbies:?}");
                    let lobby = lobbies.get_mut(&lobby_id).unwrap();

                    lobby.participants.push(Participant {
                        client_id: msg.client_id,
                        ready: false,
                    });

                    clients
                        .get(&msg.client_id)
                        .unwrap()
                        .tx_send_stream
                        .try_send(SendStreamAsyncMsg(
                            ServerToClientMessage::LobbyJoined {
                                lobby_id: lobby.id,
                                owner: msg.client_id,
                            }
                            .serialise(),
                        ))?;

                    for participant in &lobby.participants {
                        let participants = lobby.participants.clone();
                        clients
                            .get(&participant.client_id)
                            .unwrap()
                            .tx_send_stream
                            .try_send(SendStreamAsyncMsg(
                                ServerToClientMessage::UpdateLobby { participants }.serialise(),
                            ))?;
                    }
                    info!("join lobby");
                }

                ClientToServerMessage::MatchFinished { lobby_id } => {
                    let lobby = lobbies.get_mut(&lobby_id).unwrap();
                    for participant in lobby.participants.iter_mut() {
                        participant.ready = false;
                        let client = clients.get(&participant.client_id).unwrap();
                        client.tx_send_stream.try_send(SendStreamAsyncMsg(
                            ServerToClientMessage::MatchFinished.serialise(),
                        ))?;
                    }
                }
            }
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
                from_client: client_id,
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
