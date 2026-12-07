//! Économie du joueur : le **minerai**, le **graphe d'améliorations** et les
//! effets qu'il débloque.
//!
//! Le joueur gagne `1` minerai par astéroïde détruit — au laser comme à la
//! grenade (voir `game::asteroid::on_asteroid_take_damage`). Il le dépense dans
//! le menu (`game::ui`, `Tab`) sur les **nœuds** du graphe (voir [`SkillNode`]) :
//! dégât laser, capacité du jetpack, **déblocage du lance-grenades**, puis dégât
//! grenade.
//!
//! # Le graphe
//!
//! [`SkillNode::Vaisseau`] est la **racine** : toujours possédée, jamais
//! achetée. Trois branches en partent : `Degat laser`, `Fuel jetpack` et
//! `Lance-grenades`. Ce dernier est un **nœud de déblocage** (`1` niveau) : tant
//! qu'il n'est pas acheté, le joueur n'a que le laser (voir
//! `game::weapon::WeaponKind`) et le nœud `Degat grenade` reste **verrouillé**
//! (son unique prérequis). C'est l'exemple canonique de la règle « un upgrade en
//! bloque un autre » : [`Inventory::prereqs_met`] exige que **tous** les
//! prérequis d'un nœud aient au moins `1` niveau.
//!
//! # Coût et niveaux
//!
//! Le `n`-ième niveau d'une piste à niveaux illimités coûte `n` minerais (1, 2,
//! 3…), donc le coût du **prochain** niveau vaut `niveau + 1`. Le déblocage du
//! lance-grenades a un coût fixe ([`GRENADE_UNLOCK_COST`]) et un seul niveau.
//! Les pistes ne partagent pas leur compteur.
//!
//! Chaque nœud à effet expose un **gain** que son sous-système applique à sa
//! constante de base (voir [`Inventory::laser_break_multiplier`],
//! [`Inventory::extra_fuel`] et [`Inventory::bonus_grenade_damage`]) : les
//! constantes de `game::player`, `game::weapon` et `game::explosion` restent les
//! valeurs **de base** (niveau 0), et les tests qui les figent restent valides.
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

/// Un nœud du graphe de progression.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillNode {
    /// Racine toujours possédée : simple ancrage visuel, **non achetable**.
    Vaisseau,
    /// Dégât laser : accélère le brisage (`LASER_BREAK_PER_SECOND`), donc le
    /// temps de casse d'un rocher.
    LaserDamage,
    /// Capacité du réservoir du jetpack.
    JetpackFuel,
    /// Débloque l'arme lance-grenades (`1` niveau).
    GrenadeUnlock,
    /// Dégât des explosions de grenade ; verrouillé tant que l'arme n'est pas
    /// débloquée.
    GrenadeDamage,
    /// Capacité du réservoir d'oxygène (`game::oxygen`), allonge un séjour sur la
    /// planète.
    OxygenCapacity,
}

impl SkillNode {
    /// Les nœuds, dans l'ordre d'affichage du graphe et celui de
    /// [`Inventory::levels`].
    pub const ALL: [SkillNode; 6] = [
        SkillNode::Vaisseau,
        SkillNode::LaserDamage,
        SkillNode::JetpackFuel,
        SkillNode::GrenadeUnlock,
        SkillNode::GrenadeDamage,
        SkillNode::OxygenCapacity,
    ];

    /// Nombre d'entrées de [`Inventory::levels`].
    const COUNT: usize = Self::ALL.len();

    /// Libellé affiché sur le nœud.
    ///
    /// **ASCII pur volontairement** : la police par défaut embarquée dans Bevy
    /// (`FiraMono-subset.ttf`) est un sous-ensemble limité à `U+0020..=U+007E`,
    /// donc un `é` ou un tiret cadratin s'afficherait comme un vide. Voir le
    /// test `labels_are_ascii`.
    pub fn label(self) -> &'static str {
        match self {
            SkillNode::Vaisseau => "Vaisseau",
            SkillNode::LaserDamage => "Degat laser",
            SkillNode::JetpackFuel => "Fuel jetpack",
            SkillNode::GrenadeUnlock => "Lance-grenades",
            SkillNode::GrenadeDamage => "Degat grenade",
            SkillNode::OxygenCapacity => "Oxygene",
        }
    }

    /// Prérequis : **tous** doivent avoir au moins `1` niveau pour que le nœud
    /// soit abordable (voir [`Inventory::prereqs_met`]).
    ///
    /// Seul `Degat grenade` a un prérequis **non trivial** (`Lance-grenades`) :
    /// c'est le verrouillage demandé. Les autres n'exigent que la racine, ce qui
    /// est toujours vrai et sert à dessiner les arêtes du graphe.
    pub fn prereqs(self) -> &'static [SkillNode] {
        match self {
            SkillNode::Vaisseau => &[],
            SkillNode::LaserDamage | SkillNode::JetpackFuel | SkillNode::GrenadeUnlock
            | SkillNode::OxygenCapacity => &[SkillNode::Vaisseau],
            SkillNode::GrenadeDamage => &[SkillNode::GrenadeUnlock],
        }
    }

    /// Nombre de niveaux maximal, ou `None` si la piste est illimitée.
    pub fn max_level(self) -> Option<u32> {
        match self {
            SkillNode::Vaisseau | SkillNode::GrenadeUnlock => Some(1),
            SkillNode::LaserDamage
            | SkillNode::JetpackFuel
            | SkillNode::GrenadeDamage
            | SkillNode::OxygenCapacity => None,
        }
    }

    /// Vrai si le nœud s'achète. La racine non : c'est un simple ancrage.
    pub fn is_purchasable(self) -> bool {
        !matches!(self, SkillNode::Vaisseau)
    }

    /// Indice stable dans [`Inventory::levels`].
    fn index(self) -> usize {
        match self {
            SkillNode::Vaisseau => 0,
            SkillNode::LaserDamage => 1,
            SkillNode::JetpackFuel => 2,
            SkillNode::GrenadeUnlock => 3,
            SkillNode::GrenadeDamage => 4,
            SkillNode::OxygenCapacity => 5,
        }
    }
}

/// Part de brisage ajoutée par niveau de laser (`+20 %`).
pub const LASER_BREAK_PER_LEVEL: f32 = 0.20;
/// Fuel ajouté à la capacité du réservoir par niveau.
pub const JETPACK_FUEL_PER_LEVEL: f32 = 25.;
/// Dégâts ajoutés à la grenade par niveau.
pub const GRENADE_DAMAGE_PER_LEVEL: f32 = 1.;
/// Oxygène (secondes) ajouté à la capacité du réservoir par niveau.
pub const OXYGEN_PER_LEVEL: f32 = 15.;
/// Coût fixe du nœud qui **débloque** le lance-grenades (`1` niveau, donc payé
/// une seule fois).
pub const GRENADE_UNLOCK_COST: u32 = 3;

/// Minerai amassé et niveaux achetés. Une seule instance : le jeu est solo.
#[derive(Debug, Resource)]
pub struct Inventory {
    minerals: u32,
    /// Niveaux des nœuds, indexés par [`SkillNode::index`]. La racine vaut
    /// toujours `1`.
    levels: [u32; SkillNode::COUNT],
}

impl Default for Inventory {
    fn default() -> Self {
        let mut levels = [0; SkillNode::COUNT];
        // La racine `Vaisseau` est possédée dès le départ : c'est l'ancre du
        // graphe, pas un achat.
        levels[SkillNode::Vaisseau.index()] = 1;
        Self { minerals: 0, levels }
    }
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

    /// Niveau atteint sur un nœud.
    pub fn level(&self, node: SkillNode) -> u32 {
        self.levels[node.index()]
    }

    /// Vrai si **tous** les prérequis du nœud ont au moins `1` niveau.
    ///
    /// C'est la règle de déblocage : un nœud verrouillé par un autre reste
    /// inaccessible tant que le prérequis n'a pas été acheté. La racine, sans
    /// prérequis, est toujours satisfaite.
    pub fn prereqs_met(&self, node: SkillNode) -> bool {
        node.prereqs().iter().all(|prereq| self.level(*prereq) >= 1)
    }

    /// Vrai si le nœud est déjà à son niveau maximal (piste finie).
    pub fn is_maxed(&self, node: SkillNode) -> bool {
        node.max_level()
            .is_some_and(|max| self.level(node) >= max)
    }

    /// Vrai si le nœud peut être acheté du point de vue des **prérequis et du
    /// plafond**, solde mis à part : achetable, non maxé, prérequis satisfaits.
    pub fn can_purchase(&self, node: SkillNode) -> bool {
        node.is_purchasable() && !self.is_maxed(node) && self.prereqs_met(node)
    }

    /// Coût du **prochain** niveau.
    ///
    /// `niveau + 1` sur les pistes illimitées ; coût fixe pour le déblocage du
    /// lance-grenades ; `0` pour la racine (jamais achetée).
    pub fn cost(&self, node: SkillNode) -> u32 {
        match node {
            SkillNode::Vaisseau => 0,
            SkillNode::GrenadeUnlock => GRENADE_UNLOCK_COST,
            SkillNode::LaserDamage | SkillNode::JetpackFuel | SkillNode::GrenadeDamage
            | SkillNode::OxygenCapacity => self.level(node) + 1,
        }
    }

    /// Vrai si le nœud est achetable **et** que le solde couvre son coût.
    pub fn can_afford(&self, node: SkillNode) -> bool {
        self.can_purchase(node) && self.minerals >= self.cost(node)
    }

    /// Achète le prochain niveau si le nœud est abordable, et renvoie si l'achat
    /// a eu lieu. Un achat refusé (verrouillé, maxé ou trop cher) ne touche à
    /// rien.
    pub fn buy(&mut self, node: SkillNode) -> bool {
        if !self.can_afford(node) {
            return false;
        }

        self.minerals -= self.cost(node);
        self.levels[node.index()] += 1;
        true
    }

    /// Vrai si le lance-grenades est débloqué (nœud `Lance-grenades` acheté).
    pub fn grenade_unlocked(&self) -> bool {
        self.level(SkillNode::GrenadeUnlock) >= 1
    }

    /// Multiplicateur de brisage du laser (`1` à niveau 0).
    pub fn laser_break_multiplier(&self) -> f32 {
        1. + LASER_BREAK_PER_LEVEL * self.level(SkillNode::LaserDamage) as f32
    }

    /// Fuel ajouté à la capacité du réservoir (nul à niveau 0).
    pub fn extra_fuel(&self) -> f32 {
        JETPACK_FUEL_PER_LEVEL * self.level(SkillNode::JetpackFuel) as f32
    }

    /// Dégâts ajoutés à la grenade (nuls à niveau 0).
    pub fn bonus_grenade_damage(&self) -> f32 {
        GRENADE_DAMAGE_PER_LEVEL * self.level(SkillNode::GrenadeDamage) as f32
    }

    /// Oxygène ajouté à la capacité du réservoir (nul à niveau 0).
    pub fn extra_oxygen(&self) -> f32 {
        OXYGEN_PER_LEVEL * self.level(SkillNode::OxygenCapacity) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Au départ : rien de payé, la racine possédée, les effets neutres et le
    /// lance-grenades **verrouillé**.
    #[test]
    fn a_fresh_inventory_is_empty_and_neutral() {
        let inventory = Inventory::default();
        assert_eq!(inventory.minerals(), 0);
        assert_eq!(inventory.level(SkillNode::Vaisseau), 1, "la racine est possédée");

        for node in SkillNode::ALL {
            if node != SkillNode::Vaisseau {
                assert_eq!(inventory.level(node), 0, "{node:?} ne doit pas être payé");
            }
        }
        assert!(!inventory.grenade_unlocked());
        assert_eq!(inventory.laser_break_multiplier(), 1.);
        assert_eq!(inventory.extra_fuel(), 0.);
        assert_eq!(inventory.bonus_grenade_damage(), 0.);
        assert_eq!(inventory.extra_oxygen(), 0.);
    }

    /// Le coût du prochain niveau vaut `niveau + 1` : 1, 2, 3… sur une même
    /// piste, et chaque piste a son propre compteur.
    #[test]
    fn cost_is_one_then_two_then_three() {
        let mut inventory = Inventory::default();
        inventory.add_minerals(6);

        assert_eq!(inventory.cost(SkillNode::LaserDamage), 1);
        assert!(inventory.buy(SkillNode::LaserDamage));
        assert_eq!(inventory.cost(SkillNode::LaserDamage), 2);
        assert!(inventory.buy(SkillNode::LaserDamage));
        assert_eq!(inventory.cost(SkillNode::LaserDamage), 3);

        // Les autres pistes n'ont pas bougé.
        assert_eq!(inventory.cost(SkillNode::JetpackFuel), 1);
        assert_eq!(inventory.level(SkillNode::LaserDamage), 2);
        assert_eq!(inventory.minerals(), 6 - 1 - 2);
    }

    /// Sans solde suffisant, l'achat échoue et ne consomme rien.
    #[test]
    fn buying_without_funds_changes_nothing() {
        let mut inventory = Inventory::default();
        assert!(!inventory.can_afford(SkillNode::JetpackFuel));
        assert!(!inventory.buy(SkillNode::JetpackFuel));
        assert_eq!(inventory.level(SkillNode::JetpackFuel), 0);
        assert_eq!(inventory.minerals(), 0);
    }

    /// Le nœud `Degat grenade` est **verrouillé** tant que `Lance-grenades` n'est
    /// pas acheté : c'est la règle « un upgrade en bloque un autre ». Le
    /// déblocage a un coût fixe et un seul niveau.
    #[test]
    fn grenade_damage_is_locked_until_the_weapon_is_unlocked() {
        let mut inventory = Inventory::default();
        inventory.add_minerals(100);

        // Le prérequis n'est pas satisfait : l'achat est refusé même avec du
        // minerai plein les poches.
        assert!(!inventory.prereqs_met(SkillNode::GrenadeDamage));
        assert!(!inventory.can_purchase(SkillNode::GrenadeDamage));
        assert!(!inventory.buy(SkillNode::GrenadeDamage));
        assert_eq!(inventory.level(SkillNode::GrenadeDamage), 0);

        // Déblocage : coût fixe, un seul niveau.
        assert_eq!(inventory.cost(SkillNode::GrenadeUnlock), GRENADE_UNLOCK_COST);
        assert!(inventory.buy(SkillNode::GrenadeUnlock));
        assert!(inventory.grenade_unlocked());
        assert!(inventory.is_maxed(SkillNode::GrenadeUnlock));
        assert!(!inventory.buy(SkillNode::GrenadeUnlock), "un seul niveau");
        assert_eq!(
            inventory.minerals(),
            100 - GRENADE_UNLOCK_COST,
            "le déblocage coûte son prix fixe"
        );

        // Une fois débloqué, `Degat grenade` devient achetable.
        assert!(inventory.prereqs_met(SkillNode::GrenadeDamage));
        assert!(inventory.can_purchase(SkillNode::GrenadeDamage));
        assert!(inventory.buy(SkillNode::GrenadeDamage));
        assert_eq!(inventory.level(SkillNode::GrenadeDamage), 1);
    }

    /// La racine ne s'achète jamais : ni prérequis à satisfaire, ni coût.
    #[test]
    fn the_root_is_never_purchasable() {
        let mut inventory = Inventory::default();
        inventory.add_minerals(10);
        assert!(!SkillNode::Vaisseau.is_purchasable());
        assert!(inventory.prereqs_met(SkillNode::Vaisseau));
        assert!(!inventory.can_purchase(SkillNode::Vaisseau));
        assert!(!inventory.buy(SkillNode::Vaisseau));
        assert_eq!(inventory.cost(SkillNode::Vaisseau), 0);
        assert_eq!(inventory.minerals(), 10);
    }

    /// La police par défaut de Bevy ne couvre que l'ASCII imprimable : un
    /// libellé accentué s'afficherait comme un trou. On verrouille donc
    /// l'invariant ici, pour qu'un « Dégât » ajouté par erreur casse le test.
    #[test]
    fn labels_are_ascii() {
        for node in SkillNode::ALL {
            assert!(
                node.label().is_ascii(),
                "le libellé {node:?} doit rester ASCII (police embarquée) : {}",
                node.label()
            );
        }
    }

    /// Les effets suivent les constantes par niveau.
    #[test]
    fn effects_scale_with_the_level() {
        let mut inventory = Inventory::default();
        inventory.add_minerals(100);

        inventory.buy(SkillNode::LaserDamage);
        inventory.buy(SkillNode::JetpackFuel);
        inventory.buy(SkillNode::GrenadeUnlock);
        inventory.buy(SkillNode::GrenadeDamage);
        inventory.buy(SkillNode::OxygenCapacity);

        assert!((inventory.laser_break_multiplier() - (1. + LASER_BREAK_PER_LEVEL)).abs() < 1e-6);
        assert!((inventory.extra_fuel() - JETPACK_FUEL_PER_LEVEL).abs() < 1e-6);
        assert!((inventory.bonus_grenade_damage() - GRENADE_DAMAGE_PER_LEVEL).abs() < 1e-6);
        assert!((inventory.extra_oxygen() - OXYGEN_PER_LEVEL).abs() < 1e-6);
    }

    /// La piste « Oxygene » suit la même courbe de coût que les autres pistes
    /// illimitées (`niveau + 1`) et allonge le réservoir de `OXYGEN_PER_LEVEL`.
    #[test]
    fn oxygen_upgrade_raises_the_capacity() {
        let mut inventory = Inventory::default();
        inventory.add_minerals(3);

        assert_eq!(inventory.cost(SkillNode::OxygenCapacity), 1);
        assert!(inventory.buy(SkillNode::OxygenCapacity));
        assert_eq!(inventory.cost(SkillNode::OxygenCapacity), 2);
        assert!(inventory.buy(SkillNode::OxygenCapacity));

        assert_eq!(inventory.level(SkillNode::OxygenCapacity), 2);
        assert!((inventory.extra_oxygen() - 2. * OXYGEN_PER_LEVEL).abs() < 1e-6);
    }
}
