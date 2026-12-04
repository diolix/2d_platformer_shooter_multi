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

/// Profil du joueur unique : sert au chargement des sprites et au HUD.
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
