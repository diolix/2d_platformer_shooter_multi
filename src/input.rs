//! Entrée du joueur local.
//!
//! Il n'y a plus de `HashMap<ClientId, Input>` ni de paquet réseau : le jeu est
//! solo, il n'existe donc qu'**un** flux d'entrée. Ce module le produit et
//! l'expose comme ressource `LocalInput`, que les systèmes de jeu lisent.
//!
//! `update_local_input` tourne dans `FixedPreUpdate` : l'entrée est échantillonnée
//! juste avant le pas fixe qui la consomme.

use bevy::{prelude::*, window::PrimaryWindow};

use crate::{
    camera::GameCamera,
    game::{map::MapState, ui::UpgradeMenuState},
};

/// Actions du joueur pour un pas donné.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Input {
    pub left: bool,
    pub right: bool,
    pub jump: bool,
    pub shoot: bool,
    /// Position de la souris dans le monde (repère caméra 2D).
    pub mouse_pos: Vec2,
}

/// Entrée du joueur local, rafraîchie à chaque pas fixe.
#[derive(Debug, Default, Resource, Deref, DerefMut)]
pub struct LocalInput(pub Input);

pub fn update_local_input(
    q_cam: Single<(&Camera, &GlobalTransform), With<GameCamera>>,
    q_window: Single<&Window, With<PrimaryWindow>>,
    key_input_res: Res<ButtonInput<KeyCode>>,
    mouse_input_res: Res<ButtonInput<MouseButton>>,
    map: Res<MapState>,
    menu: Res<UpgradeMenuState>,
    mut local_input: ResMut<LocalInput>,
) {
    let cursor_pos = match q_window.cursor_position() {
        Some(cursor_viewport) => {
            let (cam, cam_t) = q_cam.into_inner();
            cam.viewport_to_world_2d(cam_t, cursor_viewport)
                .unwrap_or(Vec2::ZERO)
        }
        None => Vec2::ZERO,
    };

    local_input.0 = create_input_for_local_player(&key_input_res, &mouse_input_res, cursor_pos);

    // Carte ou menu ouvert : le monde continue de tourner, mais le joueur ne
    // peut plus agir. On garde `mouse_pos` pour ne pas le faire pivoter vers
    // l'origine.
    if map.open || menu.open {
        local_input.0.left = false;
        local_input.0.right = false;
        local_input.0.jump = false;
        local_input.0.shoot = false;
    }
}

pub fn create_input_for_local_player(
    key_input_res: &ButtonInput<KeyCode>,
    mouse_input_res: &ButtonInput<MouseButton>,
    mouse_pos: Vec2,
) -> Input {
    let mut input = Input::default();
    if key_input_res.pressed(KeyCode::KeyA) {
        input.left = true;
    }
    if key_input_res.pressed(KeyCode::KeyD) {
        input.right = true;
    }
    if key_input_res.pressed(KeyCode::Space) {
        input.jump = true;
    }
    if mouse_input_res.pressed(MouseButton::Left) {
        input.shoot = true;
    }

    input.mouse_pos = mouse_pos;

    input
}
