use std::collections::HashMap;

use bevy::prelude::*;
use nalgebra::Vector2;
use shared::CustomSerialisation;

use crate::network::Step;

pub const INPUT_SIZE: usize = 1;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Input {
    pub left: bool,
    pub up: bool,
    pub right: bool,
    pub down: bool,
}

impl Input {
    pub fn new(left: bool, up: bool, right: bool, down: bool) -> Self {
        Self {
            left,
            up,
            right,
            down,
        }
    }

    pub fn direction(&self) -> Vector2<f32> {
        let mut res = Vector2::new(0.0, 0.0);

        if self.left {
            res -= Vector2::x();
        }
        if self.up {
            res += Vector2::y();
        }
        if self.right {
            res += Vector2::x();
        }
        if self.down {
            res -= Vector2::y();
        }

        res
    }
}

impl CustomSerialisation<Input> for Input {
    fn serialise(&self) -> Vec<u8> {
        vec![
            (self.left as u8) << 0
                | (self.up as u8) << 1
                | (self.right as u8) << 2
                | (self.down as u8) << 3,
        ]
    }

    fn deserialize(mut bytes: Vec<u8>) -> Self {
        let byte = bytes.pop().unwrap();
        Self {
            left: (byte & (1 << 0)) != 0,
            up: (byte & (1 << 1)) != 0,
            right: (byte & (1 << 2)) != 0,
            down: (byte & (1 << 3)) != 0,
        }
    }
}

#[derive(Resource, Deref, DerefMut, Default)]
pub struct CurrentInputStep(pub Step);

#[derive(Debug, Resource, Deref, DerefMut, Default)]
pub struct SelfPlayoutInputBuffer(HashMap<Step, Input>);

pub fn feed_playout_buffer(
    input_res: Res<ButtonInput<KeyCode>>,
    mut playout_buffer: ResMut<SelfPlayoutInputBuffer>,
    mut input_step: ResMut<CurrentInputStep>,
) {
    // when the buffer is full, we ignore incoming input
    // meaning when there is a huge lag, new input are ignored
    // and when the connection resumed all the input in the buffer
    // will be played
    if playout_buffer.len() > 2 {
        return;
    }

    // it is important to increment input step before inserting it into playout_buffer
    // because steps start at 0
    **input_step += 1;

    let mut input = Input::default();
    // if input_res.pressed(KeyCode::KeyA) {
    //     input.left = true;
    // }
    // if input_res.pressed(KeyCode::KeyW) {
    //     input.up = true;
    // }
    // if input_res.pressed(KeyCode::KeyD) {
    //     input.right = true;
    // }
    // if input_res.pressed(KeyCode::KeyS) {
    //     input.down = true;
    // }
    input = Input {
        left: false,
        up: true,
        right: false,
        down: false,
    };
    playout_buffer.insert(**input_step, input);
}
