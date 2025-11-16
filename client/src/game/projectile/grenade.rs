use bevy::prelude::*;
use bevy_svg::prelude::{Origin, Svg, Svg2d};
use nalgebra::Vector2;
use rapier2d::prelude::{ColliderBuilder, ColliderHandle, InteractionGroups, RigidBodyBuilder};

use crate::{
    SVG_SCALE,
    game::{
        GRAVITY_FIELD_COLLISION_GROUP, PLAYER_COLLISION_GROUP, PROJECTILE_COLLISION_GROUP,
        TERRAIN_COLLISION_GROUP,
        explosion::SpawnExplosion,
        gravity::{Orbit, Orbiter},
        projectile::{Projectile, ProjectileHit},
    },
    physics::{PhysicPosition, PhysicsStates},
};

const PROJECTILE_RADIUS: f32 = 0.5;
const EXPLOSION_RADIUS: f32 = 8.;
const EXPLOSION_EJECTION_INTENSITY: f32 = 100.;

pub struct GrenadePlugin;

impl Plugin for GrenadePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GrenadeAsset>()
            .add_observer(spawn_grenade);
    }
}

#[derive(Debug, Resource)]
struct GrenadeAsset {
    visual: Handle<Svg>,
}

impl FromWorld for GrenadeAsset {
    fn from_world(world: &mut World) -> Self {
        let asset_server = world.resource_mut::<AssetServer>();
        let visual = asset_server.load("sprite/bullet.svg");
        Self { visual }
    }
}

#[derive(Debug, Event)]
pub struct ShootGrenade {
    pub translation: Vector2<f32>,
    pub lin_vel: Vector2<f32>,
    pub ignore: Vec<ColliderHandle>,
}

fn spawn_grenade(
    shoot_projectile: On<ShootGrenade>,
    asset: Res<GrenadeAsset>,
    mut commands: Commands,
    mut physics: ResMut<PhysicsStates>,
) {
    let entity = commands
        .spawn((
            Svg2d(asset.visual.clone()),
            Origin::TopLeft,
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
                scale: vec3(SVG_SCALE, SVG_SCALE, 1.),
                ..default()
            },
            Projectile {
                ignore_coll: shoot_projectile.ignore.clone(),
            },
            physics.register_rb(
                RigidBodyBuilder::dynamic()
                    .translation(shoot_projectile.translation)
                    .linvel(shoot_projectile.lin_vel)
                    .lock_rotations()
                    .build(),
                ColliderBuilder::ball(PROJECTILE_RADIUS)
                    .collision_groups(InteractionGroups::new(
                        PROJECTILE_COLLISION_GROUP,
                        PLAYER_COLLISION_GROUP
                            | TERRAIN_COLLISION_GROUP
                            | GRAVITY_FIELD_COLLISION_GROUP,
                    ))
                    .build(),
            ),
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
