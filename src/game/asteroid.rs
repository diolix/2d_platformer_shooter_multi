//! Astéroïdes en orbite autour de la planète, destructibles au lance-grenades.
//!
//! Ce sont de vrais **corps dynamiques** (`RigidBody::Dynamic`) : le solveur de
//! contacts les bouscule et une explosion les projette. Mais ils **ne subissent
//! aucune gravité planétaire** : `handle_gravity` n'attire que les entités
//! portant `Orbiter`, et un astéroïde n'en porte pas ; la gravité globale d'Avian
//! est nulle (`Gravity(Vec2::ZERO)` dans `game::physics`).
//!
//! Un corps dynamique sans gravité partirait tout droit : sa trajectoire est donc
//! **pilotée** par `handle_asteroid_orbit`, qui écrit une
//! `ConstantLinearAcceleration` — une accélération pure, indépendante de la masse
//! (là où `ConstantForce` serait divisée par la masse). La commande est la
//! centripète `ω²·r` de la cible courante, plus deux ressorts amortis qui ramènent
//! le rocher sur son rayon et sa vitesse tangentielle de référence (les gains
//! viennent de `ASTEROID_ORBIT_SPRING_PERIOD` et `ASTEROID_ORBIT_TANGENT_PERIOD`).
//!
//! ## La cible est **mobile** : le rocher est poussable
//!
//! Le rayon cible n'est pas figé : il **suit** le rayon réel avec un retard de
//! `ASTEROID_ORBIT_FOLLOW_PERIOD` (1 s). Un choc — celui du joueur qui le
//! percute, d'un autre rocher, ou d'une explosion — déplace donc le rocher *et*
//! sa cible : le ressort ne ramène plus le rocher là d'où il vient, il le tient
//! sur sa nouvelle orbite. Un second terme, beaucoup plus lent
//! (`ASTEROID_ORBIT_RETURN_PERIOD`, 120 s), ramène la cible vers le rayon de
//! **naissance** : le déplacement tient une à deux minutes puis s'estompe, et la
//! carte se répare au lieu de se remplir uniformément au fil d'une session.
//!
//! Ce choix a un prix assumé : sans ressort absolu, le biais numérique de
//! l'intégrateur n'est plus corrigé, et une charge **persistante** — un joueur
//! debout sur le rocher, dont le poids est une `ConstantForce` de `2_025_000` —
//! ferait couler la cible sans fin : mesuré `-559 u` en vingt minutes.
//!
//! ## Trois garde-fous
//!
//! 1. La cible reste à moins de `ASTEROID_MAX_ORBIT_DRIFT` de son rayon de
//!    naissance, et jamais sous la surface : c'est ce qui transforme la dérive
//!    due à une charge persistante en une **oscillation lente bornée**.
//! 2. `ASTEROID_CEILING_ALTITUDE` borne la hauteur. La cible y est bornée, et
//!    `clamp_asteroids_under_the_ceiling` — après le pas, avant le `Writeback`
//!    d'Avian — rogne une `Position` qui l'aurait franchie.
//! 3. Les rochers se percutent **entre eux et avec la planète**
//!    (`terrain_layers`, restitution `ASTEROID_RESTITUTION`).
//!
//! Le rocher reste franchement plus lourd que le joueur (`ASTEROID_MASS`,
//! `≈ 12 ×`) : un joueur posé dessus l'enfonce lentement et de façon bornée, et
//! un joueur lancé le bouscule nettement. Le transport du joueur reste explicite
//! (`handle_player_movement` ajoute la vitesse de son support).

use std::f32::consts::TAU;

use avian2d::prelude::*;
use bevy::prelude::*;

use crate::game::{
    PLANET_RADIUS,
    mining_vfx::{AsteroidDamaged, AsteroidShatter},
    player::Player,
    terrain_layers,
    upgrade::{Inventory, SkillNode},
    visuals::Visuals,
};
use crate::physics::FIXED_DT;

/// Rayon de l'astéroïde (visuel et collider).
///
/// Doublé de `8` à `16` en même temps que la bande s'épaississait
/// (`ASTEROID_MIN_ALTITUDE` → `ASTEROID_MAX_ALTITUDE`, `3000 u`) : une bande plus
/// large donne des cellules de grille plus grandes, donc les rochers peuvent
/// grossir sans se chevaucher (voir `ASTEROID_COUNT`). La densité locale, elle,
/// **baisse** — c'est le prix de l'épaisseur, assumé.
///
/// Choix de rendu, **pas** une contrainte physique : la grenade file à
/// `PROJECTILE_SPEED * FIXED_DT` = `37.5 u/tick`, mais Avian fait `6` sous-pas
/// par pas (`SubstepCount`, valeur par défaut), soit `6.25 u` de déplacement
/// discret — un cinquième du diamètre du rocher (`32 u`). Le
/// `CcdPlugin` (installé par `PhysicsPlugins::default()`) balaie en plus le
/// trajet d'un corps rapide contre les corps **statiques et cinématiques**
/// (`CcdFilter::DEFAULT`). Voir le test
/// `grenade_does_not_tunnel_through_asteroid`.
pub(crate) const ASTEROID_RADIUS: f32 = 16.;

/// Points de vie d'un astéroïde : il en faut **deux** explosions pour le
/// détruire (`2 × EXPLOSION_DAMAGE`).
///
/// Volontairement au-dessus d'`EXPLOSION_DAMAGE` : une explosion le projette
/// (`ASTEROID_KNOCK_SPEED`) et laisse une entaille, il faut insister pour le
/// casser. C'est ce qui rend le recul *lisible* — à un point de vie, le rocher
/// était désinséré dans le tick même de l'explosion, avant que sa nouvelle
/// vitesse ait pu être intégrée.
///
/// Les deux valeurs sont **basses** (`2` et `1`) depuis l'arrivée du laser :
/// c'est la grandeur de la jauge (`ASTEROID_BREAK_GAUGE`) qui règle la cadence
/// du laser, plus le nombre de PV.
pub(crate) const ASTEROID_MAX_HP: f32 = 2.;

/// Jauge de brisage du laser exigée pour infliger `1` dégât.
///
/// Le laser verse `LASER_BREAK_PER_SECOND` points par seconde de contact, donc
/// cette valeur fixe la cadence : `100` à `100/s` = un dégât de laser par
/// seconde. La jauge **appartient au rocher** : elle persiste quand le
/// faisceau le quitte et ne redescend jamais (voir `Asteroid::add_laser_break`).
pub(crate) const ASTEROID_BREAK_GAUGE: f32 = 100.;

/// Masse d'un astéroïde, en unités de masse Avian.
///
/// `≈ 12 ×` celle du joueur (capsule `r=20`, `L=40`, densité `1` → ≈ `2857`) :
/// le joueur **bouscule** franchement le rocher — un choc direct à sa vitesse
/// maximale lui transmet une dizaine de `u/s`, et posé dessus il l'enfonce —
/// tout en restant assez lourd pour servir d'ancrage crédible au jetpack. La
/// gravité du jeu est une `ConstantForce` **constante** (`force_intensity` =
/// `2_025_000`), soit ≈ `61 u/s²` sur `3,3e4` : le ressort radial ne se déforme
/// que de ≈ `14 u`, mais c'est le **suiveur** qui, sur la durée, laisse le
/// rocher descendre — voir `ASTEROID_MAX_ORBIT_DRIFT`, qui borne ça. C'est ce
/// bornage, et non la masse, qui règle la profondeur d'enfoncement.
///
/// À `1e6` le rocher était inébranlable ; à `1e5` il fallait déjà un choc franc
/// pour le déplacer. À `3,3e4` une simple percussion suffit, sans que la
/// ceinture perde sa tenue (toutes les interactions rocher ↔ rocher restent
/// mass-invariantes).
///
/// Nécessite `NoAutoMass` : sans ce marqueur Avian ignore `Mass` et recalcule la
/// masse depuis le collider (`≈ 1018`), et le rocher redevient un fétu.
pub(crate) const ASTEROID_MASS: f32 = 3.3e4;

/// Variation de vitesse imprimée à un astéroïde par une explosion, en u/s.
///
/// L'explosion n'utilise **pas** `intensité × 1/masse` ici : avec
/// `ASTEROID_MASS` cela donnerait ≈ `45 u/s` (presque dix fois moins que les
/// `400 u/s` voulus), et avec la masse par
/// défaut du collider (`≈ 1018`) cela donnerait `≈ 1474 u/s` (le rocher quitte
/// le niveau). On fixe donc directement la vitesse : `400 u/s` portent le rocher
/// à ≈ `43 u` de son orbite à `5 s`, et le suiveur garde ce déplacement avant que
/// le retour lent ne l'estompe (≈ `2.8 u` à `10 min`).
pub(crate) const ASTEROID_KNOCK_SPEED: f32 = 400.;

/// Période du ressort radial qui ramène le rocher sur son rayon nominal.
///
/// Donne `k_p = (2π/T)²` et un amortissement critique `k_d = 2·(2π/T)`. À `3 s`,
/// le rocher rejoint sa **cible** en quelques secondes (c'est la cible, mobile,
/// qui porte le déplacement — voir `ASTEROID_ORBIT_FOLLOW_PERIOD`), et `ω_s·dt`
/// vaut `0.035`, très loin de l'instabilité de l'Euler explicite.
pub(crate) const ASTEROID_ORBIT_SPRING_PERIOD: f32 = 3.;

/// Période du rappel tangentiel qui ramène le rocher à sa vitesse d'orbite.
pub(crate) const ASTEROID_ORBIT_TANGENT_PERIOD: f32 = 1.;

/// Constante de temps du **suiveur** d'orbite, en secondes.
///
/// Le rayon cible glisse vers le rayon réel avec ce retard : un déplacement subi
/// est donc **accepté**, puis le ressort radial tient le rocher sur sa nouvelle
/// cible. C'est le réglage de « le déplacement tient » : à `1 s`, un choc de
/// `ASTEROID_KNOCK_SPEED` écarte le rocher de ≈ `43 u` à `5 s` et ≈ `34 u` à
/// `1 min`. Plus grand (`4 s`), le ressort reprend l'excursion avant qu'elle soit
/// intégrée dans la cible et le rocher ne bouge presque pas (`17 u`).
///
/// Doit rester petit devant `ASTEROID_ORBIT_RETURN_PERIOD`, sinon le suivi
/// court-circuite le retour et le rocher ne revient jamais.
pub(crate) const ASTEROID_ORBIT_FOLLOW_PERIOD: f32 = 1.;

/// Constante de temps du **retour lent** vers le rayon de naissance, en secondes.
///
/// Sans lui, rien ne corrige jamais la dérive : mesuré `≈ -8.6 u/h` d'enfoncement
/// au repos, et sur une longue session les rochers migrent vers le plafond et
/// vers la surface pendant que la ceinture se déforme. À `120 s`, le déplacement
/// d'un choc s'estompe en deux à trois minutes et la dérive reste bornée
/// (mesuré : `-0.6 u` sur une heure simulée).
///
/// C'est le robinet du compromis « le déplacement tient » / « la carte se
/// répare ».
pub(crate) const ASTEROID_ORBIT_RETURN_PERIOD: f32 = 120.;

/// Écart maximal entre le rayon **cible** d'un rocher et son rayon de naissance.
///
/// C'est le bornage de la dérive elle-même : `target_radius` peut suivre le
/// rocher, mais jamais à plus de `200 u` de son orbite d'origine. Sans lui, une
/// charge **persistante** — un joueur debout sur le rocher, dont le poids est une
/// `ConstantForce` de `2_025_000` — fait couler la cible sans fin : mesuré
/// `-559 u` en vingt minutes, le suiveur n'ayant aucune mémoire de la naissance
/// que le retour lent à `120 s`.
///
/// Avec le bornage, le même poids produit une **oscillation lente** bornée par ce
/// plafond (mesuré sur 8 min : `-24 u` à `10 s`, `-140 u` à `2 min`, `+202 u` à
/// `6 min`, écart maximal `203 u`) au lieu d'une dérive. Le suiveur et le retour
/// lent forment une boucle dont la période se compte en dizaines de minutes.
///
/// C'est aussi le plancher du plafond : la cible reste dans
/// `[max(naissance - 200, surface), min(naissance + 200, plafond)]`. Bien plus
/// grand que le déplacement d'un choc (`≈ 43 u`), donc invisible sur les coups
/// normaux.
///
/// **Compromis à connaître** : ce bornage *est* la raideur du rocher sous une
/// charge persistante. Le baisser rend le rocher plus ferme sous le joueur mais
/// limite aussi jusqu'où un choc peut le pousser ; le monter fait l'inverse.
/// C'est un réglage de ressenti, pas de correction.
pub(crate) const ASTEROID_MAX_ORBIT_DRIFT: f32 = 200.;

/// Hauteur maximale d'un astéroïde au-dessus de la surface.
///
/// Volontairement **au-dessus** de `ASTEROID_MAX_ALTITUDE` (`3120 u`) : des
/// rochers naissent à cette altitude et seraient rappelés au premier tick si le
/// plafond passait par là. Un rocher poussé au-delà est retenu par le ressort
/// (la cible est bornée) puis, si le pas l'a franchi, par la butée dure de
/// `clamp_asteroids_under_the_ceiling`.
pub(crate) const ASTEROID_CEILING_ALTITUDE: f32 = 3420.;

/// Rayon du rocher **doré** (visuel et collider) : `≈ 2 ×` un rocher normal.
pub(crate) const GOLD_ASTEROID_RADIUS: f32 = 30.;

/// Points de vie du rocher doré.
///
/// `3 ×` le niveau d'avant (`6`) : `18 × ASTEROID_BREAK_GAUGE` à
/// `LASER_BREAK_PER_SECOND` (`100/s`) = `≈ 18 s` de contact laser, ou `18`
/// explosions à la base. Volontairement au-dessus d'`ASTEROID_MAX_HP`.
pub(crate) const GOLD_ASTEROID_MAX_HP: f32 = 18.;

/// Masse du rocher doré : `∝ r²`, soit
/// `ASTEROID_MASS × (GOLD_ASTEROID_RADIUS / ASTEROID_RADIUS)² ≈ 1,16e5`.
///
/// Le pilotage d'orbite est une **accélération** (indépendante de la masse) : le
/// rocher reste donc poussable, mais se comporte comme un solide plus lourd.
pub(crate) const GOLD_ASTEROID_MASS: f32 = ASTEROID_MASS
    * (GOLD_ASTEROID_RADIUS / ASTEROID_RADIUS)
    * (GOLD_ASTEROID_RADIUS / ASTEROID_RADIUS);

/// Hauteur maximale du rocher doré au-dessus de la surface.
pub(crate) const GOLD_ASTEROID_CEILING_ALTITUDE: f32 = 4700.;

/// Bande d'altitude du rocher doré : **distincte** de la ceinture normale
/// (`120–3120`), au-dessus. Le bord inférieur (`3400`) est `20 u` sous le
/// plafond dur normal (`3420`) — un rocher normal fortement poussé peut donc le
/// croiser, sans conséquence (les deux sont solides).
pub(crate) const GOLD_ASTEROID_MIN_ALTITUDE: f32 = 3400.;
pub(crate) const GOLD_ASTEROID_MAX_ALTITUDE: f32 = 4400.;

/// Nombre de rochers dorés par niveau.
///
/// `×4` (`256 → 1 024`) : les dorés passant à `3 ×` leur PV, quadrupler le
/// nombre de cibles compense la durée de farm des lingots (voir
/// `GOLD_ASTEROID_MAX_HP`). Chaque doré rapporte toujours **un** lingot.
pub(crate) const GOLD_ASTEROID_COUNT: usize = 1_024;

/// Décalage de graine de la grille dorée, pour que son motif de jeu ne soit pas
/// corrélé à celui de la ceinture normale (qui démarre à `0`).
const GOLD_SEED_OFFSET: u32 = 1_000_000;

/// Paramètres par **type** de rocher.
///
/// Deux types coexistent : le rocher `Normal` de la ceinture principale, et le
/// rocher `Gold`, plus gros, plus résistant, doré, qui vit dans sa **propre**
/// bande d'altitude et donne la monnaie `Lingot` (`game::upgrade`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AsteroidKind {
    Normal,
    Gold,
}

impl AsteroidKind {
    /// Rayon (visuel et collider).
    pub(crate) fn radius(self) -> f32 {
        match self {
            AsteroidKind::Normal => ASTEROID_RADIUS,
            AsteroidKind::Gold => GOLD_ASTEROID_RADIUS,
        }
    }

    /// Points de vie initiaux.
    pub(crate) fn max_hp(self) -> f32 {
        match self {
            AsteroidKind::Normal => ASTEROID_MAX_HP,
            AsteroidKind::Gold => GOLD_ASTEROID_MAX_HP,
        }
    }

    /// Masse Avian explicite.
    pub(crate) fn mass(self) -> f32 {
        match self {
            AsteroidKind::Normal => ASTEROID_MASS,
            AsteroidKind::Gold => GOLD_ASTEROID_MASS,
        }
    }

    /// Hauteur maximale au-dessus de la surface.
    pub(crate) fn ceiling_altitude(self) -> f32 {
        match self {
            AsteroidKind::Normal => ASTEROID_CEILING_ALTITUDE,
            AsteroidKind::Gold => GOLD_ASTEROID_CEILING_ALTITUDE,
        }
    }

    /// Bande d'altitude de naissance `(min, max)`.
    pub(crate) fn altitude_band(self) -> (f32, f32) {
        match self {
            AsteroidKind::Normal => (ASTEROID_MIN_ALTITUDE, ASTEROID_MAX_ALTITUDE),
            AsteroidKind::Gold => (GOLD_ASTEROID_MIN_ALTITUDE, GOLD_ASTEROID_MAX_ALTITUDE),
        }
    }
}

/// Coefficient de restitution d'un astéroïde ([`Restitution::new`]).
///
/// Avian combine deux corps avec `CoefficientCombine::Average` par défaut, donc
/// rocher ↔ rocher rebondit à `0.5`, rocher ↔ joueur et rocher ↔ planète (dont
/// la restitution est nulle) à `0.25`. Sans elle, deux rochers qui se croisent
/// s'agglutinent au lieu de se repousser.
pub(crate) const ASTEROID_RESTITUTION: f32 = 0.5;

/// Nombre de rochers **gris** au niveau 0 (avant tout achat), et **plafond** de
/// la piste « Densite » à son niveau maximal.
pub(crate) const ASTEROID_BASE_COUNT: usize = 6_400;

/// Nombre de rochers gris ajoutés par niveau de la piste « Densite ».
///
/// `ASTEROID_BASE_COUNT + ASTEROID_DENSITY_MAX_LEVEL × ASTEROID_COUNT_PER_LEVEL
/// = ASTEROID_COUNT` : la piste finie rejoint exactement le plafond.
pub(crate) const ASTEROID_COUNT_PER_LEVEL: usize = 2_400;

/// Plafond de la ceinture grise, atteint au niveau maximal de la piste
/// « Densite » (`ASTEROID_DENSITY_MAX_LEVEL`, `game::upgrade`).
///
/// `20 ×` le niveau d'origine (`1280`), **conservé** quand la bande a été
/// épaissie et les rochers agrandis : à compte constant et surface plus grande,
/// la **densité locale baisse** (`×0,22` du lot ×20 initial). C'est assumé — la
/// ceinture devient un **volume** épais, moins rempli au m², pas un disque dense.
/// Voir `ASTEROID_RADIUS` (distinctness) et `ASTEROID_MAX_ALTITUDE` (aire).
pub(crate) const ASTEROID_COUNT: usize = 25_600;

/// Nombre de rochers **gris** pour un niveau de la piste « Densite », borné au
/// plafond [`ASTEROID_COUNT`].
pub(crate) fn gray_count_for_level(level: u32) -> usize {
    (ASTEROID_BASE_COUNT + ASTEROID_COUNT_PER_LEVEL * level as usize).min(ASTEROID_COUNT)
}

/// Jeu appliqué à chaque rocher sur sa cellule de grille, en fraction de la
/// taille de cellule (par axe, avant remise sur `-1..1`).
///
/// La grille garantit des rochers distincts ; le jeu casse la régularité sans
/// rapprocher deux voisins. Borné par
/// `cellule · (1 - 2 · jeu) > 2 · ASTEROID_RADIUS` : à `0.18`, la distance
/// minimale entre deux voisins vaut `0.64 · cellule` (`≈ 45 u` à `25 600`
/// rochers), au-dessus du diamètre (`32 u`).
const ASTEROID_GRID_JITTER: f32 = 0.18;

/// Plan de spawn des astéroïdes du niveau.
///
/// Le niveau au repos utilise son [`Default`] ([`ASTEROID_BASE_COUNT`] rochers
/// gris), et la piste « Densite » (`game::upgrade`) l'écrit jusqu'au plafond
/// [`ASTEROID_COUNT`]. La feature `bench` le remplace par un total arbitraire
/// tiré de `--asteroids` (voir [`AsteroidSpawnPlan::from_total`]) : la
/// distribution est **la même recette**, plus ou moins dense, pas un autre
/// niveau.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct AsteroidSpawnPlan {
    /// Nombre de rochers.
    pub count: usize,
}

impl Default for AsteroidSpawnPlan {
    fn default() -> Self {
        Self {
            count: ASTEROID_BASE_COUNT,
        }
    }
}

impl AsteroidSpawnPlan {
    /// Nombre total de rochers que ce plan fait naître.
    pub fn total(&self) -> usize {
        self.count
    }

    /// Plan d'un **total** donné de rochers.
    ///
    /// Le plafond de la piste « Densite » s'obtient avec
    /// `from_total(ASTEROID_COUNT)`.
    pub fn from_total(n: usize) -> Self {
        Self { count: n }
    }
}

/// Bande d'altitude : distance au-dessus de la surface où vivent les rochers.
///
/// Le minimum (`120`) garde le bord inférieur au-dessus de la surface
/// (`ASTEROID_MIN_ALTITUDE > ASTEROID_RADIUS`) ; le maximum (`3120`) reste dans le
/// champ de gravité (`gravity_field_radius` = `10000`, soit `5120 + 3120 = 8240`).
pub(crate) const ASTEROID_MIN_ALTITUDE: f32 = 120.;
pub(crate) const ASTEROID_MAX_ALTITUDE: f32 = 3120.;

/// Période de révolution **nominale**, en secondes simulées.
///
/// La vitesse tangentielle correspondante vaut `2π × 6740 / 600` ≈ `70 u/s`,
/// très en dessous de la vitesse maximale du joueur (`450 u/s`), qui peut donc
/// rester posé dessus. Chaque rocher s'en écarte de
/// `ASTEROID_ORBIT_PERIOD_VARIATION`.
pub(crate) const ASTEROID_ORBIT_PERIOD: f32 = 600.;

/// Variation relative de la période d'orbite, et donc de la vitesse.
///
/// Chaque rocher tire sa propre période dans
/// `[P·(1-v), P·(1+v)]` (`600 × [0.6, 1.4]` = `[360, 840] s`, soit des vitesses
/// tangentielles de `≈ 50` à `≈ 118 u/s`). Le **sens** de rotation, lui, est
/// unique pour tout le niveau (anti-horaire) : c'est cet écart de vitesse, et lui
/// seul, qui fait qu'un rocher en rattrape un autre et le percute.
pub(crate) const ASTEROID_ORBIT_PERIOD_VARIATION: f32 = 0.4;

pub struct AsteroidPlugin;

impl Plugin for AsteroidPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AppliedDensityLevel>();
        app.add_systems(
            // Avant le pas : la piste « Densite » met le plan à jour, le champ se
            // reconstruit si le plan a bougé, puis le streaming matérialise le
            // voisinage du joueur. Enfin on écrit l'accélération de commande
            // qu'Avian intègre.
            FixedUpdate,
            (
                apply_asteroid_density
                    .run_if(resource_exists::<Inventory>)
                    .run_if(resource_exists::<AsteroidSpawnPlan>),
                rebuild_asteroid_field
                    .run_if(resource_exists::<Inventory>)
                    .run_if(resource_exists::<AsteroidField>)
                    .run_if(resource_exists::<AsteroidSpawnPlan>),
                stream_asteroids
                    .before(handle_asteroid_orbit)
                    .run_if(resource_exists::<AsteroidField>),
                handle_asteroid_orbit,
            )
                .chain(),
        )
        .add_systems(
            // Après le pas : la butée dure corrige une `Position` déjà intégrée,
            // elle doit donc lire le résultat du solveur. **Avant `Writeback`**
            // pour que la position rognée soit celle recopiée dans `Transform`
            // au même tick, sinon le rocher s'affiche à sa position d'avant
            // rognage (un pas de retard, soit jusqu'à `800/60 ≈ 13 u`).
            FixedPostUpdate,
            clamp_asteroids_under_the_ceiling
                .after(PhysicsSystems::StepSimulation)
                .before(PhysicsSystems::Writeback),
        )
        .add_observer(on_asteroid_take_damage);
    }
}

/// Astéroïde en orbite autour d'une planète.
#[derive(Debug, Component)]
pub struct Asteroid {
    /// Type du rocher : fixe ses constantes physiques (rayon, masse, PV,
    /// plafond) et la monnaie qu'il rapporte.
    kind: AsteroidKind,
    hp: f32,
    /// Jauge de brisage du laser, **persistante** : elle monte tant que le
    /// faisceau touche ce rocher et survit à son départ. Chaque
    /// `ASTEROID_BREAK_GAUGE` franchi retire `1` point de vie (voir
    /// `add_laser_break`).
    break_gauge: f32,
    /// Centre de l'orbite (le centre de la planète).
    orbit_center: Vec2,
    /// Rayon de **naissance**, figé au spawn : c'est le point que le retour lent
    /// cherche à rejoindre.
    spawn_radius: f32,
    /// Rayon **cible** de l'asservissement, mobile : c'est lui qui accepte un
    /// déplacement (voir `ASTEROID_ORBIT_FOLLOW_PERIOD`) et que le retour lent
    /// ramène vers `spawn_radius`.
    target_radius: f32,
    /// Vitesse angulaire, en radians par seconde simulée.
    angular_speed: f32,
}

impl Asteroid {
    /// Rayon du rocher (visuel et collider), selon son type.
    pub(crate) fn radius(&self) -> f32 {
        self.kind.radius()
    }

    /// Verse `gauge` points dans la jauge de brisage et renvoie le nombre de
    /// dégâts gagnés (`1` par tranche de `ASTEROID_BREAK_GAUGE`).
    ///
    /// Le reste est **conservé** : au lieu de remettre la jauge à zéro, on ne
    /// retire que les tranches complètes, sinon le brisage d'un rocher
    /// dépendrait de la découpe du temps en pas.
    pub(crate) fn add_laser_break(&mut self, gauge: f32) -> u32 {
        self.break_gauge += gauge;

        let mut damage = 0;
        while self.break_gauge >= ASTEROID_BREAK_GAUGE {
            self.break_gauge -= ASTEROID_BREAK_GAUGE;
            damage += 1;
        }

        damage
    }
}

#[cfg(test)]
impl Asteroid {
    /// Astéroïde nu, sans orbite, pour les tests qui n'ont besoin que d'une
    /// cible solide (faisceau laser, dégâts). Type `Normal`.
    pub(crate) fn for_test() -> Self {
        Self::for_test_kind(AsteroidKind::Normal)
    }

    /// Astéroïde nu d'un type donné, pour les tests qui visent le doré.
    pub(crate) fn for_test_kind(kind: AsteroidKind) -> Self {
        Asteroid {
            kind,
            hp: kind.max_hp(),
            break_gauge: 0.,
            orbit_center: Vec2::ZERO,
            spawn_radius: 0.,
            target_radius: 0.,
            angular_speed: 0.,
        }
    }

    pub(crate) fn hit_points(&self) -> f32 {
        self.hp
    }

    pub(crate) fn break_gauge(&self) -> f32 {
        self.break_gauge
    }
}

/// Dégâts infligés à l'astéroïde `entity`.
#[derive(Debug, Event)]
pub struct AsteroidTakeDamage {
    pub entity: Entity,
    pub amount: f32,
}

/// Place d'un astéroïde sur son orbite : un angle, une altitude au-dessus de la
/// surface, et la vitesse angulaire (positive pour tout le niveau, donc sens
/// anti-horaire unique).
#[derive(Debug, Clone, Copy)]
pub(crate) struct OrbitalSlot {
    /// Type du rocher de cet emplacement.
    kind: AsteroidKind,
    angle: f32,
    altitude: f32,
    angular_speed: f32,
}

impl OrbitalSlot {
    /// Type du rocher de cet emplacement.
    pub(crate) fn kind(self) -> AsteroidKind {
        self.kind
    }

    /// Position sur l'orbite, pour un centre donné (au temps zéro).
    #[cfg(test)]
    fn position(self, center: Vec2) -> Vec2 {
        self.position_at(center, 0.)
    }

    /// Position nominale à l'instant `elapsed` (secondes simulées).
    ///
    /// Fonction pure du temps : c'est ce qui permet au **streaming** de
    /// reconstruire un rocher absent sans rien mémoriser d'autre que son
    /// emplacement. La vue radar la lit aussi, pour les rochers non matérialisés.
    pub(crate) fn position_at(self, center: Vec2, elapsed: f32) -> Vec2 {
        let radius = PLANET_RADIUS + self.altitude;
        let angle = self.angle + self.angular_speed * elapsed;
        center + Vec2::new(angle.cos(), angle.sin()) * radius
    }
}

/// Flottant déterministe dans `[0, 1)` tiré d'un entier.
///
/// Le projet n'a pas de RNG (`bevy_rand` a été retiré) : on **hache** l'entier au
/// lieu de tirer un nombre. Le « hasard » est donc reproductible à l'identique
/// d'une exécution à l'autre (uniquement des opérations entières), et le niveau
/// reste testable.
fn rand01(seed: u32) -> f32 {
    let mut x = seed.wrapping_add(0x9e37_79b9);
    x = (x ^ (x >> 16)).wrapping_mul(0x21f0_aaad);
    x = (x ^ (x >> 15)).wrapping_mul(0x735a_2d97);
    x ^= x >> 15;
    (x >> 8) as f32 / (1u32 << 24) as f32
}

/// Période d'orbite d'un astéroïde, en secondes simulées. **Toujours positive** :
/// tout le niveau tourne dans le même sens (anti-horaire).
///
/// Elle portait autrefois le signe du sens de rotation — Avian intègre `ω · r`.
/// Le sens étant désormais unique, elle n'est plus qu'une magnitude, et `ω =
/// TAU / période` est positif partout.
///
/// Tirée d'une graine entière : déterministe, pas de RNG (`bevy_rand` est
/// retiré). `variation` est la variation relative de période. Les graines et
/// l'ordre des tirages sont **inchangés** : seules les magnitudes comptent, et
/// elles restent identiques au niveau d'avant.
fn orbit_period(seed: u32, variation: f32) -> f32 {
    ASTEROID_ORBIT_PERIOD * (1. + (rand01(seed) * 2. - 1.) * variation)
}

/// Répartition déterministe des astéroïdes : un **champ uniforme** sur l'anneau.
///
/// Fonction pure (pas de RNG, pas d'accès au monde) : directement testable.
///
/// Le champ est une **grille stratifiée** : l'anneau est découpé en cellules
/// (secteurs d'angle × tranches d'altitude) de côté comparable en unités monde,
/// et chaque rocher se pose au centre de sa cellule avec un léger jeu
/// (`ASTEROID_GRID_JITTER`). La grille garantit des rochers **distincts** — ce
/// qu'un tirage purement aléatoire ne savait pas faire — et le jeu casse la
/// régularité.
///
/// Le niveau d'avant alignait des **amas** `4 × 3` : à `96` amas sur `1280`
/// rochers, l'écart entre amas (`TAU/96 ≈ 0.065 rad`) était du même ordre que
/// l'étalement d'une grappe (`0.05 rad ≈ 281 u`). Densifier cette recette la
/// détruit — il faudrait `1920` amas de `281 u` pour tenir `25 600` rochers sur
/// un anneau de `≈ 35 000 u`, soit `15 ×` le tour complet — donc on abandonne
/// les amas au profit d'un champ 2D, qui tient à toute densité.
fn asteroid_slots_with(plan: AsteroidSpawnPlan) -> Vec<OrbitalSlot> {
    let (min, max) = AsteroidKind::Normal.altitude_band();
    slots_in_band(plan.total(), min, max, AsteroidKind::Normal, 0)
}

/// Répartition de la bande **dorée** : même recette que la ceinture, sur la
/// bande propre du type `Gold`, avec un décalage de graines pour ne pas corréler
/// les deux motifs de jeu.
fn gold_slots() -> Vec<OrbitalSlot> {
    let (min, max) = AsteroidKind::Gold.altitude_band();
    slots_in_band(
        GOLD_ASTEROID_COUNT,
        min,
        max,
        AsteroidKind::Gold,
        GOLD_SEED_OFFSET,
    )
}

/// Grille stratifiée d'une bande d'altitude : `n` emplacements du type `kind`,
/// répartis uniformément entre `min_altitude` et `max_altitude` (voir la recette
/// détaillée ci-dessus). `seed_offset` décale la graine de hachage — deux bandes
/// décalées ne partagent pas le même motif de jeu.
fn slots_in_band(
    n: usize,
    min_altitude: f32,
    max_altitude: f32,
    kind: AsteroidKind,
    seed_offset: u32,
) -> Vec<OrbitalSlot> {
    let mut slots = Vec::with_capacity(n);
    if n == 0 {
        return slots;
    }

    let band = max_altitude - min_altitude;
    let (cols, rows) = grid_shape_for(n, min_altitude, max_altitude);
    let cell_angle = TAU / cols as f32;
    let cell_altitude = band / rows as f32;

    for index in 0..n {
        let seed = seed_offset.wrapping_add(index as u32);
        let column = index % cols;
        let row = index / cols;

        let angle = (column as f32 + 0.5 + (rand01(seed * 2) * 2. - 1.) * ASTEROID_GRID_JITTER)
            * cell_angle;
        let altitude = min_altitude
            + (row as f32 + 0.5 + (rand01(seed * 2 + 1) * 2. - 1.) * ASTEROID_GRID_JITTER)
                * cell_altitude;
        let period = orbit_period(seed, ASTEROID_ORBIT_PERIOD_VARIATION);

        slots.push(OrbitalSlot {
            kind,
            angle,
            altitude,
            angular_speed: TAU / period,
        });
    }

    slots
}

/// Forme de la grille qui couvre l'anneau pour `n` rochers : `(cols, rows)`.
///
/// La cellule vise un carré en unités monde — sa surface vaut l'aire de
/// l'anneau divisée par le nombre de rochers — puis `rows` est déduit par un
/// plafond, pour que `cols * rows >= n` quelle que soit la division.
fn grid_shape_for(n: usize, min_altitude: f32, max_altitude: f32) -> (usize, usize) {
    let band = max_altitude - min_altitude;
    let mean_radius = PLANET_RADIUS + (min_altitude + max_altitude) / 2.;
    let cell = (TAU * mean_radius * band / n.max(1) as f32)
        .sqrt()
        .max(1e-3);
    let cols = ((TAU * mean_radius / cell).round() as usize).max(1);
    let rows = n.div_ceil(cols).max(1);
    (cols, rows)
}

/// Rayon (unités monde) autour du joueur où un rocher est **matérialisé**.
///
/// À `25 600` rochers, la physique coûte `≈ 11,5 ms` de pas fixe en moyenne et
/// `≈ 17,1 ms` au pic (mesuré en release, tête haute) : le pic dépasse le budget
/// d'une frame (`FIXED_DT = 16,67 ms`). Seuls les rochers proches du joueur
/// existent donc physiquement — les autres ne sont qu'une **position nominale**,
/// recalculée à la volée. Le champ paraît plein, la simulation reste légère.
pub(crate) const ASTEROID_STREAM_RADIUS: f32 = 1_500.;

/// Hystérésis de désinsértion : un rocher n'est retiré qu'au-delà de ce rayon.
///
/// Plus grand que `ASTEROID_STREAM_RADIUS` pour qu'un rocher à la frontière ne
/// soit pas créé puis détruit à chaque évaluation (clignotement).
pub(crate) const ASTEROID_STREAM_DESPAWN_RADIUS: f32 = 1_800.;

/// Période de réévaluation du champ, en secondes simulées.
pub(crate) const ASTEROID_STREAM_PERIOD: f32 = 0.25;

/// Le **champ d'astéroïdes** : la recette complète (`slots`) et l'état du
/// streaming (`resident`, horloge).
///
/// Les positions nominales sont une **fonction pure du temps**
/// ([`OrbitalSlot::position_at`]) : rien à mémoriser pour les rochers absents. Le
/// seul état est la liste des entités vivantes, indexée par emplacement.
///
/// Insertion par `setup_level` (`game::mod`). Son absence désactive le streaming
/// — c'est ce qui permet aux tests qui ne montent que `AsteroidPlugin` de tourner
/// sans champ.
#[derive(Resource)]
pub(crate) struct AsteroidField {
    center: Vec2,
    slots: Vec<OrbitalSlot>,
    /// Entité vivante de chaque emplacement, ou `None` s'il est absent.
    resident: Vec<Option<Entity>>,
    /// Temps simulé écoulé, en secondes : la phase de chaque orbite.
    elapsed: f32,
    /// Temps depuis la dernière réévaluation.
    timer: f32,
}

impl AsteroidField {
    pub(crate) fn new(plan: AsteroidSpawnPlan, center: Vec2) -> Self {
        let mut slots = asteroid_slots_with(plan);
        // La bande dorée s'ajoute à la ceinture normale : les deux vivent dans le
        // même champ, donc le même streaming.
        slots.extend(gold_slots());
        let resident = vec![None; slots.len()];
        Self {
            center,
            slots,
            resident,
            elapsed: 0.,
            // Force une réévaluation au premier pas fixe.
            timer: ASTEROID_STREAM_PERIOD,
        }
    }

    /// Emplacements du champ (les deux ceintures confondues), dans l'ordre de
    /// génération. La vue radar les parcourt pour dessiner les rochers même
    /// **non matérialisés** par le streaming (leur position reste une fonction
    /// pure du temps).
    pub(crate) fn slots(&self) -> &[OrbitalSlot] {
        &self.slots
    }

    /// Centre des orbites (le centre de la planète).
    pub(crate) fn center(&self) -> Vec2 {
        self.center
    }

    /// Temps simulé écoulé, en secondes : la phase de chaque orbite.
    pub(crate) fn elapsed(&self) -> f32 {
        self.elapsed
    }

    /// Reconstruit la **ceinture grise** sur un nouveau plan (piste « Densite »),
    /// en préservant les rochers dorés.
    ///
    /// La grille grise change entièrement dès que le compte change (colonnes et
    /// lignes en dépendent), donc tous les résidents **gris** sont désinsérés :
    /// ils renaîtront à leur nouvelle position au streaming suivant. La bande
    /// dorée, elle, ne dépend pas du plan : ses résidents sont conservés et
    /// simplement réindexés (la grise les précède), ce qui évite de leur faire
    /// perdre leurs PV et leur poussée à chaque achat.
    pub(crate) fn rebuild(&mut self, plan: AsteroidSpawnPlan, commands: &mut Commands) {
        let gold = gold_slots();
        let old_gray = self.slots.len().saturating_sub(gold.len());
        let kept_gold: Vec<Option<Entity>> = self.resident[old_gray..].to_vec();

        for entity in self.resident[..old_gray].iter().flatten() {
            commands.entity(*entity).try_despawn();
        }

        let mut slots = asteroid_slots_with(plan);
        let new_gray = slots.len();
        slots.extend(gold);
        self.slots = slots;

        let mut resident = vec![None; self.slots.len()];
        resident[new_gray..].copy_from_slice(&kept_gold);
        self.resident = resident;

        // Force une réévaluation immédiate : les gris neufs se matérialisent tout
        // de suite autour du joueur.
        self.timer = ASTEROID_STREAM_PERIOD;
    }
}

/// Dernier niveau de la piste « Densite » appliqué au plan de spawn.
///
/// Distingue un **achat** d'un plan posé autrement : la feature `bench` insère
/// son propre total avant que le jeu ne tourne, et le sync ne doit pas l'écraser.
/// À `0` au démarrage (le plan par défaut est déjà la ceinture de base), donc la
/// première comparaison est un no-op.
#[derive(Resource)]
struct AppliedDensityLevel(u32);

impl Default for AppliedDensityLevel {
    fn default() -> Self {
        Self(0)
    }
}

/// Écrit le plan de spawn d'après le niveau de la piste « Densite ».
///
/// N'écrit que lorsque le **niveau a changé** (un achat), pour ne pas marquer
/// `AsteroidSpawnPlan` modifié à chaque pas (source de reconstructions inutiles)
/// ni écraser un plan venu d'ailleurs.
fn apply_asteroid_density(
    inventory: Res<Inventory>,
    mut applied: ResMut<AppliedDensityLevel>,
    mut plan: ResMut<AsteroidSpawnPlan>,
) {
    let level = inventory.level(SkillNode::AsteroidDensity);
    if applied.0 == level {
        return;
    }
    applied.0 = level;
    let target = gray_count_for_level(level);
    if plan.count != target {
        plan.count = target;
    }
}

/// Reconstruit le champ quand le plan a bougé (achat de la piste « Densite »).
fn rebuild_asteroid_field(
    plan: Res<AsteroidSpawnPlan>,
    mut field: ResMut<AsteroidField>,
    mut commands: Commands,
) {
    if !plan.is_changed() {
        return;
    }
    field.rebuild(*plan, &mut commands);
}

/// **Streaming** : matérialise les rochers proches du joueur, retire les autres.
///
/// Le joueur est la référence : un rocher sous ses pieds est à distance nulle,
/// donc toujours matérialisé — le support ne peut pas disparaître sous lui. Un
/// rocher poussé hors du rayon d'hystérésis est désinséré ; sa poussée est perdue
/// (elle ne dure de toute façon qu'une à deux minutes, et le rocher est alors
/// loin, donc invisible).
fn stream_asteroids(
    mut field: ResMut<AsteroidField>,
    visuals: Res<Visuals>,
    players: Query<&Position, With<Player>>,
    mut commands: Commands,
) {
    field.elapsed += FIXED_DT;
    field.timer += FIXED_DT;
    if field.timer < ASTEROID_STREAM_PERIOD {
        return;
    }
    field.timer = 0.;

    let Ok(player) = players.single() else {
        return;
    };
    let player = player.0;

    for index in 0..field.slots.len() {
        let slot = field.slots[index];
        let nominal = slot.position_at(field.center, field.elapsed);
        let distance = nominal.distance(player);

        match field.resident[index] {
            None => {
                if distance <= ASTEROID_STREAM_RADIUS {
                    let entity = spawn_asteroid(
                        &mut commands,
                        &visuals,
                        slot.kind,
                        nominal,
                        field.center,
                        slot.angular_speed,
                    );
                    field.resident[index] = Some(entity);
                }
            }
            Some(entity) => {
                if distance > ASTEROID_STREAM_DESPAWN_RADIUS {
                    commands.entity(entity).try_despawn();
                    field.resident[index] = None;
                }
            }
        }
    }
}

fn spawn_asteroid(
    commands: &mut Commands,
    visuals: &Visuals,
    kind: AsteroidKind,
    position: Vec2,
    orbit_center: Vec2,
    angular_speed: f32,
) -> Entity {
    let offset = position - orbit_center;
    let orbit_radius = offset.length();
    // Vitesse initiale = vitesse de l'orbite nominale : le rocher démarre **sur**
    // son orbite, sans que le rappel ait à le rattraper. `tangent` est la
    // perpendiculaire anti-horaire (`+90°`) et `angular_speed` est positif, donc
    // le sens est déjà le bon.
    let tangent = Vec2::new(-offset.y, offset.x).normalize_or_zero();
    let velocity = tangent * angular_speed * orbit_radius;

    commands
        .spawn((
            Name::new("asteroid"),
            // Scale unitaire : le rayon vit dans le collider et le mesh. Un scale
            // non-unitaire serait reporté sur le collider par Avian
            // (`ColliderTransform.scale`), c'est-à-dire mis à l'échelle deux fois —
            // le bug qui faisait flotter le joueur sur la grande planète.
            Transform {
                translation: vec3(position.x, position.y, 1.),
                ..default()
            },
            Mesh2d(asteroid_mesh(visuals, kind)),
            MeshMaterial2d(asteroid_material(visuals, kind)),
            Asteroid {
                kind,
                hp: kind.max_hp(),
                break_gauge: 0.,
                orbit_center,
                spawn_radius: orbit_radius,
                target_radius: orbit_radius,
                angular_speed,
            },
            // Dynamique : le solveur de contacts et les explosions peuvent le
            // bousculer. Il ne tombe pas pour autant : `handle_asteroid_orbit` lui
            // fournit la centripète de son orbite, et rien d'autre ne l'attire.
            RigidBody::Dynamic,
            // La rotation est verrouillée : le rocher ne tourne pas (comportement
            // inchangé) et un impact excentré ne le fait pas pivoter.
            LockedAxes::ROTATION_LOCKED,
            Collider::circle(kind.radius()),
            // Masse explicite : `NoAutoMass` est **requis** pour qu'Avian la respecte
            // au lieu de la recalculer depuis la densité du collider.
            Mass(kind.mass()),
            NoAutoMass,
            // Canal de la loi de commande d'orbite (voir `handle_asteroid_orbit`).
            ConstantLinearAcceleration(Vec2::ZERO),
            // Propriétés de contact, groupées : un tuple-`Bundle` de Bevy est limité
            // à 15 éléments, et un sous-tuple en est un.
            //
            // - `Friction` : adhérence maximale sur le rocher. Le transport du joueur
            //   est assuré explicitement par `handle_player_movement`, le frottement
            //   ne fait qu'éviter de glisser sur place (Avian combine `(1+0.5)/2`).
            // - `Restitution` : le rocher rebondit sur ce qu'il touche (voir
            //   `ASTEROID_RESTITUTION`).
            // - `terrain_layers` : même solide que la planète, donc le rocher se
            //   percute lui-même, ses voisins, la planète.
            (
                Friction::new(1.0),
                Restitution::new(ASTEROID_RESTITUTION),
                terrain_layers(),
            ),
            Position(position),
            LinearVelocity(velocity),
        ))
        .id()
}

/// Mesh d'un rocher selon son type.
fn asteroid_mesh(visuals: &Visuals, kind: AsteroidKind) -> Handle<Mesh> {
    match kind {
        AsteroidKind::Normal => visuals.asteroid_mesh.clone(),
        AsteroidKind::Gold => visuals.gold_asteroid_mesh.clone(),
    }
}

/// Matériau d'un rocher selon son type.
fn asteroid_material(visuals: &Visuals, kind: AsteroidKind) -> Handle<ColorMaterial> {
    match kind {
        AsteroidKind::Normal => visuals.asteroid_material.clone(),
        AsteroidKind::Gold => visuals.gold_asteroid_material.clone(),
    }
}

/// Asservit chaque astéroïde sur son orbite circulaire, dont la cible est mobile.
///
/// Corps dynamique oblige, on n'écrit plus la vitesse (ce qui effacerait toute
/// impulsion subie) mais une **accélération** :
///
/// ```text
///   cible += (r - cible)             · dt / ASTEROID_ORBIT_FOLLOW_PERIOD
///   cible += (r_naissance - cible)   · dt / ASTEROID_ORBIT_RETURN_PERIOD
///   cible = cible bornée dans [surface, min(naissance + dérive, plafond)]
///
///   a = -u · ω²·cible                       centripète de la cible courante
///       -u · (k_p·(r - cible) + k_d·v_radial)  ressort radial amorti
///       -t · k_t·(v_tang - ω·cible)         rappel tangentiel
/// ```
///
/// `u` est la normale sortante au rayon courant et `t` sa tangente. Tout est
/// recalculé depuis la position et la vitesse **courantes**. Les deux premières
/// lignes sont ce qui distingue ce lot du précédent : la cible suit le rocher, au
/// lieu d'être le point fixe sur lequel on le ramène. Le troisième terme, très
/// lent, répare la carte à long terme.
///
/// L'accélération est en **monde** (`ConstantLinearAcceleration`), appliquée
/// telle quelle par Avian ; elle ne dépend pas de la masse, donc une masse
/// énorme n'écrase pas la commande.
fn handle_asteroid_orbit(
    mut q: Query<(
        &Position,
        &mut Asteroid,
        &LinearVelocity,
        &mut ConstantLinearAcceleration,
    )>,
) {
    // Ressort radial : raideur `ω_s²` et amortissement critique `2·ω_s`.
    let spring_speed = TAU / ASTEROID_ORBIT_SPRING_PERIOD;
    let radial_kp = spring_speed * spring_speed;
    let radial_kd = 2. * spring_speed;
    let tangent_kt = 1. / ASTEROID_ORBIT_TANGENT_PERIOD;
    // Fraction du chemin parcourue en un tick par chaque relaxation. Bornée à
    // `1` : une période plus courte que le pas ferait dépasser la cible.
    let follow_rate = (FIXED_DT / ASTEROID_ORBIT_FOLLOW_PERIOD).min(1.);
    let return_rate = (FIXED_DT / ASTEROID_ORBIT_RETURN_PERIOD).min(1.);

    for (position, mut asteroid, linvel, mut acceleration) in &mut q {
        let ceiling_radius = PLANET_RADIUS + asteroid.kind.ceiling_altitude();
        let offset = position.0 - asteroid.orbit_center;
        let radius = offset.length();
        // Repère local au rayon courant ; dégénéré au centre exact (impossible
        // en pratique), on retombe alors sur une base arbitraire.
        let (radial, tangent) = if radius > f32::EPSILON {
            let radial = offset / radius;
            (radial, Vec2::new(-radial.y, radial.x))
        } else {
            (Vec2::X, Vec2::Y)
        };

        // Suiveur : la cible glisse vers le rayon réel, donc un déplacement subi
        // est accepté. Puis le retour lent la ramène vers le rayon de naissance.
        asteroid.target_radius += (radius - asteroid.target_radius) * follow_rate;
        asteroid.target_radius +=
            (asteroid.spawn_radius - asteroid.target_radius) * return_rate;
        // La cible est bornée : par l'écart maximal à la naissance (une charge
        // persistante ne doit pas la faire couler sans fin), par la surface
        // (le rocher n'a pas de raison de viser sous la planète) et par le
        // plafond (au-dessus, le ressort ne pousse plus vers le haut ; la borne
        // dure est dans `clamp_asteroids_under_the_ceiling`).
        asteroid.target_radius = asteroid.target_radius.clamp(
            (asteroid.spawn_radius - ASTEROID_MAX_ORBIT_DRIFT)
                .max(PLANET_RADIUS + asteroid.kind.radius()),
            (asteroid.spawn_radius + ASTEROID_MAX_ORBIT_DRIFT).min(ceiling_radius),
        );

        let omega = asteroid.angular_speed;
        let target_radius = asteroid.target_radius;
        let target_speed = omega * target_radius;

        let v_radial = linvel.0.dot(radial);
        let v_tangent = linvel.0.dot(tangent);

        let a_radial = -(omega * omega * target_radius)
            - (radial_kp * (radius - target_radius) + radial_kd * v_radial);
        let a_tangent = -tangent_kt * (v_tangent - target_speed);

        acceleration.0 = radial * a_radial + tangent * a_tangent;
    }
}

/// Rogne un astéroïde qui a franchi le plafond pendant le pas.
///
/// Le ressort de `handle_asteroid_orbit` borne la *cible*, pas la position : un
/// choc violent franchirait quand même le plafond de `choc / ω_ressort` (≈ `190 u`
/// pour `ASTEROID_KNOCK_SPEED`). Cette butée est le garde-fou dur demandé —
/// « ils ne peuvent pas dépasser une certaine hauteur » — et elle tourne **après**
/// le pas, donc elle voit la position que le solveur vient de produire, mais
/// **avant** le `Writeback` d'Avian, pour que `Transform` reçoive la position
/// rognée au même tick.
///
/// La vitesse radiale sortante est annulée en même temps : sans cela, le rocher
/// resterait collé au plafond en y poussant à chaque tick. La composante
/// tangentielle, elle, est conservée — le rocher continue de tourner le long du
/// plafond.
fn clamp_asteroids_under_the_ceiling(
    mut q: Query<(&Asteroid, &mut Position, &mut LinearVelocity)>,
) {
    for (asteroid, mut position, mut linvel) in &mut q {
        let ceiling_radius = PLANET_RADIUS + asteroid.kind.ceiling_altitude();
        let offset = position.0 - asteroid.orbit_center;
        let radius = offset.length();
        if radius <= ceiling_radius || radius <= f32::EPSILON {
            continue;
        }

        let radial = offset / radius;
        position.0 = asteroid.orbit_center + radial * ceiling_radius;

        let v_radial = linvel.0.dot(radial);
        if v_radial > 0. {
            linvel.0 -= radial * v_radial;
        }
    }
}

fn on_asteroid_take_damage(
    event: On<AsteroidTakeDamage>,
    mut q: Query<(&mut Asteroid, Option<&Position>)>,
    // `Option` : les tests headless qui montent `AsteroidPlugin` sans
    // `UpgradePlugin` (orbite, contacts) n'ont pas d'inventaire, et n'ont pas
    // besoin d'en avoir un.
    inventory: Option<ResMut<Inventory>>,
    mut commands: Commands,
) {
    let Ok((mut asteroid, position)) = q.get_mut(event.entity) else {
        return;
    };

    // La récompense se joue sur la **transition** vers zéro : deux explosions
    // dans la même frame déclenchent deux fois cet observateur avant que le
    // `despawn` différé ne soit appliqué et `hp` décrémenté deux fois ; sans ce
    // garde, le même rocher créditerait deux minerais.
    let was_alive = asteroid.hp > 0.;
    asteroid.hp -= event.amount;

    // Un rocher déjà mort n'encaisse plus rien : pas de double crédit, pas de
    // flash sur un cadavre en attente de désinsértion.
    if !was_alive {
        return;
    }

    if asteroid.hp <= 0. {
        // Le cadavre va disparaître : on fige sa position maintenant pour que le
        // jet de débris (`game::mining_vfx`) naisse sur le rocher, pas dans le
        // vide après le `despawn` différé. `Position` est optionnelle pour les
        // tests qui ne montent qu'un `Asteroid` nu (sans corps physique).
        if let Some(position) = position {
            commands.trigger(AsteroidShatter {
                position: position.0,
            });
        }
        if let Some(mut inventory) = inventory {
            // La monnaie dépend du **type** : le rocher doré donne un lingot, le
            // rocher normal un minerai. Jamais les deux.
            match asteroid.kind {
                AsteroidKind::Normal => inventory.add_minerals(1),
                AsteroidKind::Gold => inventory.add_lingots(1),
            }
        }
        commands.entity(event.entity).try_despawn();
    } else {
        // Coup non létal : le rocher survit, on le signale pour son flash blanc.
        commands.trigger(AsteroidDamaged {
            entity: event.entity,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{
        PLAYER_COLLISION_GROUP, PROJECTILE_COLLISION_GROUP, TERRAIN_COLLISION_GROUP,
    };
    use crate::{game::explosion::EXPLOSION_DAMAGE, physics::PhysicsPlugin};

    /// Répartition **du niveau livré** : le plan par défaut.
    fn asteroid_slots() -> Vec<OrbitalSlot> {
        asteroid_slots_with(AsteroidSpawnPlan::default())
    }

    /// Un **échantillon** du niveau : les `n` premiers emplacements de la grille.
    ///
    /// Les tests physiques ne peuvent pas se permettre des milliers de corps
    /// dynamiques ; la loi testée (orbite, contacts) ne dépend pas de la
    /// densité.
    fn sample_slots(n: usize) -> Vec<OrbitalSlot> {
        asteroid_slots_with(AsteroidSpawnPlan::from_total(n))
    }

    /// Positions des astéroïdes autour de `center` (le niveau tel qu'il est
    /// construit), pour les tests de répartition.
    fn asteroid_positions(center: Vec2) -> Vec<Vec2> {
        asteroid_slots()
            .into_iter()
            .map(|slot| slot.position(center))
            .collect()
    }

    /// Il faut **deux** explosions pour détruire un astéroïde, et pas une de
    /// plus : le réglage est exactement `2 × EXPLOSION_DAMAGE`. Si l'un des deux
    /// nombres change, ce test le dit.
    #[test]
    fn two_explosions_are_needed_to_destroy() {
        assert!(
            ASTEROID_MAX_HP > EXPLOSION_DAMAGE,
            "un rocher meurt en une explosion (HP {} <= dégâts {EXPLOSION_DAMAGE}) \
             : le recul ne serait jamais visible",
            ASTEROID_MAX_HP
        );
        assert!(
            ASTEROID_MAX_HP <= 2. * EXPLOSION_DAMAGE,
            "il faut plus de deux explosions (HP {} > {}) ",
            ASTEROID_MAX_HP,
            2. * EXPLOSION_DAMAGE
        );
    }

    /// La jauge de brisage convertit les points en dégâts par tranches de
    /// `ASTEROID_BREAK_GAUGE`, **sans perdre le reste** : le laser peut donc
    /// s'interrompre et reprendre sans gâcher du temps de contact.
    #[test]
    fn laser_break_accumulates_into_damage() {
        let mut asteroid = Asteroid::for_test();

        // Juste sous la barre : aucun dégât, la jauge est conservée.
        assert_eq!(asteroid.add_laser_break(ASTEROID_BREAK_GAUGE - 1.), 0);
        assert!((asteroid.break_gauge - (ASTEROID_BREAK_GAUGE - 1.)).abs() < 1e-3);

        // Le point suivant franchit la barre : 1 dégât, le reste est remis à
        // zéro (il ne restait rien de plus).
        assert_eq!(asteroid.add_laser_break(1.), 1);
        assert!(asteroid.break_gauge.abs() < 1e-3);

        // Le reste est conservé entre deux appels : 150 points = 1 dégât + 50.
        assert_eq!(asteroid.add_laser_break(ASTEROID_BREAK_GAUGE * 1.5), 1);
        assert!((asteroid.break_gauge - ASTEROID_BREAK_GAUGE * 0.5).abs() < 1e-3);

        // Et un gros versement compte plusieurs tranches d'un coup.
        assert_eq!(asteroid.add_laser_break(ASTEROID_BREAK_GAUGE * 3. + 25.), 3);
        assert!((asteroid.break_gauge - 75.).abs() < 1e-3);
    }

    /// Chaque astéroïde est à une altitude dans la bande, et son bord inférieur
    /// reste strictement au-dessus de la surface.
    #[test]
    fn positions_are_counted_and_above_the_surface() {
        let center = Vec2::new(10., -20.);
        let positions = asteroid_positions(center);

        assert_eq!(positions.len(), ASTEROID_BASE_COUNT);

        for position in positions {
            let altitude = (position - center).length() - PLANET_RADIUS;
            assert!(
                altitude >= ASTEROID_MIN_ALTITUDE - 0.1
                    && altitude <= ASTEROID_MAX_ALTITUDE + 0.1,
                "altitude hors bande : {altitude}"
            );
            assert!(
                altitude > ASTEROID_RADIUS,
                "l'astéroïde mord la surface : altitude {altitude}"
            );
        }
    }

    /// Le plan par défaut fait naître la ceinture **de base** : le niveau 0 de la
    /// piste « Densite », remonté jusqu'à `ASTEROID_COUNT` par les achats.
    #[test]
    fn default_plan_is_the_base_belt() {
        let plan = AsteroidSpawnPlan::default();
        assert_eq!(plan.total(), ASTEROID_BASE_COUNT);
        assert_eq!(plan.count, ASTEROID_BASE_COUNT);
        assert_eq!(
            gray_count_for_level(crate::game::upgrade::ASTEROID_DENSITY_MAX_LEVEL),
            ASTEROID_COUNT,
            "la piste Densite doit rejoindre le plafond à son niveau maximal"
        );
    }

    /// La piste « Densite » ajoute `ASTEROID_COUNT_PER_LEVEL` rochers par niveau
    /// sans jamais dépasser `ASTEROID_COUNT`.
    #[test]
    fn density_steps_gray_rocks_up_to_the_ceiling() {
        assert_eq!(gray_count_for_level(0), ASTEROID_BASE_COUNT);
        assert_eq!(
            gray_count_for_level(1),
            ASTEROID_BASE_COUNT + ASTEROID_COUNT_PER_LEVEL
        );
        assert_eq!(gray_count_for_level(u32::MAX), ASTEROID_COUNT, "plafonné");
    }

    /// Reconstruire le champ sur un plan plus dense change le nombre de gris et
    /// **préserve** la bande dorée (qui ne dépend pas du plan).
    #[test]
    fn rebuild_swaps_gray_belt_and_keeps_gold() {
        let mut world = World::new();
        let mut commands = world.commands();

        let mut field =
            AsteroidField::new(AsteroidSpawnPlan::from_total(ASTEROID_BASE_COUNT), Vec2::ZERO);
        assert_eq!(field.slots.len(), ASTEROID_BASE_COUNT + GOLD_ASTEROID_COUNT);

        let denser = AsteroidSpawnPlan::from_total(gray_count_for_level(3));
        field.rebuild(denser, &mut commands);

        assert_eq!(
            field.slots.len(),
            denser.total() + GOLD_ASTEROID_COUNT,
            "la reconstruction doit suivre le nouveau plan"
        );
        assert_eq!(
            field
                .slots
                .iter()
                .filter(|slot| slot.kind == AsteroidKind::Gold)
                .count(),
            GOLD_ASTEROID_COUNT,
            "la bande dorée ne bouge pas"
        );
        assert_eq!(field.resident.len(), field.slots.len());
    }

    /// La synchronisation de densité ne doit **pas** écraser un plan posé de
    /// l'extérieur (la feature `bench` insère son propre total avant le jeu).
    #[test]
    fn density_sync_does_not_clobber_an_external_plan() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(AsteroidPlugin)
            .init_resource::<crate::game::upgrade::Inventory>()
            .insert_resource(AsteroidSpawnPlan::from_total(5_000));

        crate::physics::fixed_step(&mut app);

        assert_eq!(
            app.world().resource::<AsteroidSpawnPlan>().count,
            5_000,
            "le sync de densité a écrasé un plan externe"
        );
    }

    /// Acheter un niveau de densité écrit le plan de spawn correspondant.
    #[test]
    fn buying_density_rewrites_the_plan() {
        use crate::game::upgrade::{Inventory, SkillNode};

        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(AsteroidPlugin)
            .init_resource::<Inventory>()
            .init_resource::<AsteroidSpawnPlan>();
        {
            let mut inventory = app.world_mut().resource_mut::<Inventory>();
            inventory.add_minerals(10);
            assert!(inventory.buy(SkillNode::AsteroidDensity));
        }

        crate::physics::fixed_step(&mut app);

        assert_eq!(
            app.world().resource::<AsteroidSpawnPlan>().count,
            gray_count_for_level(1),
            "l'achat doit écrire le nouveau compte de gris"
        );
    }

    /// Le lot a triplé les PV du doré et quadruplé leur nombre, pour compenser la
    /// durée de farm des lingots.
    #[test]
    fn gold_rocks_are_three_times_tougher_and_four_times_more_numerous() {
        assert_eq!(GOLD_ASTEROID_MAX_HP, 18., "les dorés passent à 18 PV");
        assert_eq!(GOLD_ASTEROID_COUNT, 1_024, "quatre fois plus de dorés");
    }

    /// `from_total` renvoie exactement le total demandé, cas limites compris
    /// (zéro rocher, un seul, le niveau livré, le plafond du banc).
    #[test]
    fn from_total_round_trips() {
        for n in [0usize, 1, 3, 8, 320, 1280, ASTEROID_COUNT, 50_000] {
            let plan = AsteroidSpawnPlan::from_total(n);
            assert_eq!(plan.total(), n, "total incohérent pour {n}");
            assert_eq!(asteroid_slots_with(plan).len(), n);
        }
    }

    /// La ceinture est **continue** : chaque écart angulaire entre deux voisins
    /// reste de l'ordre du pas de la grille, donc aucune zone vide.
    #[test]
    fn distribution_is_a_dense_belt() {
        let mut angles: Vec<f32> = asteroid_slots().iter().map(|slot| slot.angle).collect();
        angles.sort_by(|a, b| a.partial_cmp(b).unwrap());

        let gaps: Vec<f32> = (0..angles.len())
            .map(|i| {
                let next = if i + 1 < angles.len() {
                    angles[i + 1]
                } else {
                    angles[0] + TAU
                };
                next - angles[i]
            })
            .collect();

        assert_eq!(gaps.len(), ASTEROID_BASE_COUNT);

        // Le pas angulaire de la grille, étalé par le jeu : aucun écart ne doit
        // le dépasser, sinon la ceinture a un trou.
        let (cols, _) =
            grid_shape_for(ASTEROID_BASE_COUNT, ASTEROID_MIN_ALTITUDE, ASTEROID_MAX_ALTITUDE);
        let widest_allowed = TAU / cols as f32 * (1. + 2. * ASTEROID_GRID_JITTER) + 1e-4;
        let widest = gaps.iter().fold(0.0_f32, |acc, gap| acc.max(*gap));
        assert!(
            widest < widest_allowed,
            "la ceinture a un trou : écart max {widest} rad (attendu < {widest_allowed})"
        );
    }

    /// Les altitudes couvrent une bonne partie de la bande.
    #[test]
    fn altitudes_vary_across_the_band() {
        let slots = asteroid_slots();
        let lo = slots.iter().map(|s| s.altitude).fold(f32::MAX, f32::min);
        let hi = slots.iter().map(|s| s.altitude).fold(f32::MIN, f32::max);
        let band = ASTEROID_MAX_ALTITUDE - ASTEROID_MIN_ALTITUDE;
        assert!(
            hi - lo > band * 0.5,
            "altitudes trop uniformes : {lo}..{hi} sur une bande de {band}"
        );
    }

    /// Deux rochers ne se chevauchent jamais. La grille le garantit ; le test le
    /// vérifie sur le niveau livré entier, en `O(n)` via une grille de hachage —
    /// deux rochers ne peuvent se chevaucher que dans des cellules voisines.
    #[test]
    fn no_two_rocks_overlap() {
        use bevy::platform::collections::HashMap;

        let center = Vec2::ZERO;
        let cell = 2. * ASTEROID_RADIUS;
        let mut buckets: HashMap<(i32, i32), Vec<Vec2>> = HashMap::new();

        for slot in asteroid_slots() {
            let position = slot.position(center);
            let key = (
                (position.x / cell).floor() as i32,
                (position.y / cell).floor() as i32,
            );
            for dx in -1..=1 {
                for dy in -1..=1 {
                    if let Some(neighbours) = buckets.get(&(key.0 + dx, key.1 + dy)) {
                        for other in neighbours {
                            let distance = position.distance(*other);
                            assert!(
                                distance > 2. * ASTEROID_RADIUS,
                                "deux rochers se chevauchent : {distance} u"
                            );
                        }
                    }
                }
            }
            buckets.entry(key).or_default().push(position);
        }
    }

    /// Le rocher doré est plus gros, plus résistant et plus lourd qu'un rocher
    /// normal : c'est la demande du lot.
    #[test]
    fn gold_rocks_are_bigger_tougher_and_heavier() {
        assert!(
            GOLD_ASTEROID_RADIUS > ASTEROID_RADIUS,
            "le doré doit être plus grand"
        );
        assert!(
            GOLD_ASTEROID_MAX_HP > ASTEROID_MAX_HP,
            "le doré doit avoir plus de PV"
        );
        let expected =
            ASTEROID_MASS * (GOLD_ASTEROID_RADIUS / ASTEROID_RADIUS).powi(2);
        assert!(
            (GOLD_ASTEROID_MASS - expected).abs() < 1e-3,
            "la masse doit suivre r² : {} vs {expected}",
            GOLD_ASTEROID_MASS
        );
    }

    /// La bande dorée est **propre** : distincte de la ceinture normale,
    /// au-dessus, et ses rochers ne mordent pas la surface.
    #[test]
    fn gold_band_is_distinct_and_above_the_normal_belt() {
        let slots = gold_slots();
        assert_eq!(slots.len(), GOLD_ASTEROID_COUNT);
        assert!(
            slots.iter().all(|slot| slot.kind == AsteroidKind::Gold),
            "tous les emplacements de la bande dorée doivent être de type Gold"
        );

        for slot in &slots {
            assert!(
                slot.altitude >= GOLD_ASTEROID_MIN_ALTITUDE - 0.1
                    && slot.altitude <= GOLD_ASTEROID_MAX_ALTITUDE + 0.1,
                "altitude dorée hors bande : {}",
                slot.altitude
            );
        }
        assert!(
            GOLD_ASTEROID_MIN_ALTITUDE > ASTEROID_MAX_ALTITUDE,
            "la bande dorée doit être au-dessus de la ceinture normale"
        );
        assert!(
            GOLD_ASTEROID_MIN_ALTITUDE > GOLD_ASTEROID_RADIUS,
            "le doré mord la surface"
        );
    }

    /// Deux rochers dorés ne se chevauchent jamais non plus.
    #[test]
    fn gold_rocks_do_not_overlap() {
        use bevy::platform::collections::HashMap;

        let center = Vec2::ZERO;
        let cell = 2. * GOLD_ASTEROID_RADIUS;
        let mut buckets: HashMap<(i32, i32), Vec<Vec2>> = HashMap::new();

        for slot in gold_slots() {
            let position = slot.position(center);
            let key = (
                (position.x / cell).floor() as i32,
                (position.y / cell).floor() as i32,
            );
            for dx in -1..=1 {
                for dy in -1..=1 {
                    if let Some(neighbours) = buckets.get(&(key.0 + dx, key.1 + dy)) {
                        for other in neighbours {
                            let distance = position.distance(*other);
                            assert!(
                                distance > 2. * GOLD_ASTEROID_RADIUS,
                                "deux rochers dorés se chevauchent : {distance} u"
                            );
                        }
                    }
                }
            }
            buckets.entry(key).or_default().push(position);
        }
    }

    /// Le champ porte les **deux** ceintures : la normale et la dorée.
    #[test]
    fn field_holds_both_belts() {
        let field = AsteroidField::new(AsteroidSpawnPlan::default(), Vec2::ZERO);
        assert_eq!(field.slots.len(), ASTEROID_BASE_COUNT + GOLD_ASTEROID_COUNT);
        let golds = field
            .slots
            .iter()
            .filter(|slot| slot.kind == AsteroidKind::Gold)
            .count();
        assert_eq!(golds, GOLD_ASTEROID_COUNT);
    }

    /// Les positions sont déterministes : deux appels donnent le même niveau.
    /// C'est le remplacement du RNG (`bevy_rand` retiré) : le « hasard » est un
    /// hash de l'index.
    #[test]
    fn positions_are_deterministic() {
        assert_eq!(
            asteroid_positions(Vec2::ZERO),
            asteroid_positions(Vec2::ZERO)
        );
    }

    /// Les vitesses varient, mais **le sens est unique** : tout le niveau tourne
    /// dans le même sens (anti-horaire, donc `angular_speed > 0`).
    #[test]
    fn orbit_speeds_vary_in_one_direction() {
        let speeds: Vec<f32> = asteroid_slots().iter().map(|s| s.angular_speed).collect();

        let not_counter_clockwise = speeds.iter().filter(|speed| **speed <= 0.).count();
        assert!(
            not_counter_clockwise == 0,
            "le sens varie encore : {not_counter_clockwise} rochers non anti-horaires sur {}",
            speeds.len()
        );

        let slowest = speeds.iter().fold(f32::MAX, |acc, s| acc.min(s.abs()));
        let fastest = speeds.iter().fold(0.0_f32, |acc, s| acc.max(s.abs()));
        assert!(
            fastest / slowest > 1.5,
            "vitesses trop uniformes : {slowest}..{fastest} rad/s"
        );
    }

    /// Un **échantillon** du niveau — des rochers variés, avec leurs vitesses
    /// tirées du hash — tient son orbite : aucun ne spirale.
    ///
    /// L'échantillon réduit est nécessaire : `25 600` corps dynamiques sur `30 s`
    /// simulées coûteraient des minutes. La loi testée ne dépend pas de la
    /// densité.
    #[test]
    fn every_varied_orbit_holds() {
        let mut app = test_app();
        let center = Vec2::ZERO;

        let spawned: Vec<(Entity, f32)> = sample_slots(256)
            .into_iter()
            .map(|slot| {
                let position = slot.position(center);
                let asteroid =
                    spawn_test_asteroid(&mut app, position, center, slot.angular_speed);
                // **Isole la loi de commande des contacts.** Le niveau réel
                // inclut `TERRAIN` dans le filtre (les rochers se percutent), et
                // sur 30 s deux rochers voisins se rejoignent forcément : leurs
                // contacts déplaceraient les rochers bien au-delà de `1 u`, et ce
                // test mesurerait les collisions au lieu de la loi d'orbite. Les
                // contacts sont couverts par `rocks_bump_into_each_other`.
                app.world_mut()
                    .entity_mut(asteroid)
                    .insert(isolated_layers());
                (asteroid, position.length())
            })
            .collect();
        assert_eq!(spawned.len(), 256);

        // 1800 ticks = 30 s simulées : une spirale lente se voit. Avec 1280
        // corps dynamiques, c'est le test le plus lourd du lot.
        for _ in 0..1800 {
            crate::physics::fixed_step(&mut app);
        }

        for (entity, radius) in spawned {
            let drift = (position_of(&app, entity) - center).length() - radius;
            assert!(drift.abs() < 1.0, "orbite dérivée de {drift} u");
        }
    }

    /// Couches d'**isolement** : même appartenance que le niveau réel, mais
    /// `TERRAIN` absent du filtre, donc deux rochers ne se voient pas.
    ///
    /// Sert uniquement aux tests de la loi d'orbite, qui mesurent la commande et
    /// non les contacts (voir `every_varied_orbit_holds`).
    fn isolated_layers() -> CollisionLayers {
        CollisionLayers::from_bits(
            TERRAIN_COLLISION_GROUP,
            PLAYER_COLLISION_GROUP | PROJECTILE_COLLISION_GROUP,
        )
    }

    /// Un astéroïde du niveau, configuré exactement comme `spawn_asteroid`.
    ///
    /// Dynamique, masse explicite, rotation verrouillée, restitution et couches
    /// réelles, et lancé sur sa vitesse d'orbite nominale.
    fn spawn_test_asteroid(
        app: &mut App,
        position: Vec2,
        center: Vec2,
        angular_speed: f32,
    ) -> Entity {
        let offset = position - center;
        let radius = offset.length();
        let tangent = Vec2::new(-offset.y, offset.x).normalize_or_zero();

        app.world_mut()
            .spawn((
                Asteroid {
                    kind: AsteroidKind::Normal,
                    hp: ASTEROID_MAX_HP,
                    break_gauge: 0.,
                    orbit_center: center,
                    spawn_radius: radius,
                    target_radius: radius,
                    angular_speed,
                },
                RigidBody::Dynamic,
                LockedAxes::ROTATION_LOCKED,
                Collider::circle(ASTEROID_RADIUS),
                Mass(ASTEROID_MASS),
                NoAutoMass,
                ConstantLinearAcceleration(Vec2::ZERO),
                Friction::new(1.0),
                Restitution::new(ASTEROID_RESTITUTION),
                terrain_layers(),
                Position(position),
                LinearVelocity(tangent * angular_speed * radius),
            ))
            .id()
    }

    fn position_of(app: &App, entity: Entity) -> Vec2 {
        app.world().get::<Position>(entity).unwrap().0
    }

    fn velocity_of(app: &App, entity: Entity) -> Vec2 {
        app.world().get::<LinearVelocity>(entity).unwrap().0
    }

    fn test_app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(PhysicsPlugin {
                show_debug_gizmo: false,
            })
            .add_plugins(AsteroidPlugin);
        crate::physics::finish_avian(&mut app);
        app
    }

    /// Un astéroïde dynamique piloté par `handle_asteroid_orbit` ne spirale pas :
    /// son rayon est préservé et il avance le long de son cercle à la vitesse
    /// angulaire attendue, quelle que soit son altitude de départ.
    #[test]
    fn orbit_preserves_radius_and_advances() {
        let mut app = test_app();

        let center = Vec2::ZERO;
        // Un astéroïde réel du niveau, à une altitude variée.
        let start = asteroid_positions(center)[0];
        let start_radius = start.length();
        let start_angle = start.y.atan2(start.x);
        let asteroid = spawn_test_asteroid(&mut app, start, center, TAU / ASTEROID_ORBIT_PERIOD);

        // 600 ticks = 10 s simulées.
        let seconds = 10.;
        for _ in 0..600 {
            crate::physics::fixed_step(&mut app);
        }

        let position = app.world().get::<Position>(asteroid).unwrap().0;
        let distance = (position - center).length();
        assert!(
            (distance - start_radius).abs() < 1.0,
            "le rayon a dérivé : {distance} au lieu de {start_radius}"
        );

        let angle = position.y.atan2(position.x);
        let advanced = (angle - start_angle).rem_euclid(TAU);
        let expected = (TAU / ASTEROID_ORBIT_PERIOD) * seconds;
        assert!(
            (advanced - expected).abs() < 0.01,
            "angle avancé {advanced}, attendu {expected}"
        );
    }

    /// L'observateur de dégâts désinsère l'astéroïde quand ses PV tombent à zéro
    /// — donc à la **deuxième** explosion, pas à la première.
    #[test]
    fn asteroid_is_despawned_by_the_second_explosion() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).add_plugins(AsteroidPlugin);

        let asteroid = app.world_mut().spawn(Asteroid::for_test()).id();

        app.world_mut().trigger(AsteroidTakeDamage {
            entity: asteroid,
            amount: EXPLOSION_DAMAGE,
        });
        app.update();

        assert!(
            app.world().get_entity(asteroid).is_ok(),
            "l'astéroïde a été détruit par une seule explosion"
        );

        app.world_mut().trigger(AsteroidTakeDamage {
            entity: asteroid,
            amount: EXPLOSION_DAMAGE,
        });
        app.update();

        assert!(
            app.world().get_entity(asteroid).is_err(),
            "l'astéroïde détruit doit être désinséré"
        );
    }

    /// Détruire un rocher crédite **un** minerai, exactement — même quand deux
    /// dégâts létaux le touchent dans la même frame avant que le `despawn`
    /// différé ne soit appliqué.
    #[test]
    fn destroying_a_rock_awards_exactly_one_mineral() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(AsteroidPlugin)
            .init_resource::<crate::game::upgrade::Inventory>();

        let asteroid = app.world_mut().spawn(Asteroid::for_test()).id();

        // Deux dégâts létaux, sans flush de commandes entre les deux : le
        // rocher n'est pas encore désinséré quand le second observateur tourne.
        for _ in 0..2 {
            app.world_mut().trigger(AsteroidTakeDamage {
                entity: asteroid,
                amount: ASTEROID_MAX_HP,
            });
        }
        app.update();

        assert!(app.world().get_entity(asteroid).is_err());
        let inventory = app.world().resource::<crate::game::upgrade::Inventory>();
        assert_eq!(
            inventory.minerals(),
            1,
            "un rocher détruit doit créditer un seul minerai"
        );
        assert_eq!(
            inventory.lingots(),
            0,
            "un rocher normal ne crédite pas de lingot"
        );
    }

    /// Détruire un rocher **doré** crédite un lingot et **pas** de minerai.
    #[test]
    fn destroying_a_gold_rock_awards_exactly_one_lingot() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(AsteroidPlugin)
            .init_resource::<crate::game::upgrade::Inventory>();

        let asteroid = app
            .world_mut()
            .spawn(Asteroid::for_test_kind(AsteroidKind::Gold))
            .id();

        // Deux dégâts létaux sans flush : un seul lingot, comme pour le minerai.
        for _ in 0..2 {
            app.world_mut().trigger(AsteroidTakeDamage {
                entity: asteroid,
                amount: GOLD_ASTEROID_MAX_HP,
            });
        }
        app.update();

        assert!(app.world().get_entity(asteroid).is_err());
        let inventory = app.world().resource::<crate::game::upgrade::Inventory>();
        assert_eq!(inventory.lingots(), 1, "un doré détruit crédite un lingot");
        assert_eq!(inventory.minerals(), 0, "un doré ne crédite pas de minerai");
    }

    /// Un coup qui laisse le rocher en vie émet `AsteroidDamaged` — le signal du
    /// flash blanc de `game::mining_vfx` ; le coup létal, lui, émet
    /// `AsteroidShatter` et **pas** de flash.
    #[test]
    fn surviving_a_hit_emits_a_damage_flash_signal() {
        #[derive(Resource, Default)]
        struct Flashes(usize);

        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(AsteroidPlugin)
            .init_resource::<Flashes>()
            .add_observer(|_: On<AsteroidDamaged>, mut flashes: ResMut<Flashes>| {
                flashes.0 += 1;
            });

        let asteroid = app
            .world_mut()
            .spawn(Asteroid::for_test())
            .id();

        app.world_mut().trigger(AsteroidTakeDamage {
            entity: asteroid,
            amount: 1.,
        });
        app.update();
        assert_eq!(
            app.world().resource::<Flashes>().0,
            1,
            "un coup qui laisse 1 PV doit signaler un flash"
        );

        app.world_mut().trigger(AsteroidTakeDamage {
            entity: asteroid,
            amount: 1.,
        });
        app.update();
        assert_eq!(
            app.world().resource::<Flashes>().0,
            1,
            "le coup létal ne doit pas émettre un flash"
        );
        assert!(
            app.world().get_entity(asteroid).is_err(),
            "le rocher doit mourir"
        );
    }

    /// La grenade touche l'astéroïde, quelle que soit la phase d'arrivée.
    ///
    /// Vérifie la chaîne de contact projectile → astéroïde : un corps dynamique
    /// rapide face à un corps kinématique. Avian balaie le trajet par swept CCD,
    /// donc le contact est détecté même quand la fenêtre de contact est plus
    /// étroite que le pas discret ; le balayage des phases le vérifie sur
    /// plusieurs échantillonnages.
    #[test]
    fn grenade_does_not_tunnel_through_asteroid() {
        use crate::game::{projectile::PROJECTILE_RADIUS, weapon::PROJECTILE_SPEED};
        use crate::physics::{FIXED_DT, PhysicsPlugin, finish_avian, fixed_step};

        let step = PROJECTILE_SPEED * FIXED_DT;

        for phase in 0..10 {
            let mut app = App::new();
            app.add_plugins(MinimalPlugins)
                .add_plugins(PhysicsPlugin {
                    show_debug_gizmo: false,
                });
            finish_avian(&mut app);

            app.world_mut().spawn((
                RigidBody::Kinematic,
                Collider::circle(ASTEROID_RADIUS),
                CollisionLayers::from_bits(
                    TERRAIN_COLLISION_GROUP,
                    PLAYER_COLLISION_GROUP | PROJECTILE_COLLISION_GROUP,
                ),
                Position(Vec2::ZERO),
            ));

            // Décalage de la position de départ d'une fraction de pas : fait
            // varier l'échantillonnage discret du créneau de contact.
            let start_x = -500. - phase as f32 * step / 10.;
            let projectile = app
                .world_mut()
                .spawn((
                    RigidBody::Dynamic,
                    Collider::circle(PROJECTILE_RADIUS),
                    CollisionLayers::from_bits(
                        PROJECTILE_COLLISION_GROUP,
                        PLAYER_COLLISION_GROUP | TERRAIN_COLLISION_GROUP,
                    ),
                    Position(Vec2::new(start_x, 0.)),
                    LinearVelocity(Vec2::new(PROJECTILE_SPEED, 0.)),
                    CollidingEntities::default(),
                ))
                .id();

            let mut hit = false;
            for _ in 0..80 {
                fixed_step(&mut app);
                if app
                    .world()
                    .get::<CollidingEntities>(projectile)
                    .is_some_and(|colliding| !colliding.0.is_empty())
                {
                    hit = true;
                    break;
                }
            }

            assert!(
                hit,
                "phase {phase}: la grenade a traversé l'astéroïde (rayon {ASTEROID_RADIUS})"
            );
        }
    }

    /// App headless du **streaming** : le champ, un joueur posé sur la
    /// ceinture, et les assets de spawn.
    fn streaming_test_app(total: usize) -> App {
        use crate::game::planet::PlanetMaterial;
        use bevy::asset::AssetPlugin;

        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(AssetPlugin::default())
            .init_asset::<Mesh>()
            .init_asset::<ColorMaterial>()
            .init_asset::<PlanetMaterial>()
            .init_resource::<Visuals>()
            .add_plugins(PhysicsPlugin {
                show_debug_gizmo: false,
            })
            .add_plugins(AsteroidPlugin);
        crate::physics::finish_avian(&mut app);

        app.insert_resource(AsteroidField::new(
            AsteroidSpawnPlan::from_total(total),
            Vec2::ZERO,
        ));
        app.world_mut().spawn((
            Player::default(),
            // Sur la ceinture, pas au centre de la planète.
            Position(Vec2::new(PLANET_RADIUS + 300., 0.)),
        ));
        app
    }

    fn single_player(app: &mut App) -> Entity {
        app.world_mut()
            .query_filtered::<Entity, With<Player>>()
            .single(app.world())
            .unwrap()
    }

    /// Un rocher naît avec une **échelle unitaire** : le rayon physique vit dans
    /// le collider, pas dans le `Transform` (un scale non-unitaire serait reporté
    /// sur le collider par Avian, donc appliqué deux fois).
    #[test]
    fn spawn_uses_unit_scale() {
        let mut app = streaming_test_app(4_096);
        crate::physics::fixed_step(&mut app);

        let mut q = app.world_mut().query_filtered::<&Transform, With<Asteroid>>();
        let mut count = 0;
        for transform in q.iter(app.world()) {
            count += 1;
            assert_eq!(
                transform.scale,
                Vec3::ONE,
                "un astéroïde ne doit pas porter son rayon en échelle"
            );
        }
        assert!(count > 0, "aucun rocher n'a été matérialisé");
    }

    /// Le streaming ne matérialise qu'un **voisinage** du joueur : le champ
    /// paraît plein, la physique reste légère.
    #[test]
    fn streaming_only_materializes_a_neighbourhood() {
        let total = 4_096;
        let mut app = streaming_test_app(total);
        crate::physics::fixed_step(&mut app);

        let player = single_player(&mut app);
        let player_position = app.world().get::<Position>(player).unwrap().0;

        let mut q = app.world_mut().query_filtered::<&Position, With<Asteroid>>();
        let mut count = 0;
        for position in q.iter(app.world()) {
            count += 1;
            assert!(
                position.0.distance(player_position) <= ASTEROID_STREAM_RADIUS + 1.,
                "rocher matérialisé hors du rayon : {}",
                position.0.distance(player_position)
            );
        }
        assert!(count > 0, "aucun rocher matérialisé");
        assert!(
            count < total / 2,
            "{count} rochers matérialisés sur {total} : le streaming ne filtre pas"
        );
    }

    /// Le streaming **suit** le joueur : après un bond, les rochers laissés
    /// derrière sont retirés et de nouveaux apparaissent.
    #[test]
    fn streaming_follows_the_player() {
        let mut app = streaming_test_app(4_096);
        crate::physics::fixed_step(&mut app);

        let player = single_player(&mut app);
        app.world_mut().get_mut::<Position>(player).unwrap().0 = Vec2::new(-5_600., 0.);

        // Laisse le champ se réévaluer.
        let steps = (ASTEROID_STREAM_PERIOD / FIXED_DT).ceil() as usize + 1;
        for _ in 0..steps {
            crate::physics::fixed_step(&mut app);
        }

        let center = app.world().get::<Position>(player).unwrap().0;
        let mut q = app.world_mut().query_filtered::<&Position, With<Asteroid>>();
        let mut count = 0;
        for position in q.iter(app.world()) {
            count += 1;
            assert!(
                position.0.distance(center) <= ASTEROID_STREAM_DESPAWN_RADIUS + 100.,
                "rocher oublié hors du rayon : {}",
                position.0.distance(center)
            );
        }
        assert!(count > 0, "plus aucun rocher après le déplacement");
    }

    /// Au repos, un astéroïde dynamique ne tombe pas.
    ///
    /// Sur 1200 ticks (20 s), son rayon ne bouge pas : la loi de commande
    /// fournit exactement la centripète de son orbite, et rien d'autre ne
    /// l'attire (aucun `Orbiter`, gravité globale nulle).
    #[test]
    fn undisturbed_orbit_does_not_fall() {
        let mut app = test_app();
        let center = Vec2::ZERO;
        let start = asteroid_positions(center)[3];
        let start_radius = start.length();
        let asteroid = spawn_test_asteroid(&mut app, start, center, TAU / ASTEROID_ORBIT_PERIOD);

        for _ in 0..1200 {
            crate::physics::fixed_step(&mut app);
        }

        let drift = (position_of(&app, asteroid) - center).length() - start_radius;
        assert!(
            drift.abs() < 0.5,
            "le rocher a dérivé de {drift} u (rayon attendu {start_radius})"
        );
    }

    /// Sur la durée, la dérive reste bornée : c'est le retour lent qui la corrige,
    /// et lui seul.
    ///
    /// Le suiveur accepte les déplacements, donc il ne corrige **pas** le biais
    /// numérique de l'intégrateur : sans `ASTEROID_ORBIT_RETURN_PERIOD`, un rocher
    /// au repos s'enfonce de ≈ `-8.6 u/h` et ne remonte jamais. Ce test prend le
    /// contre-pied : une heure simulée, dérive sous `1 u` (mesuré `-0.56 u`).
    #[test]
    fn long_run_drift_stays_bounded() {
        let mut app = test_app();
        let center = Vec2::ZERO;
        let start = asteroid_positions(center)[3];
        let start_radius = start.length();
        let asteroid = spawn_test_asteroid(&mut app, start, center, TAU / ASTEROID_ORBIT_PERIOD);

        // 72000 ticks = 20 min simulées. Au-delà, la dérive mesurée ne bouge
        // plus (`-0.56 u` à 20 min comme à 1 h) : allonger ne testerait rien de
        // plus et coûterait trois fois le temps de test.
        for _ in 0..72_000 {
            crate::physics::fixed_step(&mut app);
        }

        let drift = (position_of(&app, asteroid) - center).length() - start_radius;
        assert!(
            drift.abs() < 1.0,
            "dérive non bornée sur une heure : {drift} u"
        );
    }

    /// Un rocher ne franchit jamais le plafond, même lancé très fort vers le
    /// haut.
    ///
    /// Le ressort borne la *cible*, pas la position : sans la butée dure, un choc
    /// de `ASTEROID_KNOCK_SPEED` dépasserait le plafond de ≈ `190 u` avant de
    /// redescendre. On envoie ici `4 ×` la vitesse d'une explosion, plusieurs fois
    /// de suite, et on mesure le rayon maximum atteint.
    #[test]
    fn asteroid_never_exceeds_the_ceiling() {
        let mut app = test_app();
        let center = Vec2::ZERO;
        let ceiling = PLANET_RADIUS + ASTEROID_CEILING_ALTITUDE;
        assert!(
            ASTEROID_CEILING_ALTITUDE > ASTEROID_MAX_ALTITUDE,
            "des rochers naîtraient contre le plafond"
        );

        // Départ juste sous le plafond : le point le plus défavorable.
        let start = center + Vec2::new(ceiling - 20., 0.);
        let asteroid = spawn_test_asteroid(&mut app, start, center, TAU / ASTEROID_ORBIT_PERIOD);

        let mut max_radius: f32 = 0.;
        for _ in 0..4 {
            // Relance vers l'extérieur, en radial, puis laisse tourner.
            let radial = (position_of(&app, asteroid) - center).normalize();
            *app.world_mut().get_mut::<LinearVelocity>(asteroid).unwrap() =
                LinearVelocity(radial * 4. * ASTEROID_KNOCK_SPEED);

            for _ in 0..300 {
                crate::physics::fixed_step(&mut app);
                max_radius = max_radius.max((position_of(&app, asteroid) - center).length());
            }
        }

        assert!(
            max_radius <= ceiling + 1e-3,
            "plafond franchi : {max_radius} u pour une borne de {ceiling} u"
        );
    }

    /// **La preuve demandée** : un coup encaissé déplace le rocher, **et ça
    /// tient**.
    ///
    /// C'est tout l'écart avec le lot précédent, où le ressort absolu ramenait le
    /// rocher sur son orbite d'origine : ici la cible suit le rocher, donc l'écart
    /// persiste. Chiffres mesurés pour un choc de `ASTEROID_KNOCK_SPEED` : pic à
    /// `≈ 67 u`, `42 u` à `10 s`, `34 u` à `1 min`, `26 u` à `2 min`, puis le
    /// retour lent l'estompe (`≈ 2.8 u` à `10 min`). Le test vérifie les deux
    /// moitiés de ce compromis.
    #[test]
    fn knock_is_projected_and_the_displacement_holds() {
        let mut app = test_app();
        let center = Vec2::ZERO;
        let start = asteroid_positions(center)[0];
        let start_radius = start.length();
        let asteroid = spawn_test_asteroid(&mut app, start, center, TAU / ASTEROID_ORBIT_PERIOD);

        // Coup radial sortant, comme celui d'une grenade qui explose sous le
        // rocher.
        let radial = start.normalize();
        *app.world_mut().get_mut::<LinearVelocity>(asteroid).unwrap() =
            LinearVelocity(radial * ASTEROID_KNOCK_SPEED);

        let mut drift_at_two_minutes = 0.;
        let mut drift_at_ten_minutes = 0.;
        for tick in 1..=600 * 60 {
            crate::physics::fixed_step(&mut app);
            let drift = (position_of(&app, asteroid) - center).length() - start_radius;
            if tick == 120 * 60 {
                drift_at_two_minutes = drift;
            }
            if tick == 600 * 60 {
                drift_at_ten_minutes = drift;
            }
        }

        assert!(
            drift_at_two_minutes > 20.,
            "le déplacement ne tient pas deux minutes : {drift_at_two_minutes} u"
        );
        assert!(
            drift_at_ten_minutes.abs() < 5.,
            "le retour lent ne ramène pas le rocher : {drift_at_ten_minutes} u"
        );
    }

    /// Le rocher reste nettement plus lourd que le joueur (`≈ 12 ×`) : c'est ce
    /// qui oblige l'explosion à un traitement dédié (une vitesse écrite plutôt
    /// que `1/masse`, qui serait invisible).
    #[test]
    fn asteroid_is_much_heavier_than_player() {
        use crate::game::player::{PLAYER_HEIGHT, PLAYER_RADIUS};

        let mut app = App::new();
        app.add_plugins(MinimalPlugins).add_plugins(PhysicsPlugin {
            show_debug_gizmo: false,
        });
        crate::physics::finish_avian(&mut app);

        let rock = app
            .world_mut()
            .spawn((
                RigidBody::Dynamic,
                Collider::circle(ASTEROID_RADIUS),
                Mass(ASTEROID_MASS),
                NoAutoMass,
            ))
            .id();
        let player = app
            .world_mut()
            .spawn((
                RigidBody::Dynamic,
                Collider::capsule(PLAYER_RADIUS, PLAYER_HEIGHT),
            ))
            .id();
        crate::physics::fixed_step(&mut app);

        let rock_mass = app.world().get::<ComputedMass>(rock).unwrap().value();
        let player_mass = app.world().get::<ComputedMass>(player).unwrap().value();
        assert!(
            rock_mass > 10. * player_mass,
            "rocher {rock_mass} vs joueur {player_mass} : trop peu d'écart"
        );
        assert!(
            rock_mass < 20. * player_mass,
            "rocher {rock_mass} vs joueur {player_mass} : trop léger, ce n'est \
             plus un ancrage"
        );
    }

    /// Un joueur **debout** sur le rocher le fait couler, mais pas sans fin.
    ///
    /// `handle_gravity` applique une `ConstantForce` **constante** de `2_025_000`
    /// (le poids du joueur, transmis au rocher par le contact). C'est le cas le
    /// plus vicieux, parce qu'il est *persistant* : le suiveur n'ayant aucune
    /// mémoire de la naissance que le retour lent à `120 s`, la cible descendrait
    /// indéfiniment — mesuré `-559 u` en vingt minutes avant le bornage de
    /// `ASTEROID_MAX_ORBIT_DRIFT`.
    ///
    /// On vérifie donc deux choses : le poids *enfonce* le rocher (ce n'est plus
    /// un corps inébranlable), et l'écart reste *borné* par
    /// `ASTEROID_MAX_ORBIT_DRIFT`. Le premier rocher du niveau est à `≈ 373 u`
    /// d'altitude, donc c'est ce bornage qui joue ; pour un rocher plus bas, c'est
    /// le plancher `PLANET_RADIUS + ASTEROID_RADIUS` — le rocher se pose sur la
    /// planète.
    #[test]
    fn player_weight_sinks_the_asteroid_but_stays_bounded() {
        let mut app = test_app();
        let center = Vec2::ZERO;
        let start = asteroid_positions(center)[0];
        let start_radius = start.length();
        let asteroid = spawn_test_asteroid(&mut app, start, center, TAU / ASTEROID_ORBIT_PERIOD);

        app.world_mut()
            .entity_mut(asteroid)
            .insert(ConstantForce(-start.normalize() * 2_025_000.));

        // 28800 ticks = 8 min. Il en faut : le suiveur et le retour lent forment
        // une boucle lente, et l'excursion maximale arrive vers la sixième
        // minute. Mesuré : `203 u`.
        let mut max_drift: f32 = 0.;
        for _ in 0..28_800 {
            crate::physics::fixed_step(&mut app);
            let drift = (position_of(&app, asteroid) - center).length() - start_radius;
            max_drift = max_drift.max(drift.abs());
        }

        assert!(
            max_drift > 100.,
            "le poids du joueur n'enfonce pas le rocher ({max_drift} u) : la masse \
             est-elle retombée à sa valeur par défaut (défaut de `NoAutoMass`) ?"
        );
        assert!(
            max_drift <= ASTEROID_MAX_ORBIT_DRIFT + 30.,
            "l'enfoncement n'est pas borné par la dérive max : {max_drift} u"
        );
    }

    /// Deux rochers qui se croisent **ne se traversent pas** : ils se percutent et
    /// repartent.
    ///
    /// C'est le second volet de la demande (« même chose pour astéroïde ↔
    /// astéroïde »). Sans `TERRAIN` dans le filtre des astéroïdes, Avian ne teste
    /// même pas la paire et les deux corps s'ignorent : le test ne regarderait
    /// alors que les trajectoires, qui ne se croisent jamais par hasard.
    #[test]
    fn rocks_bump_into_each_other() {
        let mut app = test_app();
        let center = Vec2::ZERO;
        let radius = PLANET_RADIUS + ASTEROID_MIN_ALTITUDE;
        let omega = TAU / ASTEROID_ORBIT_PERIOD;

        // Deux rochers voisins sur le même anneau, donc même loi d'orbite.
        let first =
            spawn_test_asteroid(&mut app, center + Vec2::new(radius, 0.), center, omega);
        let gap_angle = 4. * ASTEROID_RADIUS / radius;
        let second = spawn_test_asteroid(
            &mut app,
            center + Vec2::from_angle(gap_angle) * radius,
            center,
            omega,
        );

        // Le premier fonce sur le second : `150 u/s` de plus, en tangentiel.
        let tangent = Vec2::new(0., 1.);
        *app.world_mut().get_mut::<LinearVelocity>(first).unwrap() =
            LinearVelocity(tangent * (omega * radius + 150.));
        let before = velocity_of(&app, second);

        let mut min_distance = f32::MAX;
        for _ in 0..40 {
            crate::physics::fixed_step(&mut app);
            min_distance =
                min_distance.min((position_of(&app, first) - position_of(&app, second)).length());
        }

        assert!(
            min_distance > 2. * ASTEROID_RADIUS - 2.,
            "les deux rochers se sont traversés (distance mini {min_distance} u)"
        );

        let delta = (velocity_of(&app, second) - before).length();
        assert!(
            delta > 5.,
            "le second rocher n'a rien senti du contact (Δv = {delta} u/s)"
        );
    }

    /// Un rocher poussé vers la planète **s'arrête sur sa surface** : il ne la
    /// traverse pas.
    ///
    /// C'est la moitié « plancher » du garde-fou. Sans `TERRAIN` dans le filtre du
    /// rocher (ou de la planète), un rocher poussé vers l'intérieur s'enfonce dans
    /// le disque.
    #[test]
    fn asteroid_is_stopped_by_the_planet() {
        let mut app = App::new();
        // `AsteroidPlugin` apporte la loi d'orbite et la butée de plafond ; les
        // deux plugins doivent être montés **avant** `finish_avian` (Avian
        // n'accepte plus de plugin une fois `App::finish()` appelé).
        app.add_plugins(MinimalPlugins)
            .add_plugins(PhysicsPlugin {
                show_debug_gizmo: false,
            })
            .add_plugins(AsteroidPlugin);
        crate::physics::finish_avian(&mut app);

        let center = Vec2::ZERO;
        // Planète avec **ses** couches (via `terrain_layers`) ; le collider est
        // posé à l'échelle effective directement, l'échelle du `Transform` étant
        // couverte par `game::tests::player_spawn_falls_toward_planet`.
        app.world_mut().spawn((
            RigidBody::Static,
            Collider::circle(PLANET_RADIUS),
            terrain_layers(),
            Position(center),
        ));

        // Un rocher près de la surface, lancé vers la planète.
        let altitude = ASTEROID_MIN_ALTITUDE;
        let start = center + Vec2::new(PLANET_RADIUS + altitude, 0.);
        let omega = TAU / ASTEROID_ORBIT_PERIOD;
        let asteroid = spawn_test_asteroid(&mut app, start, center, omega);
        *app.world_mut().get_mut::<LinearVelocity>(asteroid).unwrap() =
            LinearVelocity(Vec2::new(-200., omega * (PLANET_RADIUS + altitude)));

        let mut min_radius = f32::MAX;
        for _ in 0..180 {
            crate::physics::fixed_step(&mut app);
            min_radius = min_radius.min((position_of(&app, asteroid) - center).length());
        }

        let contact = PLANET_RADIUS + ASTEROID_RADIUS;
        assert!(
            min_radius > contact - ASTEROID_RADIUS / 2.,
            "le rocher est entré dans la planète : rayon mini {min_radius} u, \
             contact à {contact} u"
        );
    }

    /// Un joueur lancé contre un rocher le bouscule : c'est la demande d'origine.
    ///
    /// On rejoue le joueur (capsule `r=20`, `L=40`, densité `1` → ≈ `2857`, avec
    /// ses couches de collision) lancé à `450 u/s` — sa vitesse maximale — contre
    /// un rocher au repos relatif. Le rapport de masses (35:1) donne au rocher
    /// quelques `u/s` : peu, mais visible, là où la masse précédente (`1e6`) le
    /// rendait inébranlable.
    #[test]
    fn player_bump_moves_the_asteroid() {
        use crate::game::player::{PLAYER_HEIGHT, PLAYER_RADIUS};

        let mut app = test_app();
        let center = Vec2::ZERO;
        let radius = PLANET_RADIUS + ASTEROID_MIN_ALTITUDE;
        let omega = TAU / ASTEROID_ORBIT_PERIOD;
        let rock = spawn_test_asteroid(&mut app, center + Vec2::new(radius, 0.), center, omega);

        // Le joueur juste derrière le rocher, lancé sur lui.
        app.world_mut().spawn((
            RigidBody::Dynamic,
            Collider::capsule(PLAYER_RADIUS, PLAYER_HEIGHT),
            CollisionLayers::from_bits(
                PLAYER_COLLISION_GROUP,
                TERRAIN_COLLISION_GROUP | PLAYER_COLLISION_GROUP | PROJECTILE_COLLISION_GROUP,
            ),
            LockedAxes::ROTATION_LOCKED,
            Position(center + Vec2::new(radius, -(2. * ASTEROID_RADIUS + PLAYER_RADIUS + 2.))),
            LinearVelocity(Vec2::new(0., 450.)),
        ));

        let before = velocity_of(&app, rock);
        let mut max_delta: f32 = 0.;
        for _ in 0..30 {
            crate::physics::fixed_step(&mut app);
            max_delta = max_delta.max((velocity_of(&app, rock) - before).length());
        }

        assert!(
            max_delta > 2.,
            "le joueur n'a pas bougé le rocher (Δv max = {max_delta} u/s)"
        );
    }

    /// Des rochers qui se percutent ne partent pas en vrille.
    ///
    /// Les contacts entre rochers peuvent s'enchaîner : ce test est le garde-fou
    /// de stabilité (positions finies, pas d'éjection). Échantillon réduit — voir
    /// `every_varied_orbit_holds`.
    #[test]
    fn rock_contacts_do_not_blow_up_the_level() {
        let mut app = test_app();
        let center = Vec2::ZERO;

        let rocks: Vec<Entity> = sample_slots(1024)
            .into_iter()
            .map(|slot| {
                spawn_test_asteroid(&mut app, slot.position(center), center, slot.angular_speed)
            })
            .collect();

        for _ in 0..600 {
            crate::physics::fixed_step(&mut app);
        }

        for rock in rocks {
            let radius = (position_of(&app, rock) - center).length();
            assert!(
                radius.is_finite() && radius > PLANET_RADIUS * 0.9,
                "un rocher a été éjecté ou a disparu : rayon {radius}"
            );
            assert!(
                radius <= PLANET_RADIUS + ASTEROID_CEILING_ALTITUDE + 1.,
                "un rocher a franchi le plafond : rayon {radius}"
            );
        }
    }

    /// Une explosion **projette** l'astéroïde — vitesse dédiée, indépendante de
    /// la masse — et l'**entaille** sans le détruire : le recul reste donc
    /// observable, et il faut revenir finir le travail.
    #[test]
    fn explosion_knocks_asteroid_and_damages_it() {
        use crate::game::explosion::{ExplosionPlugin, SpawnExplosion};
        use bevy::asset::AssetPlugin;
        use bevy_hanabi::EffectAsset;

        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(AssetPlugin::default())
            .init_asset::<EffectAsset>()
            .add_plugins(PhysicsPlugin {
                show_debug_gizmo: false,
            })
            .add_plugins(AsteroidPlugin)
            .add_plugins(ExplosionPlugin);
        crate::physics::finish_avian(&mut app);

        let center = Vec2::ZERO;
        let start = asteroid_positions(center)[0];
        let asteroid = spawn_test_asteroid(&mut app, start, center, TAU / ASTEROID_ORBIT_PERIOD);

        // Laisse le pipeline de requêtes spatiales voir le rocher.
        for _ in 0..3 {
            crate::physics::fixed_step(&mut app);
        }
        let before = app.world().get::<LinearVelocity>(asteroid).unwrap().0;

        // Explosion décalée vers l'intérieur : le centre exact donnerait une
        // direction dégénérée.
        app.world_mut().trigger(SpawnExplosion {
            ejection_intensity: 1_500_000.,
            radius: 200.,
            position: start - start.normalize() * 50.,
            damage: EXPLOSION_DAMAGE,
        });
        app.update();

        let after = app.world().get::<LinearVelocity>(asteroid).unwrap().0;
        let delta = (after - before).length();
        assert!(
            delta > 0.4 * ASTEROID_KNOCK_SPEED,
            "l'explosion n'a pas projeté le rocher (Δv = {delta} u/s)"
        );

        // Une explosion l'entaille sans le tuer : c'est ce qui laisse le temps
        // de *voir* le recul qu'on vient de mesurer.
        let hp = app
            .world()
            .get::<Asteroid>(asteroid)
            .expect("le rocher doit survivre à une explosion")
            .hp;
        assert!(
            (hp - (ASTEROID_MAX_HP - EXPLOSION_DAMAGE)).abs() < f32::EPSILON,
            "l'explosion n'a pas retiré ses dégâts au rocher (hp {hp})"
        );

        // Et le recul **tient** : une seconde plus tard le rocher est toujours
        // vivant et nettement à l'écart de son rayon de naissance — c'est la
        // cible mobile qui accepte le déplacement, au lieu de le réorbiter en
        // quelques secondes.
        for _ in 0..60 {
            crate::physics::fixed_step(&mut app);
        }
        assert!(
            app.world().get_entity(asteroid).is_ok(),
            "le rocher ne doit pas mourir d'une seule explosion"
        );
        let drift = (position_of(&app, asteroid) - center).length() - start.length();
        assert!(
            drift > 10.,
            "le recul de l'explosion s'est évaporé en une seconde (dérive {drift} u)"
        );
    }

    /// Une grenade améliorée (niveau 1 : `+1` dégât) détruit un rocher d'un seul
    /// tir, là où la base en exige deux. Le dégât voyage par l'événement
    /// d'explosion, pas par la constante.
    #[test]
    fn upgraded_grenade_one_shots_a_rock() {
        use crate::game::explosion::{ExplosionPlugin, SpawnExplosion};
        use crate::game::upgrade::GRENADE_DAMAGE_PER_LEVEL;
        use bevy::asset::AssetPlugin;
        use bevy_hanabi::EffectAsset;

        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(AssetPlugin::default())
            .init_asset::<EffectAsset>()
            .add_plugins(PhysicsPlugin {
                show_debug_gizmo: false,
            })
            .add_plugins(AsteroidPlugin)
            .add_plugins(ExplosionPlugin);
        crate::physics::finish_avian(&mut app);

        let center = Vec2::ZERO;
        let start = asteroid_positions(center)[0];
        let asteroid = spawn_test_asteroid(&mut app, start, center, TAU / ASTEROID_ORBIT_PERIOD);

        for _ in 0..3 {
            crate::physics::fixed_step(&mut app);
        }

        app.world_mut().trigger(SpawnExplosion {
            ejection_intensity: 1_500_000.,
            radius: 200.,
            position: start - start.normalize() * 50.,
            damage: EXPLOSION_DAMAGE + GRENADE_DAMAGE_PER_LEVEL,
        });
        app.update();

        assert!(
            app.world().get_entity(asteroid).is_err(),
            "une grenade de niveau 1 doit détruire un rocher en un tir"
        );
    }

    /// La mort du rocher émet un **jet de destruction** positionné sur le cadavre,
    /// pour *toutes* les causes — ici une grenade. Le visuel est porté par
    /// `game::mining_vfx` ; l'astéroïde, lui, ne fait que signaler sa position au
    /// moment de la transition des PV vers zéro.
    #[test]
    fn a_lethal_hit_emits_a_shatter_at_the_rock() {
        use crate::game::{
            explosion::{ExplosionPlugin, SpawnExplosion},
            mining_vfx::{MiningVfxAssets, MiningVfxPlugin},
            upgrade::GRENADE_DAMAGE_PER_LEVEL,
        };
        use bevy::asset::AssetPlugin;
        use bevy_hanabi::{EffectAsset, ParticleEffect};

        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(AssetPlugin::default())
            .init_asset::<EffectAsset>()
            .add_plugins(PhysicsPlugin {
                show_debug_gizmo: false,
            })
            .add_plugins(AsteroidPlugin)
            .add_plugins(ExplosionPlugin)
            .add_plugins(MiningVfxPlugin);
        crate::physics::finish_avian(&mut app);

        let center = Vec2::ZERO;
        let start = asteroid_positions(center)[0];
        let asteroid = spawn_test_asteroid(&mut app, start, center, TAU / ASTEROID_ORBIT_PERIOD);

        for _ in 0..3 {
            crate::physics::fixed_step(&mut app);
        }

        // Position **courante** du rocher : il a déjà avancé de quelques unités sur
        // son orbite depuis `start`, et c'est cette position que le jet doit figer.
        let rock_position = app.world().get::<Position>(asteroid).unwrap().0;

        app.world_mut().trigger(SpawnExplosion {
            ejection_intensity: 1_500_000.,
            radius: 200.,
            position: rock_position - rock_position.normalize() * 50.,
            damage: EXPLOSION_DAMAGE + GRENADE_DAMAGE_PER_LEVEL,
        });
        app.update();

        let shatter = app.world().resource::<MiningVfxAssets>().shatter.clone();
        let translation = app
            .world_mut()
            .query::<(&ParticleEffect, &Transform)>()
            .iter(app.world())
            .find(|(effect, _)| effect.handle == shatter)
            .map(|(_, transform)| transform.translation)
            .expect("le jet de destruction n'est pas né sur le cadavre");
        assert!(
            translation.truncate().distance(rock_position) < 1.,
            "le jet de destruction n'est pas sur le rocher : {:?}",
            translation.truncate()
        );
    }
}

