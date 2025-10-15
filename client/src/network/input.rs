use bevy::prelude::*;

use nalgebra::{RealField, Vector2};
use shared::CustomSerialisation;

pub const INPUT_SIZE: usize = 5;

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Input {
    pub left: bool,
    pub right: bool,
    pub jump: bool,
    pub shoot: bool,
    pub gun_rotation: f32,
}

impl CustomSerialisation<Input> for Input {
    fn serialise(&self) -> Vec<u8> {
        let mut res = vec![
            (self.left as u8) << 0
                | (self.right as u8) << 1
                | (self.jump as u8) << 2
                | (self.shoot as u8) << 3,
        ];
        res.append(&mut self.gun_rotation.to_be_bytes().to_vec());
        res
    }

    fn deserialize(bytes: Vec<u8>) -> (Self, usize) {
        let input_byte = bytes[0];
        let gun_rotation_bytes: [u8; 4] = bytes[1..5].try_into().expect("Not enough bytes for f32");
        (
            Self {
                left: (input_byte & (1 << 0)) != 0,
                right: (input_byte & (1 << 1)) != 0,
                jump: (input_byte & (1 << 2)) != 0,
                shoot: (input_byte & (1 << 3)) != 0,
                gun_rotation: f32::from_be_bytes(gun_rotation_bytes),
            },
            INPUT_SIZE,
        )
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
