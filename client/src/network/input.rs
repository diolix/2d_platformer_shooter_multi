use bevy::prelude::*;

use bincode::{Decode, Encode, config};
use nalgebra::{RealField, Vector2};
use shared::CustomSerialisation;

#[derive(Debug, Default, Decode, Encode, Clone, PartialEq)]
pub struct Input {
    pub left: bool,
    pub right: bool,
    pub jump: bool,
    pub shoot: bool,
    pub gun_rotation: f32,
}

impl CustomSerialisation<Input> for Input {
    fn serialise(&self) -> Vec<u8> {
        bincode::encode_to_vec(self, config::standard()).unwrap()
    }

    fn deserialize(bytes: Vec<u8>) -> (Self, usize) {
        bincode::decode_from_slice(&bytes, config::standard()).unwrap()
    }
}

impl Input {
    pub fn new(
        key_input_res: &ButtonInput<KeyCode>,
        mouse_input_res: &ButtonInput<MouseButton>,
        mouse_pos: &Vector2<f32>,
        player_pos: &Vector2<f32>,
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

        let vec = mouse_pos - player_pos;
        input.gun_rotation = RealField::atan2(vec.y, vec.x);

        return input;
    }
}
