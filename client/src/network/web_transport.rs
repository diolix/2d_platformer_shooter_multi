use async_channel::{Receiver, Sender};
use bevy::prelude::*;
use xwt_core::prelude::*;
use xwt_web::Session;

use crate::{StartConnection, network::ConnectionStartedState};

pub struct WebtransportPlugin;

impl Plugin for WebtransportPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PacketsToSend>()
            .init_state::<ConnectionStartedState>()
            .init_resource::<ReceivedPackets>()
            .add_observer(on_start_connection)
            .add_systems(
                PreUpdate,
                sync_received_packets.run_if(in_state(ConnectionStartedState::ConnectionStarted)),
            )
            .add_systems(
                PostUpdate,
                sync_packets_to_send.run_if(in_state(ConnectionStartedState::ConnectionStarted)),
            );
    }
}

#[derive(Debug, Default, Resource, Clone, Deref, DerefMut)]
pub struct ReceivedPackets(pub Vec<Vec<u8>>);

#[derive(Debug, Resource, Deref, DerefMut)]
struct ReceivedPacketsReceiver(Receiver<Vec<u8>>);

#[derive(Debug, Default, Resource, Clone, Deref, DerefMut)]
pub struct PacketsToSend(pub Vec<Vec<u8>>);

#[derive(Debug, Resource, Deref, DerefMut)]
struct PacketsToSendSender(Sender<Vec<Vec<u8>>>);

fn on_start_connection(t: Trigger<StartConnection>, mut commands: Commands) {
    let (received_packets_sender, received_packets_receiver) =
        async_channel::unbounded::<Vec<u8>>();
    let (to_send_packets_sender, to_send_packets_receiver) =
        async_channel::unbounded::<Vec<Vec<u8>>>();
    let cert_digest = t.cert_digest.clone();
    wasm_bindgen_futures::spawn_local(async move {
        connect_client(
            received_packets_sender,
            to_send_packets_receiver,
            cert_digest,
        )
        .await
        .unwrap();
    });
    commands.insert_resource(ReceivedPacketsReceiver(received_packets_receiver));
    commands.insert_resource(PacketsToSendSender(to_send_packets_sender));
}

fn sync_received_packets(
    mut received_packets: ResMut<ReceivedPackets>,
    receiver: Res<ReceivedPacketsReceiver>,
) {
    match receiver.try_recv() {
        Ok(bytes) => received_packets.push(bytes),
        Err(err) => error!("{err:?}"),
    }
}

fn sync_packets_to_send(
    mut packets_to_send: ResMut<PacketsToSend>,
    sender: Res<PacketsToSendSender>,
) {
    match sender.try_send(packets_to_send.0.clone()) {
        Ok(_) => (),
        Err(err) => error!("{err:?}"),
    }
    **packets_to_send = vec![];
}

async fn connect_client(
    received_packets_sender: Sender<Vec<u8>>,
    to_send_packets_receiver: Receiver<Vec<Vec<u8>>>,
    cert_digest: Vec<u8>,
) -> Result<(), anyhow::Error> {
    let url: &'static str = "https://[::1]:4433";

    let server_cert_hash = xwt_cert_fingerprint::Sha256::from_fingerprint_bytes(
        cert_digest
            .try_into()
            .expect("cert_digest must be 32 bytes"),
    );

    let web_transport_options = xwt_web::WebTransportOptions {
        server_certificate_hashes: vec![xwt_web::CertificateHash {
            algorithm: xwt_web::HashAlgorithm::Sha256,
            value: server_cert_hash.into_inner().to_vec(),
        }],
        ..default()
    };

    let endpoint = xwt_web::Endpoint {
        options: web_transport_options.to_js(),
    };

    let connecting = endpoint
        .connect(url)
        .await
        .expect("make sure to run the example server before running the examples");

    let session = connecting.wait_connect().await.unwrap();
    futures_util::future::join(
        receive_datagram(received_packets_sender, &session),
        send_datagram(to_send_packets_receiver, &session),
    )
    .await;
    Ok(())
}

async fn send_datagram(rx: Receiver<Vec<Vec<u8>>>, session: &Session) {
    loop {
        let data_to_send = match rx.try_recv() {
            Ok(data) => data,
            Err(err) => {
                error!("error reading bytes from bevy {err:?}");
                continue;
            }
        };

        for bytes in data_to_send.iter() {
            if bytes.len() > 0 {
                match session.send_datagram(bytes).await {
                    Ok(_) => (),
                    Err(err) => error!("error sending datagram {err:?}"),
                }
            }
        }

        //async_timer::new_timer(std::time::Duration::from_secs(1)).await;
    }
}

pub async fn receive_datagram(tx: Sender<Vec<u8>>, session: &Session) {
    loop {
        // Read the message from the chat stream.
        // TODO, check si plusieurs packets peuvent être dans les bytes retourner, ou si tous ces bytes appartiennent au meme packet
        let bytes = match session.receive_datagram().await {
            Ok(datagram) => datagram,
            Err(err) => {
                error!("error when receiving datagram {err:?}");
                continue;
            }
        };

        match tx.send(bytes).await {
            Ok(_) => (),
            Err(err) => {
                error!("error communicating with bevy {err:?}")
            }
        };

        //async_timer::new_timer(std::time::Duration::from_millis(100)).await;
    }
}
