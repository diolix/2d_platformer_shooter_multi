use bevy::prelude::*;
use nalgebra::Vector2;
use rapier2d::prelude::{ColliderBuilder, Group, InteractionGroups, RigidBodyBuilder};

use crate::{
    GlobalState, PlayerClient,
    game::{
        explosion::ExplosionPlugin,
        gravity::{GravityPlugin, Orbit},
        player::{Player, PlayerPlugin, SpawnPlayer},
        projectile::ProjectilePlugin,
        weapon::{SpawnWeaponPickup, WeaponPlugin, WeaponVisual},
    },
    physics::{PhysicsStates, RigidBodyComp, SensorComp},
};

mod explosion;
mod gravity;
pub mod player;
mod projectile;
mod weapon;

pub struct GamePlugin;

impl Plugin for GamePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            GravityPlugin,
            WeaponPlugin,
            ExplosionPlugin,
            ProjectilePlugin,
            PlayerPlugin,
        ))
        .add_systems(OnEnter(GlobalState::InMatch), setup_level)
        .add_systems(OnEnter(GlobalState::InLocalTesting), setup_level)
        .add_systems(OnExit(GlobalState::InMatch), despawn_level);
    }
}

pub const PLAYER_COLLISION_GROUP: Group = Group::GROUP_1;
pub const WEAPON_PICKUP_COLLISION_GROUP: Group = Group::GROUP_2;
pub const TERRAIN_COLLISION_GROUP: Group = Group::GROUP_3;
pub const PROJECTILE_COLLISION_GROUP: Group = Group::GROUP_4;
pub const GRAVITY_FIELD_COLLISION_GROUP: Group = Group::GROUP_5;

pub const GRAVITY: Vector2<f32> = Vector2::new(0., 0.);

const SPACE_BETWEEN_PLAYERS: f32 = 30.;
const PLAYER_Y_POS: f32 = 0.;

//Main Floor
const FLOOR_POS: Vector2<f32> = Vector2::new(0., 0.);
const FLOOR_HEIGHT: f32 = 2.;
const FLOOR_WIDTH: f32 = 85.;

//Small Platform
const PLATFORM_SPACING: f32 = 22.;
const PLATFORM_WIDTH: f32 = 18.;
const PLATFORM_HEIGHT: f32 = 2.;
const PLATFORM_Y_POS: f32 = -8.;

fn despawn_level(
    mut commands: Commands,
    mut physics_state: ResMut<PhysicsStates>,
    q_rb: Query<(Entity, &RigidBodyComp)>,
    q_sensor: Query<(Entity, &SensorComp), Without<RigidBodyComp>>,
    q_weapon: Query<Entity, With<WeaponVisual>>,
) {
    for (entity, rbc) in q_rb {
        commands.entity(entity).despawn();
        physics_state.remove_rb(rbc.rb_handle);
    }

    for (entity, sensor) in q_sensor {
        commands.entity(entity).despawn();
        physics_state.remove_sensor(sensor.coll_handle);
    }

    for entity in q_weapon {
        commands.entity(entity).despawn();
    }
}

fn setup_level(
    mut commands: Commands,
    mut physics_state: ResMut<PhysicsStates>,
    q: Query<&PlayerClient>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    info!("setup level");
    let mut position = Vector2::new(-SPACE_BETWEEN_PLAYERS, PLAYER_Y_POS);
    for player_client in q.iter() {
        commands.trigger(SpawnPlayer {
            client_id: player_client.id,
            translation: position,
        });
        position.x += SPACE_BETWEEN_PLAYERS;
    }

    let mat = materials.add(Color::WHITE);

    //spawn planet
    commands.spawn((
        Transform::from_translation(vec3(FLOOR_POS.x, FLOOR_POS.y, 0.)),
        Mesh2d(meshes.add(Sphere::new(10.))),
        MeshMaterial2d(mat.clone()),
        Orbit::Sphere(18.),
        physics_state.register_sensor(
            ColliderBuilder::ball(200.)
                .translation(Vector2::zeros())
                .build(),
        ),
        physics_state.register_rb(
            RigidBodyBuilder::fixed().translation(FLOOR_POS).build(),
            ColliderBuilder::ball(10.)
                .collision_groups(InteractionGroups::new(
                    TERRAIN_COLLISION_GROUP,
                    PLAYER_COLLISION_GROUP,
                ))
                .build(),
        ),
    ));

    // let platform_mesh = meshes.add(Rectangle::new(PLATFORM_WIDTH, PLATFORM_HEIGHT));

    // commands.spawn((
    //     Transform::from_translation(vec3(-PLATFORM_SPACING, PLATFORM_Y_POS, 0.)),
    //     Mesh2d(platform_mesh.clone()),
    //     MeshMaterial2d(mat.clone()),
    //     physics_state.register_rb(
    //         RigidBodyBuilder::fixed()
    //             .translation(Vector2::new(-PLATFORM_SPACING, PLATFORM_Y_POS))
    //             .build(),
    //         ColliderBuilder::cuboid(PLATFORM_WIDTH / 2., PLATFORM_HEIGHT / 2.)
    //             .collision_groups(InteractionGroups::new(
    //                 TERRAIN_COLLISION_GROUP,
    //                 PLAYER_COLLISION_GROUP,
    //             ))
    //             .build(),
    //     ),
    // ));

    // commands.spawn((
    //     Transform::from_translation(vec3(PLATFORM_SPACING, PLATFORM_Y_POS, 0.)),
    //     Mesh2d(platform_mesh.clone()),
    //     MeshMaterial2d(mat.clone()),
    //     physics_state.register_rb(
    //         RigidBodyBuilder::fixed()
    //             .translation(Vector2::new(PLATFORM_SPACING, PLATFORM_Y_POS))
    //             .build(),
    //         ColliderBuilder::cuboid(PLATFORM_WIDTH / 2., PLATFORM_HEIGHT / 2.)
    //             .collision_groups(InteractionGroups::new(
    //                 TERRAIN_COLLISION_GROUP,
    //                 PLAYER_COLLISION_GROUP,
    //             ))
    //             .build(),
    //     ),
    // ));

    //spawn weapon pick up
    commands.trigger(SpawnWeaponPickup {
        pos: Vector2::new(0., -17.),
    });
    commands.trigger(SpawnWeaponPickup {
        pos: Vector2::new(-PLATFORM_SPACING, PLATFORM_Y_POS + 3.),
    });
    commands.trigger(SpawnWeaponPickup {
        pos: Vector2::new(PLATFORM_SPACING, PLATFORM_Y_POS + 3.),
    });
}
