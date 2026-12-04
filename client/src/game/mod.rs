use avian2d::prelude::*;
use bevy::prelude::*;

use crate::game::{
    explosion::ExplosionPlugin,
    gravity::{GravityPlugin, Orbit},
    player::{PlayerPlugin, SpawnPlayer},
    projectile::ProjectilePlugin,
    visuals::{PLANET_BASE_RADIUS, PLANET_COLORS, Visuals},
    weapon::{SpawnWeaponPickup, WeaponPlugin},
};

mod explosion;
mod gravity;
pub mod player;
mod projectile;
pub mod visuals;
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
        .init_resource::<Visuals>()
        // `PostStartup` : la caméra est créée dans `Startup` et l'observateur
        // `on_player_spawn` (qui règle la cible qu'elle suit) a besoin qu'elle
        // existe. En montant le niveau ici, le joueur naît après la caméra.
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

fn setup_level(mut commands: Commands) {
    info!("setup level");

    // Le fond n'est plus une entité : la `Camera2d` porte une couleur de
    // nettoyage sombre (voir `camera.rs`).

    // Un seul joueur : il n'y a plus de roster de clients à parcourir.
    commands.trigger(SpawnPlayer {
        translation: PLAYER_POS,
    });

    // `gravity_intensity` est une force : elle est intégrée `F/m × dt`. Comme
    // `dt` a été divisé par 15 et que le déplacement par tick a été ×15, la force
    // doit être ×15 × 15 = ×225 par rapport aux anciennes valeurs (`9000` ->
    // `2025000`, `10000` -> `2250000`). Voir `game::player` pour le détail.
    commands.trigger(SpawnPlanet {
        planet_name: "planet1".to_string(),
        planet_radius: 1.,
        gravity_field_radius: 10000.,
        gravity_intensity: 2025000.,
        pos: Vec2::new(0., 0.),
        distance_modifier: 0.,
        color: PLANET_COLORS[0],
    });

    commands.trigger(SpawnPlanet {
        planet_name: "planet2".to_string(),
        planet_radius: 0.6,
        gravity_field_radius: 10000.,
        gravity_intensity: 2250000.,
        pos: Vec2::new(-1250., 0.),
        distance_modifier: 300.,
        color: PLANET_COLORS[1],
    });

    commands.trigger(SpawnPlanet {
        planet_name: "planet3".to_string(),
        planet_radius: 1.,
        gravity_field_radius: 10000.,
        gravity_intensity: 2025000.,
        pos: Vec2::new(-2500., 500.),
        distance_modifier: 0.,
        color: PLANET_COLORS[2],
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
    color: Color,
}

fn on_spawn_planet(
    event: On<SpawnPlanet>,
    mut commands: Commands,
    visuals: Res<Visuals>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    info!("spawn planet");
    commands.spawn((
        Name::new(event.planet_name.clone()),
        Transform {
            translation: vec3(event.pos.x, event.pos.y, 1.),
            scale: vec3(event.planet_radius, event.planet_radius, 1.),
            ..default()
        },
        Mesh2d(visuals.planet_mesh.clone()),
        MeshMaterial2d(materials.add(ColorMaterial::from(event.color))),
        Orbit {
            force_intensity: event.gravity_intensity,
            distance_modifier: event.distance_modifier,
            field_radius: event.gravity_field_radius,
        },
        RigidBody::Static,
        Collider::circle(PLANET_BASE_RADIUS * event.planet_radius),
        CollisionLayers::from_bits(
            TERRAIN_COLLISION_GROUP,
            PLAYER_COLLISION_GROUP | PROJECTILE_COLLISION_GROUP,
        ),
        Position(event.pos),
    ));
}
