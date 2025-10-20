use std::collections::HashMap;

use bevy::{prelude::*, window::PrimaryWindow};
use nalgebra::Vector2;
use shared::{ClientId, ClientToServerMessage, Input, LobbyId, ServerToClientMessage};

use crate::{
    audio::GameAudioPlugin,
    game_logic::{FpsRes, GameLogicPlugin, GameLogicSet, Player},
    network::{CurrentStepInputs, NetworkPlugin, StepInputs, input::create_input_for_local_player},
    physics::{PhysicPosition, PhysicsPlugin},
    rendering::GameRenderPlugin,
    ui::GameUiPlugin,
};

mod audio;
pub mod game_logic;
mod network;
mod physics;
mod rendering;
mod ui;
mod weapon;

fn main() {
    App::new()
        .add_plugins((
            DefaultPlugins,
            NetworkPlugin,
            PhysicsPlugin,
            GameRenderPlugin,
            GameUiPlugin,
            GameAudioPlugin,
            GameLogicPlugin,
        ))
        .insert_resource(Time::<Fixed>::from_seconds(1. / 100.))
        .init_resource::<FpsRes>()
        .init_state::<GlobalState>()
        .add_systems(
            FixedPreUpdate,
            local_gameplay_testing.run_if(in_state(GlobalState::InLocalTesting)),
        )
        .add_observer(on_received_server_message)
        .add_observer(on_test_gameplay)
        .run();
}

#[derive(Debug, States, Hash, Clone, Copy, PartialEq, Eq, Default)]
pub enum GlobalState {
    #[default]
    NotConnected,
    InLocalTesting,
    LobbySelection,
    InLobby,
    InMatch,
}

#[derive(Resource)]
struct CurrentLobby {
    id: LobbyId,
    owner: ClientId,
}

pub fn current_step_inputs_valid(current_step_inputs: Res<CurrentStepInputs>) -> bool {
    info!(
        "current_step_inputs_valid  {}",
        current_step_inputs.is_valid
    );
    current_step_inputs.is_valid
}

fn on_received_server_message(
    message: On<ReceivedServerMessage>,
    global_state: Res<State<GlobalState>>,
    mut next_global_state: ResMut<NextState<GlobalState>>,
    mut commands: Commands,
    mut q: Query<&mut PlayerClient>,
) {
    match &message.0 {
        ServerToClientMessage::Connected { client_id } => {
            next_global_state.set(GlobalState::LobbySelection);
            commands.insert_resource(SelfId(*client_id));
        }
        ServerToClientMessage::MatchStart => next_global_state.set(GlobalState::InMatch),
        ServerToClientMessage::LobbyJoined { lobby_id, owner } => {
            commands.insert_resource(CurrentLobby {
                id: *lobby_id,
                owner: *owner,
            });
            next_global_state.set(GlobalState::InLobby);
        }
        ServerToClientMessage::RematchValidated => info!("rematch validated"),
        ServerToClientMessage::UpdateLobby { participants } => {
            info!("update lobby");
            for participant in participants {
                match q
                    .iter_mut()
                    .find(|player_client| player_client.id == participant.client_id)
                {
                    Some(mut player_client) => player_client.ready = participant.ready,
                    None => {
                        commands.spawn(PlayerClient {
                            id: participant.client_id,
                            ready: participant.ready,
                        });
                    }
                }
            }
        }
        ServerToClientMessage::MatchFinished => {
            if *global_state.get() == GlobalState::InLobby {
                return;
            }

            next_global_state.set(GlobalState::InLobby);
        }
    };
}

#[derive(Event)]
pub struct TestGamePlay;

fn on_test_gameplay(
    _: On<TestGamePlay>,
    mut next_global_state: ResMut<NextState<GlobalState>>,
    mut commands: Commands,
) {
    next_global_state.set(GlobalState::InLocalTesting);
    commands.insert_resource(SelfId(1));
    commands.spawn(PlayerClient { id: 1, ready: true });
    commands.spawn(PlayerClient { id: 2, ready: true });
}

fn local_gameplay_testing(
    q_player: Query<(&PhysicPosition, &Player)>,
    q_cam: Single<(&Camera, &GlobalTransform)>,
    q_window: Single<&Window, With<PrimaryWindow>>,
    key_input_res: Res<ButtonInput<KeyCode>>,
    mouse_input_res: Res<ButtonInput<MouseButton>>,
    mut current_step_input: ResMut<CurrentStepInputs>,
) {
    let (player_pos, _) = q_player.iter().next().unwrap();
    let cursor_pos = match q_window.cursor_position() {
        Some(cursor_viewport) => {
            let (cam, cam_t) = q_cam.into_inner();
            let cursor_pos = cam.viewport_to_world_2d(cam_t, cursor_viewport).unwrap();
            Vector2::from(cursor_pos)
        }
        None => Vector2::new(0., 0.),
    };

    let input_p_1 =
        create_input_for_local_player(&key_input_res, &mouse_input_res, &cursor_pos, player_pos);
    let input_p_2 = Input::default();
    let mut inputs: HashMap<ClientId, Input> = HashMap::new();
    inputs.insert(1, input_p_1);
    inputs.insert(2, input_p_2);

    current_step_input.step_inputs = StepInputs { step: 0, inputs };
    current_step_input.is_valid = true;
}

#[derive(Debug, PartialEq, Eq, Clone, Resource, Deref)]
pub struct SelfId(pub ClientId);

#[derive(Debug, Component)]
pub struct PlayerClient {
    id: ClientId,
    ready: bool,
}

#[derive(Debug, Event)]
pub struct StartConnection {
    pub cert_digest: Vec<u8>,
    pub ip_adress: String,
}

#[derive(Debug, Event, Deref)]
pub struct ReceivedServerMessage(pub ServerToClientMessage);

#[derive(Debug, Event, Deref, DerefMut)]
pub struct SendMessage(pub ClientToServerMessage);
