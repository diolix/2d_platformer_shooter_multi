//! Identité du joueur local.
//!
//! En solo, « qui je suis » est une constante du jeu, pas une donnée reçue du
//! serveur : un pseudo et une couleur, déclarés une fois au démarrage.

use bevy::prelude::*;
use strum_macros::{Display, EnumIter};

#[derive(Debug, PartialEq, Eq, Clone, Copy, EnumIter, Hash, Display)]
pub enum PlayerColor {
    Blue,
    Green,
    Red,
    Yellow,
}

impl PlayerColor {
    /// Couleur du placeholder procédural associé (il n'y a plus de sprite).
    pub fn to_color(self) -> Color {
        match self {
            PlayerColor::Blue => Color::srgb(0.20, 0.55, 0.95),
            PlayerColor::Green => Color::srgb(0.20, 0.80, 0.35),
            PlayerColor::Red => Color::srgb(0.90, 0.25, 0.25),
            PlayerColor::Yellow => Color::srgb(0.95, 0.80, 0.20),
        }
    }
}

/// Profil du joueur unique : sert à la couleur du placeholder et au HUD.
#[derive(Debug, Clone, Resource)]
pub struct LocalPlayerProfile {
    pub pseudo: String,
    pub color: PlayerColor,
}

impl Default for LocalPlayerProfile {
    fn default() -> Self {
        Self {
            pseudo: "Player".to_string(),
            color: PlayerColor::Blue,
        }
    }
}
