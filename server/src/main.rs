use anyhow::Result;
use std::hash::Hash;
use std::time::Duration;
use tokio::time;
use tracing::Instrument;
use tracing::error;
use tracing::info;
use tracing::info_span;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::filter::LevelFilter;
use wtransport::Connection;
use wtransport::Endpoint;
use wtransport::Identity;
use wtransport::ServerConfig;
use wtransport::endpoint::IncomingSession;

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

    for id in 0.. {
        let incoming_session = server.accept().await;
        tokio::spawn(handle_connection(incoming_session).instrument(info_span!("Connection", id)));
    }

    Ok(())
}

async fn handle_connection(incoming_session: IncomingSession) {
    let result = handle_connection_impl(incoming_session).await;
    error!("{:?}", result);
}

async fn handle_connection_impl(incoming_session: IncomingSession) -> Result<()> {
    info!("Waiting for session request...");

    let session_request = incoming_session.await?;

    info!(
        "New session: Authority: '{}', Path: '{}'",
        session_request.authority(),
        session_request.path()
    );

    let connection = session_request.accept().await?;

    info!("Waiting for data from client...");

    echo_datagram(&connection).await;
    Ok(())
}

async fn echo_datagram(connection: &Connection) {
    loop {
        let datagram = match connection.receive_datagram().await {
            Ok(datagram) => datagram,
            Err(err) => {
                error!("error receiving datagram {err:?}");
                continue;
            }
        };

        info!("datagram received {datagram:?}");

        match connection.send_datagram(datagram.as_ref()) {
            Ok(_) => (),
            Err(err) => error!("error sending {err:?}"),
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
