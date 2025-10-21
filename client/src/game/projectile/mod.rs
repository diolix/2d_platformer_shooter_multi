use bevy::prelude::*;
use nalgebra::Vector2;
use rapier2d::prelude::ColliderHandle;

use crate::{
    ValidInputSchedule,
    audio::{PlaySound, Sounds},
    game::{Player, projectile::bullet::BulletPlugin},
    physics::{PhysicsStates, RigidBodyComp},
};

mod bullet;

pub struct ProjectilePlugin;

impl Plugin for ProjectilePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(BulletPlugin)
            .add_systems(ValidInputSchedule, projectile_contact);
    }
}

#[derive(Debug, Component)]
struct Projectile {
    ignore_coll: Vec<ColliderHandle>,
    damage: u8,
}

#[derive(Debug, Event)]
pub struct ShootProjectile {
    pub translation: Vector2<f32>,
    pub lin_vel: Vector2<f32>,
    pub ignore: Vec<ColliderHandle>,
}

fn projectile_contact(
    q_projectile: Query<(Entity, &RigidBodyComp, &Projectile), Without<Player>>,
    mut q_player: Query<(&RigidBodyComp, &mut Player)>,
    physics_state: ResMut<PhysicsStates>,
    mut commands: Commands,
) {
    {
        let narrow_phase = &physics_state.narrow_phase;

        for (projectile_entity, projectile_rbc, projectile) in q_projectile {
            let projectile_coll = projectile_rbc.coll_handle;
            let contact_pairs = narrow_phase.contact_pairs_with(projectile_coll);

            for contact_pair in contact_pairs {
                if projectile.ignore_coll.contains(&contact_pair.collider1)
                    || projectile.ignore_coll.contains(&contact_pair.collider2)
                {
                    continue;
                }

                commands.entity(projectile_entity).despawn();

                let opt_player = q_player.iter_mut().find(|(player_rbc, _)| {
                    contact_pair.collider1 == player_rbc.coll_handle
                        || contact_pair.collider2 == player_rbc.coll_handle
                });

                if let Some((_, mut player)) = opt_player {
                    player.hp -= projectile.damage as f32;
                    commands.trigger(PlaySound(Sounds::PlayerHit));
                }
            }
        }
    }
}
