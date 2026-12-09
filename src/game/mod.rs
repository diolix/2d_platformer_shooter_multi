use avian2d::prelude::*;
use bevy::prelude::*;

use crate::game::{
    asteroid::{AsteroidField, AsteroidPlugin},
    explosion::ExplosionPlugin,
    gravity::{GravityPlugin, Orbit},
    map::MapPlugin,
    mining_vfx::MiningVfxPlugin,
    oxygen::OxygenPlugin,
    planet::PlanetPlugin,
    player::{PLAYER_RADIUS, PlayerPlugin, SpawnPlayer},
    projectile::ProjectilePlugin,
    ship::{SHIP_DOCK, ShipPlugin},
    ui::UpgradeUiPlugin,
    upgrade::UpgradePlugin,
    visuals::{PLANET_BASE_RADIUS, Visuals},
    weapon::WeaponPlugin,
};
use crate::ui::UiPlugin;

mod asteroid;
mod explosion;
mod gravity;
pub mod map;
mod mining_vfx;
mod oxygen;
pub mod planet;
pub mod player;
mod projectile;
pub mod ship;
pub mod ui;
pub mod upgrade;
pub mod visuals;
mod weapon;

// Re-export du plan de spawn : `main` (feature `bench`) remplace le plan par
// défaut par un total tiré de `--asteroids`.
pub use asteroid::AsteroidSpawnPlan;

pub struct GamePlugin;

impl Plugin for GamePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            GravityPlugin,
            WeaponPlugin,
            ExplosionPlugin,
            MiningVfxPlugin,
            ProjectilePlugin,
            // Le sol de la planète (fragment `assets/shaders/planet.wesl`) :
            // doit passer **avant** `Visuals`, qui lit `Assets<PlanetMaterial>`.
            PlanetPlugin,
            PlayerPlugin,
            AsteroidPlugin,
            MapPlugin,
            UpgradePlugin,
            UpgradeUiPlugin,
            // La scène « vaisseau » et son téléport, puis l'oxygène qui borne
            // un séjour sur la planète.
            ShipPlugin,
            OxygenPlugin,
            // Le widget bouton de la librairie UI, utilisé par le menu
            // d'améliorations (voir `docs/plan-boutons.md`).
            UiPlugin,
        ))
        .init_resource::<Visuals>()
        // Plan de spawn par défaut (la ceinture **de base**, `ASTEROID_BASE_COUNT`) :
        // la piste « Densite » l'écrit au runtime, et la feature `bench` l'écrase
        // après l'ajout des plugins, pour ne pas toucher au niveau livré.
        .init_resource::<AsteroidSpawnPlan>()
        // `PostStartup` : la caméra est créée dans `Startup` et l'observateur
        // `on_player_spawn` (qui règle la cible qu'elle suit) a besoin qu'elle
        // existe. En montant le niveau ici, le joueur naît après la caméra.
        .add_systems(PostStartup, setup_level)
        .add_observer(on_spawn_planet);
    }
}

// Groupes de collision. Ce sont de simples bitmasks : `CollisionLayers::from_bits`
/// les traduit directement, exactement comme l'ancien `InteractionGroups::new`.
pub const PLAYER_COLLISION_GROUP: u32 = 1 << 0;
pub const TERRAIN_COLLISION_GROUP: u32 = 1 << 2;
pub const PROJECTILE_COLLISION_GROUP: u32 = 1 << 3;

/// Couches de collision d'un **solide** du décor : la planète, et les
/// astéroïdes qui se comportent comme elle.
///
/// `TERRAIN` figure des deux côtés, appartenance **et** filtre, et c'est ce qui
/// fait que deux solides se percutent : Avian ne teste une paire que si les deux
/// corps se voient mutuellement. Avant ce lot, le filtre ne contenait ni
/// `TERRAIN` ni rien qui aille dans ce sens, donc planète et rochers se
/// traversaient mutuellement.
pub(crate) fn terrain_layers() -> CollisionLayers {
    CollisionLayers::from_bits(
        TERRAIN_COLLISION_GROUP,
        TERRAIN_COLLISION_GROUP | PLAYER_COLLISION_GROUP | PROJECTILE_COLLISION_GROUP,
    )
}

/// Centre de la planète unique du niveau.
const PLANET_CENTER: Vec2 = Vec2::new(0., 0.);

/// Facteur appliqué à `PLANET_BASE_RADIUS` : la planète unique est « grande ».
const PLANET_SCALE: f32 = 10.;

/// Rayon effectif de la planète (visuel et collider).
///
/// `on_spawn_planet` crée `Collider::circle(PLANET_BASE_RADIUS)` et un mesh de
/// rayon `PLANET_BASE_RADIUS` ; Avian applique le `Transform.scale`
/// (`PLANET_SCALE`) au collider, comme le mesh, donc les deux valent
/// `PLANET_BASE_RADIUS * PLANET_SCALE`.
pub(crate) const PLANET_RADIUS: f32 = PLANET_BASE_RADIUS * PLANET_SCALE;

/// Dégagement entre la surface de la planète et le joueur au spawn.
const PLAYER_SPAWN_MARGIN: f32 = 40.;

/// Point d'atterrissage du joueur sur la **planète** (le vaisseau a le sien,
/// [`SHIP_DOCK`]).
///
/// Le joueur y arrive par le téléport `T` (`game::ship`) ; le jeu démarre, lui,
/// amarré au vaisseau. Dérivé du rayon : un point fixe (l'ancien `(-600, 0)`)
/// tomberait dans le collider d'une planète de rayon `5120`.
pub(crate) const PLAYER_SPAWN: Vec2 = Vec2::new(
    PLANET_CENTER.x,
    PLANET_CENTER.y + PLANET_RADIUS + PLAYER_RADIUS + PLAYER_SPAWN_MARGIN,
);

fn setup_level(mut commands: Commands, asteroid_plan: Res<AsteroidSpawnPlan>) {
    info!("setup level");

    // Le fond n'est plus une entité : la `Camera2d` porte une couleur de
    // nettoyage sombre (voir `camera.rs`).

    // Un seul joueur : il démarre **amarré au vaisseau** (`game::ship`), d'où il
    // se téléporte vers la planète avec `T`.
    commands.trigger(SpawnPlayer {
        translation: SHIP_DOCK,
    });

    // Niveau unique : une seule grande planète. Il n'y a qu'un flux de gravité,
    // donc `distance_modifier` reste nul (il servait à départager des planètes
    // proches).
    //
    // `gravity_intensity` est une force : elle est intégrée `F/m × dt`. Comme
    // `dt` a été divisé par 15 et que le déplacement par tick a été ×15, la force
    // doit être ×15 × 15 = ×225 par rapport aux anciennes valeurs (`9000` ->
    // `2025000`, `10000` -> `2250000`). Voir `game::player` pour le détail.
    commands.trigger(SpawnPlanet {
        planet_name: "big planet".to_string(),
        planet_radius: PLANET_SCALE,
        gravity_field_radius: 10000.,
        gravity_intensity: 2025000.,
        pos: PLANET_CENTER,
        distance_modifier: 0.,
    });

    // Astéroïdes destructibles autour de la planète (game::asteroid). Le champ
    // entier est décrit une fois ; le **streaming** (dans `AsteroidPlugin`)
    // matérialise ensuite les seuls rochers proches du joueur.
    commands.insert_resource(AsteroidField::new(*asteroid_plan, PLANET_CENTER));
}

#[derive(Debug, Event)]
struct SpawnPlanet {
    planet_name: String,
    planet_radius: f32,
    gravity_field_radius: f32,
    gravity_intensity: f32,
    pos: Vec2,
    distance_modifier: f32,
}

fn on_spawn_planet(event: On<SpawnPlanet>, mut commands: Commands, visuals: Res<Visuals>) {
    info!("spawn planet");
    commands.spawn((
        Name::new(event.planet_name.clone()),
        Transform {
            translation: vec3(event.pos.x, event.pos.y, 1.),
            scale: vec3(event.planet_radius, event.planet_radius, 1.),
            ..default()
        },
        Mesh2d(visuals.planet_mesh.clone()),
        // Texture procédurale lunaire, partagée avec le disque de la carte `M`
        // (`game::map::spawn_map_planet`).
        MeshMaterial2d(visuals.planet_material.clone()),
        Orbit {
            force_intensity: event.gravity_intensity,
            distance_modifier: event.distance_modifier,
            field_radius: event.gravity_field_radius,
        },
        RigidBody::Static,
        // Avian applique le `Transform.scale` (`event.planet_radius`) au collider
        // via `ColliderTransform.scale` : le collider est en espace local, il ne
        // faut donc PAS pré-multiplier par `planet_radius`, sinon il est mis à
        // l'échelle deux fois (rayon `5120` au lieu de `512` pour une planète
        // ×10) et le joueur est éjecté hors du champ de gravité.
        Collider::circle(PLANET_BASE_RADIUS),
        // Solide partagé : le joueur, les projectiles **et** les astéroïdes s'y
        // arrêtent (voir `terrain_layers`).
        terrain_layers(),
        Position(event.pos),
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::gravity::Orbiter;
    use crate::physics::{PhysicsPlugin, finish_avian, fixed_step};

    /// Le joueur doit naître **hors** du collider de la planète, sinon il
    /// apparaît dans le sol. C'est ce qui interdit de revenir à un point de
    /// spawn fixe quand le rayon de la planète change.
    #[test]
    fn player_spawn_is_outside_planet() {
        let distance = (PLAYER_SPAWN - PLANET_CENTER).length();
        assert!(
            distance > PLANET_RADIUS,
            "spawn à {distance} du centre, rayon {PLANET_RADIUS}"
        );
    }

    /// Le joueur spawné au-dessus de la planète doit tomber **sur sa surface
    /// visuelle**.
    ///
    /// Reproduit `on_spawn_planet` à l'identique, `Transform.scale` compris :
    /// Avian applique ce scale au `Collider`. Si `on_spawn_planet`
    /// pré-multipliait le rayon par `planet_radius`, le collider ferait `51200`
    /// de rayon (10× le visuel) et le joueur, éjecté hors du champ de gravité
    /// (`10000`), flotterait.
    #[test]
    fn player_spawn_falls_toward_planet() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(bevy::transform::TransformPlugin)
            .add_plugins(PhysicsPlugin {
                show_debug_gizmo: false,
            })
            .add_plugins(GravityPlugin);
        finish_avian(&mut app);

        let player = app
            .world_mut()
            .spawn((
                RigidBody::Dynamic,
                Collider::capsule(PLAYER_RADIUS, crate::game::player::PLAYER_HEIGHT),
                Position(PLAYER_SPAWN),
                Rotation::default(),
                Orbiter::new(0.06),
                LockedAxes::ROTATION_LOCKED,
            ))
            .id();

        app.world_mut().spawn((
            RigidBody::Static,
            // Comme `on_spawn_planet` : collider local, mis à l'échelle par le
            // `Transform` via Avian.
            Collider::circle(PLANET_BASE_RADIUS),
            Transform {
                translation: vec3(PLANET_CENTER.x, PLANET_CENTER.y, 1.),
                scale: vec3(PLANET_SCALE, PLANET_SCALE, 1.),
                ..default()
            },
            Orbit {
                force_intensity: 2025000.,
                distance_modifier: 0.,
                field_radius: 10000.,
            },
            Position(PLANET_CENTER),
        ));

        for _ in 0..300 {
            fixed_step(&mut app);
        }

        let distance = app.world().get::<Position>(player).unwrap().0.length();
        assert!(
            distance > PLANET_RADIUS && distance < PLANET_RADIUS + PLAYER_SPAWN_MARGIN + 1.,
            "le joueur doit se poser sur la surface visuelle (rayon {PLANET_RADIUS}), \
             distance={distance}"
        );
    }
}
