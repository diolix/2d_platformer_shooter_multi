use avian2d::prelude::*;
use bevy::prelude::*;

use crate::game::{
    explosion::ExplosionPlugin,
    gravity::{GravityPlugin, Orbit},
    player::{PlayerPlugin, SpawnPlayer},
    projectile::ProjectilePlugin,
    weapon::{SpawnWeaponPickup, WeaponPlugin},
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
        .insert_resource(RespawnPoint(PLAYER_POS))
        // `PostStartup` : la caméra (créée dans `Startup`) doit exister, sinon le
        // `Single<Entity, With<Camera>>` de `setup_level` invalide le système et
        // le niveau n'est jamais monté.
        .add_systems(PostStartup, setup_level)
        .add_observer(on_spawn_planet);
    }
}

/// Point de réapparition du joueur unique (solo).
#[derive(Debug, Resource)]
pub struct RespawnPoint(pub Vec2);

// Groupes de collision. Ce sont de simples bitmasks : `CollisionLayers::from_bits`
/// les traduit directement, exactement comme l'ancien `InteractionGroups::new`.
pub const PLAYER_COLLISION_GROUP: u32 = 1 << 0;
pub const WEAPON_PICKUP_COLLISION_GROUP: u32 = 1 << 1;
pub const TERRAIN_COLLISION_GROUP: u32 = 1 << 2;
pub const PROJECTILE_COLLISION_GROUP: u32 = 1 << 3;

const PLAYER_POS: Vec2 = Vec2::new(-600., 0.);

#[derive(Component)]
pub struct BackgroundImage;

fn setup_level(
    mut commands: Commands,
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

    // Un seul joueur : il n'y a plus de roster de clients à parcourir.
    commands.trigger(SpawnPlayer {
        translation: PLAYER_POS,
    });

    commands.trigger(SpawnPlanet {
        planet_name: "planet1".to_string(),
        planet_radius: 1.,
        gravity_field_radius: 10000.,
        gravity_intensity: 9000.,
        pos: Vec2::new(0., 0.),
        distance_modifier: 0.,
        sprite_name: "planet00".to_string(),
    });

    commands.trigger(SpawnPlanet {
        planet_name: "planet2".to_string(),
        planet_radius: 0.6,
        gravity_field_radius: 10000.,
        gravity_intensity: 10000.,
        pos: Vec2::new(-1250., 0.),
        distance_modifier: 300.,
        sprite_name: "planet01".to_string(),
    });

    commands.trigger(SpawnPlanet {
        planet_name: "planet3".to_string(),
        planet_radius: 1.,
        gravity_field_radius: 10000.,
        gravity_intensity: 9000.,
        pos: Vec2::new(-2500., 500.),
        distance_modifier: 0.,
        sprite_name: "planet02".to_string(),
    });

    //spawn weapon pick up
    commands.trigger(SpawnWeaponPickup {
        pos: Vec2::new(0., 800.),
    });
    commands.trigger(SpawnWeaponPickup {
        pos: Vec2::new(-1250., 500.),
    });
    commands.trigger(SpawnWeaponPickup {
        pos: Vec2::new(-3200., 500.),
    });
}

#[derive(Debug, Event)]
struct SpawnPlanet {
    planet_name: String,
    planet_radius: f32,
    gravity_field_radius: f32,
    gravity_intensity: f32,
    pos: Vec2,
    distance_modifier: f32,
    sprite_name: String,
}

fn on_spawn_planet(
    event: On<SpawnPlanet>,
    mut commands: Commands,
    asset_server: Res<AssetServer>,
) {
    info!("spawn planet");
    commands.spawn((
        Name::new(event.planet_name.clone()),
        Transform {
            translation: vec3(event.pos.x, event.pos.y, 1.),
            scale: vec3(event.planet_radius, event.planet_radius, 1.),
            ..default()
        },
        Sprite::from_image(asset_server.load(format!("sprite/planets/{}.png", event.sprite_name))),
        Orbit {
            force_intensity: event.gravity_intensity,
            distance_modifier: event.distance_modifier,
            field_radius: event.gravity_field_radius,
        },
        RigidBody::Static,
        Collider::circle(512. * event.planet_radius),
        CollisionLayers::from_bits(
            TERRAIN_COLLISION_GROUP,
            PLAYER_COLLISION_GROUP | PROJECTILE_COLLISION_GROUP,
        ),
        Position(event.pos),
    ));
}
