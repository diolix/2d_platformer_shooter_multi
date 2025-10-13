use bevy::{color::palettes::tailwind::RED_400, prelude::*};

use crate::{
    GlobalState, PlayerRole,
    gameplay::{PLAYER_MAX_HP, Player},
};

pub struct InMatchUiPlugin;

impl Plugin for InMatchUiPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(GlobalState::InMatch), spawn_match_ui)
            .add_systems(OnEnter(GlobalState::InLocalTesting), spawn_match_ui)
            .add_systems(OnExit(GlobalState::InMatch), despawn_ui)
            .add_systems(OnExit(GlobalState::InLocalTesting), despawn_ui)
            .add_systems(Update, update_player_hp);
    }
}

#[derive(Debug, Component)]
struct RootNode;

fn spawn_match_ui(mut commands: Commands) {
    commands.spawn((
        RootNode,
        Node {
            height: Val::Percent(100.),
            width: Val::Percent(100.),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::End,
            ..default()
        },
        children![(
            Node {
                width: Val::Percent(80.),
                height: Val::Px(200.),
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                ..default()
            },
            children![
                player_hp_ui(PlayerRole::Left),
                player_hp_ui(PlayerRole::Right),
            ],
        ),],
    ));
}

#[derive(Debug, Component, Deref)]
struct PlayerHpUi(PlayerRole);

const MAX_HP_WIDTH: f32 = 140.;

fn player_hp_ui(player: PlayerRole) -> impl Bundle {
    let text = match player {
        PlayerRole::Left => "Player 1",
        PlayerRole::Right => "Player 2",
    };

    (
        Node {
            height: px(60.),
            width: px(MAX_HP_WIDTH),
            flex_direction: FlexDirection::Column,
            justify_content: JustifyContent::SpaceBetween,
            ..default()
        },
        children![
            Text::new(text),
            (
                PlayerHpUi(player),
                Node {
                    height: Val::Px(30.),
                    width: Val::Px(MAX_HP_WIDTH),
                    ..default()
                },
                BackgroundColor(Color::from(RED_400))
            )
        ],
    )
}

fn update_player_hp(
    q_ui: Query<(&PlayerHpUi, &mut Node), Without<Player>>,
    q_player: Query<&Player>,
) {
    for (player_hp_ui, mut node) in q_ui {
        let player_hp = q_player
            .iter()
            .find(|player| player.role == **player_hp_ui)
            .unwrap()
            .hp;

        let percent_hp = player_hp / PLAYER_MAX_HP;
        node.width = px(MAX_HP_WIDTH * percent_hp);
        info!("percent {percent_hp}");
    }
}

fn despawn_ui(mut commands: Commands, q: Single<Entity, With<RootNode>>) {
    commands.entity(*q).despawn();
}
