use bevy::{
    ecs::{system::SystemId, world::DeferredWorld},
    prelude::*,
    window::PrimaryWindow,
};
use nalgebra::Vector2;

use crate::{
    gameplay::{Player, gameplay_systems, setup_level},
    network::{NetworkPlugin, NextStepEvent, Step, input::Input},
    physics::{PhysicPosition, PhysicsPlugin, physics_systems},
    rendering::CustomRenderPlugin,
    ui::{connection_ui::ConnectionUiPlugin, game_ui::GameUiPlugin},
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
            ConnectionUiPlugin,
            GameUiPlugin,
        ))
        .init_resource::<IsTestingGameplay>()
        .init_resource::<GameSystems>()
        .init_resource::<CurrentStepInputs>()
        .add_systems(Startup, setup_level)
        .add_systems(
            FixedUpdate,
            test_gameplay.run_if(resource_exists::<SelfRole>),
        )
        .add_observer(on_next_frame)
        .add_observer(on_test_gameplay)
        .run();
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

#[derive(Debug, Resource, Deref, DerefMut, Default)]
struct IsTestingGameplay(bool);

#[derive(Event)]
pub struct TestGamePlay;

fn on_test_gameplay(_: On<TestGamePlay>, mut is_testing_gameplay: ResMut<IsTestingGameplay>) {
    **is_testing_gameplay = true;
}

fn test_gameplay(
    mut commands: Commands,
    self_role: Res<SelfRole>,
    q_player: Query<(&PhysicPosition, &Player)>,
    q_cam: Single<(&Camera, &GlobalTransform)>,
    q_window: Single<&Window, With<PrimaryWindow>>,
    key_input_res: Res<ButtonInput<KeyCode>>,
    mouse_input_res: Res<ButtonInput<MouseButton>>,
    is_testing: Res<IsTestingGameplay>,
) {
    if !**is_testing {
        return;
    }

    let mut player_pos = Vector2::new(0., 0.);
    for (pos, player) in q_player {
        if player.role == **self_role {
            player_pos = **pos;
            break;
        }
    }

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
    pub left_player_input: Input,
    pub right_player_input: Input,
}

impl CurrentStepInputs {
    pub fn get_input(&self, role: &PlayerRole) -> &Input {
        match role {
            PlayerRole::Left => &self.left_player_input,
            PlayerRole::Right => &self.right_player_input,
        }
    }
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum PlayerRole {
    Left,
    Right,
}

#[derive(Debug, PartialEq, Eq, Clone, Resource, Deref)]
pub struct SelfRole(pub PlayerRole);

#[derive(Debug, Event)]
pub struct StartConnection {
    pub cert_digest: Vec<u8>,
    pub url: String,
}

fn on_next_frame(
    next_step: On<NextStepEvent>,
    mut commands: Commands,
    self_role: Res<SelfRole>,
    mut current_step_input: ResMut<CurrentStepInputs>,
    game_systems: Res<GameSystems>,
) {
    *current_step_input = match &**self_role {
        PlayerRole::Left => CurrentStepInputs {
            step: next_step.step,
            left_player_input: next_step.self_input.clone(),
            right_player_input: next_step.other_input.clone(),
        },
        PlayerRole::Right => CurrentStepInputs {
            step: next_step.step,
            left_player_input: next_step.other_input.clone(),
            right_player_input: next_step.self_input.clone(),
        },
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
