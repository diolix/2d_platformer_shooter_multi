//! Librairie UI : un bouton pixel, profond, animé et sonore.
//!
//! Portée depuis `../texture-shader/src/ui/` (voir `docs/plan-boutons.md`). Elle
//! reste de l'**UI Bevy native** (`bevy_ui`), rendue par la caméra de jeu qui
//! porte `IsDefaultUiCamera`. Le « pixel » vient du style : tailles entières,
//! `FontSmoothing::None` si une police pixel est fournie, palette réduite.
//!
//! Contenu :
//! - [`UiTheme`] : jetons de style et de mouvement ;
//! - [`UiFont`] : police si `assets/fonts/NotoSansMono-Regular.ttf` existe,
//!   sinon repli sur la police par défaut embarquée ;
//! - [`button`] : le widget bouton, avec profondeur / squash / pop / flash ;
//! - [`sfx`] : bips synthétisés (aucun fichier audio).
//!
//! Le widget est utilisé par le menu d'améliorations (`crate::game::ui`).

mod button;
mod motion;
mod sfx;

pub use button::{Face, Label, UiButton, button, register_observers};

use bevy::{
    prelude::*,
    text::{FontSmoothing, FontSource},
};

use motion::SpringParams;

/// Jetons de style et de mouvement partagés par les widgets.
#[derive(Resource)]
pub struct UiTheme {
    // Couleurs
    pub bg: Color,
    pub bg_hover: Color,
    pub bg_press: Color,
    pub bg_disabled: Color,
    pub border: Color,
    pub border_hover: Color,
    pub border_disabled: Color,
    pub text: Color,
    /// Teinte du flash d'activation.
    pub flash_color: Color,

    // Survol
    /// Gain de `scale` au survol.
    pub hover_gain: f32,
    /// Vitesse de lissage du survol (par seconde).
    pub hover_rate: f32,

    // Enfoncement / déformation (face seule)
    /// Vitesse de lissage de l'enfoncement (par seconde).
    pub press_rate: f32,
    /// Étalement horizontal à l'appui.
    pub squash_x: f32,
    /// Écrasement vertical à l'appui.
    pub squash_y: f32,
    /// Gain de l'anticipation (étirement bref avant l'appui).
    pub anticipate: f32,
    /// Durée de l'anticipation, en secondes.
    pub anticipate_time: f32,
    /// Descente de la face à l'appui, en pixels.
    pub press_sink: f32,

    // Profondeur
    pub shadow_color: Color,
    /// Décalage de l'ombre au repos, en pixels.
    pub shadow_offset: Vec2,
    /// Étalement de l'ombre, en pixels.
    pub shadow_spread: f32,

    // Pop (ressort)
    pub spring: SpringParams,
    /// Vitesse initiale du pop d'activation (≈ amplitude du dépassement).
    pub pop_impulse: f32,

    // Flash
    /// Durée du flash d'activation, en secondes.
    pub flash_time: f32,

    // Refus (bouton désactivé)
    /// Amplitude de la secousse de refus, en pixels.
    pub refuse_amplitude: f32,
    /// Durée de la secousse de refus, en secondes.
    pub refuse_time: f32,

    // Dimensions
    /// Largeur **minimale** d'un bouton, en pixels logiques : le bouton grandit
    /// au-delà si le libellé et le padding le demandent.
    pub button_width: f32,
    /// Hauteur **minimale** d'un bouton, en pixels logiques.
    pub button_height: f32,
    /// Padding interne d'un bouton (x = horizontal, y = vertical), en pixels
    /// logiques : l'air entre le libellé et la bordure.
    pub button_padding: Vec2,
    /// Épaisseur de bordure d'un bouton, en pixels logiques.
    pub button_border: f32,

    // Typographie
    /// Taille de police entière, en pixels logiques.
    pub font_size: f32,

    // Son
    /// Intervalle minimal entre deux ticks de survol, en secondes (anti-rebond).
    pub tick_throttle: f32,
    /// Variation relative du pitch appliquée à chaque lecture.
    pub pitch_variance: f32,
}

impl Default for UiTheme {
    fn default() -> Self {
        Self {
            bg: Color::srgb(0.16, 0.17, 0.22),
            bg_hover: Color::srgb(0.26, 0.29, 0.37),
            bg_press: Color::srgb(0.20, 0.44, 0.28),
            bg_disabled: Color::srgb(0.13, 0.13, 0.16),
            border: Color::srgb(0.42, 0.44, 0.52),
            border_hover: Color::srgb(0.88, 0.89, 0.95),
            border_disabled: Color::srgb(0.22, 0.22, 0.26),
            text: Color::srgb(0.93, 0.93, 0.97),
            flash_color: Color::srgb(1.0, 0.97, 0.88),

            hover_gain: 0.06,
            hover_rate: 18.0,

            press_rate: 30.0,
            squash_x: 0.06,
            squash_y: 0.08,
            anticipate: 0.03,
            anticipate_time: 0.05,
            press_sink: 3.0,

            shadow_color: Color::srgba(0.0, 0.0, 0.0, 0.55),
            shadow_offset: Vec2::new(0.0, 3.0),
            shadow_spread: 0.0,

            spring: SpringParams::default(),
            pop_impulse: 1.6,

            flash_time: 0.08,

            refuse_amplitude: 4.0,
            refuse_time: 0.12,

            // Élargi depuis 220 : les libellés d'amélioration portent le niveau
            // et le coût, et doivent tenir sur une ligne (voir le plan).
            button_width: 320.0,
            button_height: 52.0,
            button_padding: Vec2::new(28.0, 16.0),
            button_border: 4.0,

            font_size: 20.0,

            tick_throttle: 0.06,
            pitch_variance: 0.05,
        }
    }
}

/// Police des widgets.
///
/// `Handle` du TTF si `assets/fonts/NotoSansMono-Regular.ttf` est présent,
/// sinon la police par défaut de Bevy (FiraMono embarqué). Le repli évite un
/// asset manquant.
///
/// [`smoothing`](Self::smoothing) suit la police : `None` (bords nets) n'a de
/// sens qu'avec un TTF **pixel** ; sur une police lissée, désactiver
/// l'antialiasing rend les lettres rugueuses.
#[derive(Resource)]
pub struct UiFont {
    pub source: FontSource,
    /// Lissage à appliquer aux nœuds texte bâtis par la librairie.
    pub smoothing: FontSmoothing,
}

impl Default for UiFont {
    fn default() -> Self {
        Self {
            source: FontSource::default(),
            smoothing: FontSmoothing::AntiAliased,
        }
    }
}

/// Branche la librairie UI sur l'app.
pub struct UiPlugin;

impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<UiTheme>()
            .add_systems(Startup, load_font)
            .add_systems(Update, button::animate_faces)
            .add_plugins(sfx::SfxPlugin);
        button::register_observers(app);
    }
}

/// Chemin disque (pour tester la présence) et chemin d'asset (pour le chargement).
///
/// Le fichier est une **monospace lissée** (`NotoSansMono`), pas une police
/// pixel : voir `docs/plan-boutons.md`, point ouvert « bords pixel nets ».
const FONT_FILE: &str = "assets/fonts/NotoSansMono-Regular.ttf";
const FONT_ASSET: &str = "fonts/NotoSansMono-Regular.ttf";

fn load_font(mut commands: Commands, asset_server: Res<AssetServer>) {
    let font = if std::path::Path::new(FONT_FILE).is_file() {
        UiFont {
            source: FontSource::from(asset_server.load(FONT_ASSET)),
            smoothing: FontSmoothing::AntiAliased,
        }
    } else {
        info!(
            "{FONT_FILE} absent : texte en FiraMono lissée. Déposer un TTF \
             pour changer de police."
        );
        UiFont::default()
    };
    commands.insert_resource(font);
}
