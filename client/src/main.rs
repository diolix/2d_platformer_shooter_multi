use std::collections::HashMap;

use bevy::{
    color::palettes::tailwind::{BLUE_400, GREEN_400, RED_400, YELLOW_400},
    ecs::schedule::{ScheduleLabel, SingleThreadedExecutor},
    prelude::*,
    window::PrimaryWindow,
};
use bevy_hanabi::HanabiPlugin;
use bevy_rand::{global::GlobalRng, plugin::EntropyPlugin, prelude::WyRand};
use nalgebra::Vector2;
use rand_core::SeedableRng;
use shared::{ClientId, ClientToServerMessage, Input, LobbyId, PlayerColor, ServerToClientMessage};

use crate::{
    camera::GameCameraPlugin,
    game::GamePlugin,
    network::{CurrentStepInputs, NetworkPlugin, StepInputs, input::create_input_for_local_player},
    physics::PhysicsPlugin,
    ui::GameUiPlugin,
};

mod camera;
pub mod game;
mod network;
mod physics;
mod ui;
pub mod utils;

fn main() {
    let mut valid_input_schedule = Schedule::new(ValidInputSchedule);
    // Bevy 0.18 a supprimé `ExecutorKind` / `set_executor_kind`. L'exécuteur
    // mono-threadé reste disponible et explicitement sélectionnable : il est
    // requis ici, car l'ordre déterministe des systèmes du pas lockstep
    // conditionne la non-divergence des clients.
    valid_input_schedule.set_executor(SingleThreadedExecutor::new());
    println!("test");
    App::new()
        .add_schedule(valid_input_schedule)
        .add_plugins((
            DefaultPlugins,
            HanabiPlugin,
            EntropyPlugin::<WyRand>::default(),
            NetworkPlugin,
            PhysicsPlugin {
                show_debug_gizmo: false,
            },
            GameUiPlugin,
            GameCameraPlugin,
            GamePlugin,
        ))
        .insert_resource(Time::<Fixed>::from_seconds(1. / 60.))
        .init_resource::<FpsRes>()
        .init_state::<GlobalState>()
        .add_systems(
            FixedUpdate,
            valid_input_schedule_runner
                .run_if(in_state(GlobalState::InMatch).or_else(in_state(GlobalState::InLocalTesting))),
        )
        .add_systems(
            FixedPreUpdate,
            local_gameplay_testing.run_if(in_state(GlobalState::InLocalTesting)),
        )
        .add_observer(on_received_server_message)
        .add_observer(on_test_gameplay)
        .run();
}

pub const DOMAIN_NAME: &'static str = "wstefini.cloud";

#[derive(ScheduleLabel, Debug, Hash, PartialEq, Eq, Clone)]
pub struct ValidInputSchedule;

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
pub struct CurrentLobby {
    pub id: LobbyId,
    pub owner: ClientId,
}

fn valid_input_schedule_runner(world: &mut World) {
    if world.resource::<CurrentStepInputs>().is_valid {
        world.run_schedule(ValidInputSchedule);
    }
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
    mut global_rand: Single<&mut WyRand, With<GlobalRng>>,
    mut next_global_state: ResMut<NextState<GlobalState>>,
    mut commands: Commands,
    mut q: Query<&mut PlayerClient>,
) {
    match &message.0 {
        ServerToClientMessage::Connected { client_id } => {
            next_global_state.set(GlobalState::LobbySelection);
            commands.insert_resource(SelfId(client_id.clone()));
        }
        ServerToClientMessage::MatchStart => next_global_state.set(GlobalState::InMatch),
        ServerToClientMessage::LobbyJoined {
            lobby_id,
            seed,
            owner,
        } => {
            commands.insert_resource(CurrentLobby {
                id: lobby_id.clone(),
                owner: owner.clone(),
            });
            next_global_state.set(GlobalState::InLobby);
            **global_rand = WyRand::seed_from_u64(*seed);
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
                            id: participant.client_id.clone(),
                            ready: participant.ready,
                            pseudo: participant.pseudo.clone(),
                            color: participant.color,
                        });
                    }
                }
            }
        }
        ServerToClientMessage::MatchFinished => {
            if *global_state.get() == GlobalState::InLobby {
                return;
            }

            info!("set in lobby");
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
    commands.insert_resource(SelfId("test1".into()));
    commands.spawn(PlayerClient {
        id: "test1".into(),
        ready: true,
        pseudo: "test1".to_string(),
        color: PlayerColor::Blue,
    });
    commands.spawn(PlayerClient {
        id: "test2".to_string(),
        ready: true,
        pseudo: "test2".to_string(),
        color: PlayerColor::Red,
    });
}

fn local_gameplay_testing(
    q_cam: Single<(&Camera, &GlobalTransform)>,
    q_window: Single<&Window, With<PrimaryWindow>>,
    key_input_res: Res<ButtonInput<KeyCode>>,
    mouse_input_res: Res<ButtonInput<MouseButton>>,
    mut current_step_input: ResMut<CurrentStepInputs>,
) {
    let cursor_pos = match q_window.cursor_position() {
        Some(cursor_viewport) => {
            let (cam, cam_t) = q_cam.into_inner();
            let cursor_pos = cam.viewport_to_world_2d(cam_t, cursor_viewport).unwrap();
            // Conversion bevy -> nalgebra écrite à la main : la feature
            // `convert-glam030` de nalgebra a été retirée (voir `Cargo.toml`).
            Vector2::new(cursor_pos.x, cursor_pos.y)
        }
        None => Vector2::new(0., 0.),
    };

    let input_p_1 = create_input_for_local_player(&key_input_res, &mouse_input_res, &cursor_pos);
    let input_p_2 = Input::default();
    let mut inputs: HashMap<ClientId, Input> = HashMap::new();
    inputs.insert("test1".into(), input_p_1);
    inputs.insert("test2".into(), input_p_2);

    current_step_input.step_inputs = StepInputs { step: 0, inputs };
    current_step_input.is_valid = true;
}

#[derive(Debug, PartialEq, Eq, Clone, Resource, Deref)]
pub struct SelfId(pub ClientId);

#[derive(Debug, Component)]
pub struct PlayerClient {
    id: ClientId,
    pseudo: String,
    color: PlayerColor,
    ready: bool,
}

impl PlayerClient {
    pub fn get_bevy_color(&self) -> Color {
        PlayerClient::player_color_to_bevy(self.color)
    }

    pub fn player_color_to_bevy(player_color: PlayerColor) -> Color {
        match player_color {
            PlayerColor::Blue => Color::from(BLUE_400),
            PlayerColor::Green => Color::from(GREEN_400),
            PlayerColor::Red => Color::from(RED_400),
            PlayerColor::Yellow => Color::from(YELLOW_400),
        }
    }
}

#[derive(Debug, Event)]
pub struct StartConnection {
    pub ip: String,
    pub port: u16,
    pub secure_connection: bool,
}

#[derive(Debug, Event, Deref)]
pub struct ReceivedServerMessage(pub ServerToClientMessage);

#[derive(Debug, Event, Deref, DerefMut)]
pub struct SendMessage(pub ClientToServerMessage);

fn print_fps(time: Res<Time>, mut state: ResMut<FpsRes>) {
    let now = time.elapsed_secs();
    let delta = now - state.last_time;
    state.last_time = now;
    state.frame_count += 1;
    if delta > 0.00001 {
        state.all_fps.push(1. / delta);
    }
    if state.frame_count % state.print_each_nb_tick == 0 {
        let mean = state.all_fps.iter().copied().sum::<f32>() / state.all_fps.len() as f32;
        state.all_fps.clear();
        info!("sum fps for {} frames: {}", state.print_each_nb_tick, mean);
    }
}

#[derive(Debug, Resource)]
pub struct FpsRes {
    last_time: f32,
    all_fps: Vec<f32>,
    print_each_nb_tick: u64,
    frame_count: u64,
}

impl Default for FpsRes {
    fn default() -> Self {
        Self {
            last_time: Default::default(),
            all_fps: Default::default(),
            print_each_nb_tick: 100,
            frame_count: Default::default(),
        }
    }
}
