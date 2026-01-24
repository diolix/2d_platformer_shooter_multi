use bevy::prelude::*;
use rapier2d::prelude::ColliderHandle;
use shared::ClientId;

use crate::{
    ValidInputSchedule,
    game::{
        Player,
        projectile::{grenade::GrenadePlugin, laser::LaserPlugin},
    },
    physics::{PhysicsStates, RigidBodyComp},
};

pub mod grenade;
pub mod laser;

pub struct ProjectilePlugin;

impl Plugin for ProjectilePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((GrenadePlugin, LaserPlugin))
            .add_systems(ValidInputSchedule, projectile_contact);
    }
}

#[derive(Debug, Component)]
struct Projectile {
    ignore_coll: Vec<ColliderHandle>,
}

#[derive(Debug, EntityEvent)]
pub struct ProjectileHit {
    pub entity: Entity,
    pub hit_collider: ColliderHandle,
    pub opt_player_hit: Option<ClientId>,
}

fn projectile_contact(
    q_projectile: Query<(Entity, &RigidBodyComp, &Projectile), Without<Player>>,
    q_player: Query<(&RigidBodyComp, &Player)>,
    physics_state: ResMut<PhysicsStates>,
    mut commands: Commands,
) {
    {
        let narrow_phase = &physics_state.narrow_phase;

        for (projectile_entity, projectile_rbc, projectile) in q_projectile {
            let projectile_coll = projectile_rbc.coll_handle;
            let contact_pairs = narrow_phase
                .contact_pairs_with(projectile_coll)
                .filter(|pair| pair.has_any_active_contact);

            for contact_pair in contact_pairs {
                if projectile.ignore_coll.contains(&contact_pair.collider1)
                    || projectile.ignore_coll.contains(&contact_pair.collider2)
                {
                    info!("ignore projectlie contact");
                    continue;
                }

                let opt_player = q_player
                    .iter()
                    .find(|(player_rbc, _)| {
                        contact_pair.collider1 == player_rbc.coll_handle
                            || contact_pair.collider2 == player_rbc.coll_handle
                    })
                    .map(|(_, player)| player.id.clone());

                let other_collider = if contact_pair.collider1 != projectile_rbc.coll_handle {
                    contact_pair.collider1.clone()
                } else {
                    contact_pair.collider2.clone()
                };
                info!("Projectile hit {other_collider:?}");
                commands.trigger(ProjectileHit {
                    entity: projectile_entity,
                    hit_collider: other_collider,
                    opt_player_hit: opt_player,
                });
            }
        }
    }
}
