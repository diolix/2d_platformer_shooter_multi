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

const PLAYER_POS: [Vector2<f32>; 4] = [
    Vector2::new(-600., 0.),
    Vector2::new(600., 0.),
    Vector2::new(120., 30.),
    Vector2::new(30., 0.),
];

#[derive(Component)]
pub struct BackgroundImage;

fn despawn_level(
    mut commands: Commands,
    mut physics_state: ResMut<PhysicsStates>,
    q_rb: Query<(Entity, &RigidBodyComp)>,
    q_sensor: Query<(Entity, &SensorComp), Without<RigidBodyComp>>,
    q_weapon: Query<Entity, With<WeaponVisual>>,
    q_background: Query<Entity, With<BackgroundImage>>,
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

    for entity in q_background {
        commands.entity(entity).despawn();
    }
}

fn setup_level(
    mut commands: Commands,
    q_player: Query<&PlayerClient>,
    q_cam: Single<Entity, With<Camera>>,
    asset_server: Res<AssetServer>,
) {
    info!("setup level");

    //spawn background
    commands.spawn((
        Transform {
            translation: vec3(0., 0., -2.),
            scale: vec3(1., 1., 1.),
            ..default()
        },
        BackgroundImage,
        Sprite::from_image(asset_server.load("sprite/background.png")),
        ChildOf(q_cam.into_inner()),
    ));
    {
        //     let background: Handle<Image> = asset_server.load("sprite/background.png");
        //     commands.spawn((
        //         Transform {
        //             translation: vec3(0., 0., -2.),
        //             scale: vec3(0.1, 0.1, 1.),
        //             ..default()
        //         },
        //         BackgroundImage,
        //         Sprite::from_image(background.clone()),
        //     ));

        //     commands.spawn((
        //         Transform {
        //             translation: vec3(300., 0., -2.),
        //             scale: vec3(0.1, 0.1, 1.),
        //             ..default()
        //         },
        //         BackgroundImage,
        //         Sprite::from_image(background.clone()),
        //     ));

        //     commands.spawn((
        //         Transform {
        //             translation: vec3(-300., 0., -2.),
        //             scale: vec3(0.1, 0.1, 1.),
        //             ..default()
        //         },
        //         BackgroundImage,
        //         Sprite::from_image(background.clone()),
        //     ));

        //     commands.spawn((
        //         Transform {
        //             translation: vec3(0., 300., -2.),
        //             scale: vec3(0.1, 0.1, 1.),
        //             ..default()
        //         },
        //         BackgroundImage,
        //         Sprite::from_image(background.clone()),
        //     ));

        //     commands.spawn((
        //         Transform {
        //             translation: vec3(0., -300., -2.),
        //             scale: vec3(0.1, 0.1, 1.),
        //             ..default()
        //         },
        //         BackgroundImage,
        //         Sprite::from_image(background.clone()),
        //     ));

        //     commands.spawn((
        //         Transform {
        //             translation: vec3(300., 300., -2.),
        //             scale: vec3(0.1, 0.1, 1.),
        //             ..default()
        //         },
        //         BackgroundImage,
        //         Sprite::from_image(background.clone()),
        //     ));

        //     commands.spawn((
        //         Transform {
        //             translation: vec3(-300., -300., -2.),
        //             scale: vec3(0.1, 0.1, 1.),
        //             ..default()
        //         },
        //         BackgroundImage,
        //         Sprite::from_image(background.clone()),
        //     ));

        //     commands.spawn((
        //         Transform {
        //             translation: vec3(300., -300., -2.),
        //             scale: vec3(0.1, 0.1, 1.),
        //             ..default()
        //         },
        //         BackgroundImage,
        //         Sprite::from_image(background.clone()),
        //     ));

        //     commands.spawn((
        //         Transform {
        //             translation: vec3(-300., 300., -2.),
        //             scale: vec3(0.1, 0.1, 1.),
        //             ..default()
        //         },
        //         BackgroundImage,
        //         Sprite::from_image(background.clone()),
        //     ));
    }

    for (index, player_client) in q_player.iter().enumerate() {
        commands.trigger(SpawnPlayer {
            client_id: player_client.id,
            translation: PLAYER_POS[index],
        });
    }
    // !!!!!!!!!!!!!!!!!!!
    commands.trigger(SpawnPlanet {
        planet_radius: 1.,
        gravity_field_radius: 10000.,
        gravity_intensity: 10000.,
        pos: Vector2::new(0., 0.),
        distance_modifier: 0.,
        sprite_name: "planet00".to_string(),
    });

    // commands.trigger(SpawnPlanet {
    //     planet_radius: 35.,
    //     gravity_field_radius: 1000.,
    //     gravity_intensity: 18.,
    //     pos: Vector2::new(-10., 0.),
    //     distance_modifier: -17.,
    //     sprite_name: "planet01".to_string(),
    // });

    // commands.trigger(SpawnPlanet {
    //     planet_radius: 15.,
    //     gravity_field_radius: 1000.,
    //     gravity_intensity: 18.,
    //     pos: Vector2::new(70., -25.),
    //     distance_modifier: 0.,
    //     sprite_name: "planet02".to_string(),
    // });

    // commands.trigger(SpawnPlanet {
    //     planet_radius: 35.,
    //     gravity_field_radius: 1000.,
    //     gravity_intensity: 18.,
    //     pos: Vector2::new(150., 0.),
    //     distance_modifier: -17.,
    //     sprite_name: "planet04".to_string(),
    // });

    //spawn weapon pick up
    commands.trigger(SpawnWeaponPickup {
        pos: Vector2::new(-600., 100.),
    });
    // commands.trigger(SpawnWeaponPickup {
    //     pos: Vector2::new(-10., 50.),
    // });
    // commands.trigger(SpawnWeaponPickup {
    //     pos: Vector2::new(150., 50.),
    // });
}

#[derive(Debug, Event)]
struct SpawnPlanet {
    planet_radius: f32,
    gravity_field_radius: f32,
    gravity_intensity: f32,
    pos: Vector2<f32>,
    distance_modifier: f32,
    sprite_name: String,
}

fn on_spawn_planet(
    event: On<SpawnPlanet>,
    mut commands: Commands,
    mut physics: ResMut<PhysicsStates>,
    asset_server: Res<AssetServer>,
) {
    info!("spawn planet");
    let rbc = physics.register_rb(
        RigidBodyBuilder::fixed().translation(event.pos).build(),
        ColliderBuilder::ball(512. * event.planet_radius)
            .collision_groups(InteractionGroups::new(
                TERRAIN_COLLISION_GROUP,
                PLAYER_COLLISION_GROUP | PROJECTILE_COLLISION_GROUP,
            ))
            .build(),
    );

    commands.spawn((
        Transform {
            translation: vec3(event.pos.x, event.pos.y, 1.),
            scale: vec3(event.planet_radius, event.planet_radius, 1.),
            ..default()
        },
        Sprite::from_image(asset_server.load(format!("sprite/planets/{}.png", event.sprite_name))),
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
