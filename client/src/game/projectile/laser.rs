use bevy::prelude::*;
use bevy_svg::prelude::{Origin, Svg, Svg2d};
use nalgebra::Vector2;
use rapier2d::prelude::{ColliderBuilder, ColliderHandle, InteractionGroups, RigidBodyBuilder};

use crate::{
    SVG_SCALE, ValidInputSchedule,
    game::{
        PLAYER_COLLISION_GROUP, PROJECTILE_COLLISION_GROUP, TERRAIN_COLLISION_GROUP,
        player::{Player, PlayerTakeDamage},
        projectile::{Projectile, ProjectileHit},
    },
    physics::{PhysicPosition, PhysicsStates},
};

pub struct LaserPlugin;

const LASER_DAMAGE: f32 = 10.;
const LASER_RADIUS: f32 = 0.5;
const LASER_LIFETIME: u32 = 120;

impl Plugin for LaserPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LaserAsset>()
            .add_observer(spawn_laser)
            .add_systems(ValidInputSchedule, handle_laser_lifetime);
    }
}

#[derive(Debug, Resource)]
struct LaserAsset {
    visual: Handle<Svg>,
}

impl FromWorld for LaserAsset {
    fn from_world(world: &mut World) -> Self {
        let asset_server = world.resource_mut::<AssetServer>();
        let visual = asset_server.load("sprite/laser.svg");
        Self { visual }
    }
}

#[derive(Debug, Event)]
pub struct ShootLaser {
    pub translation: Vector2<f32>,
    pub lin_vel: Vector2<f32>,
    pub ignore: Vec<ColliderHandle>,
}

#[derive(Debug, Component, Deref, DerefMut)]
struct LaserLifeTime(u32);

fn spawn_laser(
    shoot_projectile: On<ShootLaser>,
    asset: Res<LaserAsset>,
    mut commands: Commands,
    mut physics: ResMut<PhysicsStates>,
) {
    let projectile_entity = commands
        .spawn((
            Svg2d(asset.visual.clone()),
            Origin::Center,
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
                scale: vec3(SVG_SCALE, SVG_SCALE, 1.),
                ..default()
            },
            Projectile {
                ignore_coll: shoot_projectile.ignore.clone(),
            },
            LaserLifeTime(LASER_LIFETIME),
            physics.register_rb(
                RigidBodyBuilder::dynamic()
                    .translation(shoot_projectile.translation)
                    .linvel(shoot_projectile.lin_vel)
                    .gravity_scale(0.)
                    .lock_rotations()
                    .build(),
                ColliderBuilder::ball(LASER_RADIUS)
                    .collision_groups(InteractionGroups::new(
                        PROJECTILE_COLLISION_GROUP,
                        PLAYER_COLLISION_GROUP | TERRAIN_COLLISION_GROUP,
                    ))
                    .build(),
            ),
        ))
        .id();

    commands.entity(projectile_entity).observe(on_hit);
}

fn on_hit(event: On<ProjectileHit>, mut commands: Commands, mut q_player: Query<&mut Player>) {
    commands.entity(event.entity).despawn();
    if let Some(client_id) = event.opt_player_hit {
        let player = q_player
            .iter_mut()
            .find(|player| player.id == client_id)
            .unwrap();
        commands.trigger(PlayerTakeDamage {
            client_id: player.id,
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
