use bevy::{color::palettes::tailwind::RED_400, prelude::*};
use shared::{ClientId, LobbyId};

use crate::{
    GlobalState, PlayerClient,
    game::player::{PLAYER_MAX_HP, Player},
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

fn spawn_match_ui(mut commands: Commands, q: Query<&PlayerClient>) {
    let clients_id: Vec<(ClientId, String)> = q
        .iter()
        .map(|player_client| (player_client.id.clone(), player_client.pseudo.clone()))
        .collect();

    commands.spawn((
        RootNode,
        Node {
            height: Val::Percent(100.),
            width: Val::Percent(100.),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Start,
            ..default()
        },
        Children::spawn((Spawn((
            Node {
                width: Val::Percent(80.),
                height: Val::Px(200.),
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                ..default()
            },
            Children::spawn(SpawnIter(
                clients_id
                    .into_iter()
                    .map(|(id, pseudo)| player_hp_ui(id, pseudo)),
            )),
        )),)),
    ));
}

#[derive(Debug, Component)]
struct PlayerHpUi {
    client_id: ClientId,
}

const MAX_HP_WIDTH: f32 = 140.;

fn player_hp_ui(client_id: ClientId, pseudo: String) -> impl Bundle {
    let text = pseudo;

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
                PlayerHpUi { client_id },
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
    for (player_ui, mut node) in q_ui {
        match q_player
            .iter()
            .find(|player| player.id == player_ui.client_id)
        {
            Some(player) => {
                let percent_hp = player.hp / PLAYER_MAX_HP;
                node.width = px(MAX_HP_WIDTH * percent_hp);
            }
            None => node.width = px(0.),
        }
    }
}

fn despawn_ui(mut commands: Commands, q: Single<Entity, With<RootNode>>) {
    commands.entity(*q).despawn();
}
