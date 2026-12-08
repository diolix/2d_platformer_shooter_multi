//! Économie du joueur : le **minerai**, le **graphe d'améliorations** et les
//! effets qu'il débloque.
//!
//! Le joueur gagne `1` minerai par astéroïde détruit — au laser comme à la
//! grenade (voir `game::asteroid::on_asteroid_take_damage`). Il le dépense dans
//! le menu (`game::ui`, `Tab`) sur les **nœuds** du graphe (voir [`SkillNode`]) :
//! dégât laser, longueur, largeur, percée, capacité du jetpack, densité de la
//! ceinture, **déblocage du lance-grenades**, dégât grenade, cadence de grenade
//! et oxygène.
//!
//! # Deux monnaies
//!
//! Le **minerai** vient des rochers normaux ; le **lingot** vient du **rocher
//! doré** (`game::asteroid::AsteroidKind::Gold`), un type plus rare et plus
//! résistant vivant dans sa propre bande d'altitude. Chaque nœud est payé dans
//! **une** monnaie (voir [`SkillNode::currency`]) : le déblocage du
//! lance-grenades et la **cadence** de grenade se paient en lingots, tout le
//! reste en minerai.
//!
//! # Le graphe
//!
//! [`SkillNode::Vaisseau`] est la **racine** : toujours possédée, jamais
//! achetée. Toutes les pistes en pendent directement, `Degat laser`, `Longueur
//! laser`, `Largeur laser`, `Percee laser`, `Densite` comprise. Le nœud
//! `Lance-grenades` est un **nœud de déblocage** (`1` niveau) : tant qu'il n'est
//! pas acheté, le joueur n'a que le laser (voir `game::weapon::WeaponKind`) et
//! le nœud `Degat grenade` reste **verrouillé** (son unique prérequis). C'est
//! l'exemple canonique de la règle « un upgrade en bloque un autre » :
//! [`Inventory::prereqs_met`] exige que **tous** les prérequis d'un nœud aient
//! au moins `1` niveau.
//!
//! # Coût et niveaux
//!
//! Le `n`-ième niveau d'une piste à niveaux illimités coûte `n` unités de sa
//! monnaie (1, 2, 3…), donc le coût du **prochain** niveau vaut `niveau + 1`. Le
//! déblocage du lance-grenades a un coût **fixe** en lingots
//! ([`GRENADE_UNLOCK_COST`]) et un seul niveau ; il débloque l'arme **et** ajoute
//! un bonus fixe de dégât d'explosion ([`GRENADE_UNLOCK_DAMAGE_BONUS`]). Les
//! pistes ne partagent pas leur compteur.
//!
//! Chaque nœud à effet expose un **gain** que son sous-système applique à sa
//! constante de base (voir [`Inventory::laser_damage_bonus`],
//! [`Inventory::laser_range_bonus`], [`Inventory::laser_width_bonus`],
//! [`Inventory::laser_pierce_targets`], [`Inventory::extra_fuel`],
//! [`Inventory::grenade_cooldown_steps`] et
//! [`Inventory::bonus_grenade_damage`]) : les constantes de `game::player`,
//! `game::weapon`, `game::explosion` et `game::asteroid` restent les valeurs
//! **de base** (niveau 0), et les tests qui les figent restent valides.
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
    /// Dégât laser : chaque tranche de jauge franchie retire `1` dégât de plus
    /// (`LASER_DAMAGE`).
    LaserDamage,
    /// Longueur du faisceau laser : allonge `LASER_RANGE`.
    LaserRange,
    /// Largeur du faisceau laser : épaissit la zone de minage (shape cast
    /// rectangulaire).
    LaserWidth,
    /// Percée du laser : nombre de rochers que le faisceau transperce avant de
    /// s'arrêter (max `LASER_PIERCE_MAX_LEVEL`, où il ne s'arrête plus sur les
    /// rochers).
    LaserPierce,
    /// Capacité du réservoir du jetpack.
    JetpackFuel,
    /// Débloque l'arme lance-grenades (`1` niveau). Payé en **lingots** (voir
    /// [`SkillNode::currency`]) et ajoute un bonus fixe de dégât d'explosion.
    GrenadeUnlock,
    /// Dégât des explosions de grenade ; verrouillé tant que l'arme n'est pas
    /// débloquée.
    GrenadeDamage,
    /// Cadence de tir du lance-grenades : réduit la recharge. Payé en
    /// **lingots**.
    GrenadeCooldown,
    /// Capacité du réservoir d'oxygène (`game::oxygen`), allonge un séjour sur la
    /// planète.
    OxygenCapacity,
    /// Densité de la ceinture : fait naître plus de rochers **gris** (jusqu'au
    /// plafond `game::asteroid::ASTEROID_COUNT`).
    AsteroidDensity,
}

impl SkillNode {
    /// Les nœuds, dans l'ordre d'affichage du graphe et celui de
    /// [`Inventory::levels`].
    pub const ALL: [SkillNode; 11] = [
        SkillNode::Vaisseau,
        SkillNode::LaserDamage,
        SkillNode::LaserRange,
        SkillNode::LaserWidth,
        SkillNode::LaserPierce,
        SkillNode::JetpackFuel,
        SkillNode::GrenadeUnlock,
        SkillNode::GrenadeDamage,
        SkillNode::GrenadeCooldown,
        SkillNode::OxygenCapacity,
        SkillNode::AsteroidDensity,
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
            SkillNode::LaserRange => "Longueur laser",
            SkillNode::LaserWidth => "Largeur laser",
            SkillNode::LaserPierce => "Percee laser",
            SkillNode::JetpackFuel => "Fuel jetpack",
            SkillNode::GrenadeUnlock => "Lance-grenades",
            SkillNode::GrenadeDamage => "Degat grenade",
            SkillNode::GrenadeCooldown => "Cadence grenade",
            SkillNode::OxygenCapacity => "Oxygene",
            SkillNode::AsteroidDensity => "Densite asteros",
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
            SkillNode::LaserDamage
            | SkillNode::LaserRange
            | SkillNode::LaserWidth
            | SkillNode::LaserPierce
            | SkillNode::JetpackFuel
            | SkillNode::GrenadeUnlock
            | SkillNode::GrenadeCooldown
            | SkillNode::OxygenCapacity
            | SkillNode::AsteroidDensity => &[SkillNode::Vaisseau],
            SkillNode::GrenadeDamage => &[SkillNode::GrenadeUnlock],
        }
    }

    /// Nombre de niveaux maximal, ou `None` si la piste est illimitée.
    pub fn max_level(self) -> Option<u32> {
        match self {
            SkillNode::Vaisseau | SkillNode::GrenadeUnlock => Some(1),
            SkillNode::LaserPierce => Some(LASER_PIERCE_MAX_LEVEL),
            SkillNode::GrenadeCooldown => Some(GRENADE_COOLDOWN_MAX_LEVEL),
            SkillNode::AsteroidDensity => Some(ASTEROID_DENSITY_MAX_LEVEL),
            SkillNode::LaserDamage
            | SkillNode::LaserRange
            | SkillNode::LaserWidth
            | SkillNode::JetpackFuel
            | SkillNode::GrenadeDamage
            | SkillNode::OxygenCapacity => None,
        }
    }

    /// Vrai si le nœud s'achète. La racine non : c'est un simple ancrage.
    pub fn is_purchasable(self) -> bool {
        !matches!(self, SkillNode::Vaisseau)
    }

    /// Monnaie qui paie le nœud.
    ///
    /// [`SkillNode::GrenadeUnlock`] et [`SkillNode::GrenadeCooldown`] se paient
    /// en [`Currency::Lingots`] ; tous les autres — et la racine non achetée —
    /// en [`Currency::Minerals`].
    pub fn currency(self) -> Currency {
        match self {
            SkillNode::GrenadeUnlock | SkillNode::GrenadeCooldown => Currency::Lingots,
            _ => Currency::Minerals,
        }
    }

    /// Indice stable dans [`Inventory::levels`].
    fn index(self) -> usize {
        match self {
            SkillNode::Vaisseau => 0,
            SkillNode::LaserDamage => 1,
            SkillNode::LaserRange => 2,
            SkillNode::LaserWidth => 3,
            SkillNode::LaserPierce => 4,
            SkillNode::JetpackFuel => 5,
            SkillNode::GrenadeUnlock => 6,
            SkillNode::GrenadeDamage => 7,
            SkillNode::GrenadeCooldown => 8,
            SkillNode::OxygenCapacity => 9,
            SkillNode::AsteroidDensity => 10,
        }
    }
}

/// Les deux monnaies du jeu. Chaque nœud est payé dans **une seule** d'entre
/// elles (voir [`SkillNode::currency`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Currency {
    /// Gagné sur les rochers normaux.
    Minerals,
    /// Gagné sur les rochers dorés.
    Lingots,
}

/// Portée ajoutée au faisceau laser par niveau, en unités (piste illimitée).
pub const LASER_RANGE_PER_LEVEL: f32 = 100.;
/// Épaisseur ajoutée au faisceau laser par niveau, en unités (piste illimitée).
pub const LASER_WIDTH_PER_LEVEL: f32 = 4.;
/// Dégâts ajoutés par tranche de jauge franchie, et par niveau (piste
/// illimitée).
pub const LASER_DAMAGE_PER_LEVEL: f32 = 1.;
/// Niveau maximal de la percée : au-delà, le faisceau ne s'arrête plus sur les
/// rochers (il traverse tout jusqu'à la portée).
pub const LASER_PIERCE_MAX_LEVEL: u32 = 5;
/// Pas de recharge du lance-grenades de base (1 s à `60` Hz).
pub const GRENADE_COOLDOWN_STEPS: u8 = 60;
/// Pas retirés à la recharge du lance-grenades par niveau.
pub const GRENADE_COOLDOWN_PER_LEVEL_STEPS: u8 = 6;
/// Plancher de la recharge du lance-grenades (`0,2 s`).
pub const GRENADE_COOLDOWN_FLOOR_STEPS: u8 = 12;
/// Niveau maximal de la piste « Cadence grenade » (jusqu'au plancher).
pub const GRENADE_COOLDOWN_MAX_LEVEL: u32 = 8;
/// Niveau maximal de la piste « Densite » (jusqu'au plafond de la ceinture).
pub const ASTEROID_DENSITY_MAX_LEVEL: u32 = 8;
/// Fuel ajouté à la capacité du réservoir par niveau.
pub const JETPACK_FUEL_PER_LEVEL: f32 = 25.;
/// Dégâts ajoutés à la grenade par niveau.
pub const GRENADE_DAMAGE_PER_LEVEL: f32 = 1.;
/// Oxygène (secondes) ajouté à la capacité du réservoir par niveau.
pub const OXYGEN_PER_LEVEL: f32 = 15.;
/// Coût fixe, en **lingots**, du nœud qui **débloque** le lance-grenades (`1`
/// niveau, donc payé une seule fois).
pub const GRENADE_UNLOCK_COST: u32 = 3;
/// Dégâts d'explosion **fixes** ajoutés par le nœud de déblocage, en plus de ce
/// que débloque l'arme (voir [`Inventory::bonus_grenade_damage`]).
pub const GRENADE_UNLOCK_DAMAGE_BONUS: f32 = 1.;

/// Minerai amassé et niveaux achetés. Une seule instance : le jeu est solo.
#[derive(Debug, Resource)]
pub struct Inventory {
    minerals: u32,
    lingots: u32,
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
        Self {
            minerals: 0,
            lingots: 0,
            levels,
        }
    }
}

impl Inventory {
    /// Minerai disponible.
    pub fn minerals(&self) -> u32 {
        self.minerals
    }

    /// Lingots disponibles (gagnés sur les rochers dorés).
    pub fn lingots(&self) -> u32 {
        self.lingots
    }

    /// Crédite `amount` minerais (le gain d'un rocher normal vaut `1`).
    pub fn add_minerals(&mut self, amount: u32) {
        self.minerals += amount;
    }

    /// Crédite `amount` lingots (le gain d'un rocher doré vaut `1`).
    pub fn add_lingots(&mut self, amount: u32) {
        self.lingots += amount;
    }

    /// Solde de la monnaie demandée.
    fn balance(&self, currency: Currency) -> u32 {
        match currency {
            Currency::Minerals => self.minerals,
            Currency::Lingots => self.lingots,
        }
    }

    /// Débite la monnaie demandée. L'appelant garantit le solde suffisant
    /// (voir [`Inventory::can_afford`]).
    fn spend(&mut self, currency: Currency, amount: u32) {
        match currency {
            Currency::Minerals => self.minerals -= amount,
            Currency::Lingots => self.lingots -= amount,
        }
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
            SkillNode::LaserDamage
            | SkillNode::LaserRange
            | SkillNode::LaserWidth
            | SkillNode::LaserPierce
            | SkillNode::JetpackFuel
            | SkillNode::GrenadeDamage
            | SkillNode::GrenadeCooldown
            | SkillNode::OxygenCapacity
            | SkillNode::AsteroidDensity => self.level(node) + 1,
        }
    }

    /// Vrai si le nœud est achetable **et** que le solde de sa monnaie couvre
    /// son coût.
    pub fn can_afford(&self, node: SkillNode) -> bool {
        self.can_purchase(node) && self.balance(node.currency()) >= self.cost(node)
    }

    /// Achète le prochain niveau si le nœud est abordable, et renvoie si l'achat
    /// a eu lieu. Un achat refusé (verrouillé, maxé ou trop cher) ne touche à
    /// rien.
    pub fn buy(&mut self, node: SkillNode) -> bool {
        if !self.can_afford(node) {
            return false;
        }

        self.spend(node.currency(), self.cost(node));
        self.levels[node.index()] += 1;
        true
    }

    /// Vrai si le lance-grenades est débloqué (nœud `Lance-grenades` acheté).
    pub fn grenade_unlocked(&self) -> bool {
        self.level(SkillNode::GrenadeUnlock) >= 1
    }

    /// Dégâts ajoutés par tranche de jauge franchie (nuls à niveau 0).
    pub fn laser_damage_bonus(&self) -> f32 {
        LASER_DAMAGE_PER_LEVEL * self.level(SkillNode::LaserDamage) as f32
    }

    /// Portée ajoutée au faisceau laser (nulle à niveau 0).
    pub fn laser_range_bonus(&self) -> f32 {
        LASER_RANGE_PER_LEVEL * self.level(SkillNode::LaserRange) as f32
    }

    /// Largeur ajoutée au faisceau laser (nulle à niveau 0).
    pub fn laser_width_bonus(&self) -> f32 {
        LASER_WIDTH_PER_LEVEL * self.level(SkillNode::LaserWidth) as f32
    }

    /// Nombre de rochers que le faisceau peut toucher.
    ///
    /// `1` à niveau 0 (aucune percée), `niveau + 1` ensuite, et `usize::MAX` au
    /// niveau maximal ([`LASER_PIERCE_MAX_LEVEL`]) : le faisceau ne s'arrête
    /// plus sur les rochers.
    pub fn laser_pierce_targets(&self) -> usize {
        let level = self.level(SkillNode::LaserPierce);
        if level >= LASER_PIERCE_MAX_LEVEL {
            usize::MAX
        } else {
            level as usize + 1
        }
    }

    /// Pas de recharge courants du lance-grenades, plancher compris.
    pub fn grenade_cooldown_steps(&self) -> u8 {
        GRENADE_COOLDOWN_STEPS
            .saturating_sub(
                GRENADE_COOLDOWN_PER_LEVEL_STEPS * self.level(SkillNode::GrenadeCooldown) as u8,
            )
            .max(GRENADE_COOLDOWN_FLOOR_STEPS)
    }

    /// Fuel ajouté à la capacité du réservoir (nul à niveau 0).
    pub fn extra_fuel(&self) -> f32 {
        JETPACK_FUEL_PER_LEVEL * self.level(SkillNode::JetpackFuel) as f32
    }

    /// Dégâts ajoutés à la grenade (nuls à niveau 0), **bonus fixe du
    /// déblocage compris** : acheter le nœud `Lance-grenades` ajoute
    /// `GRENADE_UNLOCK_DAMAGE_BONUS` à la grenade, en plus de tout ce que
    /// débloque `Degat grenade`.
    pub fn bonus_grenade_damage(&self) -> f32 {
        GRENADE_DAMAGE_PER_LEVEL * self.level(SkillNode::GrenadeDamage) as f32
            + GRENADE_UNLOCK_DAMAGE_BONUS * self.level(SkillNode::GrenadeUnlock) as f32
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
        assert_eq!(inventory.lingots(), 0);
        assert_eq!(inventory.level(SkillNode::Vaisseau), 1, "la racine est possédée");

        for node in SkillNode::ALL {
            if node != SkillNode::Vaisseau {
                assert_eq!(inventory.level(node), 0, "{node:?} ne doit pas être payé");
            }
        }
        assert!(!inventory.grenade_unlocked());
        assert_eq!(inventory.laser_damage_bonus(), 0.);
        assert_eq!(inventory.laser_range_bonus(), 0.);
        assert_eq!(inventory.laser_width_bonus(), 0.);
        assert_eq!(inventory.laser_pierce_targets(), 1, "sans percée : un rocher");
        assert_eq!(
            inventory.grenade_cooldown_steps(),
            GRENADE_COOLDOWN_STEPS,
            "la recharge de base est celle de la constante"
        );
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
    /// déblocage se paie en **lingots**, a un coût fixe et un seul niveau.
    #[test]
    fn grenade_damage_is_locked_until_the_weapon_is_unlocked() {
        let mut inventory = Inventory::default();
        inventory.add_minerals(100);
        inventory.add_lingots(100);

        // Le prérequis n'est pas satisfait : l'achat est refusé même avec du
        // minerai plein les poches.
        assert!(!inventory.prereqs_met(SkillNode::GrenadeDamage));
        assert!(!inventory.can_purchase(SkillNode::GrenadeDamage));
        assert!(!inventory.buy(SkillNode::GrenadeDamage));
        assert_eq!(inventory.level(SkillNode::GrenadeDamage), 0);

        // Déblocage : payé en lingots, coût fixe, un seul niveau.
        assert_eq!(inventory.cost(SkillNode::GrenadeUnlock), GRENADE_UNLOCK_COST);
        assert_eq!(SkillNode::GrenadeUnlock.currency(), Currency::Lingots);
        assert!(inventory.buy(SkillNode::GrenadeUnlock));
        assert!(inventory.grenade_unlocked());
        assert!(inventory.is_maxed(SkillNode::GrenadeUnlock));
        assert!(!inventory.buy(SkillNode::GrenadeUnlock), "un seul niveau");
        assert_eq!(
            inventory.lingots(),
            100 - GRENADE_UNLOCK_COST,
            "le déblocage coûte son prix fixe en lingots"
        );
        assert_eq!(
            inventory.minerals(),
            100,
            "le déblocage ne touche pas au minerai"
        );

        // Une fois débloqué, `Degat grenade` devient achetable, en minerai.
        assert!(inventory.prereqs_met(SkillNode::GrenadeDamage));
        assert!(inventory.can_purchase(SkillNode::GrenadeDamage));
        assert!(inventory.buy(SkillNode::GrenadeDamage));
        assert_eq!(inventory.level(SkillNode::GrenadeDamage), 1);
        assert_eq!(inventory.minerals(), 99, "Degat grenade se paie en minerai");
    }

    /// Sans lingots, le déblocage échoue même avec des minerais : chaque nœud
    /// n'accepte que **sa** monnaie.
    #[test]
    fn the_grenade_unlock_only_accepts_lingots() {
        let mut inventory = Inventory::default();
        inventory.add_minerals(GRENADE_UNLOCK_COST + 10);

        assert!(!inventory.can_afford(SkillNode::GrenadeUnlock));
        assert!(!inventory.buy(SkillNode::GrenadeUnlock));
        assert_eq!(inventory.level(SkillNode::GrenadeUnlock), 0);
        assert_eq!(inventory.minerals(), GRENADE_UNLOCK_COST + 10, "rien débité");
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
        inventory.add_lingots(100);

        inventory.buy(SkillNode::LaserDamage);
        inventory.buy(SkillNode::LaserRange);
        inventory.buy(SkillNode::LaserWidth);
        inventory.buy(SkillNode::LaserPierce);
        inventory.buy(SkillNode::JetpackFuel);
        inventory.buy(SkillNode::GrenadeUnlock);
        inventory.buy(SkillNode::GrenadeDamage);
        inventory.buy(SkillNode::GrenadeCooldown);
        inventory.buy(SkillNode::OxygenCapacity);
        inventory.buy(SkillNode::AsteroidDensity);

        assert!((inventory.laser_damage_bonus() - LASER_DAMAGE_PER_LEVEL).abs() < 1e-6);
        assert!((inventory.laser_range_bonus() - LASER_RANGE_PER_LEVEL).abs() < 1e-6);
        assert!((inventory.laser_width_bonus() - LASER_WIDTH_PER_LEVEL).abs() < 1e-6);
        assert_eq!(inventory.laser_pierce_targets(), 2, "niveau 1 : deux rochers");
        assert!((inventory.extra_fuel() - JETPACK_FUEL_PER_LEVEL).abs() < 1e-6);
        assert!(
            (inventory.bonus_grenade_damage()
                - (GRENADE_DAMAGE_PER_LEVEL + GRENADE_UNLOCK_DAMAGE_BONUS))
                .abs()
                < 1e-6
        );
        assert_eq!(inventory.extra_oxygen(), OXYGEN_PER_LEVEL);
    }

    /// La percée suit la demande : niveau 1 → deux rochers, …, niveau maximal
    /// → plus de limite (`usize::MAX`).
    #[test]
    fn laser_pierce_scales_then_becomes_unlimited() {
        let mut inventory = Inventory::default();
        inventory.add_minerals(100);

        for level in 0..LASER_PIERCE_MAX_LEVEL {
            assert_eq!(inventory.laser_pierce_targets(), level as usize + 1);
            assert!(inventory.buy(SkillNode::LaserPierce));
        }
        assert!(inventory.is_maxed(SkillNode::LaserPierce));
        assert_eq!(inventory.laser_pierce_targets(), usize::MAX);
        assert!(!inventory.buy(SkillNode::LaserPierce), "percée maxée");
    }

    /// La cadence de grenade suit la courbe demandée et s'arrête au plancher.
    #[test]
    fn grenade_cooldown_falls_then_floors() {
        let mut inventory = Inventory::default();
        inventory.add_lingots(1_000);

        assert_eq!(SkillNode::GrenadeCooldown.currency(), Currency::Lingots);
        for _ in 0..GRENADE_COOLDOWN_MAX_LEVEL {
            assert!(inventory.buy(SkillNode::GrenadeCooldown));
        }
        assert!(inventory.is_maxed(SkillNode::GrenadeCooldown));
        assert_eq!(
            inventory.grenade_cooldown_steps(),
            GRENADE_COOLDOWN_FLOOR_STEPS,
            "la recharge atteint le plancher au niveau maximal"
        );
        assert!(!inventory.buy(SkillNode::GrenadeCooldown), "cadence maxée");

        // Les lingots ont payé la piste : 1 + 2 + … + 8 = 36.
        assert_eq!(inventory.lingots(), 1_000 - 36);
        assert_eq!(inventory.minerals(), 0, "la cadence ne se paie pas en minerai");
    }

    /// La densité de la ceinture suit la courbe demandée (base + pas), en
    /// minerai, et s'arrête au niveau maximal.
    #[test]
    fn asteroid_density_is_a_finite_mineral_track() {
        let mut inventory = Inventory::default();
        inventory.add_minerals(100);
        assert_eq!(SkillNode::AsteroidDensity.currency(), Currency::Minerals);
        assert_eq!(
            SkillNode::AsteroidDensity.max_level(),
            Some(ASTEROID_DENSITY_MAX_LEVEL)
        );

        for _ in 0..ASTEROID_DENSITY_MAX_LEVEL {
            assert!(inventory.buy(SkillNode::AsteroidDensity));
        }
        assert!(inventory.is_maxed(SkillNode::AsteroidDensity));
        assert!(!inventory.buy(SkillNode::AsteroidDensity), "densité maxée");
    }

    /// Acheter le nœud de déblocage ajoute `GRENADE_UNLOCK_DAMAGE_BONUS` à la
    /// grenade, en plus du déblocage de l'arme.
    #[test]
    fn unlocking_the_grenade_adds_a_fixed_damage_bonus() {
        let mut inventory = Inventory::default();
        inventory.add_lingots(GRENADE_UNLOCK_COST);
        assert_eq!(inventory.bonus_grenade_damage(), 0.);

        assert!(inventory.buy(SkillNode::GrenadeUnlock));
        assert!(
            (inventory.bonus_grenade_damage() - GRENADE_UNLOCK_DAMAGE_BONUS).abs() < 1e-6,
            "le déblocage doit ajouter son bonus fixe"
        );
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
