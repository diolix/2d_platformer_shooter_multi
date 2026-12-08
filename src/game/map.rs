//! Carte du niveau, en deux vues : une **carte plein écran** (`M`) et une
//! **minimap circulaire** permanente en haut à droite.
//!
//! Les deux vues sont une **seconde caméra** dessinée par-dessus la caméra de
//! jeu, sur une couche de rendu dédiée : la caméra de jeu (couche `0`) ne voit
//! donc ni le disque de la planète ni les points qu'on dessine ici.
//!
//! - La **carte plein écran** ([`MAP_LAYER`], `order 2`) occupe toute la
//!   fenêtre et n'est active que lorsque `M` l'ouvre ; la caméra de jeu est
//!   alors mise en veille (`Camera::is_active`).
//! - La **minimap** ([`MINIMAP_LAYER`], `order 1`) occupe un petit viewport
//!   carré et ne **clear pas** : seul le disque opaque dessine le cercle, les
//!   coins du viewport laissent voir le jeu. Elle est masquée tant que la carte
//!   plein écran est ouverte.
//!
//! Les deux caméras sont **fixes** (pas de suivi, pas de rotation) : la planète
//! reste immobile et le Nord ne bouge jamais, même si la caméra de jeu tourne
//! avec le joueur. Le monde, lui, continue de tourner — aucune vue ne met en
//! pause.
//!
//! La **ceinture d'astéroïdes** n'est pas dessinée rocher par rocher : à
//! `25 600` rochers, un point par rocher coûterait `25 600` entités et se
//! chevaucherait en un pavé illisible. Elle est rendue comme un **anneau plein**
//! (`Annulus`), à la bande d'altitude où vivent les rochers.
//!
//! Le **joueur**, lui, garde un point par vue : sa taille à l'écran vaut
//! `rayon_monde / échelle_caméra`, et `Transform.scale = dot_px × échelle` ;
//! comme la minimap a une échelle bien plus grande que la carte plein écran,
//! **chaque vue a son propre point** (un point partagé ferait moins d'un pixel
//! sur la minimap). Chaque point recopie la `Position` de sa cible (voir
//! [`sync_map_dots`]) et se désinsère avec elle.

use avian2d::prelude::Position;
use bevy::{
    camera::{Viewport, visibility::RenderLayers},
    prelude::*,
    window::PrimaryWindow,
};

use crate::{
    game::{
        PLANET_RADIUS,
        asteroid::{
            ASTEROID_CEILING_ALTITUDE, ASTEROID_MAX_ALTITUDE, ASTEROID_MIN_ALTITUDE,
            GOLD_ASTEROID_CEILING_ALTITUDE,
        },
        player::Player,
        visuals::{PLANET_BASE_RADIUS, PLANET_COLOR, Visuals},
    },
    profile::LocalPlayerProfile,
};

/// Couche de rendu réservée à la carte plein écran.
const MAP_LAYER: usize = 1;

/// Couche de rendu réservée à la minimap.
const MINIMAP_LAYER: usize = 2;

/// Rayon couvert par les deux vues : surface de la planète + plafond des
/// astéroïdes + marge.
///
/// Contient donc **tout** l'anneau d'astéroïdes, y compris la bande dorée : on
/// prend le **maximum** des deux plafonds (`GOLD_ASTEROID_CEILING_ALTITUDE`,
/// `4700 u`, domine le plafond normal `3420 u`).
pub(crate) const MAP_RADIUS: f32 = PLANET_RADIUS
    + max_ceiling_altitude()
    + 300.;

/// Plafond d'altitude le plus haut parmi tous les types de rochers.
const fn max_ceiling_altitude() -> f32 {
    if GOLD_ASTEROID_CEILING_ALTITUDE > ASTEROID_CEILING_ALTITUDE {
        GOLD_ASTEROID_CEILING_ALTITUDE
    } else {
        ASTEROID_CEILING_ALTITUDE
    }
}

/// Rayon à l'écran du point du joueur sur la carte plein écran, en pixels
/// logiques.
const PLAYER_DOT_PX: f32 = 6.;

/// Couleur de l'anneau de la ceinture d'astéroïdes, dans les deux vues.
const BELT_RING_COLOR: Color = Color::srgb(0.62, 0.58, 0.52);

/// Côté du viewport **logique** de la minimap, en pixels.
const MINIMAP_SIZE_PX: f32 = 200.;

/// Marge entre la minimap et les bords de la fenêtre, en pixels logiques.
const MINIMAP_MARGIN_PX: f32 = 16.;

/// Rayon à l'écran du point du joueur sur la minimap.
const MINIMAP_PLAYER_DOT_PX: f32 = 3.;

/// Épaisseur du contour circulaire de la minimap, en pixels.
const MINIMAP_RING_PX: f32 = 1.5;

/// Échelle de la minimap : son viewport **logique** vaut toujours
/// `MINIMAP_SIZE_PX` quelle que soit la fenêtre, donc son échelle est une
/// constante (contrairement à la carte plein écran, qui dépend de la fenêtre).
const MINIMAP_SCALE: f32 = 2. * MAP_RADIUS / MINIMAP_SIZE_PX;

/// Couleur de fond de la carte plein écran : la même que la caméra de jeu.
const MAP_BACKGROUND: Color = Color::srgb(0.05, 0.06, 0.09);

/// Couleur du disque de la minimap, légèrement plus claire que la carte plein
/// écran pour la détacher du jeu.
const MINIMAP_BACKGROUND: Color = Color::srgb(0.09, 0.10, 0.14);

/// Couleur du contour circulaire de la minimap.
const MINIMAP_RING_COLOR: Color = Color::srgb(0.50, 0.55, 0.65);

pub struct MapPlugin;

impl Plugin for MapPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MapState>()
            .add_systems(
                Startup,
                (
                    spawn_map_camera,
                    spawn_map_planet,
                    spawn_belt_rings,
                    spawn_minimap_camera,
                    spawn_minimap_disc,
                ),
            )
            .add_systems(
                Update,
                (
                    toggle_map,
                    update_map_camera_scale,
                    update_minimap_viewport,
                    sync_map_dots,
                    // Après les deux bascules : l'activité des caméras se lit sur
                    // l'état consolidé de la carte **et** du menu d'améliorations.
                    sync_overlay_cameras
                        .after(toggle_map)
                        .after(crate::game::ui::toggle_upgrade_menu),
                ),
            )
            // Le point du joueur est créé en observant sa cible : aucun système
            // de spawn à ordonner, et un joueur ne peut pas exister sans son
            // point. La ceinture, elle, est un anneau statique (`spawn_belt_rings`).
            .add_observer(on_spawn_player_map_dot);
    }
}

/// État de la carte plein écran. `open` pilote l'activité des caméras et le
/// verrouillage des commandes (voir `input::update_local_input`).
#[derive(Debug, Default, Resource)]
pub struct MapState {
    pub open: bool,
}

/// Marqueur de la caméra de la carte plein écran (la caméra de jeu porte
/// `camera::GameCamera`).
#[derive(Debug, Component)]
pub(crate) struct MapCamera;

/// Marqueur de la caméra de la minimap.
#[derive(Debug, Component)]
pub(crate) struct MinimapCamera;

/// Quelle vue porte un point. Chaque vue a la sienne car leurs échelles
/// diffèrent (voir la doc du module).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RadarView {
    /// Carte plein écran (`MAP_LAYER`).
    Full,
    /// Minimap (`MINIMAP_LAYER`).
    Mini,
}

impl RadarView {
    fn layer(self) -> usize {
        match self {
            RadarView::Full => MAP_LAYER,
            RadarView::Mini => MINIMAP_LAYER,
        }
    }
}

/// Point d'une vue qui recopie la `Position` de `target`.
#[derive(Debug, Component)]
struct MapDot {
    target: Entity,
    view: RadarView,
}

fn spawn_map_camera(mut commands: Commands) {
    let mut projection = OrthographicProjection::default_2d();
    // Valeur de départ seulement : `update_map_camera_scale` la recalcule à
    // chaque frame depuis la taille de la fenêtre.
    projection.scale = map_scale(Vec2::splat(720.)).unwrap_or(1.);

    commands.spawn((
        Camera2d,
        Camera {
            // Au-dessus de la minimap : la carte plein écran est opaque et la
            // recouvre entièrement quand elle est active.
            order: 2,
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

/// Disque de la planète sur la carte plein écran, à la même échelle que dans le
/// monde.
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

/// Caméra de la minimap : petit viewport carré en haut à droite, sans clear
/// (les coins laissent voir le jeu, seul le disque dessine le cercle).
fn spawn_minimap_camera(mut commands: Commands) {
    let mut projection = OrthographicProjection::default_2d();
    projection.scale = MINIMAP_SCALE;

    commands.spawn((
        Camera2d,
        Camera {
            order: 1,
            // Pas de clear : le fond de la minimap est le disque opaque, et les
            // coins du viewport carré restent transparents.
            clear_color: ClearColorConfig::None,
            // Toujours active : `toggle_map` l'éteint tant que la carte plein
            // écran est ouverte.
            is_active: true,
            viewport: Some(Viewport::default()),
            ..default()
        },
        Projection::Orthographic(projection),
        Msaa::Sample4,
        RenderLayers::layer(MINIMAP_LAYER),
        Transform::from_xyz(0., 0., 0.),
        MinimapCamera,
    ));
}

/// Fond opaque, planète et contour de la minimap, tous fixes.
///
/// Le disque de fond a exactement `MAP_RADIUS` de rayon : il remplit le cercle
/// inscrit du viewport carré, dont les coins restent transparents.
fn spawn_minimap_disc(
    mut commands: Commands,
    visuals: Res<Visuals>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    commands.spawn((
        Mesh2d(visuals.map_dot_mesh.clone()),
        MeshMaterial2d(materials.add(ColorMaterial::from(MINIMAP_BACKGROUND))),
        RenderLayers::layer(MINIMAP_LAYER),
        Transform {
            translation: vec3(0., 0., -1.),
            scale: Vec3::splat(MAP_RADIUS),
            ..default()
        },
    ));

    commands.spawn((
        Mesh2d(visuals.planet_mesh.clone()),
        MeshMaterial2d(materials.add(ColorMaterial::from(PLANET_COLOR))),
        RenderLayers::layer(MINIMAP_LAYER),
        Transform {
            translation: vec3(0., 0., -0.5),
            scale: Vec3::splat(PLANET_RADIUS / PLANET_BASE_RADIUS),
            ..default()
        },
    ));

    // Contour : anneau de rayon extérieur `MAP_RADIUS`, construit en unités
    // monde pour la minimap (son échelle est constante).
    let ring = meshes.add(Annulus::new(
        MAP_RADIUS - MINIMAP_RING_PX * MINIMAP_SCALE,
        MAP_RADIUS,
    ));
    commands.spawn((
        Mesh2d(ring),
        MeshMaterial2d(materials.add(ColorMaterial::from(MINIMAP_RING_COLOR))),
        RenderLayers::layer(MINIMAP_LAYER),
        Transform::from_xyz(0., 0., 1.),
    ));
}

/// Rayons interne et externe de l'anneau de la ceinture, en unités monde : la
/// bande d'altitude où naissent les rochers.
fn belt_radii() -> (f32, f32) {
    (
        PLANET_RADIUS + ASTEROID_MIN_ALTITUDE,
        PLANET_RADIUS + ASTEROID_MAX_ALTITUDE,
    )
}

/// Anneau plein de la ceinture d'astéroïdes, dans les deux vues.
///
/// Un seul mesh et un seul matériau, partagés par les deux anneaux : la
/// géométrie vit en unités monde, donc l'échelle de chaque caméra la place
/// correctement (la carte plein écran suit la fenêtre, la minimap a son échelle
/// constante).
fn spawn_belt_rings(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    let (inner, outer) = belt_radii();
    let mesh = meshes.add(Annulus::new(inner, outer));
    let material = materials.add(ColorMaterial::from(BELT_RING_COLOR));

    for (layer, z) in [(MAP_LAYER, 0.5), (MINIMAP_LAYER, 0.0)] {
        commands.spawn((
            Mesh2d(mesh.clone()),
            MeshMaterial2d(material.clone()),
            RenderLayers::layer(layer),
            Transform::from_xyz(0., 0., z),
        ));
    }
}

fn on_spawn_player_map_dot(
    event: On<Add<Player>>,
    visuals: Res<Visuals>,
    profile: Res<LocalPlayerProfile>,
    mut commands: Commands,
) {
    let material = visuals.player_materials[&profile.color].clone();

    for view in [RadarView::Full, RadarView::Mini] {
        commands.spawn((
            Mesh2d(visuals.map_dot_mesh.clone()),
            MeshMaterial2d(material.clone()),
            RenderLayers::layer(view.layer()),
            Transform::default(),
            MapDot {
                target: event.event_target(),
                view,
            },
        ));
    }
}

/// `M` bascule la carte plein écran. Ouvrir la carte **ferme** le menu
/// d'améliorations : une seule surcouche plein écran à la fois.
///
/// L'activité des caméras est centralisée par [`sync_overlay_cameras`], qui lit
/// l'état consolidé de la carte et du menu : les deux bascules ne touchent donc
/// pas aux caméras, ce qui évite que l'une écrase le réglage de l'autre.
pub(crate) fn toggle_map(
    keys: Res<ButtonInput<KeyCode>>,
    mut state: ResMut<MapState>,
    mut menu: ResMut<crate::game::ui::UpgradeMenuState>,
) {
    if !keys.just_pressed(KeyCode::KeyM) {
        return;
    }

    state.open = !state.open;

    if state.open {
        menu.open = false;
    }
}

/// Règle l'activité des trois caméras depuis l'état des deux surcouches.
///
/// - carte ouverte : carte allumée, jeu **et** minimap éteints ;
/// - menu ouvert : jeu allumé (l'UI cible la caméra de jeu), minimap éteinte ;
/// - rien : jeu et minimap allumés, carte éteinte.
fn sync_overlay_cameras(
    map: Res<MapState>,
    menu: Res<crate::game::ui::UpgradeMenuState>,
    mut cameras: Query<(&mut Camera, Has<MapCamera>, Has<MinimapCamera>)>,
) {
    for (mut camera, is_map, is_minimap) in &mut cameras {
        camera.is_active = if is_map {
            map.open
        } else if is_minimap {
            !map.open && !menu.open
        } else {
            !map.open
        };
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

/// Replace le viewport carré de la minimap en haut à droite, à chaque frame
/// (réagit au redimensionnement et au changement de facteur d'échelle).
fn update_minimap_viewport(
    window: Single<&Window, With<PrimaryWindow>>,
    mut cameras: Query<&mut Camera, With<MinimapCamera>>,
) {
    let (position, size) = minimap_viewport(
        window.physical_width(),
        window.physical_height(),
        window.scale_factor(),
    );

    for mut camera in &mut cameras {
        camera.viewport = Some(Viewport {
            physical_position: position,
            physical_size: size,
            depth: 0.0..1.0,
        });
    }
}

/// Recopie la position de chaque cible dans son point, et désinsère un point
/// dont la cible a disparu.
///
/// L'échelle et la taille de point dépendent de la vue : la carte plein écran
/// suit la fenêtre, la minimap a une échelle constante.
fn sync_map_dots(
    mut commands: Commands,
    window: Single<&Window, With<PrimaryWindow>>,
    targets: Query<&Position>,
    mut dots: Query<(Entity, &MapDot, &mut Transform)>,
) {
    let full_scale = map_scale(window_size(*window));

    for (entity, dot, mut transform) in &mut dots {
        let Ok(position) = targets.get(dot.target) else {
            commands.entity(entity).despawn();
            continue;
        };

        let (scale, dot_px, z) = match dot.view {
            RadarView::Full => {
                // Sans taille de fenêtre, l'échelle de la carte plein écran
                // n'existe pas encore : on laisse ses points en place.
                let Some(scale) = full_scale else {
                    continue;
                };
                (scale, PLAYER_DOT_PX, 2.)
            }
            RadarView::Mini => (MINIMAP_SCALE, MINIMAP_PLAYER_DOT_PX, 0.5),
        };

        let position = clamp_to_edge(position.0, MAP_RADIUS);

        transform.translation = vec3(position.x, position.y, z);
        // Le mesh fait un rayon de `1.` : le scale est directement la taille à
        // l'écran, en unités monde (`px` × échelle de la caméra).
        transform.scale = Vec3::splat(dot_px * scale);
    }
}

fn window_size(window: &Window) -> Vec2 {
    Vec2::new(window.width(), window.height())
}

/// Échelle de la caméra de la carte plein écran : la plus petite dimension de la
/// fenêtre doit couvrir `MAP_RADIUS` de chaque côté du centre.
///
/// `None` tant que la fenêtre n'a pas de taille (première frame).
fn map_scale(window_size: Vec2) -> Option<f32> {
    let smallest = window_size.min_element();
    (smallest > 0.).then(|| 2. * MAP_RADIUS / smallest)
}

/// Position et taille **physiques** du viewport de la minimap : un carré de
/// `MINIMAP_SIZE_PX` logiques dans le coin haut-droit, à `MINIMAP_MARGIN_PX` du
/// bord.
///
/// Sur une fenêtre plus petite que la minimap, le carré est réduit pour tenir
/// dans la fenêtre (l'échelle constante n'y inscrit alors plus exactement le
/// disque : cas limite, la carte déborde un peu).
fn minimap_viewport(physical_width: u32, physical_height: u32, scale_factor: f32) -> (UVec2, UVec2) {
    let requested = (MINIMAP_SIZE_PX * scale_factor).round() as u32;
    let size = requested.min(physical_width).min(physical_height).max(1);
    let margin = (MINIMAP_MARGIN_PX * scale_factor).round() as u32;

    let x = physical_width.saturating_sub(size).saturating_sub(margin);
    let y = margin.min(physical_height.saturating_sub(size));
    (UVec2::new(x, y), UVec2::splat(size))
}

/// Ramène un point hors cadre sur le bord du disque, sans changer sa direction :
/// on garde ainsi l'information « de quel côté est le joueur ».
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

    /// Le cadre des deux vues doit contenir tout l'anneau d'astéroïdes, y
    /// compris la bande dorée.
    #[test]
    fn map_radius_covers_the_asteroid_belt() {
        assert!(
            MAP_RADIUS >= PLANET_RADIUS + ASTEROID_CEILING_ALTITUDE,
            "MAP_RADIUS {MAP_RADIUS} < surface + plafond normal"
        );
        assert!(
            MAP_RADIUS >= PLANET_RADIUS + GOLD_ASTEROID_CEILING_ALTITUDE,
            "MAP_RADIUS {MAP_RADIUS} < surface + plafond doré"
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

    /// Le viewport logique de la minimap vaut toujours `MINIMAP_SIZE_PX`, donc
    /// son échelle constante inscrit exactement le disque de rayon `MAP_RADIUS`.
    #[test]
    fn minimap_scale_inscribes_the_whole_belt() {
        let half_extent = MINIMAP_SCALE * MINIMAP_SIZE_PX / 2.;
        assert!(
            (half_extent - MAP_RADIUS).abs() < 1e-2,
            "demi-champ {half_extent} ≠ {MAP_RADIUS}"
        );
    }

    /// La minimap se pose en haut à droite, à la marge demandée, et grossit avec
    /// le facteur d'échelle.
    #[test]
    fn minimap_viewport_sits_in_the_top_right() {
        let (position, size) = minimap_viewport(1280, 720, 1.);
        assert_eq!(size, UVec2::splat(200));
        assert_eq!(position, UVec2::new(1280 - 200 - 16, 16));

        let (position, size) = minimap_viewport(2560, 1440, 2.);
        assert_eq!(size, UVec2::splat(400));
        assert_eq!(position, UVec2::new(2560 - 400 - 32, 32));
    }

    /// Sur une fenêtre plus petite que la minimap, le carré est réduit et reste
    /// dans la fenêtre.
    #[test]
    fn minimap_viewport_fits_a_tiny_window() {
        let (position, size) = minimap_viewport(100, 100, 1.);
        assert_eq!(size, UVec2::splat(100));
        assert_eq!(position, UVec2::ZERO);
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

    /// L'anneau de la ceinture tient dans le cadre des deux vues et couvre la
    /// bande d'altitude des rochers.
    #[test]
    fn belt_ring_covers_the_rock_band() {
        let (inner, outer) = belt_radii();
        assert!(inner >= PLANET_RADIUS, "l'anneau mord la surface");
        assert!(outer <= MAP_RADIUS, "l'anneau déborde du cadre");
        assert!(inner < outer, "anneau dégénéré : {inner}..{outer}");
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
            .spawn((
                Transform::default(),
                MapDot {
                    target,
                    view: RadarView::Full,
                },
            ))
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

    /// Un point de la minimap prend l'échelle constante de la minimap, pas celle
    /// de la carte plein écran.
    #[test]
    fn minimap_dots_use_the_minimap_scale() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_systems(Update, sync_map_dots);

        app.world_mut().spawn((Window::default(), PrimaryWindow));

        let target = app.world_mut().spawn(Position(Vec2::new(100., 0.))).id();
        let dot = app
            .world_mut()
            .spawn((
                Transform::default(),
                MapDot {
                    target,
                    view: RadarView::Mini,
                },
            ))
            .id();

        app.update();

        let scale = app.world().get::<Transform>(dot).unwrap().scale.x;
        assert!((scale - MINIMAP_PLAYER_DOT_PX * MINIMAP_SCALE).abs() < 1e-3);
    }

    /// `M` bascule l'état et l'activité des caméras : la carte plein écran
    /// s'allume, la caméra de jeu et la minimap s'éteignent ; `M` de nouveau
    /// rétablit la situation.
    #[test]
    fn toggle_map_switches_the_cameras() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<MapState>()
            .init_resource::<crate::game::ui::UpgradeMenuState>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_systems(
                Update,
                (toggle_map, sync_overlay_cameras.after(toggle_map)),
            );

        // Reproduit `spawn_map_camera` et `spawn_minimap_camera` : la carte naît
        // éteinte, la minimap allumée.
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
        let minimap_camera = app
            .world_mut()
            .spawn((Camera::default(), MinimapCamera))
            .id();

        let active = |app: &App, entity| app.world().get::<Camera>(entity).unwrap().is_active;

        app.update();
        assert!(active(&app, game_camera));
        assert!(!active(&app, map_camera));
        assert!(active(&app, minimap_camera));

        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyM);
        app.update();

        assert!(app.world().resource::<MapState>().open);
        assert!(!active(&app, game_camera));
        assert!(active(&app, map_camera));
        assert!(!active(&app, minimap_camera), "la minimap se masque sous M");

        // `reset_all` simule le relâchement de `M` (`clear` ne vide que les
        // « just pressed », pas l'ensemble des touches pressées).
        {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.reset_all();
            keys.press(KeyCode::KeyM);
        }
        app.update();

        assert!(!app.world().resource::<MapState>().open);
        assert!(active(&app, game_camera));
        assert!(!active(&app, map_camera));
        assert!(active(&app, minimap_camera));
    }
}
