use bevy::{
    color::palettes::tailwind::{GREEN_400, RED_400},
    prelude::*,
};

use crate::{GlobalState, PlayerRole, SelfRole, gameplay::Player};

pub struct InLobbyUiPlugin;

impl Plugin for InLobbyUiPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(GlobalState::InLobby), spawn_ui)
            .add_systems(OnExit(GlobalState::InLobby), despawn_ui)
            .add_systems(Update, handle_players_ready);
    }
}

#[derive(Debug, Component)]
struct RootNode;

#[derive(Debug, Component)]
struct PlayersContainer;

#[derive(Debug, Component)]
struct PlayerLabel;

#[derive(Debug, Component, Deref)]
struct PlayerReady(PlayerRole);

fn spawn_ui(mut commands: Commands, self_role: Res<SelfRole>) {
    commands.spawn((
        RootNode,
        Node {
            width: percent(100.),
            height: percent(100.),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        children![(
            Node {
                width: px(300.),
                height: px(500.),
                flex_direction: FlexDirection::Column,
                ..default()
            },
            BackgroundColor(Color::BLACK),
            children![(
                Node {
                    height: px(400),
                    width: percent(100.),
                    flex_direction: FlexDirection::Column,
                    justify_content: JustifyContent::SpaceAround,
                    ..default()
                },
                PlayersContainer,
                children![player_ui(**self_role)]
            )]
        )],
    ));
}

fn player_ui(player_role: PlayerRole) -> impl Bundle {
    let label = match player_role {
        PlayerRole::Left => "Player Left",
        PlayerRole::Right => "Player Right",
    };
    (
        Node {
            width: percent(100.),
            height: px(50.),
            ..default()
        },
        children![
            (
                Node {
                    width: percent(80.),
                    height: percent(100.),
                    ..default()
                },
                Text::new(label)
            ),
            (
                Node {
                    width: percent(20.),
                    height: percent(100.),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                children![(
                    PlayerReady(player_role),
                    Node {
                        width: px(50.),
                        height: px(50.),
                        ..default()
                    },
                    BackgroundColor(Color::from(RED_400))
                )]
            )
        ],
    )
}

fn handle_players_ready(
    q_ui: Query<(&PlayerReady, &mut BackgroundColor)>,
    q_player: Query<&Player>,
) {
    for (player_ready, mut bg) in q_ui {
        let player = q_player
            .iter()
            .find(|player| player.role == **player_ready)
            .unwrap();

        if player.ready {
            *bg = BackgroundColor(Color::from(GREEN_400));
        } else {
            *bg = BackgroundColor(Color::from(RED_400));
        }
    }
}

fn despawn_ui(mut commands: Commands, q: Single<Entity, With<RootNode>>) {
    commands.entity(*q).despawn();
}
