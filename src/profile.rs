//! Identité du joueur local.
//!
//! En solo, « qui je suis » est une constante du jeu, pas une donnée reçue du
//! serveur : une couleur, déclarée une fois au démarrage.
//!
//! Il n'y a plus de pseudo : il n'était lu que par la barre de vie du HUD, et
//! le joueur est immortel.
//!
//! La couleur ne teinte **plus le corps** du joueur (c'est un sprite, voir
//! `docs/plan-sprite-joueur.md`) : elle reste celle de son **point sur les
//! radars** (`game::map`).

use bevy::prelude::*;
use strum_macros::EnumIter;

#[derive(Debug, PartialEq, Eq, Clone, Copy, EnumIter, Hash)]
pub enum PlayerColor {
    Blue,
    Green,
    Red,
    Yellow,
}

impl PlayerColor {
    /// Couleur du **point du joueur sur les radars** (le corps est un sprite,
    /// il ne porte plus cette teinte).
    pub fn to_color(self) -> Color {
        match self {
            PlayerColor::Blue => Color::srgb(0.20, 0.55, 0.95),
            PlayerColor::Green => Color::srgb(0.20, 0.80, 0.35),
            PlayerColor::Red => Color::srgb(0.90, 0.25, 0.25),
            PlayerColor::Yellow => Color::srgb(0.95, 0.80, 0.20),
        }
    }
}

/// Profil du joueur unique : sert à la couleur de son point de radar.
#[derive(Debug, Clone, Resource, Default)]
pub struct LocalPlayerProfile {
    pub color: PlayerColor,
}

impl Default for PlayerColor {
    fn default() -> Self {
        PlayerColor::Blue
    }
}
