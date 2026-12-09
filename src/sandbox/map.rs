//! Vue carte plein écran (`M`) : le monde vu de loin, **centré sur l'entité
//! pilotée** (le vaisseau si le joueur est à bord, le joueur sinon),
//! **orientation fixe** (axes monde) et **zoomable à la molette**.
//!
//! On reprend la **recette** de `game::map` — une seconde caméra sur une
//! `RenderLayers` dédiée, allumée par `Camera::is_active` — sans en partager le
//! code : le bac à sable est isolé. Le rendu est **réel** : la caméra regarde le
//! monde lui-même, donc les corps célestes sont leurs vrais disques. Des
//! **pastilles** de taille écran constante marquent le joueur et le vaisseau,
//! qui seraient sinon invisibles à l'échelle système (rayon `12 u` < `1 px`).
//!
//! ```text
//! SandboxCamera    (order -2, layer 0)      -> SceneImage 640x360
//! ScreenCamera     (order  0, layer 3)      -> fenêtre : upscale du canvas
//! SandboxMapCamera (order  1, layers [0,1]) -> fenêtre : carte opaque
//! ```
//!
//! **Sur `M` tout s'éteint sauf la carte** — y compris la caméra écran, qui
//! upscale le canvas. Ce n'est pas qu'une économie : Bevy 0.20 ne fait pas
//! « clear puis dessiner » pour des caméras empilées sur une même cible, il les
//! **compose** — la première écrit en **remplacement**, les suivantes sont
//! **alpha-blendées** par-dessus (`bevy_core_pipeline/src/upscaling/mod.rs`,
//! `sorted_camera_index_for_target > 0`). Tant que la caméra écran restait
//! allumée, la carte était donc la seconde et son opacité dépendait d'un
//! mélange au lieu d'un remplacement — le canvas se voyait dessous. En
//! l'éteignant, la carte devient la **seule** caméra de la fenêtre : index `0`,
//! mode remplacement.

use avian2d::prelude::Position;
use bevy::{
    camera::visibility::RenderLayers,
    input::mouse::AccumulatedMouseScroll,
    prelude::*,
    window::PrimaryWindow,
};

use super::{
    MAP_DOT_LAYER,
    camera::SandboxCamera,
    player::SandboxPlayer,
    ship::{Aboard, SandboxShip},
};
use crate::canvas::ScreenCamera;

/// Rayon monde visible au zoom **avant** maximal (vue serrée, `2 000 u` de
/// large).
pub const MAP_MIN_RADIUS: f32 = 1_000.;
/// Rayon monde visible au zoom **arrière** maximal : tout le système (l'orbite
/// de la planète B est à `≈ 21 240 u`).
pub const MAP_MAX_RADIUS: f32 = 25_000.;
/// Facteur d'échelle d'un cran de molette.
const ZOOM_STEP: f32 = 1.2;
/// Nombre de crans de molette au plus pris en compte par frame : une souris en
/// mode « pixel » envoie de grands `delta` et ferait sauter le zoom.
const ZOOM_MAX_LINES: f32 = 3.;
/// Rayon **écran** de la pastille du joueur, en pixels — constant quelle que
/// soit l'échelle.
const DOT_PX: f32 = 5.;
/// Rayon écran de la pastille du vaisseau, un peu plus grosse (c'est un objet
/// plus gros, et elle doit rester distinguable quand on dézoome).
const SHIP_DOT_PX: f32 = 7.;
const MAP_BACKGROUND: Color = Color::srgb(0.04, 0.05, 0.08);
const DOT_COLOR: Color = Color::srgb(0.98, 0.86, 0.25);
const SHIP_DOT_COLOR: Color = Color::srgb(0.40, 0.85, 0.95);

pub struct SandboxMapPlugin;

impl Plugin for SandboxMapPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MapOpen>()
            .init_resource::<MapZoom>()
            .add_systems(Startup, spawn_map)
            // `M` et la molette sont lus dans `Update`, **pas** `FixedUpdate` :
            // `AccumulatedMouseScroll` est remis à zéro à chaque frame de rendu,
            // un cran lu depuis le pas fixe pourrait tomber dans le vide.
            .add_systems(Update, (toggle_map, zoom_map))
            // Après le pas fixe : `Position` est à jour.
            .add_systems(PostUpdate, (sync_map_cameras, update_map_view).chain());
    }
}

/// La carte est-elle ouverte ?
///
/// Lue par `player_control` pour **geler le joueur à pied** tant qu'elle est
/// affichée (le monde, lui, continue de tourner). Le **vaisseau piloté**, lui,
/// garde ses commandes : c'est un engin de navigation, et la carte son
/// instrument — on pilote en la consultant (`ship::ship_control`).
#[derive(Resource, Default)]
pub struct MapOpen(pub bool);

/// Zoom courant : le **rayon monde** visible autour du joueur.
#[derive(Resource)]
pub struct MapZoom {
    pub radius: f32,
}

impl Default for MapZoom {
    fn default() -> Self {
        Self {
            radius: MAP_MAX_RADIUS,
        }
    }
}

/// La caméra de la carte.
#[derive(Component)]
pub struct SandboxMapCamera;

/// Ce que marque une pastille de la carte.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapDot {
    Player,
    Ship,
}

/// Caméra carte (opaque, inactive au départ) + pastille du joueur.
fn spawn_map(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    let mut projection = OrthographicProjection::default_2d();
    // Valeur de départ seulement : `update_map_view` la recalcule depuis la
    // taille de la fenêtre (absente en test headless).
    projection.scale = map_scale(Vec2::splat(720.), MAP_MAX_RADIUS);

    commands.spawn((
        Camera2d,
        Camera {
            // Au-dessus de la caméra écran : la carte est opaque et la recouvre
            // entièrement quand elle est active.
            order: 1,
            clear_color: ClearColorConfig::Custom(MAP_BACKGROUND),
            // Éteinte au démarrage : le monde s'affiche tant qu'on n'a pas
            // appuyé sur `M`.
            is_active: false,
            ..default()
        },
        Projection::Orthographic(projection),
        // Comme `ScreenCamera` : une caméra qui vise **la fenêtre** doit
        // s'accorder sur le nombre d'échantillons — Bevy met la texture de
        // profondeur en cache par `camera.target` (voir `canvas.rs`).
        Msaa::Sample4,
        // Le monde (couche `0`) **et** la pastille (couche `MAP_DOT_LAYER`, que
        // la caméra monde ne voit pas).
        RenderLayers::from_layers(&[0, MAP_DOT_LAYER]),
        Transform::default(),
        SandboxMapCamera,
    ));

    // Rayon **unité** : c'est `Transform.scale` qui lui donne sa taille écran
    // constante, recalculée chaque frame par `update_map_view`.
    commands.spawn((
        Mesh2d(meshes.add(Circle::new(1.))),
        MeshMaterial2d(materials.add(ColorMaterial::from(DOT_COLOR))),
        // Au-dessus des corps célestes (z = 0).
        Transform::from_xyz(0., 0., 1.),
        RenderLayers::layer(MAP_DOT_LAYER),
        MapDot::Player,
    ));

    commands.spawn((
        Mesh2d(meshes.add(Circle::new(1.))),
        MeshMaterial2d(materials.add(ColorMaterial::from(SHIP_DOT_COLOR))),
        Transform::from_xyz(0., 0., 1.),
        RenderLayers::layer(MAP_DOT_LAYER),
        MapDot::Ship,
    ));
}

/// `M` ouvre / ferme la carte ; à l'ouverture, le zoom revient à la vue
/// **système** (déterministe).
fn toggle_map(
    keyboard: Res<ButtonInput<KeyCode>>,
    mut open: ResMut<MapOpen>,
    mut zoom: ResMut<MapZoom>,
) {
    if !keyboard.just_pressed(KeyCode::KeyM) {
        return;
    }
    open.0 = !open.0;
    if open.0 {
        zoom.radius = MAP_MAX_RADIUS;
    }
}

/// Molette : resserre / élargit la vue, bornée à `[MIN, MAX]`.
fn zoom_map(
    scroll: Res<AccumulatedMouseScroll>,
    open: Res<MapOpen>,
    mut zoom: ResMut<MapZoom>,
) {
    if !open.0 || scroll.delta.y == 0. {
        return;
    }
    let lines = scroll.delta.y.clamp(-ZOOM_MAX_LINES, ZOOM_MAX_LINES);
    zoom.radius = zoom_after_scroll(zoom.radius, lines);
}

/// Éteint **tout** ce qui n'est pas la carte quand elle est ouverte, et
/// réciproquement.
///
/// La caméra écran en fait partie : c'est elle qui upscale le canvas vers la
/// fenêtre. La laisser allumée aurait deux effets — dessiner inutilement sous
/// une surcouche opaque, et surtout faire de la carte la **seconde** caméra de
/// la fenêtre, donc une caméra **alpha-blendée** au lieu d'une caméra qui
/// remplace (voir la doc du module).
fn sync_map_cameras(
    open: Res<MapOpen>,
    mut cameras: Query<
        (&mut Camera, Has<SandboxMapCamera>),
        Or<(With<SandboxCamera>, With<SandboxMapCamera>, With<ScreenCamera>)>,
    >,
) {
    for (mut camera, is_map) in &mut cameras {
        camera.is_active = is_map == open.0;
    }
}

/// Centre la carte sur l'**entité pilotée** (orientation **fixe** : aucune
/// rotation), règle l'échelle visible et la taille écran des pastilles.
fn update_map_view(
    zoom: Res<MapZoom>,
    window: Query<&Window, With<PrimaryWindow>>,
    players: Query<(&Position, Option<&Aboard>), With<SandboxPlayer>>,
    ships: Query<&Position, With<SandboxShip>>,
    mut camera: Query<(&mut Transform, &mut Projection), With<SandboxMapCamera>>,
    // `Without<SandboxMapCamera>` : disjoint de la requête ci-dessus (B0001).
    mut dots: Query<(&mut Transform, &MapDot), Without<SandboxMapCamera>>,
) {
    let Ok((mut transform, mut projection)) = camera.single_mut() else {
        return;
    };
    let Projection::Orthographic(ortho) = &mut *projection else {
        return;
    };

    // Sans fenêtre (test headless), on garde l'échelle posée au spawn.
    if let Ok(window) = window.single() {
        ortho.scale = map_scale(
            Vec2::new(window.resolution.width(), window.resolution.height()),
            zoom.radius,
        );
    }

    let Ok((player_position, aboard)) = players.single() else {
        return;
    };
    let ship_position = ships.single().ok().map(|position| position.0);
    // À bord, la carte se cale sur le vaisseau : le joueur y est « dedans ».
    let piloted = aboard.and_then(|aboard| ships.get(aboard.0).ok().map(|p| p.0));

    let focus = piloted.unwrap_or(player_position.0);
    transform.translation.x = focus.x;
    transform.translation.y = focus.y;

    // Pastilles de taille écran **constante** : rayon monde = `px · échelle`.
    for (mut dot, kind) in &mut dots {
        let (position, radius_px) = match kind {
            MapDot::Player => (player_position.0, DOT_PX),
            MapDot::Ship => match ship_position {
                Some(position) => (position, SHIP_DOT_PX),
                None => continue,
            },
        };
        dot.translation.x = position.x;
        dot.translation.y = position.y;
        dot.scale = Vec3::splat(radius_px * ortho.scale);
    }
}

/// Échelle orthographique pour que le rayon `radius` tienne dans la **plus
/// petite** dimension de la fenêtre (comme `game::map::map_scale`).
fn map_scale(window_size: Vec2, radius: f32) -> f32 {
    let smallest = window_size.x.min(window_size.y);
    if smallest > 0. {
        2. * radius / smallest
    } else {
        1.
    }
}

/// Nouveau rayon visible après `lines` crans de molette (positif = zoom avant,
/// donc rayon plus **petit**), borné à `[MAP_MIN_RADIUS, MAP_MAX_RADIUS]`.
fn zoom_after_scroll(radius: f32, lines: f32) -> f32 {
    (radius * ZOOM_STEP.powf(-lines)).clamp(MAP_MIN_RADIUS, MAP_MAX_RADIUS)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Le rayon visible tient dans la plus petite dimension, et une fenêtre
    /// nulle ne divise pas par zéro.
    #[test]
    fn map_scale_fits_the_radius_in_the_smaller_dimension() {
        let window = Vec2::new(1280., 720.);
        let scale = map_scale(window, MAP_MAX_RADIUS);
        // 16:9 : c'est la hauteur qui contraint.
        assert!((scale - 2. * MAP_MAX_RADIUS / 720.).abs() < 1e-3, "{scale}");
        // Le rayon tient bien verticalement.
        assert!(MAP_MAX_RADIUS <= window.y * scale / 2. + 1e-3);
        // Fenêtre nulle : échelle de secours.
        assert_eq!(map_scale(Vec2::ZERO, MAP_MAX_RADIUS), 1.);
    }

    /// La molette change le rayon dans le bon sens.
    #[test]
    fn zooming_in_shrinks_the_visible_radius() {
        assert!(zoom_after_scroll(10_000., 1.) < 10_000.);
        assert!(zoom_after_scroll(10_000., -1.) > 10_000.);
    }

    /// Le zoom ne sort jamais de `[MIN, MAX]`.
    #[test]
    fn zoom_is_clamped_both_ways() {
        let mut radius = MAP_MAX_RADIUS;
        for _ in 0..500 {
            radius = zoom_after_scroll(radius, 1.);
        }
        assert!((radius - MAP_MIN_RADIUS).abs() < 1e-3, "plancher : {radius}");

        for _ in 0..500 {
            radius = zoom_after_scroll(radius, -1.);
        }
        assert!((radius - MAP_MAX_RADIUS).abs() < 1e-3, "plafond : {radius}");
    }

    /// Carte ouverte : les commandes sont **gelées** (le joueur n'accélère pas) ;
    /// carte fermée, il accélère. Montage minimal, sans gravité ni orbites.
    #[test]
    fn map_locks_player_controls() {
        use crate::{
            physics::{PhysicsPlugin, finish_avian, fixed_step},
            sandbox::{
                GroundContact, PLAYER_GROUP, SOLID_GROUP,
                player::{PLAYER_RADIUS, SandboxPlayerPlugin},
                transport::GroundProbe,
            },
        };
        use avian2d::prelude::*;

        fn velocity_after(map_open: bool) -> Vec2 {
            let mut app = App::new();
            app.add_plugins(MinimalPlugins)
                .init_resource::<ButtonInput<KeyCode>>()
                .add_plugins(PhysicsPlugin {
                    show_debug_gizmo: false,
                })
                .add_plugins(SandboxPlayerPlugin);
            // `SandboxPlayerPlugin` lit `MapOpen` mais ne l'initialise pas : il
            // appartient à `SandboxMapPlugin`, absent de ce montage minimal.
            app.init_resource::<MapOpen>();
            app.world_mut().resource_mut::<MapOpen>().0 = map_open;
            finish_avian(&mut app);

            // Sol statique sous le joueur.
            app.world_mut().spawn((
                RigidBody::Static,
                Collider::circle(200.),
                Position(Vec2::ZERO),
                Rotation::IDENTITY,
                CollisionLayers::from_bits(SOLID_GROUP, SOLID_GROUP | PLAYER_GROUP),
            ));
            let player = app
                .world_mut()
                .spawn((
                    SandboxPlayer::default(),
                    GroundContact::default(),
                    GroundProbe::new(PLAYER_RADIUS),
                    RigidBody::Dynamic,
                    Collider::circle(PLAYER_RADIUS),
                    Position(Vec2::new(0., 200. + PLAYER_RADIUS)),
                    Rotation::IDENTITY,
                    LinearVelocity::ZERO,
                    CollisionLayers::from_bits(PLAYER_GROUP, SOLID_GROUP | PLAYER_GROUP),
                    LockedAxes::ROTATION_LOCKED,
                ))
                .id();

            // On maintient `D` (le contrôle lit `pressed`, pas `just_pressed`).
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.reset_all();
            keys.press(KeyCode::KeyD);

            for _ in 0..30 {
                fixed_step(&mut app);
            }

            app.world().get::<LinearVelocity>(player).unwrap().0
        }

        assert!(
            velocity_after(false).x > 50.,
            "carte fermée, le joueur doit marcher"
        );
        assert!(
            velocity_after(true).x.abs() < 1.,
            "carte ouverte, le joueur doit être gelé"
        );
    }
}
