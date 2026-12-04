//! Astéroïdes en orbite autour de la planète, destructibles au lance-grenades.
//!
//! Ils portent `RigidBody::Kinematic` : Avian **n'applique aucune force** à un
//! corps non-dynamique (`if !rb.is_dynamic() { return; }` dans l'intégration des
//! vitesses), mais **intègre leur position depuis `LinearVelocity`**
//! (`integrate_positions`, sauf `CustomPositionIntegration`). On réécrit donc la
//! vitesse tangentielle à chaque tick et le moteur fait tourner l'astéroïde :
//! c'est une orbite *scriptée*, pas une orbite gravitationnelle (la
//! `ConstantForce` du jeu est constante, elle ferait simplement tomber un corps
//! dynamique).
//!
//! Le solveur de contacts lit la vitesse du corps : un astéroïde mobile pousse
//! donc le joueur qui s'y pose, au lieu de le traverser.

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

/// Amas : nombre d'amas, et rochers par amas.
pub(crate) const ASTEROID_CLUSTER_COUNT: usize = 12;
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
pub(crate) const ASTEROID_LONE_COUNT: usize = 40;

/// Nombre total d'astéroïdes : `12 × 10 + 40 = 160`.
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

/// Période de révolution, en secondes simulées.
///
/// Lente et **identique pour tous** : à `PLANET_RADIUS + 200`, la vitesse
/// tangentielle vaut `2π × 5320 / 600` ≈ `56 u/s`, très en dessous de la vitesse
/// maximale du joueur (`450 u/s`), qui peut donc rester posé dessus. Comme la
/// vitesse angulaire est commune, les amas se déplacent sans se déformer.
pub(crate) const ASTEROID_ORBIT_PERIOD: f32 = 600.;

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
    /// Vitesse angulaire, en radians par seconde simulée.
    angular_speed: f32,
}

/// Fait apparaître un astéroïde sur son orbite.
#[derive(Debug, Event)]
pub struct SpawnAsteroid {
    pub position: Vec2,
    pub orbit_center: Vec2,
}

/// Dégâts infligés à l'astéroïde `entity`.
#[derive(Debug, Event)]
pub struct AsteroidTakeDamage {
    pub entity: Entity,
    pub amount: f32,
}

/// Place d'un astéroïde sur son orbite : un angle et une altitude au-dessus de
/// la surface.
#[derive(Debug, Clone, Copy)]
struct OrbitalSlot {
    angle: f32,
    altitude: f32,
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
            slots.push(OrbitalSlot { angle, altitude });
        }
    }

    // Solitaires : répartis sur tout l'anneau, altitude libre dans la bande.
    for lone in 0..ASTEROID_LONE_COUNT {
        let seed = 0x5000 + lone as u32 * 2;
        let angle = TAU * (lone as f32 + rand01(seed)) / ASTEROID_LONE_COUNT as f32;
        let altitude = lerp(
            ASTEROID_MIN_ALTITUDE,
            ASTEROID_MAX_ALTITUDE,
            rand01(seed + 1),
        );
        slots.push(OrbitalSlot { angle, altitude });
    }

    slots
}

/// Positions des astéroïdes autour de `center`.
pub(crate) fn asteroid_positions(center: Vec2) -> Vec<Vec2> {
    asteroid_slots()
        .into_iter()
        .map(|slot| slot.position(center))
        .collect()
}

/// Émet les `SpawnAsteroid` des astéroïdes du niveau.
pub(crate) fn spawn_asteroids(commands: &mut Commands, center: Vec2) {
    for position in asteroid_positions(center) {
        commands.trigger(SpawnAsteroid {
            position,
            orbit_center: center,
        });
    }
}

fn on_spawn_asteroid(
    event: On<SpawnAsteroid>,
    visuals: Res<Visuals>,
    mut commands: Commands,
) {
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
            angular_speed: TAU / ASTEROID_ORBIT_PERIOD,
        },
        // Kinématique : aucune force, mais la position est intégrée depuis la
        // vitesse qu'on écrit dans `handle_asteroid_orbit`.
        RigidBody::Kinematic,
        Collider::circle(ASTEROID_RADIUS),
        // Adhérence maximale sur le rocher. Le transport du joueur est assuré
        // explicitement par `handle_player_movement`, le frottement ne fait
        // qu'éviter de glisser sur place (Avian combine `(1.0 + 0.5) / 2`).
        Friction::new(1.0),
        CollisionLayers::from_bits(
            TERRAIN_COLLISION_GROUP,
            PLAYER_COLLISION_GROUP | PROJECTILE_COLLISION_GROUP,
        ),
        Position(event.position),
        LinearVelocity::ZERO,
    ));
}

/// Réécrit chaque tick la vitesse tangentielle de chaque astéroïde.
///
/// La vitesse est dérivée de la position **courante** relative au centre : le
/// rayon est préservé même si le corps a légèrement dérivé, au lieu de dépendre
/// d'un angle qu'il faudrait tenir à jour.
fn handle_asteroid_orbit(mut q: Query<(&Position, &Asteroid, &mut LinearVelocity)>) {
    for (position, asteroid, mut linvel) in &mut q {
        let radius = position.0 - asteroid.orbit_center;
        let tangent = Vec2::new(-radius.y, radius.x).normalize_or_zero();
        linvel.0 = tangent * asteroid.angular_speed * radius.length();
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
            widest > 0.15,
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

    /// Un astéroïde kinématique piloté par `handle_asteroid_orbit` ne spirale
    /// pas : son rayon est préservé et il avance le long de son cercle à la
    /// vitesse angulaire attendue, quelle que soit son altitude de départ.
    #[test]
    fn orbit_preserves_radius_and_advances() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(PhysicsPlugin {
                show_debug_gizmo: false,
            })
            .add_plugins(AsteroidPlugin);
        crate::physics::finish_avian(&mut app);

        let center = Vec2::ZERO;
        // Un astéroïde réel du niveau, à une altitude variée.
        let start = asteroid_positions(center)[0];
        let start_radius = start.length();
        let start_angle = start.y.atan2(start.x);
        let asteroid = app
            .world_mut()
            .spawn((
                Asteroid {
                    hp: ASTEROID_MAX_HP,
                    orbit_center: center,
                    angular_speed: TAU / ASTEROID_ORBIT_PERIOD,
                },
                RigidBody::Kinematic,
                Collider::circle(ASTEROID_RADIUS),
                Position(start),
                LinearVelocity::ZERO,
            ))
            .id();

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
}
