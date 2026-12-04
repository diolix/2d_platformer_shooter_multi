use avian2d::prelude::*;
use bevy::prelude::*;

use crate::{
    game::{
        PLAYER_COLLISION_GROUP, PROJECTILE_COLLISION_GROUP, TERRAIN_COLLISION_GROUP,
        explosion::SpawnExplosion,
        gravity::Orbiter,
        projectile::{Projectile, ProjectileHit},
    },
    physics::PhysicPosition,
};

const PROJECTILE_RADIUS: f32 = 10.;
const EXPLOSION_RADIUS: f32 = 200.;
const EXPLOSION_EJECTION_INTENSITY: f32 = 100000.;

pub struct GrenadePlugin;

impl Plugin for GrenadePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GrenadeAsset>()
            .add_observer(spawn_grenade);
    }
}

#[derive(Debug, Resource)]
struct GrenadeAsset {
    visual: Handle<Image>,
}

impl FromWorld for GrenadeAsset {
    fn from_world(world: &mut World) -> Self {
        let asset_server = world.resource_mut::<AssetServer>();
        let visual = asset_server.load("sprite/bullet.png");
        Self { visual }
    }
}

#[derive(Debug, Event)]
pub struct ShootGrenade {
    pub translation: Vec2,
    pub lin_vel: Vec2,
    pub ignore: Vec<Entity>,
}

fn spawn_grenade(
    shoot_projectile: On<ShootGrenade>,
    assets: Res<GrenadeAsset>,
    mut commands: Commands,
) {
    let entity = commands
        .spawn((
            Sprite::from_image(assets.visual.clone()),
            PhysicPosition {
                visual_translation: shoot_projectile.translation,
                interpolation_factor: 70.,
                ..default()
            },
            Orbiter::new(0.),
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
            RigidBody::Dynamic,
            Collider::circle(PROJECTILE_RADIUS),
            CollisionLayers::from_bits(
                PROJECTILE_COLLISION_GROUP,
                PLAYER_COLLISION_GROUP | TERRAIN_COLLISION_GROUP,
            ),
            LockedAxes::ROTATION_LOCKED,
            Position(shoot_projectile.translation),
            LinearVelocity(shoot_projectile.lin_vel),
            CollidingEntities::default(),
        ))
        .id();

    commands.entity(entity).observe(on_hit);
}

fn on_hit(
    event: On<ProjectileHit>,
    mut commands: Commands,
    q: Query<&PhysicPosition, With<Projectile>>,
) {
    let position = q.get(event.entity).unwrap().visual_translation;
    commands.entity(event.entity).despawn();
    commands.trigger(SpawnExplosion {
        position,
        ejection_intensity: EXPLOSION_EJECTION_INTENSITY,
        radius: EXPLOSION_RADIUS,
    });
}
