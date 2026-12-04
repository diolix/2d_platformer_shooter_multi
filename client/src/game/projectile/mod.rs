use avian2d::prelude::*;
use bevy::prelude::*;

use crate::{
    game::{
        player::Player,
        projectile::{grenade::GrenadePlugin, laser::LaserPlugin},
    },
};

pub mod grenade;
pub mod laser;

pub struct ProjectilePlugin;

impl Plugin for ProjectilePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((GrenadePlugin, LaserPlugin)).add_systems(
            // Après le pas : lit les événements de collision du tick.
            FixedPostUpdate,
            projectile_contact.after(PhysicsSystems::StepSimulation),
        );
    }
}

#[derive(Debug, Component)]
struct Projectile {
    /// Entités (le plus souvent le tireur) avec lesquelles ce projectile ne doit
    /// pas interagir.
    ignore_coll: Vec<Entity>,
}

#[derive(Debug, EntityEvent)]
pub struct ProjectileHit {
    pub entity: Entity,
    /// Entité touchée.
    #[allow(dead_code)] // utile pour un futur effet d'impact localisé
    pub hit_entity: Entity,
    /// Vaut `Some(hit_entity)` si l'entité touchée est le joueur.
    pub hit_player: Option<Entity>,
}

/// Déclenche `ProjectileHit` quand un projectile touche quelque chose.
///
/// `CollidingEntities` est le composant qu'Avian maintient avec les entités
/// actuellement en contact : l'équivalent direct des `contact_pairs_with(..)
/// .has_any_active_contact()` de rapier.
fn projectile_contact(
    q_projectile: Query<(Entity, &CollidingEntities, &Projectile)>,
    q_player: Query<(), With<Player>>,
    mut commands: Commands,
) {
    for (projectile_entity, colliding, projectile) in q_projectile {
        for other_entity in colliding.0.iter().copied() {
            if projectile.ignore_coll.contains(&other_entity) {
                info!("ignore projectile contact");
                continue;
            }

            let hit_player = q_player.get(other_entity).ok().map(|_| other_entity);

            info!("Projectile hit {other_entity:?}");
            commands.trigger(ProjectileHit {
                entity: projectile_entity,
                hit_entity: other_entity,
                hit_player,
            });
        }
    }
}
