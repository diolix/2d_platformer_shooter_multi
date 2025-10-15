use bevy::{
    ecs::system::SystemId, platform::collections::HashMap, prelude::*, window::PrimaryWindow,
};
use nalgebra::Vector2;
use shared::{ClientId, ClientToServerMessage, LobbyId, ServerToClientMessage};

use crate::{
    gameplay::{Player, gameplay_systems, setup_level},
    network::{NetworkPlugin, NextStepEvent, Step, input::Input},
    physics::{PhysicPosition, PhysicsPlugin, physics_systems},
    rendering::CustomRenderPlugin,
    ui::GameUiPlugin,
};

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
            CustomRenderPlugin,
            GameUiPlugin,
        ))
        .init_resource::<GameSystems>()
        .init_resource::<CurrentStepInputs>()
        .init_state::<GlobalState>()
        .add_systems(OnEnter(GlobalState::InMatch), setup_level)
        .add_systems(
            FixedUpdate,
            local_gameplay_testing.run_if(in_state(GlobalState::InLocalTesting)),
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
    mut global_state: ResMut<NextState<GlobalState>>,
    mut commands: Commands,
    mut q: Query<&mut PlayerClient>,
) {
    match &message.0 {
        ServerToClientMessage::GameStart => global_state.set(GlobalState::InMatch),
        ServerToClientMessage::LobbyJoined { lobby_id, owner } => {
            commands.insert_resource(CurrentLobby {
                id: *lobby_id,
                owner: *owner,
            });
            global_state.set(GlobalState::InLobby);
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

fn on_test_gameplay(_: On<TestGamePlay>, mut next_global_state: ResMut<NextState<GlobalState>>) {
    next_global_state.set(GlobalState::InLocalTesting);
}

fn local_gameplay_testing(
    mut commands: Commands,
    self_id: Res<SelfId>,
    q_player: Query<(&PhysicPosition, &Player)>,
    q_cam: Single<(&Camera, &GlobalTransform)>,
    q_window: Single<&Window, With<PrimaryWindow>>,
    key_input_res: Res<ButtonInput<KeyCode>>,
    mouse_input_res: Res<ButtonInput<MouseButton>>,
) {
    let mut player_pos = Vector2::new(0., 0.);
    // for (pos, player) in q_player {
    //     if player.role == **self_id {
    //         player_pos = **pos;
    //         break;
    //     }
    // }

    let cursor_pos = match q_window.cursor_position() {
        Some(cursor_viewport) => {
            let (cam, cam_t) = q_cam.into_inner();
            let cursor_pos = cam.viewport_to_world_2d(cam_t, cursor_viewport).unwrap();
            Vector2::from(cursor_pos)
        }
        None => Vector2::new(0., 0.),
    };

    let input = Input::new(&key_input_res, &mouse_input_res, &cursor_pos, &player_pos);
    commands.trigger(NextStepEvent {
        step: 0,
        self_input: input,
        other_input: Input::default(),
    });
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
    self_id: Res<SelfId>,
    mut current_step_input: ResMut<CurrentStepInputs>,
    game_systems: Res<GameSystems>,
) {
    // if
    // *current_step_input = match &**self_id {
    //     PlayerRole::Left => CurrentStepInputs {
    //         step: next_step.step,
    //         left_player_input: next_step.self_input.clone(),
    //         right_player_input: next_step.other_input.clone(),
    //     },
    //     PlayerRole::Right => CurrentStepInputs {
    //         step: next_step.step,
    //         left_player_input: next_step.other_input.clone(),
    //         right_player_input: next_step.self_input.clone(),
    //     },
    // };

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
