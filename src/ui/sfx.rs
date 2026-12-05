//! SFX procédural : des bips synthétisés en mémoire, **sans aucun fichier**.
//!
//! Porté depuis `../texture-shader/src/ui/sfx.rs` (voir `docs/plan-boutons.md`).
//!
//! Le type [`Blip`] est un asset décodable par un [`BlipDecoder`] qui implémente
//! `Iterator` + `Source`. Le décodeur est **fini** (il renvoie `None` après
//! `duration`) : c'est ce qui permet à `PlaybackSettings::DESPAWN` de nettoyer
//! l'entité audio. L'exemple `examples/audio/decodable.rs` de Bevy, lui, est
//! infini — ne pas le copier tel quel.
//!
//! Chaque lecture reçoit une **variation de pitch** (via la vitesse de lecture)
//! tirée d'un xorshift maison, pour éviter la répétition mécanique. Le tick de
//! survol est soumis à un **anti-rebond** posé dans `animate_faces`.
//!
//! Les sons sont déclenchés par les transitions exposées sur
//! [`ButtonFeedback`], donc **après** `animate_faces`.

use core::time::Duration;

use bevy::{
    audio::{AddAudioSource, ChannelCount, Decodable, SampleRate, Source},
    prelude::*,
    reflect::TypePath,
};

use super::{
    UiTheme,
    button::{ButtonFeedback, UiButton, animate_faces},
    motion::jitter,
};

/// Fréquence d'échantillonnage des bips.
const SAMPLE_RATE: u32 = 44_100;

/// Forme d'onde d'un [`Blip`].
#[derive(Clone, Copy, Debug)]
pub enum Wave {
    /// Créneaux : timbre sec, « 8 bits ».
    Square,
    /// Triangle : timbre plus doux.
    Triangle,
}

/// Un bip synthétisé, jouable sans fichier audio.
#[derive(Asset, TypePath, Clone)]
pub struct Blip {
    pub frequency: f32,
    pub duration: f32,
    pub volume: f32,
    pub wave: Wave,
}

/// Décodeur fini d'un [`Blip`].
pub struct BlipDecoder {
    /// Échantillon courant.
    sample: u32,
    /// Nombre total d'échantillons.
    total: u32,
    frequency: f32,
    volume: f32,
    wave: Wave,
    sample_rate: SampleRate,
}

impl BlipDecoder {
    /// Enveloppe attaque/relâche, pour éviter les clics en début et fin.
    fn envelope(t: f32) -> f32 {
        const ATTACK: f32 = 0.05;
        const RELEASE: f32 = 0.6;
        if t < ATTACK {
            t / ATTACK
        } else if t > RELEASE {
            ((1.0 - t) / (1.0 - RELEASE)).max(0.0)
        } else {
            1.0
        }
    }
}

impl Iterator for BlipDecoder {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.sample >= self.total {
            return None;
        }
        let t = self.sample as f32 / SAMPLE_RATE as f32;
        let phase = (t * self.frequency).fract();
        let raw = match self.wave {
            Wave::Square => {
                if phase < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
            Wave::Triangle => 4.0 * (phase - 0.5).abs() - 1.0,
        };
        let env = Self::envelope(self.sample as f32 / self.total as f32);
        self.sample += 1;
        Some(raw * env * self.volume)
    }
}

impl Source for BlipDecoder {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> ChannelCount {
        ChannelCount::new(1).unwrap()
    }

    fn sample_rate(&self) -> SampleRate {
        self.sample_rate
    }

    fn total_duration(&self) -> Option<Duration> {
        Some(Duration::from_secs_f32(
            self.total as f32 / SAMPLE_RATE as f32,
        ))
    }
}

impl Decodable for Blip {
    type Decoder = BlipDecoder;

    fn decoder(&self) -> BlipDecoder {
        BlipDecoder {
            sample: 0,
            total: (self.duration * SAMPLE_RATE as f32).max(1.0) as u32,
            frequency: self.frequency,
            volume: self.volume,
            wave: self.wave,
            sample_rate: SampleRate::new(SAMPLE_RATE).unwrap(),
        }
    }
}

/// Poignées des bips de la librairie.
#[derive(Resource)]
pub struct Sfx {
    /// Tick de survol : aigu, court et discret.
    hover: Handle<Blip>,
    /// Enfoncement : médium, sec.
    press: Handle<Blip>,
    /// Activation (relâchement) : grave et franc.
    click: Handle<Blip>,
    /// Refus (bouton désactivé) : très grave, sourd.
    refuse: Handle<Blip>,
}

/// État du générateur de pitch. Amorcé **non nul** (xorshift).
#[derive(Resource)]
struct SfxRng(u32);

impl Default for SfxRng {
    fn default() -> Self {
        Self(0x9E37_79B9)
    }
}

/// Branche les SFX procéduraux sur l'app.
pub struct SfxPlugin;

impl Plugin for SfxPlugin {
    fn build(&self, app: &mut App) {
        app.add_audio_source::<Blip>()
            .init_resource::<SfxRng>()
            .add_systems(Startup, setup_sfx)
            .add_systems(Update, button_sfx.after(animate_faces));
    }
}

fn setup_sfx(mut commands: Commands, mut blips: ResMut<Assets<Blip>>) {
    commands.insert_resource(Sfx {
        hover: blips.add(Blip {
            frequency: 1_200.0,
            duration: 0.03,
            volume: 0.22,
            wave: Wave::Square,
        }),
        press: blips.add(Blip {
            frequency: 700.0,
            duration: 0.04,
            volume: 0.30,
            wave: Wave::Square,
        }),
        click: blips.add(Blip {
            frequency: 320.0,
            duration: 0.08,
            volume: 0.45,
            wave: Wave::Triangle,
        }),
        refuse: blips.add(Blip {
            frequency: 120.0,
            duration: 0.05,
            volume: 0.40,
            wave: Wave::Triangle,
        }),
    });
}

/// Joue un son pour chaque transition de bouton de la frame.
///
/// `hover_started` / `press_started` sont des fronts d'une seule frame ; les
/// impulsions `activated` / `refused` sont **consommées** (remises à faux) pour
/// ne pas se rejouer.
fn button_sfx(
    mut commands: Commands,
    sfx: Option<Res<Sfx>>,
    theme: Res<UiTheme>,
    mut rng: ResMut<SfxRng>,
    mut buttons: Query<&mut ButtonFeedback, With<UiButton>>,
) {
    let Some(sfx) = sfx else {
        return;
    };
    for mut feedback in &mut buttons {
        if feedback.hover_started {
            play(&mut commands, &sfx.hover, &theme, &mut rng);
        }
        if feedback.press_started {
            play(&mut commands, &sfx.press, &theme, &mut rng);
        }
        if feedback.activated {
            feedback.activated = false;
            play(&mut commands, &sfx.click, &theme, &mut rng);
        }
        if feedback.refused {
            feedback.refused = false;
            play(&mut commands, &sfx.refuse, &theme, &mut rng);
        }
    }
}

fn play(commands: &mut Commands, blip: &Handle<Blip>, theme: &UiTheme, rng: &mut SfxRng) {
    let speed = 1.0 + jitter(&mut rng.0) * theme.pitch_variance;
    commands.spawn((
        AudioPlayer(blip.clone()),
        PlaybackSettings::DESPAWN.with_speed(speed),
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blip(duration: f32) -> Blip {
        Blip {
            frequency: 440.0,
            duration,
            volume: 1.0,
            wave: Wave::Square,
        }
    }

    #[test]
    fn decoder_is_finite() {
        let decoder = blip(0.05).decoder();
        let total = (0.05 * SAMPLE_RATE as f32) as usize;
        assert_eq!(decoder.count(), total);
    }

    #[test]
    fn total_duration_is_reported() {
        let decoder = blip(0.05).decoder();
        let duration = decoder.total_duration().expect("durée connue");
        assert!((duration.as_secs_f32() - 0.05).abs() < 1e-3);
    }

    #[test]
    fn samples_stay_in_range_and_fade_out() {
        let samples: Vec<f32> = blip(0.05).decoder().collect();
        assert!(samples.iter().all(|s| (-1.0..=1.0).contains(s)));
        // L'enveloppe ramène l'échantillon final près de zéro (≈ 1e-3, inaudible).
        assert!(samples.last().copied().unwrap().abs() < 5e-3);
    }
}
