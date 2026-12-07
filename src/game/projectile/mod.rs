use avian2d::prelude::*;
use bevy::prelude::*;

use crate::{
    game::{
        PLAYER_COLLISION_GROUP, PROJECTILE_COLLISION_GROUP, TERRAIN_COLLISION_GROUP,
        explosion::SpawnExplosion,
        gravity::Orbiter,
        visuals::Visuals,
    },
};

pub(crate) const PROJECTILE_RADIUS: f32 = 10.;
pub(crate) const EXPLOSION_RADIUS: f32 = 200.;
/// Part de la gravité planétaire que subit la grenade. `1.` la ferait tomber à
/// la vitesse d'un corps libre ; on la veut plus légère pour allonger sa portée
/// sans la rendre insensible au champ.
pub(crate) const GRENADE_GRAVITY_SCALE: f32 = 0.35;
// Impulsion ×15 : voir le commentaire des constantes dans `game::player`.
pub(crate) const EXPLOSION_EJECTION_INTENSITY: f32 = 1500000.;

pub struct ProjectilePlugin;

impl Plugin for ProjectilePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            // Après le pas : lit les événements de collision du tick.
            FixedPostUpdate,
            projectile_contact.after(PhysicsSystems::StepSimulation),
        );
    }
}

/// Le projectile unique du lance-grenades.
#[derive(Debug, Component)]
struct Projectile {
    /// Entités (le tireur) avec lesquelles ce projectile ne doit pas interagir.
    ignore_coll: Vec<Entity>,
    /// Dégâts que l'explosion infligera aux rochers, figés au tir : c'est la
    /// piste « dégât grenade » du joueur au moment où la grenade part (voir
    /// `game::upgrade`).
    damage: f32,
}

#[derive(Debug, EntityEvent)]
pub struct ProjectileHit {
    pub entity: Entity,
    /// Entité touchée.
    #[allow(dead_code)] // utile pour un futur effet d'impact localisé
    pub hit_entity: Entity,
}

/// Fait apparaître le projectile du lance-grenades.
///
/// Appelé directement par `game::weapon` : il n'y a qu'un projectile, plus
/// d'événement intermédiaire ni de dispatch par type d'arme.
pub(crate) fn spawn_grenade(
    commands: &mut Commands,
    visuals: &Visuals,
    translation: Vec2,
    lin_vel: Vec2,
    ignore: Vec<Entity>,
    damage: f32,
) {
    let entity = commands
        .spawn((
            Mesh2d(visuals.projectile_mesh.clone()),
            MeshMaterial2d(visuals.projectile_material.clone()),
            Orbiter::new(0.).with_gravity_scale(GRENADE_GRAVITY_SCALE),
            Transform {
                translation: vec3(translation.x, translation.y, 2.),
                ..default()
            },
            Projectile {
                ignore_coll: ignore,
                damage,
            },
            RigidBody::Dynamic,
            Collider::circle(PROJECTILE_RADIUS),
            CollisionLayers::from_bits(
                PROJECTILE_COLLISION_GROUP,
                PLAYER_COLLISION_GROUP | TERRAIN_COLLISION_GROUP,
            ),
            LockedAxes::ROTATION_LOCKED,
            Position(translation),
            LinearVelocity(lin_vel),
            CollidingEntities::default(),
        ))
        .id();

    commands.entity(entity).observe(on_hit);
}

fn on_hit(
    event: On<ProjectileHit>,
    mut commands: Commands,
    q: Query<(&Position, &Projectile)>,
) {
    let Ok((position, projectile)) = q.get(event.entity) else {
        return;
    };
    let position = position.0;
    commands.entity(event.entity).despawn();
    commands.trigger(SpawnExplosion {
        position,
        ejection_intensity: EXPLOSION_EJECTION_INTENSITY,
        radius: EXPLOSION_RADIUS,
        damage: projectile.damage,
    });
}

/// Déclenche `ProjectileHit` quand un projectile touche quelque chose.
///
/// `CollidingEntities` est le composant qu'Avian maintient avec les entités
/// actuellement en contact : l'équivalent direct des `contact_pairs_with(..)
/// .has_any_active_contact()` de rapier.
fn projectile_contact(
    q_projectile: Query<(Entity, &CollidingEntities, &Projectile)>,
    mut commands: Commands,
) {
    for (projectile_entity, colliding, projectile) in q_projectile {
        for other_entity in colliding.0.iter().copied() {
            if projectile.ignore_coll.contains(&other_entity) {
                info!("ignore projectile contact");
                continue;
            }

            info!("Projectile hit {other_entity:?}");
            commands.trigger(ProjectileHit {
                entity: projectile_entity,
                hit_entity: other_entity,
            });
        }
    }
}
