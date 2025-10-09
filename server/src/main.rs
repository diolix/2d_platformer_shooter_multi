use anyhow::Result;
use shared::GAME_START_MSG;
use std::time::Duration;
use tracing::error;
use tracing::info;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::filter::LevelFilter;
use wtransport::Connection;
use wtransport::Endpoint;
use wtransport::Identity;
use wtransport::SendStream;
use wtransport::ServerConfig;

struct Client {
    connection: Connection,
    send_stream: SendStream,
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

    info!("Server ready!");

    let mut connections: Vec<Client> = vec![];

    loop {
        let incoming_session = server.accept().await;
        info!("Waiting for session request...");

        let connection = incoming_session.await?.accept().await?;

        info!("Accept request, connected");

        let (send_stream, _) = connection.open_bi().await?.await?;
        info!("Stream oppened");

        connections.push(Client {
            connection,
            send_stream,
        });

        if connections.len() == 2 {
            let mut client_1 = connections.pop().unwrap();
            let mut client_2 = connections.pop().unwrap();

            client_1.send_stream.write(&[GAME_START_MSG]).await?;
            client_2.send_stream.write(&[GAME_START_MSG]).await?;
            info!("send game start");

            tokio::spawn(relay_datagrams2(client_1.connection, client_2.connection));
        }
    }
}

async fn relay_datagrams2(client_1: Connection, client_2: Connection) {
    let relay_1_to_2 = async || {
        loop {
            match client_1.receive_datagram().await {
                Ok(datagram) => {
                    //info!("received datagram for client 1");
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
                    //info!("received datagram for client 2");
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
