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
    GunShot,
    PlayerHit,
    PlayerDeath,
}

#[derive(Debug, Resource)]
struct AudioAssets {
    jump: Handle<AudioSource>,
    gun_shot: Handle<AudioSource>,
    player_hit: Handle<AudioSource>,
    player_death: Handle<AudioSource>,
}

impl AudioAssets {
    fn get_sound(&self, sound: &Sounds) -> Handle<AudioSource> {
        match sound {
            Sounds::Jump => self.jump.clone(),
            Sounds::GunShot => self.gun_shot.clone(),
            Sounds::PlayerHit => self.player_hit.clone(),
            Sounds::PlayerDeath => self.player_death.clone(),
        }
    }
}

impl FromWorld for AudioAssets {
    fn from_world(world: &mut World) -> Self {
        let jump = world.resource_mut::<AssetServer>().load("sound/jump.mp3");
        let gun_shot = world
            .resource_mut::<AssetServer>()
            .load("sound/gun_shot.mp3");
        let player_hit = world
            .resource_mut::<AssetServer>()
            .load("sound/player_hit.mp3");
        let player_death = world
            .resource_mut::<AssetServer>()
            .load("sound/player_death.mp3");
        Self {
            jump,
            gun_shot,
            player_hit,
            player_death,
        }
    }
}

fn on_play_sound(sound: On<PlaySound>, mut commands: Commands, sound_assets: Res<AudioAssets>) {
    let sound_asset = sound_assets.get_sound(&*sound);
    commands.spawn((AudioPlayer::new(sound_asset), PlaybackSettings::DESPAWN));
}
