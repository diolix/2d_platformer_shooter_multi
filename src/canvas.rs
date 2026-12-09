//! Canvas pixel-perfect : le monde rend dans une image basse résolution
//! (`640×360`), une caméra écran l'agrandit d'un facteur **entier** et porte
//! l'UI native.
//!
//! C'est le **cœur** du socle de `../texture-shader` (`src/canvas.rs`), sans
//! l'étage de composition A/C ni son shader : le jeu n'en a pas besoin pour
//! pixeliser, et on garde la police comme seul **asset d'UI** (le fond est une
//! image à part, `src/background.rs`).
//!
//! ```text
//! caméra monde (ordre −2, couche 0) → Image A (640×360, sRGB)
//! caméra écran (ordre  0, couche 3) → fenêtre : upscale entier de A + UI
//! ```
//!
//! La caméra de jeu (`camera::GameCamera`) est la caméra **monde** : elle rend
//! dans `SceneImage` au lieu de la fenêtre, à `PIXEL_SCALE` unités monde par
//! pixel du canvas. La caméra écran, elle, n'est jamais déplacée : elle affiche
//! le canvas centré et les barres noires laissent voir son fond.
//!
//! Motif repris de `bevy-0.20.1/examples/2d/pixel_grid_snap.rs`.

use bevy::{
    camera::visibility::RenderLayers,
    prelude::*,
    render::render_resource::TextureFormat,
    ui::IsDefaultUiCamera,
    window::PrimaryWindow,
};

/// Résolution logique du canvas, en pixels.
///
/// Décision figée : `1280×720` (taille de fenêtre par défaut de Bevy) donne un
/// facteur d'agrandissement entier de `2`, donc un remplissage exact.
pub const CANVAS_SIZE: UVec2 = UVec2::new(640, 360);

/// Unités monde par pixel du canvas pour la caméra de jeu.
///
/// À `2`, la caméra monde voit `640 × 2 = 1280 u` de large : le champ actuel du
/// jeu (qui voyait `1 u` par pixel logique), mais rendu dans une image 640×360.
/// Le joueur (`40×80 u`) fait donc `20×40` pixels de canvas.
pub const PIXEL_SCALE: f32 = 2.;

/// Couche de rendu du canvas, réservée à la caméra écran et à son sprite.
///
/// Le monde vit sur la couche par défaut (`0`), la carte `M` sur `1` et la
/// minimap sur `2` (voir `game::map`). `3` évite toute collision.
pub const SCREEN_LAYER: RenderLayers = RenderLayers::layer(3);

/// L'image basse résolution où la caméra de jeu rend le monde.
///
/// La caméra monde la lit à sa création ([`crate::camera`]), la caméra écran
/// l'affiche via son sprite.
#[derive(Resource)]
pub struct SceneImage(pub Handle<Image>);

/// La caméra qui agrandit le canvas à la résolution native et porte l'UI.
///
/// C'est elle qui reçoit [`IsDefaultUiCamera`] : le HUD, la carte et le menu se
/// dessinent donc en résolution native, pas dans le canvas.
#[derive(Component)]
pub struct ScreenCamera;

/// Branche le canvas pixel-perfect sur l'app.
pub struct CanvasPlugin;

impl Plugin for CanvasPlugin {
    fn build(&self, app: &mut App) {
        app
            // `PreStartup` : la caméra monde (`camera::spawn_camera`, en
            // `Startup`) lit `SceneImage` ; l'image doit exister avant.
            .add_systems(PreStartup, setup_scene_image)
            // `fit_canvas` dès `Startup`, avant le premier pas fixe (`FixedMain`
            // s'exécute avant `Update`) : sinon `input::update_local_input`
            // lirait l'échelle par défaut de la caméra écran et raterait sa
            // visée du premier tick. La fenêtre, elle, est déjà là (spawnée au
            // build de `WindowPlugin`).
            .add_systems(Startup, (spawn_screen_camera, fit_canvas).chain())
            // Chaque frame : gestion des redimensionnements, sans brancher un
            // lecteur d'événement ni dépendre d'un premier `WindowResized`.
            .add_systems(Update, fit_canvas);
    }
}

/// Crée l'image cible de la caméra monde et l'expose en ressource.
fn setup_scene_image(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let scene = images.add(Image::new_target_texture(
        CANVAS_SIZE.x,
        CANVAS_SIZE.y,
        TextureFormat::Bgra8UnormSrgb,
        None,
    ));
    commands.insert_resource(SceneImage(scene));
}

/// La caméra écran (native, porte l'UI) et le sprite plein écran qui affiche le
/// canvas agrandi.
fn spawn_screen_camera(mut commands: Commands, scene: Res<SceneImage>) {
    commands.spawn((
        Camera2d,
        Camera {
            // Au-dessus de la caméra monde (qui rend dans l'image, pas la
            // fenêtre). La minimap (`1`) et la carte (`2`) restent au-dessus de
            // l'UI, comme avant.
            order: 0,
            clear_color: ClearColorConfig::Custom(Color::BLACK),
            ..default()
        },
        // **Sample4 comme la minimap et la carte**, pas `Msaa::Off` : Bevy
        // met en cache la texture de profondeur par `camera.target`
        // (`bevy_core_pipeline::core_2d::prepare_core_2d_depth_textures`), donc
        // toutes les caméras qui visent **la fenêtre** doivent s'accorder sur
        // le nombre d'échantillons, sinon la passe casse (validation wgpu). Le
        // pixel art, lui, se joue dans l'image 640×360 de la caméra monde, qui
        // a sa cible propre et reste en `Msaa::Off`.
        Msaa::Sample4,
        // Sans ce marqueur, `bevy_ui` cible la caméra d'ordre le plus haut
        // (minimap, puis carte) et le HUD s'afficherait dans leurs viewports.
        IsDefaultUiCamera,
        SCREEN_LAYER,
        ScreenCamera,
    ));

    // Le canvas, affiché à sa taille native en pixels canvas : la projection de
    // la caméra écran (`fit_canvas`) le grossit d'un facteur entier.
    commands.spawn((Sprite::from_image(scene.0.clone()), SCREEN_LAYER));
}

/// Agrandit le canvas d'un facteur entier : `scale` de la projection
/// orthographique = `1 / floor(min(w/640, h/360))`. Le canvas reste centré, les
/// bandes non couvertes laissent voir le fond noir de la caméra écran.
fn fit_canvas(
    window: Query<&Window, With<PrimaryWindow>>,
    mut projection: Query<&mut Projection, With<ScreenCamera>>,
) {
    let Ok(window) = window.single() else {
        return;
    };
    let Ok(mut projection) = projection.single_mut() else {
        return;
    };
    let Projection::Orthographic(ortho) = &mut *projection else {
        return;
    };

    let window_size = Vec2::new(window.resolution.width(), window.resolution.height());
    let scale = integer_scale(window_size, CANVAS_SIZE);
    ortho.scale = 1. / scale as f32;
}

/// Facteur d'agrandissement **entier** du canvas.
///
/// `scale = max(1, floor(min(window.x / canvas.x, window.y / canvas.y)))`.
/// Toujours ≥ 1, même si la fenêtre est plus petite que le canvas. Copie de
/// `../texture-shader/src/math.rs::integer_scale`.
fn integer_scale(window: Vec2, canvas: UVec2) -> u32 {
    let ratio_x = window.x / canvas.x as f32;
    let ratio_y = window.y / canvas.y as f32;
    ratio_x.min(ratio_y).floor().max(1.0) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    /// L'agrandissement est toujours entier et vaut au moins `1`.
    #[test]
    fn integer_scale_is_whole_and_at_least_one() {
        assert_eq!(integer_scale(Vec2::new(1280., 720.), CANVAS_SIZE), 2);
        assert_eq!(integer_scale(Vec2::new(1920., 1080.), CANVAS_SIZE), 3);
        // 1366×768 → ×2, avec des bandes verticales.
        assert_eq!(integer_scale(Vec2::new(1366., 768.), CANVAS_SIZE), 2);
        // Fenêtre plus petite que le canvas : on ne descend pas sous 1.
        assert_eq!(integer_scale(Vec2::new(100., 100.), CANVAS_SIZE), 1);
    }
}
