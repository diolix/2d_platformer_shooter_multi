use bevy::{color::palettes::tailwind::RED_400, prelude::*};

use crate::{
    game::player::{PLAYER_MAX_HP, Player},
    profile::LocalPlayerProfile,
};

pub struct InMatchUiPlugin;

impl Plugin for InMatchUiPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_match_ui)
            .add_systems(Update, update_player_hp);
    }
}

#[derive(Debug, Component)]
struct RootNode;

fn spawn_match_ui(mut commands: Commands, profile: Res<LocalPlayerProfile>) {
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
            Children::spawn(Spawn(player_hp_ui(profile.pseudo.clone()))),
        )),)),
    ));
}

/// Barre de vie du joueur unique.
#[derive(Debug, Component)]
struct PlayerHpUi;

const MAX_HP_WIDTH: f32 = 140.;

fn player_hp_ui(pseudo: String) -> impl Bundle {
    (
        Node {
            height: px(60.),
            width: px(MAX_HP_WIDTH),
            flex_direction: FlexDirection::Column,
            justify_content: JustifyContent::SpaceBetween,
            ..default()
        },
        children![
            Text::new(pseudo),
            (
                PlayerHpUi,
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

fn update_player_hp(mut q_ui: Query<&mut Node, With<PlayerHpUi>>, q_player: Query<&Player>) {
    let player = q_player.iter().next();

    for mut node in &mut q_ui {
        node.width = px(match player {
            Some(player) => MAX_HP_WIDTH * (player.hp / PLAYER_MAX_HP).clamp(0., 1.),
            // Le joueur est mort et attend de réapparaître : barre vide.
            None => 0.,
        });
    }
}
