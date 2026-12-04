//! Carte plein écran du niveau, ouverte et fermée par `M`.
//!
//! La carte est une **seconde caméra** (`order 1`) qui rend tout l'écran quand
//! elle est active, sur la couche de rendu [`MAP_LAYER`] : la caméra de jeu
//! (couche `0`) ne voit donc ni le disque de la planète ni les points qu'on
//! dessine ici. La caméra de jeu est simplement mise en veille pendant que la
//! carte est ouverte (`Camera::is_active`), pour ne pas rendre deux fois la même
//! fenêtre.
//!
//! La caméra de la carte est **fixe** (pas de suivi, pas de rotation) : la
//! planète reste immobile et le Nord de la carte ne bouge jamais, même si la
//! caméra de jeu tourne avec le joueur. Le monde, lui, continue de tourner — la
//! carte ne met rien en pause.
//!
//! Les points sont des entités dédiées : un astéroïde a un rayon de `18 u`, soit
//! moins d'un pixel à l'échelle de la carte, donc le rendu direct serait
//! invisible. Chaque point recopie la `Position` de sa cible (voir
//! [`sync_map_dots`]), et se désinsère tout seul quand la cible disparaît (un
//! astéroïde détruit par deux explosions).

use avian2d::prelude::Position;
use bevy::{camera::visibility::RenderLayers, prelude::*, window::PrimaryWindow};

use crate::{
    game::{
        PLANET_RADIUS,
        asteroid::{ASTEROID_CEILING_ALTITUDE, Asteroid},
        player::Player,
        visuals::{PLANET_BASE_RADIUS, PLANET_COLOR, Visuals},
    },
    profile::LocalPlayerProfile,
};

/// Couche de rendu réservée à la carte.
const MAP_LAYER: usize = 1;

/// Rayon couvert par la carte : surface de la planète + plafond des astéroïdes
/// + marge.
///
/// Contient donc **tout** l'anneau d'astéroïdes : `ASTEROID_CEILING_ALTITUDE`
/// (`1200 u`) est la hauteur maximale qu'un rocher peut atteindre.
pub(crate) const MAP_RADIUS: f32 = PLANET_RADIUS + ASTEROID_CEILING_ALTITUDE + 300.;

/// Rayon à l'écran d'un point d'astéroïde, en pixels logiques.
const ASTEROID_DOT_PX: f32 = 3.;

/// Rayon à l'écran du point du joueur, en pixels logiques.
const PLAYER_DOT_PX: f32 = 6.;

/// Couleur de fond de la carte : la même que la caméra de jeu.
const MAP_BACKGROUND: Color = Color::srgb(0.05, 0.06, 0.09);

pub struct MapPlugin;

impl Plugin for MapPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MapState>()
            .add_systems(Startup, (spawn_map_camera, spawn_map_planet))
            .add_systems(
                Update,
                (toggle_map, update_map_camera_scale, sync_map_dots),
            )
            // Les points sont créés en observant leurs cibles : aucun système de
            // spawn à ordonner, et un astéroïde ne peut pas exister sans son
            // point.
            .add_observer(on_spawn_asteroid_map_dot)
            .add_observer(on_spawn_player_map_dot);
    }
}

/// État de la carte. `open` pilote l'activité des deux caméras et le
/// verrouillage des commandes (voir `input::update_local_input`).
#[derive(Debug, Default, Resource)]
pub struct MapState {
    pub open: bool,
}

/// Marqueur de la caméra de la carte (la caméra de jeu porte
/// `camera::GameCamera`).
#[derive(Debug, Component)]
struct MapCamera;

/// Point de la carte qui recopie la `Position` de `target`.
#[derive(Debug, Component)]
struct MapDot {
    target: Entity,
    /// Point du joueur : il est plaqué sur le bord s'il sort du cadre, et il est
    /// plus gros que les astéroïdes.
    clamp: bool,
}

fn spawn_map_camera(mut commands: Commands) {
    let mut projection = OrthographicProjection::default_2d();
    // Valeur de départ seulement : `update_map_camera_scale` la recalcule à
    // chaque frame depuis la taille de la fenêtre.
    projection.scale = map_scale(Vec2::splat(720.)).unwrap_or(1.);

    commands.spawn((
        Camera2d,
        Camera {
            order: 1,
            clear_color: ClearColorConfig::Custom(MAP_BACKGROUND),
            // Désactivée au démarrage : le jeu s'affiche tant qu'on n'a pas
            // appuyé sur `M`.
            is_active: false,
            ..default()
        },
        Projection::Orthographic(projection),
        Msaa::Sample4,
        RenderLayers::layer(MAP_LAYER),
        Transform::from_xyz(0., 0., 0.),
        MapCamera,
    ));
}

/// Disque de la planète sur la carte, à la même échelle que dans le monde.
fn spawn_map_planet(
    mut commands: Commands,
    visuals: Res<Visuals>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    commands.spawn((
        Mesh2d(visuals.planet_mesh.clone()),
        MeshMaterial2d(materials.add(ColorMaterial::from(PLANET_COLOR))),
        RenderLayers::layer(MAP_LAYER),
        Transform {
            translation: vec3(0., 0., 0.),
            // Le mesh est un cercle de `PLANET_BASE_RADIUS`, la planète du monde
            // est ce cercle mis à l'échelle `PLANET_SCALE` : on reproduit ce
            // rapport sans dépendre de la constante privée de `game`.
            scale: Vec3::splat(PLANET_RADIUS / PLANET_BASE_RADIUS),
            ..default()
        },
    ));
}

fn on_spawn_asteroid_map_dot(
    event: On<Add<Asteroid>>,
    visuals: Res<Visuals>,
    mut commands: Commands,
) {
    spawn_map_dot(
        &mut commands,
        &visuals.map_dot_mesh,
        &visuals.asteroid_material,
        event.event_target(),
        false,
    );
}

fn on_spawn_player_map_dot(
    event: On<Add<Player>>,
    visuals: Res<Visuals>,
    profile: Res<LocalPlayerProfile>,
    mut commands: Commands,
) {
    let material = visuals.player_materials[&profile.color].clone();
    spawn_map_dot(
        &mut commands,
        &visuals.map_dot_mesh,
        &material,
        event.event_target(),
        true,
    );
}

fn spawn_map_dot(
    commands: &mut Commands,
    mesh: &Handle<Mesh>,
    material: &Handle<ColorMaterial>,
    target: Entity,
    clamp: bool,
) {
    commands.spawn((
        Mesh2d(mesh.clone()),
        MeshMaterial2d(material.clone()),
        RenderLayers::layer(MAP_LAYER),
        Transform::default(),
        MapDot { target, clamp },
    ));
}

/// `M` bascule la carte. La caméra de jeu s'éteint quand la carte s'allume, et
/// inversement : une seule des deux rend la fenêtre à la fois.
fn toggle_map(
    keys: Res<ButtonInput<KeyCode>>,
    mut state: ResMut<MapState>,
    mut cameras: Query<(&mut Camera, Has<MapCamera>)>,
) {
    if !keys.just_pressed(KeyCode::KeyM) {
        return;
    }

    state.open = !state.open;

    for (mut camera, is_map) in &mut cameras {
        camera.is_active = if is_map { state.open } else { !state.open };
    }
}

/// Règle l'échelle de la caméra de la carte pour que tout l'anneau tienne dans
/// la fenêtre, quelle que soit sa taille.
fn update_map_camera_scale(
    window: Single<&Window, With<PrimaryWindow>>,
    mut cameras: Query<&mut Projection, With<MapCamera>>,
) {
    let Some(scale) = map_scale(window_size(*window)) else {
        return;
    };

    for mut projection in &mut cameras {
        if let Projection::Orthographic(orthographic) = &mut *projection {
            orthographic.scale = scale;
        }
    }
}

/// Recopie la position de chaque cible dans son point, et désinsère un point
/// dont la cible a disparu (astéroïde détruit).
fn sync_map_dots(
    mut commands: Commands,
    window: Single<&Window, With<PrimaryWindow>>,
    targets: Query<&Position>,
    mut dots: Query<(Entity, &MapDot, &mut Transform)>,
) {
    let Some(scale) = map_scale(window_size(*window)) else {
        return;
    };

    for (entity, dot, mut transform) in &mut dots {
        let Ok(position) = targets.get(dot.target) else {
            commands.entity(entity).despawn();
            continue;
        };

        let (position, dot_px, z) = if dot.clamp {
            (clamp_to_edge(position.0, MAP_RADIUS), PLAYER_DOT_PX, 2.)
        } else {
            (position.0, ASTEROID_DOT_PX, 1.)
        };

        transform.translation = vec3(position.x, position.y, z);
        // Le mesh fait un rayon de `1.` : le scale est directement la taille à
        // l'écran, en unités monde (`px` × échelle de la caméra).
        transform.scale = Vec3::splat(dot_px * scale);
    }
}

fn window_size(window: &Window) -> Vec2 {
    Vec2::new(window.width(), window.height())
}

/// Échelle de la caméra de la carte : la plus petite dimension de la fenêtre
/// doit couvrir `MAP_RADIUS` de chaque côté du centre.
///
/// `None` tant que la fenêtre n'a pas de taille (première frame).
fn map_scale(window_size: Vec2) -> Option<f32> {
    let smallest = window_size.min_element();
    (smallest > 0.).then(|| 2. * MAP_RADIUS / smallest)
}

/// Ramène un point hors cadre sur le bord du disque de la carte, sans changer
/// sa direction : on garde ainsi l'information « de quel côté est le joueur ».
fn clamp_to_edge(position: Vec2, radius: f32) -> Vec2 {
    let length = position.length();
    if length <= radius {
        position
    } else {
        position / length * radius
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Le cadre de la carte doit contenir tout l'anneau d'astéroïdes.
    #[test]
    fn map_radius_covers_the_asteroid_belt() {
        assert!(
            MAP_RADIUS >= PLANET_RADIUS + ASTEROID_CEILING_ALTITUDE,
            "MAP_RADIUS {MAP_RADIUS} < surface + plafond"
        );
    }

    /// Pour n'importe quelle fenêtre, la plus petite dimension montre au moins
    /// `MAP_RADIUS` de chaque côté du centre.
    #[test]
    fn map_scale_fits_the_whole_belt() {
        for (width, height) in [(1280., 720.), (720., 1280.), (640., 480.), (300., 300.)] {
            let scale = map_scale(Vec2::new(width, height)).unwrap();
            let half_extent = scale * width.min(height) / 2.;
            assert!(
                half_extent >= MAP_RADIUS,
                "fenêtre {width}×{height} : demi-champ {half_extent} < {MAP_RADIUS}"
            );
        }
    }

    /// Une fenêtre sans taille ne produit pas d'échelle (division par zéro).
    #[test]
    fn map_scale_is_none_for_an_empty_window() {
        assert_eq!(map_scale(Vec2::ZERO), None);
        assert_eq!(map_scale(Vec2::new(0., 720.)), None);
    }

    /// Un point dans le cadre ne bouge pas ; un point dehors est ramené sur le
    /// bord, dans la même direction et à la bonne distance.
    #[test]
    fn clamp_to_edge_keeps_the_direction() {
        let inside = Vec2::new(100., -200.);
        assert_eq!(clamp_to_edge(inside, 1000.), inside);

        let outside = Vec2::new(3000., 4000.); // longueur 5000
        let clamped = clamp_to_edge(outside, 1000.);
        assert!((clamped.length() - 1000.).abs() < 1e-3, "{clamped}");
        assert!(clamped.normalize().dot(outside.normalize()) > 0.9999);
    }

    /// Le point du joueur est plus gros que celui d'un astéroïde.
    #[test]
    fn the_player_dot_is_the_bigger_one() {
        assert!(PLAYER_DOT_PX > ASTEROID_DOT_PX);
    }

    /// Un point suit sa cible, et se désinsère quand la cible disparaît.
    #[test]
    fn map_dot_follows_and_cleans_up() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_systems(Update, sync_map_dots);

        app.world_mut().spawn((Window::default(), PrimaryWindow));

        let target = app
            .world_mut()
            .spawn(Position(Vec2::new(400., -50.)))
            .id();
        let dot = app
            .world_mut()
            .spawn((Transform::default(), MapDot { target, clamp: false }))
            .id();

        app.update();

        let transform = app.world().get::<Transform>(dot).expect("le point existe");
        assert_eq!(transform.translation.truncate(), Vec2::new(400., -50.));

        app.world_mut().entity_mut(target).despawn();
        app.update();

        assert!(
            app.world().get_entity(dot).is_err(),
            "le point doit disparaître avec sa cible"
        );
    }

    /// `M` bascule l'état et l'activité des deux caméras.
    #[test]
    fn toggle_map_switches_the_cameras() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<MapState>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_systems(Update, toggle_map);

        // Reproduit `spawn_map_camera` : la carte naît éteinte.
        let game_camera = app.world_mut().spawn(Camera::default()).id();
        let map_camera = app
            .world_mut()
            .spawn((
                Camera {
                    is_active: false,
                    ..default()
                },
                MapCamera,
            ))
            .id();

        app.update();
        assert!(app.world().get::<Camera>(game_camera).unwrap().is_active);
        assert!(!app.world().get::<Camera>(map_camera).unwrap().is_active);

        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyM);
        app.update();

        assert!(app.world().resource::<MapState>().open);
        assert!(!app.world().get::<Camera>(game_camera).unwrap().is_active);
        assert!(app.world().get::<Camera>(map_camera).unwrap().is_active);
    }
}
