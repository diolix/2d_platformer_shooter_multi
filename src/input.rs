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
    canvas::{CANVAS_SIZE, ScreenCamera},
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

/// Position d'un point du plan du canvas (repère **écran**, centré, `y` vers le
/// haut) en pixels **image** (coin haut-gauche, `y` vers le bas).
///
/// Le sprite du canvas est posé à l'origine sur la caméra écran, un pixel image
/// par unité écran : le centre du canvas est donc `(0, 0)` et son coin
/// haut-gauche `(−160, +90)`. Cette conversion est ce qui rend les coordonnées
/// exploitables par [`Camera::viewport_to_world_2d`] de la caméra **monde**,
/// dont la cible fait justement `640×360` (elle ne connaît pas la fenêtre).
fn canvas_local_to_image(local: Vec2) -> Vec2 {
    Vec2::new(
        local.x + CANVAS_SIZE.x as f32 * 0.5,
        CANVAS_SIZE.y as f32 * 0.5 - local.y,
    )
}

pub fn update_local_input(
    q_game_cam: Single<(&Camera, &GlobalTransform), With<GameCamera>>,
    q_screen_cam: Single<(&Camera, &GlobalTransform), With<ScreenCamera>>,
    q_window: Single<&Window, With<PrimaryWindow>>,
    key_input_res: Res<ButtonInput<KeyCode>>,
    mouse_input_res: Res<ButtonInput<MouseButton>>,
    map: Res<MapState>,
    menu: Res<UpgradeMenuState>,
    mut local_input: ResMut<LocalInput>,
) {
    let cursor_pos = match q_window.cursor_position() {
        Some(cursor_viewport) => {
            // La souris est mesurée en pixels de **fenêtre** : seule la caméra
            // écran sait les lire. `viewport_to_world_2d` y donne la position
            // sur le plan du canvas (coordonnées écran centrées), que l'on
            // ramène en pixels image avant d'interroger la caméra **monde**.
            // Sans ce détour, la caméra monde (cible `640×360`) interprétait
            // les pixels de fenêtre comme des pixels de canvas : la visée
            // partait du coin de l'écran.
            let (screen_cam, screen_t) = q_screen_cam.into_inner();
            let canvas_local = screen_cam
                .viewport_to_world_2d(screen_t, cursor_viewport)
                .unwrap_or(Vec2::ZERO);
            let (game_cam, game_t) = q_game_cam.into_inner();
            game_cam
                .viewport_to_world_2d(game_t, canvas_local_to_image(canvas_local))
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

#[cfg(test)]
mod tests {
    use super::*;

    /// La conversion écran → image du canvas place bien le centre et les coins.
    ///
    /// C'est la pièce qui, cassée, faisait viser depuis le coin de l'écran : le
    /// curseur de la fenêtre était lu comme un pixel de canvas.
    #[test]
    fn canvas_local_to_image_maps_the_corners() {
        let half = Vec2::new(CANVAS_SIZE.x as f32 * 0.5, CANVAS_SIZE.y as f32 * 0.5);
        // Centre du canvas.
        assert_eq!(canvas_local_to_image(Vec2::ZERO), half);
        // Coin haut-gauche en repère écran (`y` vers le haut).
        assert_eq!(canvas_local_to_image(Vec2::new(-half.x, half.y)), Vec2::ZERO);
        // Coin bas-droit.
        assert_eq!(
            canvas_local_to_image(Vec2::new(half.x, -half.y)),
            Vec2::new(CANVAS_SIZE.x as f32, CANVAS_SIZE.y as f32)
        );
    }
}
