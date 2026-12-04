mod in_match;

use bevy::prelude::*;

use crate::ui::in_match::InMatchUiPlugin;

pub struct GameUiPlugin;

impl Plugin for GameUiPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(InMatchUiPlugin);
    }
}
