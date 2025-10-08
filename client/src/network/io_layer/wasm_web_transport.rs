use anyhow::Result;
use async_channel::{Receiver, Sender};
use bevy::prelude::*;
use xwt_core::prelude::*;
use xwt_web::{RecvStream, SendStream, Session};

use crate::{
    StartConnection,
    network::io_layer::{
        ConnectionState, DatagramsToSend, ReceivedDatagrams, ReceivedStreams, StreamsToSend,
    },
};

pub struct WasmWebtransportPlugin;

impl Plugin for WasmWebtransportPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(on_start_connection)
            .add_systems(
                PreUpdate,
                (sync_received_datagrams, sync_received_streams)
                    .run_if(in_state(ConnectionState::ConnectionStarted)),
            )
            .add_systems(
                PostUpdate,
                (sync_datagrams_to_send, sync_streams_to_send)
                    .run_if(in_state(ConnectionState::ConnectionStarted)),
            );
    }
}

#[derive(Debug, Resource, Deref, DerefMut)]
struct ReceivedDatagramsReceiver(Receiver<Vec<u8>>);

#[derive(Debug, Resource, Deref, DerefMut)]
struct DatagramsToSendSender(Sender<Vec<Vec<u8>>>);

#[derive(Debug, Resource, Deref, DerefMut)]
struct ReceivedStreamsReceiver(Receiver<Vec<u8>>);

#[derive(Debug, Resource, Deref, DerefMut)]
struct StreamsToSendSender(Sender<Vec<Vec<u8>>>);

fn on_start_connection(
    t: Trigger<StartConnection>,
    mut commands: Commands,
    mut connection_next_state: ResMut<NextState<ConnectionState>>,
) {
    let (received_packets_sender, received_packets_receiver) =
        async_channel::unbounded::<Vec<u8>>();
    let (to_send_packets_sender, to_send_packets_receiver) =
        async_channel::unbounded::<Vec<Vec<u8>>>();
    let (received_streams_sender, received_streams_receiver) =
        async_channel::unbounded::<Vec<u8>>();
    let (to_send_streams_sender, to_send_streams_receiver) =
        async_channel::unbounded::<Vec<Vec<u8>>>();
    let cert_digest = t.cert_digest.clone();
    wasm_bindgen_futures::spawn_local(async move {
        connect_client(
            received_packets_sender,
            to_send_packets_receiver,
            received_streams_sender,
            to_send_streams_receiver,
            cert_digest,
        )
        .await
        .unwrap();
    });
    commands.insert_resource(ReceivedDatagramsReceiver(received_packets_receiver));
    commands.insert_resource(DatagramsToSendSender(to_send_packets_sender));
    commands.insert_resource(ReceivedStreamsReceiver(received_streams_receiver));
    commands.insert_resource(StreamsToSendSender(to_send_streams_sender));
    connection_next_state.set(ConnectionState::ConnectionStarted);
}

fn sync_received_datagrams(
    mut received_packets: ResMut<ReceivedDatagrams>,
    receiver: Res<ReceivedDatagramsReceiver>,
) {
    match receiver.try_recv() {
        Ok(bytes) => {
            //info!("sync received datagram {bytes:?}");
            received_packets.push(bytes)
        }
        Err(err) => {
            //error!("{err:?}")
        }
    }
}

fn sync_datagrams_to_send(
    mut datagrams_to_send: ResMut<DatagramsToSend>,
    sender: Res<DatagramsToSendSender>,
) {
    if datagrams_to_send.len() == 0 {
        return;
    }
    match sender.try_send(datagrams_to_send.0.clone()) {
        Ok(_) => (),
        Err(err) => error!("{err:?}"),
    }
    **datagrams_to_send = vec![];
}

fn sync_received_streams(
    mut received_packets: ResMut<ReceivedStreams>,
    receiver: Res<ReceivedStreamsReceiver>,
) {
    match receiver.try_recv() {
        Ok(bytes) => received_packets.push(bytes),
        Err(err) => {
            //error!("{err:?}")
        }
    }
}

fn sync_streams_to_send(
    mut packets_to_send: ResMut<StreamsToSend>,
    sender: Res<StreamsToSendSender>,
) {
    match sender.try_send(packets_to_send.0.clone()) {
        Ok(_) => (),
        Err(err) => error!("{err:?}"),
    }
    **packets_to_send = vec![];
}

async fn connect_client(
    received_datagrams_sender: Sender<Vec<u8>>,
    to_send_datagrams_receiver: Receiver<Vec<Vec<u8>>>,
    received_streams_sender: Sender<Vec<u8>>,
    to_send_streams_receiver: Receiver<Vec<Vec<u8>>>,
    cert_digest: Vec<u8>,
) -> Result<()> {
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
        .map_err(|e| anyhow::anyhow!("{:?}", e))?;

    let session = connecting
        .wait_connect()
        .await
        .map_err(|e| anyhow::anyhow!("{:?}", e))?;

    let (streams_send, streams_read) = session
        .open_bi()
        .await
        .map_err(|e| anyhow::anyhow!("{:?}", e))?
        .0;

    futures_util::future::join4(
        receive_streams(received_streams_sender, streams_read),
        send_stream(to_send_streams_receiver, streams_send),
        receive_datagram(received_datagrams_sender, &session),
        send_datagram(to_send_datagrams_receiver, &session),
    )
    .await;
    Ok(())
}

async fn send_datagram(rx: Receiver<Vec<Vec<u8>>>, session: &Session) {
    loop {
        async_timer::new_timer(std::time::Duration::from_millis(100)).await;
        let data_to_send = match rx.try_recv() {
            Ok(data) => data,
            Err(err) => {
                //error!("error reading bytes from bevy {err:?}");
                continue;
            }
        };

        for bytes in data_to_send.iter() {
            if bytes.len() > 0 {
                info!("send datagram to server");
                match session.send_datagram(bytes).await {
                    Ok(_) => (),
                    Err(err) => error!("error sending datagram {err:?}"),
                }
            }
        }
    }
}

async fn receive_datagram(tx: Sender<Vec<u8>>, session: &Session) {
    loop {
        async_timer::new_timer(std::time::Duration::from_millis(100)).await;
        // Read the message from the chat stream.
        // TODO, check si plusieurs packets peuvent être dans les bytes retourner, ou si tous ces bytes appartiennent au meme packet
        let bytes = match session.receive_datagram().await {
            Ok(datagram) => datagram,
            Err(err) => {
                //error!("error when receiving datagram {err:?}");
                continue;
            }
        };

        info!("received datagram");

        match tx.send(bytes).await {
            Ok(_) => (),
            Err(err) => {
                error!("error communicating with bevy {err:?}")
            }
        };
    }
}

async fn send_stream(rx: Receiver<Vec<Vec<u8>>>, mut send_streams: SendStream) {
    loop {
        async_timer::new_timer(std::time::Duration::from_millis(100)).await;
        let data_to_send = match rx.try_recv() {
            Ok(data) => data,
            Err(err) => {
                //error!("error reading bytes from bevy {err:?}");
                continue;
            }
        };

        for bytes in data_to_send.iter() {
            if bytes.len() > 0 {
                match send_streams.write(bytes).await {
                    Ok(_) => (),
                    Err(err) => error!("error sending stream {err:?}"),
                }
            }
        }
    }
}

async fn receive_streams(tx: Sender<Vec<u8>>, mut received_stream: RecvStream) {
    let mut read_buf = [0u8; 1024];
    loop {
        async_timer::new_timer(std::time::Duration::from_millis(100)).await;
        // Read the message from the chat stream.
        // TODO, check si plusieurs packets peuvent être dans les bytes retourner, ou si tous ces bytes appartiennent au meme packet
        let len = match received_stream.read(&mut read_buf).await {
            Ok(bytes) => bytes,
            Err(err) => {
                //error!("error receiving stream {err:?}");
                continue;
            }
        };

        let bytes = &read_buf[..len.get()];

        match tx.send(bytes.into()).await {
            Ok(_) => (),
            Err(err) => {
                error!("error communicating with bevy {err:?}")
            }
        };
    }
}
