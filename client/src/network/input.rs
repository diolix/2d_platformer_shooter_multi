use bevy::prelude::*;

use shared::CustomSerialisation;

pub const INPUT_SIZE: usize = 1;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Input {
    pub left: bool,
    pub right: bool,
    pub jump: bool,
}

impl CustomSerialisation<Input> for Input {
    fn serialise(&self) -> Vec<u8> {
        vec![(self.left as u8) << 0 | (self.right as u8) << 1 | (self.jump as u8) << 2]
    }

    fn deserialize(mut bytes: Vec<u8>) -> Self {
        let byte = bytes.pop().unwrap();
        Self {
            left: (byte & (1 << 0)) != 0,
            right: (byte & (1 << 1)) != 0,
            jump: (byte & (1 << 2)) != 0,
        }
    }
}

impl Input {
    pub fn from_button_input(input_res: &ButtonInput<KeyCode>) -> Input {
        let mut input = Input::default();
        if input_res.pressed(KeyCode::KeyA) {
            input.left = true;
        }
        if input_res.pressed(KeyCode::KeyD) {
            input.right = true;
        }
        if input_res.pressed(KeyCode::Space) {
            input.jump = true;
        }
        return input;
    }
}
