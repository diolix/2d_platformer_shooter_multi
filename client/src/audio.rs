use bevy::prelude::*;

pub struct GameAudioPlugin;

impl Plugin for GameAudioPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AudioAssets>()
            .add_observer(on_play_sound);
    }
}

#[derive(Debug, Event, Deref)]
pub struct PlaySound(pub Sounds);

#[derive(Debug)]
pub enum Sounds {
    Jump,
}

#[derive(Debug, Resource)]
struct AudioAssets {
    jump_sound: Handle<AudioSource>,
}

impl AudioAssets {
    fn get_sound(&self, sound: &Sounds) -> Handle<AudioSource> {
        match sound {
            Sounds::Jump => self.jump_sound.clone(),
        }
    }
}

impl FromWorld for AudioAssets {
    fn from_world(world: &mut World) -> Self {
        let jump_sound = world.resource_mut::<AssetServer>().load("sound/jump.mp3");
        Self { jump_sound }
    }
}

fn on_play_sound(sound: On<PlaySound>, mut commands: Commands, sound_assets: Res<AudioAssets>) {
    let sound_asset = sound_assets.get_sound(&*sound);
    commands.spawn((AudioPlayer::new(sound_asset), PlaybackSettings::DESPAWN));
}
