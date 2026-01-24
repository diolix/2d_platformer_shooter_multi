use std::time::Duration;

use anyhow::Result;
use async_channel::{Receiver, Sender};
use bevy::prelude::*;
use tokio::time;
use wtransport::{ClientConfig, Connection, Endpoint, RecvStream, SendStream};

use crate::{
    StartConnection,
    network::{
        ConnectionState,
        io_layer::{DatagramToSend, ReceivedDatagrams, ReceivedStreams, StreamsToSend},
    },
};

pub struct NativeWebtransportPlugin;

impl Plugin for NativeWebtransportPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TokioRuntime>()
            .add_observer(on_start_connection)
            .add_systems(
                FixedPreUpdate,
                (sync_received_datagrams, sync_received_streams)
                    .run_if(in_state(ConnectionState::Connected)),
            )
            .add_systems(
                FixedPostUpdate,
                (sync_datagrams_to_send, sync_streams_to_send)
                    .run_if(in_state(ConnectionState::Connected)),
            );
    }
}

#[derive(Debug, Resource, Deref, DerefMut)]
struct ReceivedDatagramsReceiver(Receiver<Vec<u8>>);

#[derive(Debug, Resource, Deref, DerefMut)]
struct DatagramsToSendSender(Sender<Vec<u8>>);

#[derive(Debug, Resource, Deref, DerefMut)]
struct ReceivedStreamsReceiver(Receiver<Vec<u8>>);

#[derive(Debug, Resource, Deref, DerefMut)]
struct StreamsToSendSender(Sender<Vec<u8>>);

#[derive(Debug, Resource, Deref)]
struct TokioRuntime(tokio::runtime::Handle);

impl Default for TokioRuntime {
    fn default() -> Self {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("failed to create tokio runtime");
        let runtime = Box::leak(Box::new(runtime));
        Self(runtime.handle().clone())
    }
}

fn on_start_connection(
    event: On<StartConnection>,
    runtime: Res<TokioRuntime>,
    mut commands: Commands,
    mut connection_next_state: ResMut<NextState<ConnectionState>>,
) {
    let (received_packets_sender, received_packets_receiver) =
        async_channel::unbounded::<Vec<u8>>();
    let (to_send_packets_sender, to_send_packets_receiver) = async_channel::unbounded::<Vec<u8>>();
    let (received_streams_sender, received_streams_receiver) =
        async_channel::unbounded::<Vec<u8>>();
    let (to_send_streams_sender, to_send_streams_receiver) = async_channel::unbounded::<Vec<u8>>();
    let url = format!("https://{}:4433", event.ip);
    let secure_connection = event.secure_connection;

    runtime.spawn(async move {
        connect_client(
            received_packets_sender,
            to_send_packets_receiver,
            received_streams_sender,
            to_send_streams_receiver,
            &url,
            secure_connection,
        )
        .await
        .unwrap();
    });
    commands.insert_resource(ReceivedDatagramsReceiver(received_packets_receiver));
    commands.insert_resource(DatagramsToSendSender(to_send_packets_sender));
    commands.insert_resource(ReceivedStreamsReceiver(received_streams_receiver));
    commands.insert_resource(StreamsToSendSender(to_send_streams_sender));
    connection_next_state.set(ConnectionState::Connected);
}

async fn connect_client(
    received_datagrams_sender: Sender<Vec<u8>>,
    to_send_datagrams_receiver: Receiver<Vec<u8>>,
    received_streams_sender: Sender<Vec<u8>>,
    to_send_streams_receiver: Receiver<Vec<u8>>,
    url: &str,
    secure_connection: bool,
) -> Result<()> {
    let client_config = if secure_connection {
        ClientConfig::builder()
            .with_bind_default()
            .with_native_certs()
            .build()
    } else {
        ClientConfig::builder()
            .with_bind_default()
            .with_no_cert_validation()
            .build()
    };

    info!("start connection");
    let connection = Endpoint::client(client_config)
        .unwrap()
        .connect(url)
        .await?;

    info!("start opening stream");

    let (streams_send, streams_read) = connection.accept_bi().await?;
    info!("stream accepted");

    tokio::join!(
        receive_streams(received_streams_sender, streams_read),
        send_stream(to_send_streams_receiver, streams_send),
        receive_datagram(received_datagrams_sender, &connection),
        send_datagram(to_send_datagrams_receiver, &connection),
    );

    Ok(())
}

async fn send_datagram(rx: Receiver<Vec<u8>>, session: &Connection) {
    loop {
        let mut packets_to_send: Vec<Vec<u8>> = vec![];

        match rx.recv().await {
            Ok(packet) => {
                packets_to_send.push(packet);
            }
            Err(err) => {
                error!("error reading bytes from bevy {err:?}");
                continue;
            }
        };

        for packet in packets_to_send.iter() {
            match session.send_datagram(packet) {
                Ok(_) => (),
                Err(err) => error!("error sending datagram {err:?}"),
            }
        }
    }
}

async fn receive_datagram(tx: Sender<Vec<u8>>, session: &Connection) {
    loop {
        let bytes = match session.receive_datagram().await {
            Ok(datagram) => datagram,
            Err(err) => {
                //error!("error when receiving datagram {err:?}");
                continue;
            }
        };

        match tx.send(bytes.to_vec()).await {
            Ok(_) => (),
            Err(err) => {
                error!("error communicating with bevy {err:?}")
            }
        };
    }
}

async fn send_stream(rx: Receiver<Vec<u8>>, mut send_streams: SendStream) {
    loop {
        let data_to_send = match rx.recv().await {
            Ok(v) => v,
            Err(e) => {
                error!("{e:?}");
                panic!();
            }
        };

        if data_to_send.len() == 0 {
            continue;
        }

        match send_streams.write(&data_to_send).await {
            Ok(_) => (),
            Err(err) => error!("error sending stream {err:?}"),
        }
    }
}

async fn receive_streams(tx: Sender<Vec<u8>>, mut received_stream: RecvStream) {
    let mut read_buf = [0u8; 1024];
    let mut interval = time::interval(Duration::from_millis(100));
    loop {
        interval.tick().await;
        // Read the message from the chat stream.
        // TODO, check si plusieurs packets peuvent être dans les bytes retourner, ou si tous ces bytes appartiennent au meme packet

        let len = match received_stream.read(&mut read_buf).await.unwrap() {
            Some(len) => len,
            None => continue,
        };

        let bytes = &read_buf[..len];

        match tx.send(bytes.into()).await {
            Ok(_) => (),
            Err(err) => {
                error!("error communicating with bevy {err:?}")
            }
        };
    }
}

fn sync_received_datagrams(
    mut received_packets: ResMut<ReceivedDatagrams>,
    receiver: Res<ReceivedDatagramsReceiver>,
) {
    if received_packets.len() > 0 {
        warn!("DONT FORGET TO DRAIN RECEIVED PACKETS");
        received_packets.clear();
    }

    while !receiver.is_empty() {
        match receiver.try_recv() {
            Ok(bytes) => received_packets.push(bytes),
            Err(err) => {
                error!("{err:?}")
            }
        }
    }
}

fn sync_datagrams_to_send(
    mut datagrams_to_send: ResMut<DatagramToSend>,
    sender: Res<DatagramsToSendSender>,
) {
    if datagrams_to_send.len() == 0 {
        return;
    }
    for datagram in datagrams_to_send.iter() {
        match sender.try_send(datagram.clone()) {
            Ok(_) => (),
            Err(err) => error!("{err:?}"),
        }
    }

    **datagrams_to_send = vec![];
}

fn sync_received_streams(
    mut received_packets: ResMut<ReceivedStreams>,
    receiver: Res<ReceivedStreamsReceiver>,
) {
    match receiver.try_recv() {
        Ok(bytes) => {
            let len = bytes.len();

            received_packets.push(bytes)
        }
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
