use avian2d::prelude::*;
use bevy::prelude::*;

use crate::{
    ValidInputSchedule,
    game::{
        PLAYER_COLLISION_GROUP, PROJECTILE_COLLISION_GROUP, TERRAIN_COLLISION_GROUP,
        player::{Player, PlayerTakeDamage},
        projectile::{Projectile, ProjectileHit},
    },
    physics::{PhysicPosition, PhysicsStepSet},
};

pub struct LaserPlugin;

const LASER_DAMAGE: f32 = 10.;
const LASER_RADIUS: f32 = 0.5;
const LASER_LIFETIME: u32 = 120;

impl Plugin for LaserPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LaserAsset>()
            .add_observer(spawn_laser)
            .add_systems(
                ValidInputSchedule,
                handle_laser_lifetime.after(PhysicsStepSet),
            );
    }
}

#[derive(Debug, Resource)]
struct LaserAsset {
    visual: Handle<Image>,
}

impl FromWorld for LaserAsset {
    fn from_world(world: &mut World) -> Self {
        let asset_server = world.resource_mut::<AssetServer>();
        let visual = asset_server.load("sprite/laser.png");
        Self { visual }
    }
}

#[derive(Debug, Event)]
pub struct ShootLaser {
    pub translation: Vec2,
    pub lin_vel: Vec2,
    pub ignore: Vec<Entity>,
}

#[derive(Debug, Component, Deref, DerefMut)]
struct LaserLifeTime(u32);

fn spawn_laser(
    shoot_projectile: On<ShootLaser>,
    asset: Res<LaserAsset>,
    mut commands: Commands,
) {
    let projectile_entity = commands
        .spawn((
            Sprite::from_image(asset.visual.clone()),
            PhysicPosition {
                visual_translation: shoot_projectile.translation,
                interpolation_factor: 70.,
                ..default()
            },
            Transform {
                translation: vec3(
                    shoot_projectile.translation.x,
                    shoot_projectile.translation.y,
                    2.,
                ),

                ..default()
            },
            Projectile {
                ignore_coll: shoot_projectile.ignore.clone(),
            },
            LaserLifeTime(LASER_LIFETIME),
            RigidBody::Dynamic,
            Collider::circle(LASER_RADIUS),
            CollisionLayers::from_bits(
                PROJECTILE_COLLISION_GROUP,
                PLAYER_COLLISION_GROUP | TERRAIN_COLLISION_GROUP,
            ),
            LockedAxes::ROTATION_LOCKED,
            // Le laser ignore la gravité des planètes (comme `gravity_scale(0.)`
            // chez rapier).
            GravityScale(0.),
            Position(shoot_projectile.translation),
            LinearVelocity(shoot_projectile.lin_vel),
            CollidingEntities::default(),
        ))
        .id();

    commands.entity(projectile_entity).observe(on_hit);
}

fn on_hit(event: On<ProjectileHit>, mut commands: Commands, mut q_player: Query<&mut Player>) {
    commands.entity(event.entity).despawn();
    if let Some(client_id) = &event.opt_player_hit {
        let player = q_player
            .iter_mut()
            .find(|player| player.id == *client_id)
            .unwrap();
        commands.trigger(PlayerTakeDamage {
            client_id: player.id.clone(),
            amount: LASER_DAMAGE,
        });
    }
}

fn handle_laser_lifetime(q: Query<(Entity, &mut LaserLifeTime)>, mut commands: Commands) {
    for (entity, mut laser_life_time) in q {
        **laser_life_time -= 1;

        if **laser_life_time <= 0 {
            commands.entity(entity).despawn();
        }
    }
}
