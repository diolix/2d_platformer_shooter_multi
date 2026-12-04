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
pub(crate) const ASTEROID_RADIUS: f32 = 30.;

/// Points de vie d'un astéroïde : une seule explosion le détruit.
pub(crate) const ASTEROID_MAX_HP: f32 = 10.;

/// Nombre d'astéroïdes de l'anneau.
pub(crate) const ASTEROID_COUNT: usize = 32;

/// Distance de l'anneau au centre de la planète : juste au-dessus de la surface
/// (le bord interne est à `PLANET_RADIUS + 200 - ASTEROID_RADIUS` = `5290`, un
/// peu plus haut que le spawn du joueur à `5180`), et dans le champ de gravité
/// (`gravity_field_radius` = `10000`).
pub(crate) const ASTEROID_RING_RADIUS: f32 = PLANET_RADIUS + 200.;

/// Période de révolution, en secondes simulées.
///
/// Lente à dessein : à `ASTEROID_RING_RADIUS`, la vitesse tangentielle vaut
/// `2π × 5320 / 600` ≈ `56 u/s`, très en dessous de la vitesse maximale du
/// joueur (`450 u/s`), qui peut donc rester posé dessus.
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

/// Positions d'un anneau régulier autour de `center`.
///
/// Fonction pure : les positions sont déterministes (pas de RNG, `bevy_rand` a
/// été retiré du projet), donc testables sans lancer l'app.
pub(crate) fn asteroid_ring_positions(center: Vec2) -> [Vec2; ASTEROID_COUNT] {
    core::array::from_fn(|i| {
        let angle = i as f32 / ASTEROID_COUNT as f32 * TAU;
        center + Vec2::new(angle.cos(), angle.sin()) * ASTEROID_RING_RADIUS
    })
}

/// Émet les `SpawnAsteroid` d'un anneau régulier autour de `center`.
pub(crate) fn spawn_asteroid_ring(commands: &mut Commands, center: Vec2) {
    for position in asteroid_ring_positions(center) {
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

    /// L'anneau place `ASTEROID_COUNT` astéroïdes à `ASTEROID_RING_RADIUS` du
    /// centre, régulièrement espacés.
    #[test]
    fn ring_is_regular_and_on_the_right_radius() {
        let center = Vec2::new(10., -20.);
        let positions = asteroid_ring_positions(center);

        assert_eq!(positions.len(), ASTEROID_COUNT);

        for position in positions {
            let distance = (position - center).length();
            assert!(
                (distance - ASTEROID_RING_RADIUS).abs() < 0.1,
                "distance {distance}, attendu {ASTEROID_RING_RADIUS}"
            );
        }

        // Espacement régulier : la corde entre voisins est constante.
        let first = (positions[1] - positions[0]).length();
        for i in 1..ASTEROID_COUNT {
            let next = (positions[(i + 1) % ASTEROID_COUNT] - positions[i]).length();
            assert!(
                (next - first).abs() < 0.1,
                "espacement irrégulier : {first} vs {next}"
            );
        }
    }

    /// Un astéroïde kinématique piloté par `handle_asteroid_orbit` ne spirale
    /// pas : son rayon reste `ASTEROID_RING_RADIUS` et il avance le long de son
    /// cercle à la vitesse angulaire attendue.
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
        let start = Vec2::new(ASTEROID_RING_RADIUS, 0.);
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
            (distance - ASTEROID_RING_RADIUS).abs() < 1.0,
            "le rayon a dérivé : {distance}"
        );

        let angle = position.y.atan2(position.x);
        let expected = (TAU / ASTEROID_ORBIT_PERIOD) * seconds;
        assert!(
            (angle - expected).abs() < 0.01,
            "angle {angle}, attendu {expected}"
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
            position: Vec2::new(ASTEROID_RING_RADIUS, 0.),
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
