use std::collections::HashMap;

use bevy::{ecs::system::SystemId, prelude::*, window::PrimaryWindow};
use nalgebra::Vector2;
use shared::{ClientId, ClientToServerMessage, Input, LobbyId, ServerToClientMessage, Step};

use crate::{
    audio::GameAudioPlugin,
    gameplay::{Player, despawn_level, gameplay_systems, setup_level},
    network::{NetworkPlugin, NextStepEvent, input::create_input_for_local_player},
    physics::{PhysicPosition, PhysicsPlugin, physics_systems},
    rendering::GameRenderPlugin,
    ui::GameUiPlugin,
};

mod audio;
pub mod gameplay;
mod network;
mod physics;
mod rendering;
mod ui;

fn main() {
    App::new()
        .add_plugins((
            DefaultPlugins,
            NetworkPlugin,
            PhysicsPlugin,
            GameRenderPlugin,
            GameUiPlugin,
            GameAudioPlugin,
        ))
        .insert_resource(Time::<Fixed>::from_seconds(0.01))
        .init_resource::<GameSystems>()
        .init_resource::<CurrentStepInputs>()
        .init_state::<GlobalState>()
        .add_systems(OnEnter(GlobalState::InMatch), setup_level)
        .add_systems(OnEnter(GlobalState::InLocalTesting), setup_level)
        .add_systems(OnExit(GlobalState::InMatch), despawn_level)
        .add_systems(
            FixedUpdate,
            local_gameplay_testing.run_if(
                in_state(GlobalState::InLocalTesting).or(in_state(GlobalState::InLocalTesting)),
            ),
        )
        .add_observer(on_received_server_message)
        .add_observer(on_next_frame)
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

#[derive(Resource, Deref, DerefMut)]
struct GameSystems(Vec<SystemId>);

impl FromWorld for GameSystems {
    fn from_world(world: &mut World) -> Self {
        let mut systems = gameplay_systems(world);
        systems.push(world.register_system(print_fps));
        systems.append(&mut physics_systems(world));
        Self(systems)
    }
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
    mut commands: Commands,
    q_player: Query<(&PhysicPosition, &Player)>,
    self_id: Res<SelfId>,
    q_cam: Single<(&Camera, &GlobalTransform)>,
    q_window: Single<&Window, With<PrimaryWindow>>,
    key_input_res: Res<ButtonInput<KeyCode>>,
    mouse_input_res: Res<ButtonInput<MouseButton>>,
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

    info!("trigger next step event");
    commands.trigger(NextStepEvent { step: 0, inputs });
}

#[derive(Debug, Resource, Default)]
pub struct CurrentStepInputs {
    pub step: Step,
    pub players_input: HashMap<ClientId, Input>,
}

impl CurrentStepInputs {
    pub fn get_input(&self, id: &ClientId) -> &Input {
        self.players_input.get(id).unwrap()
    }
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

fn on_next_frame(
    next_step: On<NextStepEvent>,
    mut commands: Commands,
    mut current_step_input: ResMut<CurrentStepInputs>,
    game_systems: Res<GameSystems>,
) {
    *current_step_input = CurrentStepInputs {
        step: next_step.step,
        players_input: next_step.inputs.clone(),
    };
    for id in (**game_systems).clone().iter() {
        commands.run_system(*id);
    }
}

fn print_fps(
    mut nb_lock_step: Local<u32>,
    mut delta_timer: Local<f32>,
    mut prev_time: Local<f32>,
    time: Res<Time>,
) {
    let delta_s = time.elapsed_secs() - *prev_time;
    *delta_timer -= delta_s;
    if delta_s > 0.016 {
        *nb_lock_step += 1;
    }
    if *delta_timer < 0. {
        *delta_timer = 1.;
        *nb_lock_step = 0;
    }
    *prev_time = time.elapsed_secs();
}
