//! Économie du joueur : le **minerai** et les **améliorations** qu'il achète.
//!
//! Le joueur gagne `1` minerai par astéroïde détruit — au laser comme à la
//! grenade (voir `game::asteroid::on_asteroid_take_damage`). Il le dépense dans
//! le menu level-up (`game::ui`, `Tab`) sur **trois pistes indépendantes** :
//! dégât laser, capacité du jetpack, dégât grenade.
//!
//! Le `n`-ième niveau d'une piste coûte `n` minerais (1, 2, 3…), donc le coût
//! du **prochain** niveau vaut `niveau + 1`. Les pistes ne partagent pas leur
//! compteur : monter le laser ne rend pas le fuel plus cher.
//!
//! Chaque piste expose un **gain** que son sous-système applique à sa constante
//! de base (voir [`Inventory::laser_break_multiplier`], [`Inventory::extra_fuel`]
//! et [`Inventory::bonus_grenade_damage`]) : les constantes de `game::player`,
//! `game::weapon` et `game::explosion` restent les valeurs **de base** (niveau
//! 0), et les tests qui les figent restent valides.
//!
//! Tout vit en mémoire : il n'y a **aucune persistance** (le projet n'a pas de
//! système de sauvegarde). Un lancement neuf repart à zéro.

use bevy::prelude::*;

pub struct UpgradePlugin;

impl Plugin for UpgradePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Inventory>();
    }
}

/// Une des trois pistes d'amélioration, dans l'ordre d'affichage du menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpgradeKind {
    /// Dégât laser : accélère le brisage (`LASER_BREAK_PER_SECOND`), donc le
    /// temps de casse d'un rocher.
    Laser,
    /// Capacité du réservoir du jetpack.
    Fuel,
    /// Dégât des explosions de grenade.
    Grenade,
}

impl UpgradeKind {
    /// Les trois pistes, dans l'ordre du menu et celui de [`Inventory::levels`].
    pub const ALL: [UpgradeKind; 3] = [
        UpgradeKind::Laser,
        UpgradeKind::Fuel,
        UpgradeKind::Grenade,
    ];

    /// Libellé affiché dans le menu.
    ///
    /// **ASCII pur volontairement** : la police par défaut embarquée dans Bevy
    /// (`FiraMono-subset.ttf`) est un sous-ensemble limité à `U+0020..=U+007E`,
    /// donc un `é` ou un tiret cadratin s'afficherait comme un vide. Voir le
    /// test `labels_are_ascii`.
    pub fn label(self) -> &'static str {
        match self {
            UpgradeKind::Laser => "Degat laser",
            UpgradeKind::Fuel => "Fuel jetpack",
            UpgradeKind::Grenade => "Degat grenade",
        }
    }

    /// Indice stable dans [`Inventory::levels`].
    fn index(self) -> usize {
        match self {
            UpgradeKind::Laser => 0,
            UpgradeKind::Fuel => 1,
            UpgradeKind::Grenade => 2,
        }
    }
}

/// Part de brisage ajoutée par niveau de laser (`+20 %`).
pub const LASER_BREAK_PER_LEVEL: f32 = 0.20;
/// Fuel ajouté à la capacité du réservoir par niveau.
pub const JETPACK_FUEL_PER_LEVEL: f32 = 25.;
/// Dégâts ajoutés à la grenade par niveau.
pub const GRENADE_DAMAGE_PER_LEVEL: f32 = 1.;

/// Minerai amassé et niveaux achetés. Une seule instance : le jeu est solo.
#[derive(Debug, Resource, Default)]
pub struct Inventory {
    minerals: u32,
    /// Niveaux des trois pistes, indexés par [`UpgradeKind::index`].
    levels: [u32; 3],
}

impl Inventory {
    /// Minerai disponible.
    pub fn minerals(&self) -> u32 {
        self.minerals
    }

    /// Crédite `amount` minerais (le gain d'un astéroïde détruit vaut `1`).
    pub fn add_minerals(&mut self, amount: u32) {
        self.minerals += amount;
    }

    /// Niveau atteint sur une piste.
    pub fn level(&self, kind: UpgradeKind) -> u32 {
        self.levels[kind.index()]
    }

    /// Coût du **prochain** niveau : `niveau + 1`.
    pub fn cost(&self, kind: UpgradeKind) -> u32 {
        self.level(kind) + 1
    }

    /// Vrai si le solde couvre [`Self::cost`].
    pub fn can_afford(&self, kind: UpgradeKind) -> bool {
        self.minerals >= self.cost(kind)
    }

    /// Achète le prochain niveau si le solde suffit, et renvoie si l'achat a eu
    /// lieu. Un achat refusé ne touche à rien.
    pub fn buy(&mut self, kind: UpgradeKind) -> bool {
        let cost = self.cost(kind);
        if self.minerals < cost {
            return false;
        }

        self.minerals -= cost;
        self.levels[kind.index()] += 1;
        true
    }

    /// Multiplicateur de brisage du laser (`1` à niveau 0).
    pub fn laser_break_multiplier(&self) -> f32 {
        1. + LASER_BREAK_PER_LEVEL * self.level(UpgradeKind::Laser) as f32
    }

    /// Fuel ajouté à la capacité du réservoir (nul à niveau 0).
    pub fn extra_fuel(&self) -> f32 {
        JETPACK_FUEL_PER_LEVEL * self.level(UpgradeKind::Fuel) as f32
    }

    /// Dégâts ajoutés à la grenade (nuls à niveau 0).
    pub fn bonus_grenade_damage(&self) -> f32 {
        GRENADE_DAMAGE_PER_LEVEL * self.level(UpgradeKind::Grenade) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Au départ : rien, et les effets sont ceux des constantes de base.
    #[test]
    fn a_fresh_inventory_is_empty_and_neutral() {
        let inventory = Inventory::default();
        assert_eq!(inventory.minerals(), 0);

        for kind in UpgradeKind::ALL {
            assert_eq!(inventory.level(kind), 0);
        }
        assert_eq!(inventory.laser_break_multiplier(), 1.);
        assert_eq!(inventory.extra_fuel(), 0.);
        assert_eq!(inventory.bonus_grenade_damage(), 0.);
    }

    /// Le coût du prochain niveau vaut `niveau + 1` : 1, 2, 3… sur une même
    /// piste, et chaque piste a son propre compteur.
    #[test]
    fn cost_is_one_then_two_then_three() {
        let mut inventory = Inventory::default();
        inventory.add_minerals(6);

        assert_eq!(inventory.cost(UpgradeKind::Laser), 1);
        assert!(inventory.buy(UpgradeKind::Laser));
        assert_eq!(inventory.cost(UpgradeKind::Laser), 2);
        assert!(inventory.buy(UpgradeKind::Laser));
        assert_eq!(inventory.cost(UpgradeKind::Laser), 3);

        // Les autres pistes n'ont pas bougé.
        assert_eq!(inventory.cost(UpgradeKind::Fuel), 1);
        assert_eq!(inventory.level(UpgradeKind::Laser), 2);
        assert_eq!(inventory.minerals(), 6 - 1 - 2);
    }

    /// Sans solde suffisant, l'achat échoue et ne consomme rien.
    #[test]
    fn buying_without_funds_changes_nothing() {
        let mut inventory = Inventory::default();
        assert!(!inventory.can_afford(UpgradeKind::Fuel));
        assert!(!inventory.buy(UpgradeKind::Fuel));
        assert_eq!(inventory.level(UpgradeKind::Fuel), 0);
        assert_eq!(inventory.minerals(), 0);
    }

    /// La police par défaut de Bevy ne couvre que l'ASCII imprimable : un
    /// libellé accentué s'afficherait comme un trou. On verrouille donc
    /// l'invariant ici, pour qu'un « Dégât » ajouté par erreur casse le test.
    #[test]
    fn labels_are_ascii() {
        for kind in UpgradeKind::ALL {
            assert!(
                kind.label().is_ascii(),
                "le libellé {:?} doit rester ASCII (police embarquée) : {}",
                kind,
                kind.label()
            );
        }
    }

    /// Les effets suivent les constantes par niveau.
    #[test]
    fn effects_scale_with_the_level() {
        let mut inventory = Inventory::default();
        inventory.add_minerals(100);

        inventory.buy(UpgradeKind::Laser);
        inventory.buy(UpgradeKind::Fuel);
        inventory.buy(UpgradeKind::Grenade);

        assert!((inventory.laser_break_multiplier() - (1. + LASER_BREAK_PER_LEVEL)).abs() < 1e-6);
        assert!((inventory.extra_fuel() - JETPACK_FUEL_PER_LEVEL).abs() < 1e-6);
        assert!((inventory.bonus_grenade_damage() - GRENADE_DAMAGE_PER_LEVEL).abs() < 1e-6);
    }
}
