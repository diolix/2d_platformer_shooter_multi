//! Carte du niveau, en deux vues **locales** : une **carte plein écran**
//! (`M`) et une **minimap circulaire** permanente en haut à droite.
//!
//! Les deux vues sont une **seconde caméra** dessinée par-dessus la caméra de
//! jeu, sur une couche de rendu dédiée : la caméra de jeu (couche `0`) ne voit
//! donc ni la planète ni les points qu'on dessine ici.
//!
//! - La **carte plein écran** ([`MAP_LAYER`], `order 2`) occupe toute la
//!   fenêtre et n'est active que lorsque `M` l'ouvre ; la caméra de jeu est
//!   alors mise en veille (`Camera::is_active`).
//! - La **minimap** ([`MINIMAP_LAYER`], `order 1`) occupe un petit viewport
//!   carré et ne **clear pas** : seul le disque opaque dessine le cercle, les
//!   coins du viewport laissent voir le jeu. Elle est masquée tant que la carte
//!   plein écran est ouverte.
//!
//! # Vue locale, orientée joueur
//!
//! Contrairement à l'ancienne carte (planète entière, orientation monde fixe),
//! les deux vues **suivent le joueur** sur une fenêtre de [`RADAR_RADIUS`] de
//! demi-étendue, soit `≈ 3000 u` de large — le rayon de streaming des rochers.
//! Le joueur apparaît au **tiers bas** et la verticale locale est l'axe « haut » :
//! le sol (la planète) reste donc toujours en bas, et la vue **tourne** quand le
//! joueur orbite. Le monde, lui, continue de tourner — aucune vue ne met en pause.
//!
//! # Rochers individuels
//!
//! La ceinture n'est plus un **anneau plein** ([`Annulus`]) mais un **point par
//! rocher visible**. Le streaming ne matérialise que les rochers proches
//! (`ASTEROID_STREAM_RADIUS`), mais leur position nominale est une **fonction
//! pure du temps** (`OrbitalSlot::position_at`) : la vue parcourt donc les
//! emplacements du champ sans dépendre des entités physiques, et les distingue
//! par leur type (gris / doré). Comme la fenêtre est étroite, seuls quelques
//! centaines de rochers sont dessinés — un pool de points par vue est réutilisé
//! d'une frame à l'autre (pas de spawn/despawn en régime établi).
//!
//! # Repères
//!
//! Le joueur garde un point par vue : sa taille à l'écran vaut
//! `rayon_monde / échelle_caméra`, et `Transform.scale = dot_px × échelle` ;
//! comme la minimap a une échelle bien plus grande que la carte plein écran,
//! **chaque vue a son propre point**. Un **indicateur** permanent sur la minimap
//! pointe vers le vaisseau (depuis la planète) ou vers la planète (depuis le
//! vaisseau), que la vue locale ne peut jamais montrer (il est à `13 000 u`).

use avian2d::prelude::Position;
use bevy::{
    camera::{Viewport, visibility::RenderLayers},
    prelude::*,
    window::PrimaryWindow,
};

use crate::{
    game::{
        asteroid::{ASTEROID_STREAM_RADIUS, AsteroidField, AsteroidKind},
        player::Player,
        ship::{PlayerLocation, SHIP_CENTER},
        visuals::{PLANET_BASE_RADIUS, Visuals},
    },
    profile::LocalPlayerProfile,
};

/// Couche de rendu réservée à la carte plein écran.
const MAP_LAYER: usize = 1;

/// Couche de rendu réservée à la minimap.
const MINIMAP_LAYER: usize = 2;

/// Demi-étendue de la fenêtre locale des deux vues, en unités monde.
///
/// Alignée sur le rayon de **streaming** des rochers : tout ce qui est dessiné
/// dans le rayon est un rocher qui existe physiquement autour du joueur.
pub(crate) const RADAR_RADIUS: f32 = ASTEROID_STREAM_RADIUS;

/// Décalage de la caméra radar **au-dessus** du joueur, le long de la verticale
/// locale : le joueur apparaît au **tiers bas** de la vue, le sol sous lui.
///
/// Sans ce décalage, une vue centrée sur un joueur posé au sol serait couverte
/// à moitié par l'intérieur de la planète (rayon `10 000 u`, surface quasi
/// droite à cette échelle).
const RADAR_PLAYER_OFFSET: f32 = RADAR_RADIUS / 3.;

/// Fraction de [`RADAR_RADIUS`] où se pose l'indicateur de repère sur le bord de
/// la minimap.
const INDICATOR_FRAME_FRACTION: f32 = 0.88;

/// Côté du viewport **logique** de la minimap, en pixels.
const MINIMAP_SIZE_PX: f32 = 200.;

/// Marge entre la minimap et les bords de la fenêtre, en pixels logiques.
const MINIMAP_MARGIN_PX: f32 = 16.;

/// Rayon à l'écran du point du joueur sur la carte plein écran, en pixels
/// logiques.
const PLAYER_DOT_PX: f32 = 6.;

/// Rayon à l'écran du point du joueur sur la minimap.
const MINIMAP_PLAYER_DOT_PX: f32 = 3.;

/// Épaisseur du contour circulaire de la minimap, en pixels.
const MINIMAP_RING_PX: f32 = 1.5;

/// Échelle de la minimap : son viewport **logique** vaut toujours
/// `MINIMAP_SIZE_PX` quelle que soit la fenêtre, donc son échelle est une
/// constante (contrairement à la carte plein écran, qui dépend de la fenêtre).
const MINIMAP_SCALE: f32 = 2. * RADAR_RADIUS / MINIMAP_SIZE_PX;

/// Couleur de fond de la carte plein écran : la même que la caméra de jeu.
const MAP_BACKGROUND: Color = Color::srgb(0.05, 0.06, 0.09);

/// Couleur du disque de la minimap, légèrement plus claire que la carte plein
/// écran pour la détacher du jeu.
const MINIMAP_BACKGROUND: Color = Color::srgb(0.09, 0.10, 0.14);

/// Couleur du contour circulaire de la minimap.
const MINIMAP_RING_COLOR: Color = Color::srgb(0.50, 0.55, 0.65);

/// Couleur de l'indicateur de repère (vaisseau / planète) sur la minimap.
const INDICATOR_COLOR: Color = Color::srgb(0.95, 0.80, 0.35);

pub struct MapPlugin;

impl Plugin for MapPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MapState>()
            .add_systems(
                Startup,
                (
                    spawn_map_camera,
                    spawn_map_planet,
                    spawn_minimap_camera,
                    spawn_minimap_disc,
                    spawn_ship_indicator,
                ),
            )
            .add_systems(
                Update,
                (
                    toggle_map,
                    update_map_camera_scale,
                    update_minimap_viewport,
                    // La caméra radar doit être posée **avant** les points et
                    // rochers, qui lisent son repère.
                    follow_radar,
                    sync_rock_dots.after(follow_radar),
                    sync_map_dots.after(follow_radar),
                    sync_ship_indicator,
                    // Après les deux bascules : l'activité des caméras se lit sur
                    // l'état consolidé de la carte **et** du menu d'améliorations.
                    sync_overlay_cameras
                        .after(toggle_map)
                        .after(crate::game::ui::toggle_upgrade_menu),
                ),
            )
            // Le point du joueur est créé en observant sa cible : aucun système
            // de spawn à ordonner, et un joueur ne peut pas exister sans son
            // point.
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

/// Entité dont le `Transform` suit le repère radar (les deux caméras et le
/// cadre de la minimap).
#[derive(Debug, Component)]
struct RadarAnchored;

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

    fn index(self) -> usize {
        match self {
            RadarView::Full => 0,
            RadarView::Mini => 1,
        }
    }

    /// Profondeur `z` des rochers de cette vue.
    fn rock_z(self) -> f32 {
        match self {
            RadarView::Full => 1.,
            RadarView::Mini => 0.4,
        }
    }
}

/// Les deux vues, dans l'ordre des index (`RadarView::index`).
const VIEWS: [RadarView; 2] = [RadarView::Full, RadarView::Mini];

/// Les deux types de rocher, dans l'ordre des index (`kind_index`).
const KINDS: [AsteroidKind; 2] = [AsteroidKind::Normal, AsteroidKind::Gold];

fn kind_index(kind: AsteroidKind) -> usize {
    match kind {
        AsteroidKind::Normal => 0,
        AsteroidKind::Gold => 1,
    }
}

/// Point d'une vue qui recopie la `Position` de `target`.
#[derive(Debug, Component)]
struct MapDot {
    target: Entity,
    view: RadarView,
}

/// Un rocher dessiné par une vue. Son matériau (gris / doré) est fixé à la
/// création : le pool est groupé par `(view, kind)` et un point ne change jamais
/// de type.
#[derive(Debug, Component)]
struct RockDot {
    view: RadarView,
    kind: AsteroidKind,
}

/// Indicateur de repère (vaisseau / planète) sur la minimap.
#[derive(Debug, Component)]
struct ShipIndicator;

/// Verticale locale d'un point du monde : la direction qui l'éloigne du centre
/// de la planète (l'origine). Au vaisseau, elle vaut `+Y`, comme sa gravité
/// locale (`SHIP_GRAVITY_DIRECTION = -Y`).
fn local_up(position: Vec2) -> Vec2 {
    let up = position.normalize_or_zero();
    if up == Vec2::ZERO { Vec2::Y } else { up }
}

/// Angle de rotation (autour de `Z`) d'une caméra radar : la verticale locale
/// `up` doit apparaître vers le **haut** de l'écran (`+Y`).
fn radar_camera_angle(up: Vec2) -> f32 {
    up.y.atan2(up.x) - std::f32::consts::FRAC_PI_2
}

/// Tourne `v` de `angle` radians autour de l'origine.
fn rotate(v: Vec2, angle: f32) -> Vec2 {
    let (sin, cos) = angle.sin_cos();
    Vec2::new(cos * v.x - sin * v.y, sin * v.x + cos * v.y)
}

/// Position de la caméra radar : le joueur, décalé de la verticale locale.
fn radar_center(player: Vec2) -> Vec2 {
    player + local_up(player) * RADAR_PLAYER_OFFSET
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
        RadarAnchored,
        MapCamera,
    ));
}

/// Disque de la planète sur la carte plein écran, à la même échelle que dans le
/// monde.
fn spawn_map_planet(mut commands: Commands, visuals: Res<Visuals>) {
    commands.spawn((
        Mesh2d(visuals.planet_mesh.clone()),
        // Même matériau que le sol du monde : la carte `M` montre la tuile de
        // sol, pas un aplat.
        MeshMaterial2d(visuals.planet_material.clone()),
        RenderLayers::layer(MAP_LAYER),
        Transform {
            translation: vec3(0., 0., 0.),
            // Le mesh est un cercle de `PLANET_BASE_RADIUS`, la planète du monde
            // est ce cercle mis à l'échelle `PLANET_SCALE` : on reproduit ce
            // rapport sans dépendre de la constante privée de `game`.
            scale: Vec3::splat(crate::game::PLANET_RADIUS / PLANET_BASE_RADIUS),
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
        RadarAnchored,
        MinimapCamera,
    ));
}

/// Fond opaque et contour de la minimap. Tous deux **suivent** le repère radar
/// (`RadarAnchored`) : le disque a exactement `RADAR_RADIUS` de rayon et remplit
/// le cercle inscrit du viewport carré.
fn spawn_minimap_disc(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    commands.spawn((
        Mesh2d(meshes.add(Circle::new(1.))),
        MeshMaterial2d(materials.add(ColorMaterial::from(MINIMAP_BACKGROUND))),
        RenderLayers::layer(MINIMAP_LAYER),
        Transform {
            translation: vec3(0., 0., -1.),
            scale: Vec3::splat(RADAR_RADIUS),
            ..default()
        },
        RadarAnchored,
    ));

    // Contour : anneau de rayon extérieur `RADAR_RADIUS`, construit en unités
    // monde pour la minimap (son échelle est constante).
    let ring = meshes.add(Annulus::new(
        RADAR_RADIUS - MINIMAP_RING_PX * MINIMAP_SCALE,
        RADAR_RADIUS,
    ));
    commands.spawn((
        Mesh2d(ring),
        MeshMaterial2d(materials.add(ColorMaterial::from(MINIMAP_RING_COLOR))),
        RenderLayers::layer(MINIMAP_LAYER),
        Transform::from_xyz(0., 0., 1.),
        RadarAnchored,
    ));
}

/// Indicateur de repère permanent de la minimap (voir `sync_ship_indicator`) :
/// un triangle posé sur le bord du cadre, pointant vers le vaisseau ou la
/// planète.
fn spawn_ship_indicator(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    // Triangle de `≈ 10 px` sur la minimap (son échelle vaut `15 u/px`) :
    // pointe vers `+X`, que `sync_ship_indicator` tourne vers la cible.
    let mesh = meshes.add(Triangle2d::new(
        Vec2::new(90., 0.),
        Vec2::new(-60., 60.),
        Vec2::new(-60., -60.),
    ));
    commands.spawn((
        Mesh2d(mesh),
        MeshMaterial2d(materials.add(ColorMaterial::from(INDICATOR_COLOR))),
        RenderLayers::layer(MINIMAP_LAYER),
        Transform::from_xyz(0., 0., 1.5),
        Visibility::Hidden,
        ShipIndicator,
    ));
}

fn on_spawn_player_map_dot(
    event: On<Add<Player>>,
    visuals: Res<Visuals>,
    profile: Res<LocalPlayerProfile>,
    mut commands: Commands,
) {
    let material = visuals.player_materials[&profile.color].clone();

    for view in VIEWS {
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

/// Règle l'échelle de la caméra de la carte pour que la fenêtre couvre
/// `RADAR_RADIUS` de chaque côté, quelle que soit sa taille.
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

/// Pose le repère radar (les deux caméras et le cadre de la minimap) sur le
/// joueur : translation = joueur + verticale locale × [`RADAR_PLAYER_OFFSET`],
/// rotation = verticale locale vers le haut de l'écran.
fn follow_radar(
    players: Query<&Position, With<Player>>,
    mut anchored: Query<&mut Transform, (With<RadarAnchored>, Without<Player>)>,
) {
    let Ok(player) = players.single() else {
        return;
    };

    let up = local_up(player.0);
    let center = player.0 + up * RADAR_PLAYER_OFFSET;
    let rotation = Quat::from_rotation_z(radar_camera_angle(up));

    for mut transform in &mut anchored {
        transform.translation = vec3(center.x, center.y, transform.translation.z);
        transform.rotation = rotation;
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

        transform.translation = vec3(position.x, position.y, z);
        // Le mesh fait un rayon de `1.` : le scale est directement la taille à
        // l'écran, en unités monde (`px` × échelle de la caméra).
        transform.scale = Vec3::splat(dot_px * scale);
    }
}

/// Dessine les rochers visibles dans la fenêtre locale de chaque vue.
///
/// Le pool de points est **groupé par `(vue, type)`** : un point gris ne sert
/// jamais de point doré, donc son matériau ne change pas. En régime établi, le
/// système ne fait que réutiliser et masquer les points existants ; il n'en crée
/// que lorsque le nombre de rochers visibles dépasse le pool précédent.
fn sync_rock_dots(
    mut commands: Commands,
    field: Option<Res<AsteroidField>>,
    window: Single<&Window, With<PrimaryWindow>>,
    visuals: Res<Visuals>,
    mut dots: Query<(&RockDot, &mut Transform, &mut Visibility), Without<MapCamera>>,
    camera: Single<&Transform, With<MapCamera>>,
) {
    let full_scale = map_scale(window_size(*window));

    // Rochers visibles par vue (indexés `[vue][type]`). La fenêtre de la carte
    // plein écran suit la fenêtre d'affichage ; celle de la minimap est carrée.
    let rocks: [[Vec<Vec2>; 2]; 2] = match field.as_deref() {
        Some(field) => {
            let center = camera.translation.truncate();
            let angle = camera.rotation.to_euler(EulerRot::ZYX).0;
            let half_mini = Vec2::splat(RADAR_RADIUS);
            let half_full = match full_scale {
                Some(scale) => window_size(*window) * scale / 2.,
                None => Vec2::ZERO,
            };
            [
                rocks_in_rect(field, center, angle, half_full),
                rocks_in_rect(field, center, angle, half_mini),
            ]
        }
        // Sans champ (tests qui ne montent pas `AsteroidField`), il n'y a rien à
        // dessiner : tous les points sont masqués.
        None => [empty_rocks(), empty_rocks()],
    };

    // Réutilise les points existants : chacun prend le prochain rocher de son
    // groupe, ou se cache s'il n'y en a plus.
    let mut assigned = [[0usize; 2]; 2];
    for (dot, mut transform, mut visibility) in &mut dots {
        let view = dot.view.index();
        let kind = kind_index(dot.kind);
        // La carte plein écran n'a pas encore d'échelle (fenêtre sans taille) :
        // on laisse ses points masqués jusqu'à la prochaine frame.
        let ready = match dot.view {
            RadarView::Full => full_scale.is_some(),
            RadarView::Mini => true,
        };
        if !ready {
            *visibility = Visibility::Hidden;
            continue;
        }

        match rocks[view][kind].get(assigned[view][kind]) {
            Some(position) => {
                *visibility = Visibility::Inherited;
                transform.translation = vec3(position.x, position.y, dot.view.rock_z());
                // Le mesh fait un rayon de `1.` : le scale est le **rayon monde**
                // du rocher, donc sa taille à l'écran suit l'échelle de la vue.
                transform.scale = Vec3::splat(dot.kind.radius());
                assigned[view][kind] += 1;
            }
            None => *visibility = Visibility::Hidden,
        }
    }

    // Complète le pool là où il manquait des points.
    for view in VIEWS {
        if view == RadarView::Full && full_scale.is_none() {
            continue;
        }
        for kind in KINDS {
            let positions = &rocks[view.index()][kind_index(kind)];
            let material = match kind {
                AsteroidKind::Normal => visuals.asteroid_material.clone(),
                AsteroidKind::Gold => visuals.gold_asteroid_material.clone(),
            };
            for position in &positions[assigned[view.index()][kind_index(kind)]..] {
                commands.spawn((
                    Mesh2d(visuals.map_dot_mesh.clone()),
                    MeshMaterial2d(material.clone()),
                    RenderLayers::layer(view.layer()),
                    Transform {
                        translation: vec3(position.x, position.y, view.rock_z()),
                        scale: Vec3::splat(kind.radius()),
                        ..default()
                    },
                    Visibility::Inherited,
                    RockDot { view, kind },
                ));
            }
        }
    }
}

/// Vecteurs vides pour les deux types de rocher.
fn empty_rocks() -> [Vec<Vec2>; 2] {
    [Vec::new(), Vec::new()]
}

/// Rochers dont la position nominale tombe dans la fenêtre locale d'une vue,
/// groupés par type.
///
/// `half_extents` est exprimé dans le repère de la caméra (tourné de
/// `radar_camera_angle`), donc le test est un simple encadrement.
fn rocks_in_rect(
    field: &AsteroidField,
    camera_center: Vec2,
    camera_angle: f32,
    half_extents: Vec2,
) -> [Vec<Vec2>; 2] {
    let mut rocks = empty_rocks();
    let center = field.center();
    let elapsed = field.elapsed();

    for slot in field.slots() {
        let position = slot.position_at(center, elapsed);
        let local = rotate(position - camera_center, -camera_angle);
        let radius = slot.kind().radius();
        if local.x.abs() <= half_extents.x + radius && local.y.abs() <= half_extents.y + radius {
            rocks[kind_index(slot.kind())].push(position);
        }
    }

    rocks
}

/// Pose l'indicateur de repère sur le bord du cadre de la minimap, dans la
/// direction du vaisseau (depuis la planète) ou de la planète (depuis le
/// vaisseau).
fn sync_ship_indicator(
    location: Option<Res<PlayerLocation>>,
    players: Query<&Position, With<Player>>,
    mut indicators: Query<(&mut Transform, &mut Visibility), With<ShipIndicator>>,
) {
    let Ok(player) = players.single() else {
        return;
    };
    let Some(location) = location else {
        return;
    };

    let target = match *location {
        PlayerLocation::Planet => SHIP_CENTER,
        PlayerLocation::Ship => crate::game::PLAYER_SPAWN,
    };
    let direction = (target - player.0).normalize_or_zero();
    let center = radar_center(player.0);

    for (mut transform, mut visibility) in &mut indicators {
        if direction == Vec2::ZERO {
            *visibility = Visibility::Hidden;
            continue;
        }

        let position = center + direction * (RADAR_RADIUS * INDICATOR_FRAME_FRACTION);
        *visibility = Visibility::Inherited;
        transform.translation = vec3(position.x, position.y, 1.5);
        transform.rotation = Quat::from_rotation_z(direction.y.atan2(direction.x));
    }
}

fn window_size(window: &Window) -> Vec2 {
    Vec2::new(window.width(), window.height())
}

/// Échelle de la caméra de la carte plein écran : la plus petite dimension de la
/// fenêtre doit couvrir `RADAR_RADIUS` de chaque côté du centre.
///
/// `None` tant que la fenêtre n'a pas de taille (première frame).
fn map_scale(window_size: Vec2) -> Option<f32> {
    let smallest = window_size.min_element();
    (smallest > 0.).then(|| 2. * RADAR_RADIUS / smallest)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::planet::PlanetMaterial;

    /// La verticale locale pointe à l'opposé de la planète, et vaut `+Y` hors
    /// de tout (vaisseau, origine).
    #[test]
    fn local_up_points_away_from_the_planet() {
        assert_eq!(local_up(Vec2::new(0., 10000.)), Vec2::Y);
        assert_eq!(local_up(Vec2::new(10000., 0.)), Vec2::X);
        assert_eq!(local_up(Vec2::ZERO), Vec2::Y, "repli sans direction");
        // Vaisseau : au-dessus de la planète, la gravité locale y est -Y.
        assert_eq!(local_up(Vec2::new(0., 13000.)), Vec2::Y);
    }

    /// La rotation de la caméra radar amène la verticale locale vers le haut de
    /// l'écran, quelle que soit la position du joueur sur l'orbite.
    #[test]
    fn radar_camera_angle_puts_local_up_on_top() {
        for angle in [0.0_f32, 0.7, 1.5, 3.0, -2.2] {
            let up = Vec2::new(angle.cos(), angle.sin());
            let camera_angle = radar_camera_angle(up);
            let screen = rotate(up, -camera_angle);
            assert!(
                (screen - Vec2::Y).length() < 1e-4,
                "up {up:?} → écran {screen:?}"
            );
        }
    }

    /// Pour n'importe quelle fenêtre, la plus petite dimension montre au moins
    /// `RADAR_RADIUS` de chaque côté du centre.
    #[test]
    fn map_scale_covers_the_radar_window() {
        for (width, height) in [(1280., 720.), (720., 1280.), (640., 480.), (300., 300.)] {
            let scale = map_scale(Vec2::new(width, height)).unwrap();
            let half_extent = scale * width.min(height) / 2.;
            assert!(
                (half_extent - RADAR_RADIUS).abs() < 1e-3,
                "fenêtre {width}×{height} : demi-champ {half_extent} ≠ {RADAR_RADIUS}"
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
    /// son échelle constante inscrit exactement le disque de rayon `RADAR_RADIUS`.
    #[test]
    fn minimap_scale_inscribes_the_radar_window() {
        let half_extent = MINIMAP_SCALE * MINIMAP_SIZE_PX / 2.;
        assert!(
            (half_extent - RADAR_RADIUS).abs() < 1e-2,
            "demi-champ {half_extent} ≠ {RADAR_RADIUS}"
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

    /// Le joueur apparaît au tiers bas : le centre de la vue est
    /// `RADAR_PLAYER_OFFSET` au-dessus de lui.
    #[test]
    fn radar_center_sits_above_the_player() {
        let player = Vec2::new(0., 10040.);
        let center = radar_center(player);
        assert!(center.y > player.y);
        assert!((center.y - player.y - RADAR_PLAYER_OFFSET).abs() < 1e-3);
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

    /// Le filtre de fenêtre ne garde que les rochers dans le rectangle local, et
    /// sépare les deux types.
    #[test]
    fn rocks_in_rect_filters_by_the_local_window() {
        let field = AsteroidField::new(crate::game::AsteroidSpawnPlan::default(), Vec2::ZERO);
        // Fenêtre minuscule : quasi rien ne passe.
        let tiny = rocks_in_rect(&field, Vec2::new(0., 10000.), 0., Vec2::splat(1.));
        assert!(tiny[0].is_empty() && tiny[1].is_empty());

        // Fenêtre large : on trouve des rochers, tous dans le rectangle local.
        let half = Vec2::splat(1500.);
        let rocks = rocks_in_rect(&field, Vec2::new(0., 10000.), 0., half);
        let total = rocks[0].len() + rocks[1].len();
        assert!(total > 0, "aucun rocher dans une fenêtre de 3000 u");
        for position in rocks[0].iter().chain(rocks[1].iter()) {
            let local = *position - Vec2::new(0., 10000.);
            assert!(local.x.abs() <= half.x + crate::game::asteroid::GOLD_ASTEROID_RADIUS + 1e-3);
            assert!(local.y.abs() <= half.y + crate::game::asteroid::GOLD_ASTEROID_RADIUS + 1e-3);
        }
    }

    /// Le pool de rochers se remplit puis se stabilise : aucun spawn en régime
    /// établi, et tous les points utilisés sont visibles.
    #[test]
    fn rock_dot_pool_grows_then_settles() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(Assets::<Mesh>::default())
            .insert_resource(Assets::<ColorMaterial>::default())
            .insert_resource(Assets::<PlanetMaterial>::default())
            .init_resource::<Visuals>()
            .insert_resource(AsteroidField::new(
                crate::game::AsteroidSpawnPlan::default(),
                Vec2::ZERO,
            ))
            .add_systems(Update, (follow_radar, sync_rock_dots.after(follow_radar)));

        app.world_mut().spawn((Window::default(), PrimaryWindow));
        app.world_mut().spawn((Player::default(), Position(Vec2::new(0., 10040.))));
        app.world_mut().spawn((MapCamera, RadarAnchored, Transform::default()));

        // Deux frames : la première remplit le pool, la seconde est stable.
        app.update();
        app.update();

        let count = |app: &mut App| {
            app.world_mut()
                .query::<&RockDot>()
                .iter(app.world())
                .count()
        };
        let visible = |app: &mut App| {
            app.world_mut()
                .query::<(&RockDot, &Visibility)>()
                .iter(app.world())
                .filter(|(_, visibility)| **visibility == Visibility::Inherited)
                .count()
        };

        let after_fill = count(&mut app);
        assert!(after_fill > 0, "le pool de rochers doit se remplir");

        app.update();
        assert_eq!(count(&mut app), after_fill, "aucun spawn en régime établi");
        assert!(visible(&mut app) <= after_fill);
        assert!(visible(&mut app) > 0, "des rochers doivent être visibles");
    }
}
