use bevy::prelude::*;

use nalgebra::Vector2;
use shared::{Input, SerializedVector2};

pub fn create_input_for_local_player(
    key_input_res: &ButtonInput<KeyCode>,
    mouse_input_res: &ButtonInput<MouseButton>,
    mouse_pos: &Vector2<f32>,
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

    // let vec = mouse_pos - player_pos;
    // input.gun_rotation = RealField::atan2(vec.y, vec.x);
    input.mouse_pos = SerializedVector2 {
        x: mouse_pos.x,
        y: mouse_pos.y,
    };

    return input;
}
