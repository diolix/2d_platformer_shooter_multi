use bevy::{ecs::system::SystemId, prelude::*};
use nalgebra::Vector2;
use rapier2d::prelude::{ColliderBuilder, RigidBodyBuilder};

use crate::{
    network::{NetworkPlugin, NextStepEvent, Step, input::Input},
    physics::{PhysicPosition, PhysicsPlugin, PhysicsStates, Velocity, physics_systems},
    rendering::CustomRenderPlugin,
    ui::CustomUiPlugin,
};

mod network;
mod physics;
mod rendering;
mod ui;

const PLAYER_SPEED: f32 = 10.;
const SPACE_BETWEEN_PLAYERS: f32 = 30.;
const PLAYER_Y_POS: f32 = -20.;

fn main() {
    App::new()
        .add_plugins((
            DefaultPlugins,
            NetworkPlugin,
            PhysicsPlugin,
            CustomRenderPlugin,
            CustomUiPlugin,
        ))
        .init_resource::<GameSystems>()
        .init_resource::<CurrentStepInputs>()
        .add_systems(Startup, spawn_game_entities)
        .add_observer(on_next_frame)
        .run();
}

#[derive(Resource, Deref, DerefMut)]
struct GameSystems(Vec<SystemId>);

impl FromWorld for GameSystems {
    fn from_world(world: &mut World) -> Self {
        let mut systems = vec![world.register_system(handle_player_movements)];
        systems.append(&mut physics_systems(world));
        Self(systems)
    }
}

#[derive(Debug, Resource, Default)]
struct CurrentStepInputs {
    step: Step,
    self_input: Input,
    other_input: Input,
}

#[derive(Debug, PartialEq, Eq, Clone, Component)]
pub enum PlayerRole {
    Left,
    Right,
}

#[derive(Debug, PartialEq, Eq, Clone, Resource, Deref)]
struct SelfRole(PlayerRole);

#[derive(Debug, Event)]
pub struct StartConnection {
    pub cert_digest: Vec<u8>,
}

fn spawn_game_entities(mut commands: Commands, mut physics_state: ResMut<PhysicsStates>) {
    let position_left = Vector2::new(-SPACE_BETWEEN_PLAYERS, PLAYER_Y_POS);
    commands.spawn((
        Transform::from_translation(vec3(-SPACE_BETWEEN_PLAYERS, PLAYER_Y_POS, 0.)),
        PhysicPosition(position_left),
        PlayerRole::Left,
        physics_state.register_rb(
            RigidBodyBuilder::dynamic()
                .translation(position_left)
                .build(),
            ColliderBuilder::ball(1.).build(),
        ),
        Velocity::default(),
    ));

    let position_right = Vector2::new(SPACE_BETWEEN_PLAYERS, PLAYER_Y_POS);
    commands.spawn((
        Transform::from_translation(vec3(SPACE_BETWEEN_PLAYERS, PLAYER_Y_POS, 0.)),
        PhysicPosition(position_right),
        PlayerRole::Right,
        physics_state.register_rb(
            RigidBodyBuilder::dynamic()
                .translation(position_right)
                .build(),
            ColliderBuilder::ball(1.).build(),
        ),
        Velocity::default(),
    ));
}

fn handle_player_movements(
    q: Query<(&mut Velocity, &PlayerRole)>,
    step_inputs: Res<CurrentStepInputs>,
    self_role: Res<SelfRole>,
) {
    for (mut velocity, role) in q {
        let input = if *role == **self_role {
            step_inputs.self_input.clone()
        } else {
            step_inputs.other_input.clone()
        };

        let direction = input.direction();

        **velocity = direction * PLAYER_SPEED;
    }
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
