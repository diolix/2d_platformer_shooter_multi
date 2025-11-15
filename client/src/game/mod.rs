use bevy::{color::palettes::css::SANDY_BROWN, prelude::*};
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
        .add_systems(OnExit(GlobalState::InMatch), despawn_level)
        .add_observer(on_spawn_planet);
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

fn setup_level(mut commands: Commands, q: Query<&PlayerClient>) {
    info!("setup level");
    let mut position = Vector2::new(-SPACE_BETWEEN_PLAYERS, PLAYER_Y_POS);
    for player_client in q.iter() {
        commands.trigger(SpawnPlayer {
            client_id: player_client.id,
            translation: position,
        });
        position.x += SPACE_BETWEEN_PLAYERS;
    }

    commands.trigger(SpawnPlanet {
        planet_radius: 15.,
        gravity_field_radius: 1000.,
        gravity_intensity: 18.,
        pos: Vector2::new(-100., 20.),
        distance_modifier: 0.,
    });

    commands.trigger(SpawnPlanet {
        planet_radius: 35.,
        gravity_field_radius: 1000.,
        gravity_intensity: 18.,
        pos: Vector2::new(-10., 0.),
        distance_modifier: -17.,
    });

    commands.trigger(SpawnPlanet {
        planet_radius: 15.,
        gravity_field_radius: 1000.,
        gravity_intensity: 18.,
        pos: Vector2::new(70., -25.),
        distance_modifier: 0.,
    });

    commands.trigger(SpawnPlanet {
        planet_radius: 35.,
        gravity_field_radius: 1000.,
        gravity_intensity: 18.,
        pos: Vector2::new(150., 0.),
        distance_modifier: -17.,
    });

    //spawn weapon pick up
    commands.trigger(SpawnWeaponPickup {
        pos: Vector2::new(-125., 5.),
    });
    commands.trigger(SpawnWeaponPickup {
        pos: Vector2::new(-10., 50.),
    });
    commands.trigger(SpawnWeaponPickup {
        pos: Vector2::new(150., 50.),
    });
}

#[derive(Debug, Event)]
struct SpawnPlanet {
    planet_radius: f32,
    gravity_field_radius: f32,
    gravity_intensity: f32,
    pos: Vector2<f32>,
    distance_modifier: f32,
}

fn on_spawn_planet(
    event: On<SpawnPlanet>,
    mut commands: Commands,
    mut physics: ResMut<PhysicsStates>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    let rbc = physics.register_rb(
        RigidBodyBuilder::fixed().translation(event.pos).build(),
        ColliderBuilder::ball(event.planet_radius)
            .collision_groups(InteractionGroups::new(
                TERRAIN_COLLISION_GROUP,
                PLAYER_COLLISION_GROUP,
            ))
            .build(),
    );
    commands.spawn((
        Transform::from_translation(vec3(event.pos.x, event.pos.y, 0.)),
        Mesh2d(meshes.add(Sphere::new(event.planet_radius))),
        MeshMaterial2d(materials.add(Color::from(SANDY_BROWN))),
        Orbit {
            force_intensity: event.gravity_intensity,
            distance_modifier: event.distance_modifier,
        },
        physics.register_sensor_with_parent(
            ColliderBuilder::ball(event.gravity_field_radius)
                .translation(Vector2::zeros())
                .collision_groups(InteractionGroups::new(
                    GRAVITY_FIELD_COLLISION_GROUP,
                    PLAYER_COLLISION_GROUP | PROJECTILE_COLLISION_GROUP,
                ))
                .build(),
            rbc.rb_handle,
        ),
        rbc,
    ));
}
