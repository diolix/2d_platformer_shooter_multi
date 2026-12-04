use avian2d::prelude::*;
use bevy::prelude::*;
use shared::ClientId;

use crate::{
    ValidInputSchedule,
    game::{
        Player,
        projectile::{grenade::GrenadePlugin, laser::LaserPlugin},
    },
    physics::PhysicsStepSet,
};

pub mod grenade;
pub mod laser;

pub struct ProjectilePlugin;

impl Plugin for ProjectilePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((GrenadePlugin, LaserPlugin))
            .add_systems(ValidInputSchedule, projectile_contact.after(PhysicsStepSet));
    }
}

#[derive(Debug, Component)]
struct Projectile {
    /// Entités (le tireur) avec lesquelles ce projectile ne doit pas interagir.
    ignore_coll: Vec<Entity>,
}

#[derive(Debug, EntityEvent)]
pub struct ProjectileHit {
    pub entity: Entity,
    pub hit_collider: Entity,
    pub opt_player_hit: Option<ClientId>,
}

/// Déclenche `ProjectileHit` quand un projectile touche quelque chose.
///
/// `CollidingEntities` est le composant qu'Avian maintient avec les entités
/// actuellement en contact : l'équivalent direct des `contact_pairs_with(..)
/// .has_any_active_contact()` de rapier.
fn projectile_contact(
    q_projectile: Query<(Entity, &CollidingEntities, &Projectile), Without<Player>>,
    q_player: Query<&Player>,
    mut commands: Commands,
) {
    for (projectile_entity, colliding, projectile) in q_projectile {
        for other_collider in colliding.0.iter().copied() {
            if projectile.ignore_coll.contains(&other_collider) {
                info!("ignore projectlie contact");
                continue;
            }

            let opt_player = q_player
                .get(other_collider)
                .ok()
                .map(|player| player.id.clone());

            info!("Projectile hit {other_collider:?}");
            commands.trigger(ProjectileHit {
                entity: projectile_entity,
                hit_collider: other_collider,
                opt_player_hit: opt_player,
            });
        }
    }
}
