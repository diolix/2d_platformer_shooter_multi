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
//! centripète `ω²·r₀` de l'orbite nominale, plus deux ressorts amortis qui ramènent
//! le rocher sur son rayon et sa vitesse tangentielle de référence (les gains
//! viennent de `ASTEROID_ORBIT_SPRING_PERIOD` et `ASTEROID_ORBIT_TANGENT_PERIOD`).
//! Au repos c'est exactement une orbite circulaire uniforme ; après un coup de
//! grenade, le rocher dérive puis **se réorbite** (voir `ASTEROID_KNOCK_SPEED`).
//!
//! Le rocher est très lourd (`ASTEROID_MASS`) : un joueur posé dessus ne le pousse
//! qu'à peine. Le transport du joueur reste explicite (`handle_player_movement`
//! ajoute la vitesse de son support).

use std::f32::consts::TAU;

use avian2d::prelude::*;
use bevy::prelude::*;

use crate::game::{
    PLAYER_COLLISION_GROUP, PLANET_RADIUS, PROJECTILE_COLLISION_GROUP, TERRAIN_COLLISION_GROUP,
    visuals::Visuals,
};

/// Rayon de l'astéroïde (visuel et collider).
///
/// Choix de rendu, **pas** une contrainte physique : le projectile est un corps
/// dynamique rapide (`PROJECTILE_SPEED * FIXED_DT` = `37.5` u/tick) et
/// l'astéroïde un corps kinématique, donc le swept CCD d'Avian (`CcdPlugin`,
/// ajouté par `PhysicsPlugins::default()`) balaie le trajet et empêche la
/// grenade de traverser, même un rocher plus petit que le pas du projectile.
/// Voir le test `grenade_does_not_tunnel_through_asteroid`.
pub(crate) const ASTEROID_RADIUS: f32 = 18.;

/// Points de vie d'un astéroïde : une seule explosion le détruit.
pub(crate) const ASTEROID_MAX_HP: f32 = 10.;

/// Masse d'un astéroïde, en unités de masse Avian.
///
/// Volontairement énorme devant celle du joueur (capsule `r=20`, `L=40`,
/// densité `1` → ≈ `2857`) : un joueur posé dessus le pousse à peine. La gravité
/// du jeu est une `ConstantForce` **constante** (`force_intensity` = `2_025_000`),
/// soit ≈ `2.03 u/s²` sur une masse de `1e6`, que le ressort radial encaisse en
/// se décalant de ≈ `0.5 u` — invisible.
///
/// Nécessite `NoAutoMass` : sans ce marqueur Avian ignore `Mass` et recalcule la
/// masse depuis le collider.
pub(crate) const ASTEROID_MASS: f32 = 1.0e6;

/// Variation de vitesse imprimée à un astéroïde par une explosion, en u/s.
///
/// L'explosion n'utilise **pas** `intensité × 1/masse` ici : avec
/// `ASTEROID_MASS` cela donnerait `1.5 u/s` (invisible), et avec la masse par
/// défaut du collider (`≈ 1018`) cela donnerait `≈ 1474 u/s` (le rocher quitte
/// le niveau). On fixe donc directement la vitesse : `400 u/s` écarte le rocher
/// d'environ `66 u` avant que les ressorts ne le ramènent en quelques secondes.
pub(crate) const ASTEROID_KNOCK_SPEED: f32 = 400.;

/// Période du ressort radial qui ramène le rocher sur son rayon nominal.
///
/// Donne `k_p = (2π/T)²` et un amortissement critique `k_d = 2·(2π/T)`. À `3 s`,
/// le retour prend quelques secondes — le coup reste visible — et `ω_s·dt`
/// vaut `0.035`, très loin de l'instabilité de l'Euler explicite.
pub(crate) const ASTEROID_ORBIT_SPRING_PERIOD: f32 = 3.;

/// Période du rappel tangentiel qui ramène le rocher à sa vitesse d'orbite.
pub(crate) const ASTEROID_ORBIT_TANGENT_PERIOD: f32 = 1.;

/// Amas : nombre d'amas, et rochers par amas.
pub(crate) const ASTEROID_CLUSTER_COUNT: usize = 24;
pub(crate) const ASTEROID_CLUSTER_SIZE: usize = 10;

/// Grille implicite d'un amas : ses membres se posent sur une grille
/// `COLS × ROWS` (capacité `12 > ASTEROID_CLUSTER_SIZE`) avec un peu de jeu.
///
/// Sans grille, un tirage purement aléatoire finit toujours par produire une
/// paire quasi confondue (mesuré : `5 u` d'écart pour un diamètre de `36`) ; la
/// grille garantit des rochers distincts.
const ASTEROID_CLUSTER_COLS: usize = 4;
const ASTEROID_CLUSTER_ROWS: usize = 3;

/// Jeu appliqué à chaque membre sur sa cellule de grille, en fraction de la
/// taille de cellule. Assez grand pour casser la régularité, assez petit pour ne
/// pas rapprocher deux voisins (`0.35 × cellule` reste sous `cellule / 2`).
const ASTEROID_CLUSTER_JITTER: f32 = 0.35;

/// Rochers solitaires, répartis sur tout l'anneau.
pub(crate) const ASTEROID_LONE_COUNT: usize = 80;

/// Nombre total d'astéroïdes : `24 × 10 + 80 = 320`.
pub(crate) const ASTEROID_COUNT: usize =
    ASTEROID_CLUSTER_COUNT * ASTEROID_CLUSTER_SIZE + ASTEROID_LONE_COUNT;

/// Bande d'altitude : distance au-dessus de la surface où vivent les rochers.
///
/// Le minimum (`120`) garde le bord inférieur au-dessus de la surface
/// (`ASTEROID_MIN_ALTITUDE > ASTEROID_RADIUS`) ; le maximum (`900`) reste dans le
/// champ de gravité (`gravity_field_radius` = `10000`, soit `5120 + 900 = 6020`).
pub(crate) const ASTEROID_MIN_ALTITUDE: f32 = 120.;
pub(crate) const ASTEROID_MAX_ALTITUDE: f32 = 900.;

/// Dispersion d'un amas autour de son centre : écart angulaire (radians) et
/// d'altitude.
///
/// Calibrés pour que `ASTEROID_CLUSTER_SIZE` rochers forment une **grappe** et
/// pas une traînée : avec `4 × 3` cellules, `0.05 rad` ≈ `281 u` de large et
/// `200 u` de haut donnent des cellules d'environ `70 u`, soit ~`45 u` entre les
/// deux rochers les plus proches — distincts (diamètre `36 u`) sans être
/// dispersés. Doit rester très petit devant l'écart entre deux amas
/// (`TAU / ASTEROID_CLUSTER_COUNT` ≈ `0.52`).
pub(crate) const ASTEROID_CLUSTER_ANGLE_SPREAD: f32 = 0.05;
pub(crate) const ASTEROID_CLUSTER_ALTITUDE_SPREAD: f32 = 200.;

/// Période de révolution **nominale**, en secondes simulées.
///
/// La vitesse tangentielle correspondante vaut `2π × 5320 / 600` ≈ `56 u/s`,
/// très en dessous de la vitesse maximale du joueur (`450 u/s`), qui peut donc
/// rester posé dessus. Chaque amas et chaque solitaire s'en écarte de
/// `ASTEROID_ORBIT_PERIOD_VARIATION`.
pub(crate) const ASTEROID_ORBIT_PERIOD: f32 = 600.;

/// Variation relative de la période d'orbite, et donc de la vitesse.
///
/// Chaque amas et chaque solitaire tire sa propre période dans
/// `[P·(1-v), P·(1+v)]` (`600 × [0.6, 1.4]` = `[360, 840] s`, soit des vitesses
/// tangentielles de `≈ 40` à `≈ 93 u/s`) et son propre **sens** de rotation
/// (horaire ou anti-horaire).
pub(crate) const ASTEROID_ORBIT_PERIOD_VARIATION: f32 = 0.4;

/// Désordre interne d'un amas : variation relative de période appliquée par
/// membre, **par-dessus** celle de son amas.
///
/// Très faible à dessein : à `0.02`, les rochers d'un même amas (vitesse de base
/// `≈ 56 u/s`, soit `ω ≈ 0.0105 rad/s`) se décalent angulairement de `≈ 0.02 ·
/// ω · t` ; il faut plusieurs dizaines de secondes pour qu'un amas se déforme
/// visiblement, et il reste reconnaissable plusieurs minutes. C'est ce qui
/// distingue « un amas qui vit » d'« un amas qui se dissout ».
const ASTEROID_CLUSTER_PERIOD_JITTER: f32 = 0.02;

pub struct AsteroidPlugin;

impl Plugin for AsteroidPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            // Avant le pas : on écrit `LinearVelocity`, qu'Avian intègre ensuite.
            FixedUpdate,
            handle_asteroid_orbit,
        )
        .add_observer(on_spawn_asteroid)
        .add_observer(on_asteroid_take_damage);
    }
}

/// Astéroïde en orbite autour d'une planète.
#[derive(Debug, Component)]
pub struct Asteroid {
    hp: f32,
    /// Centre de l'orbite (le centre de la planète).
    orbit_center: Vec2,
    /// Rayon **nominal** de l'orbite, figé au spawn : c'est la cible que le
    /// ressort radial cherche à retrouver après un coup.
    orbit_radius: f32,
    /// Vitesse angulaire, en radians par seconde simulée.
    angular_speed: f32,
}

/// Fait apparaître un astéroïde sur son orbite.
#[derive(Debug, Event)]
pub struct SpawnAsteroid {
    pub position: Vec2,
    pub orbit_center: Vec2,
    /// Vitesse angulaire **signée**, en radians par seconde : le signe porte le
    /// sens de rotation (négatif = sens horaire).
    pub angular_speed: f32,
}

/// Dégâts infligés à l'astéroïde `entity`.
#[derive(Debug, Event)]
pub struct AsteroidTakeDamage {
    pub entity: Entity,
    pub amount: f32,
}

/// Place d'un astéroïde sur son orbite : un angle, une altitude au-dessus de la
/// surface, et la vitesse angulaire **signée** (le signe porte le sens de
/// rotation, négatif = sens horaire).
#[derive(Debug, Clone, Copy)]
struct OrbitalSlot {
    angle: f32,
    altitude: f32,
    angular_speed: f32,
}

impl OrbitalSlot {
    /// Position sur l'orbite, pour un centre donné.
    fn position(self, center: Vec2) -> Vec2 {
        let radius = PLANET_RADIUS + self.altitude;
        center + Vec2::new(self.angle.cos(), self.angle.sin()) * radius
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

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Période d'orbite **signée** d'un astéroïde, en secondes simulées.
///
/// Le signe porte le sens de rotation : Avian intègre `ω · r` signé, et la loi
/// de commande n'utilise `ω` que via `ω·r` (vitesse tangentielle cible) et
/// `ω²·r` (centripète, donc toujours rentrante), si bien qu'une période négative
/// fait simplement tourner le rocher dans l'autre sens.
///
/// Tirée d'une graine entière : déterministe, pas de RNG (`bevy_rand` est
/// retiré). `variation` est la variation relative de période.
fn orbit_period(seed: u32, variation: f32) -> f32 {
    let period = ASTEROID_ORBIT_PERIOD * (1. + (rand01(seed) * 2. - 1.) * variation);
    let direction = if rand01(seed ^ 0x5bf0_3635) < 0.5 {
        -1.
    } else {
        1.
    };
    direction * period
}

/// Répartition déterministe des astéroïdes : des amas denses et des solitaires,
/// à des altitudes variées.
///
/// Fonction pure (pas de RNG, pas d'accès au monde) : directement testable.
fn asteroid_slots() -> Vec<OrbitalSlot> {
    let mut slots = Vec::with_capacity(ASTEROID_COUNT);

    // Amas : un centre par amas, réparti régulièrement sur l'anneau avec un peu
    // de jeu, puis `ASTEROID_CLUSTER_SIZE` membres dispersés autour de lui.
    let slot_width = TAU / ASTEROID_CLUSTER_COUNT as f32;
    for cluster in 0..ASTEROID_CLUSTER_COUNT {
        let seed = cluster as u32 * 2;
        // Vitesse et sens **de l'amas** : ses membres partagent cette base, donc
        // l'amas reste un groupe. Les solitaires, eux, tirent les leurs.
        let cluster_period =
            orbit_period(0x7000 + cluster as u32, ASTEROID_ORBIT_PERIOD_VARIATION);
        let base_angle = slot_width * cluster as f32 + (rand01(seed) - 0.5) * slot_width * 0.4;
        let base_altitude = lerp(
            ASTEROID_MIN_ALTITUDE + ASTEROID_CLUSTER_ALTITUDE_SPREAD / 2.,
            ASTEROID_MAX_ALTITUDE - ASTEROID_CLUSTER_ALTITUDE_SPREAD / 2.,
            rand01(seed + 1),
        );

        // Grille implicite + jeu : une grappe serrée, sans rochers confondus.
        for member in 0..ASTEROID_CLUSTER_SIZE {
            let seed = 0x1000 + (cluster * ASTEROID_CLUSTER_SIZE + member) as u32 * 2;
            let column = member % ASTEROID_CLUSTER_COLS;
            let row = member / ASTEROID_CLUSTER_COLS;

            let angle = base_angle
                + ((column as f32 + 0.5) / ASTEROID_CLUSTER_COLS as f32 - 0.5)
                    * ASTEROID_CLUSTER_ANGLE_SPREAD
                + (rand01(seed) - 0.5) * ASTEROID_CLUSTER_ANGLE_SPREAD
                    / ASTEROID_CLUSTER_COLS as f32
                    * ASTEROID_CLUSTER_JITTER;
            let altitude = (base_altitude
                + ((row as f32 + 0.5) / ASTEROID_CLUSTER_ROWS as f32 - 0.5)
                    * ASTEROID_CLUSTER_ALTITUDE_SPREAD
                + (rand01(seed + 1) - 0.5) * ASTEROID_CLUSTER_ALTITUDE_SPREAD
                    / ASTEROID_CLUSTER_ROWS as f32
                    * ASTEROID_CLUSTER_JITTER)
                .clamp(ASTEROID_MIN_ALTITUDE, ASTEROID_MAX_ALTITUDE);

            // Désordre interne : le membre dérive très légèrement de la vitesse
            // de son amas. Le facteur reste positif (`>= 0.98`), donc le sens de
            // l'amas est conservé.
            let jitter =
                1. + (rand01(0xa000 + (cluster * ASTEROID_CLUSTER_SIZE + member) as u32) * 2. - 1.)
                    * ASTEROID_CLUSTER_PERIOD_JITTER;

            slots.push(OrbitalSlot {
                angle,
                altitude,
                angular_speed: TAU / (cluster_period * jitter),
            });
        }
    }

    // Solitaires : répartis sur tout l'anneau, altitude libre dans la bande, et
    // chacun sa vitesse et son sens.
    for lone in 0..ASTEROID_LONE_COUNT {
        let seed = 0x5000 + lone as u32 * 2;
        let angle = TAU * (lone as f32 + rand01(seed)) / ASTEROID_LONE_COUNT as f32;
        let altitude = lerp(
            ASTEROID_MIN_ALTITUDE,
            ASTEROID_MAX_ALTITUDE,
            rand01(seed + 1),
        );
        let period = orbit_period(0xb000 + lone as u32, ASTEROID_ORBIT_PERIOD_VARIATION);
        slots.push(OrbitalSlot {
            angle,
            altitude,
            angular_speed: TAU / period,
        });
    }

    slots
}

/// Émet les `SpawnAsteroid` des astéroïdes du niveau.
pub(crate) fn spawn_asteroids(commands: &mut Commands, center: Vec2) {
    for slot in asteroid_slots() {
        commands.trigger(SpawnAsteroid {
            position: slot.position(center),
            orbit_center: center,
            angular_speed: slot.angular_speed,
        });
    }
}

fn on_spawn_asteroid(
    event: On<SpawnAsteroid>,
    visuals: Res<Visuals>,
    mut commands: Commands,
) {
    let offset = event.position - event.orbit_center;
    let orbit_radius = offset.length();
    let angular_speed = event.angular_speed;
    // Vitesse initiale = vitesse de l'orbite nominale : le rocher démarre **sur**
    // son orbite, sans que le rappel ait à le rattraper. `angular_speed` est
    // signé, donc le sens est déjà le bon.
    let tangent = Vec2::new(-offset.y, offset.x).normalize_or_zero();
    let velocity = tangent * angular_speed * orbit_radius;

    commands.spawn((
        Name::new("asteroid"),
        // Scale unitaire : le rayon vit dans le collider et le mesh. Un scale
        // non-unitaire serait reporté sur le collider par Avian
        // (`ColliderTransform.scale`), c'est-à-dire mis à l'échelle deux fois —
        // le bug qui faisait flotter le joueur sur la grande planète.
        Transform {
            translation: vec3(event.position.x, event.position.y, 1.),
            ..default()
        },
        Mesh2d(visuals.asteroid_mesh.clone()),
        MeshMaterial2d(visuals.asteroid_material.clone()),
        Asteroid {
            hp: ASTEROID_MAX_HP,
            orbit_center: event.orbit_center,
            orbit_radius,
            angular_speed,
        },
        // Dynamique : le solveur de contacts et les explosions peuvent le
        // bousculer. Il ne tombe pas pour autant : `handle_asteroid_orbit` lui
        // fournit la centripète de son orbite, et rien d'autre ne l'attire.
        RigidBody::Dynamic,
        // La rotation est verrouillée : le rocher ne tourne pas (comportement
        // inchangé) et un impact excentré ne le fait pas pivoter.
        LockedAxes::ROTATION_LOCKED,
        Collider::circle(ASTEROID_RADIUS),
        // Masse explicite : `NoAutoMass` est **requis** pour qu'Avian la respecte
        // au lieu de la recalculer depuis la densité du collider.
        Mass(ASTEROID_MASS),
        NoAutoMass,
        // Canal de la loi de commande d'orbite (voir `handle_asteroid_orbit`).
        ConstantLinearAcceleration(Vec2::ZERO),
        // Adhérence maximale sur le rocher. Le transport du joueur est assuré
        // explicitement par `handle_player_movement`, le frottement ne fait
        // qu'éviter de glisser sur place (Avian combine `(1.0 + 0.5) / 2`).
        Friction::new(1.0),
        CollisionLayers::from_bits(
            TERRAIN_COLLISION_GROUP,
            PLAYER_COLLISION_GROUP | PROJECTILE_COLLISION_GROUP,
        ),
        Position(event.position),
        LinearVelocity(velocity),
    ));
}

/// Asservit chaque astéroïde sur son orbite circulaire nominale.
///
/// Corps dynamique oblige, on n'écrit plus la vitesse (ce qui effacerait toute
/// impulsion subie) mais une **accélération** :
///
/// ```text
///   a = -u · ω²·r₀                          centripète de l'orbite nominale
///       -u · (k_p·(r - r₀) + k_d·v_radial)  ressort radial amorti
///       -t · k_t·(v_tang - ω·r₀)           rappel tangentiel
/// ```
///
/// `u` est la normale sortante au rayon courant et `t` sa tangente. Tout est
/// recalculé depuis la position et la vitesse **courantes** : c'est le même
/// calcul qui tient l'orbite et qui la restaure après un coup.
///
/// L'accélération est en **monde** (`ConstantLinearAcceleration`), appliquée
/// telle quelle par Avian ; elle ne dépend pas de la masse, donc une masse
/// énorme n'écrase pas la commande.
fn handle_asteroid_orbit(
    mut q: Query<(
        &Position,
        &Asteroid,
        &LinearVelocity,
        &mut ConstantLinearAcceleration,
    )>,
) {
    // Ressort radial : raideur `ω_s²` et amortissement critique `2·ω_s`.
    let spring_speed = TAU / ASTEROID_ORBIT_SPRING_PERIOD;
    let radial_kp = spring_speed * spring_speed;
    let radial_kd = 2. * spring_speed;
    let tangent_kt = 1. / ASTEROID_ORBIT_TANGENT_PERIOD;

    for (position, asteroid, linvel, mut acceleration) in &mut q {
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

        let omega = asteroid.angular_speed;
        let nominal_radius = asteroid.orbit_radius;
        let nominal_speed = omega * nominal_radius;

        let v_radial = linvel.0.dot(radial);
        let v_tangent = linvel.0.dot(tangent);

        let a_radial = -(omega * omega * nominal_radius)
            - (radial_kp * (radius - nominal_radius) + radial_kd * v_radial);
        let a_tangent = -tangent_kt * (v_tangent - nominal_speed);

        acceleration.0 = radial * a_radial + tangent * a_tangent;
    }
}

fn on_asteroid_take_damage(
    event: On<AsteroidTakeDamage>,
    mut q: Query<&mut Asteroid>,
    mut commands: Commands,
) {
    let Ok(mut asteroid) = q.get_mut(event.entity) else {
        return;
    };

    asteroid.hp -= event.amount;

    if asteroid.hp <= 0. {
        commands.entity(event.entity).try_despawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{game::explosion::EXPLOSION_DAMAGE, physics::PhysicsPlugin};

    /// Positions des astéroïdes autour de `center` (le niveau tel qu'il est
    /// construit), pour les tests de répartition.
    fn asteroid_positions(center: Vec2) -> Vec<Vec2> {
        asteroid_slots()
            .into_iter()
            .map(|slot| slot.position(center))
            .collect()
    }

    /// Une explosion suffit à détruire un astéroïde. C'est le réglage « pas
    /// beaucoup de vie » : si l'un des deux change, ce test le dit.
    #[test]
    fn one_explosion_is_enough_to_destroy() {
        assert!(
            ASTEROID_MAX_HP <= EXPLOSION_DAMAGE,
            "HP astéroïde {} > dégâts d'explosion {EXPLOSION_DAMAGE}",
            ASTEROID_MAX_HP
        );
    }

    /// Chaque astéroïde est à une altitude dans la bande, et son bord inférieur
    /// reste strictement au-dessus de la surface.
    #[test]
    fn positions_are_counted_and_above_the_surface() {
        let center = Vec2::new(10., -20.);
        let positions = asteroid_positions(center);

        assert_eq!(positions.len(), ASTEROID_COUNT);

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

    /// La répartition contient à la fois des amas denses et des solitaires.
    ///
    /// Triés par angle, un amas produit des écarts serrés et les zones vides des
    /// écarts larges.
    #[test]
    fn distribution_has_clusters_and_lone_asteroids() {
        let mut angles: Vec<f32> = asteroid_slots().iter().map(|slot| slot.angle).collect();
        angles.sort_by(|a, b| a.partial_cmp(b).unwrap());

        let mut gaps: Vec<f32> = (0..angles.len())
            .map(|i| {
                let next = if i + 1 < angles.len() {
                    angles[i + 1]
                } else {
                    angles[0] + TAU
                };
                next - angles[i]
            })
            .collect();

        // Amas : les écarts internes restent sous la dispersion angulaire d'un
        // amas. On tolère la coupure à `2π` (un amas à cheval sur l'origine) et
        // un solitaire égaré dans un amas.
        let tight = gaps
            .iter()
            .filter(|gap| **gap < ASTEROID_CLUSTER_ANGLE_SPREAD * 1.1)
            .count();
        assert!(
            tight >= ASTEROID_CLUSTER_COUNT * (ASTEROID_CLUSTER_SIZE - 2),
            "trop peu d'écarts serrés ({tight}) : les amas ne ressortent pas"
        );

        // Solitaires : il reste de larges zones vides entre les amas.
        gaps.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let widest = gaps.last().copied().unwrap();
        assert!(
            widest > 0.1,
            "aucune zone vide (écart max {widest}) : tout serait en amas"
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

    /// Dans un amas, deux rochers ne se superposent pas.
    ///
    /// `asteroid_slots` place les `ASTEROID_CLUSTER_COUNT * ASTEROID_CLUSTER_SIZE`
    /// premiers emplacements en amas (les solitaires suivent) ; la grille + le
    /// jeu garantissent qu'ils restent distincts.
    #[test]
    fn cluster_members_do_not_overlap() {
        let slots = asteroid_slots();
        let clustered = &slots[..ASTEROID_CLUSTER_COUNT * ASTEROID_CLUSTER_SIZE];

        for (i, a) in clustered.iter().enumerate() {
            for b in &clustered[i + 1..] {
                let distance = a.position(Vec2::ZERO).distance(b.position(Vec2::ZERO));
                assert!(
                    distance > 2. * ASTEROID_RADIUS,
                    "deux rochers d'un amas se superposent : {distance} u"
                );
            }
        }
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

    /// La vitesse et le sens varient : les deux sens de rotation sont
    /// représentés, et les vitesses (en valeur absolue) s'étalent.
    #[test]
    fn orbit_speeds_and_directions_vary() {
        let speeds: Vec<f32> = asteroid_slots().iter().map(|s| s.angular_speed).collect();

        let clockwise = speeds.iter().filter(|speed| **speed < 0.).count();
        assert!(
            clockwise > 0 && clockwise < speeds.len(),
            "un seul sens représenté : {clockwise} horaires sur {}",
            speeds.len()
        );

        let slowest = speeds.iter().fold(f32::MAX, |acc, s| acc.min(s.abs()));
        let fastest = speeds.iter().fold(0.0_f32, |acc, s| acc.max(s.abs()));
        assert!(
            fastest / slowest > 1.5,
            "vitesses trop uniformes : {slowest}..{fastest} rad/s"
        );

        // Le sens de l'amas doit être partagé par tous ses membres : c'est ce
        // qui l'empêche de se dissoudre instantanément.
        let clustered = &speeds[..ASTEROID_CLUSTER_COUNT * ASTEROID_CLUSTER_SIZE];
        for (cluster, members) in clustered.chunks(ASTEROID_CLUSTER_SIZE).enumerate() {
            let sign = members[0].is_sign_positive();
            assert!(
                members.iter().all(|speed| speed.is_sign_positive() == sign),
                "l'amas {cluster} part dans les deux sens à la fois"
            );
        }
    }

    /// Le niveau réel — ses 320 rochers, avec leurs vitesses et leurs sens tirés
    /// du hash — tient son orbite : aucun ne spirale, ni dans un sens ni dans
    /// l'autre.
    #[test]
    fn every_varied_orbit_holds() {
        let mut app = test_app();
        let center = Vec2::ZERO;

        let spawned: Vec<(Entity, f32)> = asteroid_slots()
            .into_iter()
            .map(|slot| {
                let position = slot.position(center);
                (
                    spawn_test_asteroid(&mut app, position, center, slot.angular_speed),
                    position.length(),
                )
            })
            .collect();
        assert_eq!(spawned.len(), ASTEROID_COUNT);

        // 1800 ticks = 30 s simulées : une spirale lente se voit, et le coût
        // reste acceptable même avec 320 corps dynamiques.
        for _ in 0..1800 {
            crate::physics::fixed_step(&mut app);
        }

        for (entity, radius) in spawned {
            let drift = (position_of(&app, entity) - center).length() - radius;
            assert!(drift.abs() < 1.0, "orbite dérivée de {drift} u");
        }
    }

    /// Un astéroïde du niveau, configuré exactement comme `on_spawn_asteroid`.
    ///
    /// Dynamique, masse explicite, rotation verrouillée, et lancé sur sa vitesse
    /// d'orbite nominale.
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
                    hp: ASTEROID_MAX_HP,
                    orbit_center: center,
                    orbit_radius: radius,
                    angular_speed,
                },
                RigidBody::Dynamic,
                LockedAxes::ROTATION_LOCKED,
                Collider::circle(ASTEROID_RADIUS),
                Mass(ASTEROID_MASS),
                NoAutoMass,
                ConstantLinearAcceleration(Vec2::ZERO),
                // Mêmes couches que `on_spawn_asteroid` : les rochers ne se
                // collisionnent pas entre eux. Sans elles (couches par défaut),
                // les 320 corps se poussent et le test mesurerait les contacts,
                // pas la loi d'orbite.
                CollisionLayers::from_bits(
                    TERRAIN_COLLISION_GROUP,
                    PLAYER_COLLISION_GROUP | PROJECTILE_COLLISION_GROUP,
                ),
                Position(position),
                LinearVelocity(tangent * angular_speed * radius),
            ))
            .id()
    }

    fn position_of(app: &App, entity: Entity) -> Vec2 {
        app.world().get::<Position>(entity).unwrap().0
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

    /// L'observateur de dégâts désinsère l'astéroïde quand ses PV tombent à zéro.
    #[test]
    fn asteroid_is_despawned_when_hp_reaches_zero() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).add_plugins(AsteroidPlugin);

        let asteroid = app
            .world_mut()
            .spawn(Asteroid {
                hp: ASTEROID_MAX_HP,
                orbit_center: Vec2::ZERO,
                orbit_radius: 0.,
                angular_speed: 0.,
            })
            .id();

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

    /// Les astéroïdes spawnent avec une échelle unitaire : le rayon physique vit
    /// dans le collider, pas dans le `Transform`.
    #[test]
    fn spawn_uses_unit_scale() {
        use bevy::asset::AssetPlugin;

        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(AssetPlugin::default())
            .init_asset::<Mesh>()
            .init_asset::<ColorMaterial>()
            .init_resource::<Visuals>()
            .add_plugins(AsteroidPlugin);

        app.world_mut().trigger(SpawnAsteroid {
            position: asteroid_positions(Vec2::ZERO)[0],
            orbit_center: Vec2::ZERO,
            angular_speed: TAU / ASTEROID_ORBIT_PERIOD,
        });
        app.update();

        let mut q = app.world_mut().query_filtered::<&Transform, With<Asteroid>>();
        let transform = q.single(app.world()).unwrap();
        assert_eq!(
            transform.scale,
            Vec3::ONE,
            "un astéroïde ne doit pas porter son rayon en échelle"
        );
    }

    /// **La preuve demandée** : au repos, un astéroïde dynamique ne tombe pas.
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

    /// Un coup encaissé écarte le rocher, puis la loi de commande le réorbite :
    /// « projeté puis réorbite ».
    #[test]
    fn knock_is_projected_then_returns_to_orbit() {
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

        let mut max_drift: f32 = 0.;
        let mut recovered_at = None;
        for tick in 1..=600 {
            crate::physics::fixed_step(&mut app);
            let drift = (position_of(&app, asteroid) - center).length() - start_radius;
            max_drift = max_drift.max(drift.abs());
            if tick > 120 && drift.abs() < 1.0 && recovered_at.is_none() {
                recovered_at = Some(tick);
            }
        }

        assert!(
            max_drift > 20.,
            "le coup n'a presque pas bougé le rocher (écart max {max_drift} u)"
        );
        assert!(
            recovered_at.is_some(),
            "le rocher ne s'est pas réorbité (écart final {:.1} u)",
            (position_of(&app, asteroid) - center).length() - start_radius
        );
    }

    /// Le rocher écrase le joueur en masse : c'est ce qui le rend impoussable et
    /// ce qui oblige l'explosion à un traitement dédié (et non `1/masse`).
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
    }

    /// Le poids du joueur ne pousse pas le rocher hors de son orbite.
    ///
    /// `handle_gravity` applique une `ConstantForce` **constante** de
    /// `2_025_000` (le poids du joueur, transmis au rocher par le contact). On
    /// l'applique directement au rocher : c'est le pire cas du joueur posé
    /// dessus, et le ressort radial l'encaisse sans dériver de plus de `1 u`.
    #[test]
    fn player_weight_does_not_push_asteroid() {
        let mut app = test_app();
        let center = Vec2::ZERO;
        let start = asteroid_positions(center)[0];
        let start_radius = start.length();
        let asteroid = spawn_test_asteroid(&mut app, start, center, TAU / ASTEROID_ORBIT_PERIOD);

        app.world_mut()
            .entity_mut(asteroid)
            .insert(ConstantForce(-start.normalize() * 2_025_000.));

        let mut max_drift: f32 = 0.;
        for _ in 0..600 {
            crate::physics::fixed_step(&mut app);
            let drift = (position_of(&app, asteroid) - center).length() - start_radius;
            max_drift = max_drift.max(drift.abs());
        }

        assert!(
            max_drift < 1.0,
            "le poids du joueur a décalé le rocher de {max_drift} u"
        );
    }

    /// Une explosion projette l'astéroïde — vitesse dédiée, indépendante de la
    /// masse — et lui retire ses PV.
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
        // Le rocher survit à cette explosion : on veut lire sa vitesse après.
        app.world_mut().get_mut::<Asteroid>(asteroid).unwrap().hp =
            ASTEROID_MAX_HP + EXPLOSION_DAMAGE;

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
        });
        app.update();

        let after = app.world().get::<LinearVelocity>(asteroid).unwrap().0;
        let delta = (after - before).length();
        assert!(
            delta > 0.4 * ASTEROID_KNOCK_SPEED,
            "l'explosion n'a pas projeté le rocher (Δv = {delta} u/s)"
        );

        let hp = app.world().get::<Asteroid>(asteroid).unwrap().hp;
        assert!(
            (hp - ASTEROID_MAX_HP).abs() < f32::EPSILON,
            "l'explosion n'a pas retiré ses dégâts au rocher (hp {hp})"
        );
    }
}
