use bevy::{ecs::system::SystemId, prelude::*};

use crate::{
    gameplay::{gameplay_systems, handle_player_movements, setup_level},
    network::{NetworkPlugin, NextStepEvent, Step, input::Input},
    physics::{PhysicsPlugin, physics_systems},
    rendering::CustomRenderPlugin,
    ui::CustomUiPlugin,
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
            CustomUiPlugin,
        ))
        .init_resource::<IsTestingGameplay>()
        .init_resource::<GameSystems>()
        .init_resource::<CurrentStepInputs>()
        .add_systems(Startup, setup_level)
        .add_systems(FixedUpdate, test_gameplay)
        .add_observer(on_next_frame)
        .add_observer(on_test_gameplay)
        .run();
}

#[derive(Resource, Deref, DerefMut)]
struct GameSystems(Vec<SystemId>);

impl FromWorld for GameSystems {
    fn from_world(world: &mut World) -> Self {
        let mut systems = gameplay_systems(world);
        systems.append(&mut physics_systems(world));
        Self(systems)
    }
}

#[derive(Debug, Resource, Deref, DerefMut, Default)]
struct IsTestingGameplay(bool);

#[derive(Event)]
pub struct TestGamePlay;

fn on_test_gameplay(_: Trigger<TestGamePlay>, mut is_testing_gameplay: ResMut<IsTestingGameplay>) {
    **is_testing_gameplay = true;
}

fn test_gameplay(
    mut commands: Commands,
    input_res: Res<ButtonInput<KeyCode>>,
    is_testing: Res<IsTestingGameplay>,
) {
    if !**is_testing {
        return;
    }

    let input = Input::from_button_input(&input_res);
    commands.trigger(NextStepEvent {
        step: 0,
        self_input: input,
        other_input: Input::default(),
    });
}

#[derive(Debug, Resource, Default)]
pub struct CurrentStepInputs {
    pub step: Step,
    pub self_input: Input,
    pub other_input: Input,
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum PlayerRole {
    Left,
    Right,
}

#[derive(Debug, PartialEq, Eq, Clone, Resource, Deref)]
pub struct SelfRole(pub PlayerRole);

#[derive(Debug, Event)]
pub struct StartConnection {
    pub cert_digest: Vec<u8>,
}

fn on_next_frame(t: Trigger<NextStepEvent>, world: &mut World) {
    {
        let mut current_step_inputs = world.resource_mut::<CurrentStepInputs>();
        *current_step_inputs = CurrentStepInputs {
            step: t.step,
            self_input: t.self_input.clone(),
            other_input: t.other_input.clone(),
        };
    }

    let game_systems = (**world.resource::<GameSystems>()).clone();

    for id in game_systems.iter() {
        if let Some(e) = world.run_system(*id).err() {
            warn!("{:?}", e);
        }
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
        info!("nb lock_step for sec {nb_lock_step:?}");
        *nb_lock_step = 0;
    }
    *prev_time = time.elapsed_secs();
}
