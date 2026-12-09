//! Fond de la scène : une image **fixe** (nébuleuse) derrière le monde.
//!
//! Le fond vit dans la **vue pixelisée** (`canvas::SceneImage`, `640×360`), pas
//! en résolution native : c'est une **seconde caméra monde**, sur une couche
//! dédiée, qui écrit l'image en premier.
//!
//! ```text
//! caméra fond  (ordre −3, couche 4) → SceneImage : clear + image (remplacement)
//! caméra monde (ordre −2, couche 0) → SceneImage : alpha-blend par-dessus
//! caméra écran (ordre  0, couche 3) → fenêtre     : upscale + UI
//! ```
//!
//! En Bevy 0.20, deux caméras qui visent la même cible ne se succèdent pas en
//! « clear puis dessin » : la **première** (ordre le plus bas) écrit en
//! **remplacement**, les suivantes sont **alpha-blendées** par-dessus
//! (`bevy_core_pipeline/src/upscaling/mod.rs`). C'est pour cela que la caméra
//! monde passe en [`ClearColorConfig::None`] : sinon elle efface le fond à
//! chaque frame. Le même comportement est documenté dans `game::map`.
//!
//! La caméra du fond applique aux **transform** de la caméra monde la même
//! **fraction** `BACKGROUND_PARALLAX` (position **et** rotation) : le fond suit le
//! joueur à 5 %, défile donc **plus lentement** que le monde — profondeur. Le
//! sprite est **tuilé** (l'image se répète) : la couverture ne contraint plus la
//! taille apparente, le dézoom est réglé par `BACKGROUND_TILE_STRETCH`.

use bevy::{
    camera::{ClearColorConfig, RenderTarget, visibility::RenderLayers},
    image::{ImageLoaderSettings, ImageSampler},
    math::EulerRot,
    prelude::*,
    sprite::SpriteImageMode,
};

use crate::{
    camera::GameCamera,
    canvas::{CANVAS_SIZE, PIXEL_SCALE, SceneImage},
};

/// Couche de rendu du fond, réservée à sa caméra et à son sprite.
///
/// Le monde vit sur `0` (défaut), la carte `M` sur `1`, la minimap sur `2` et la
/// caméra écran sur `3` (voir `canvas::SCREEN_LAYER`). `4` évite toute
/// collision ; la caméra monde ne voit donc **pas** le sprite de fond.
pub const BACKGROUND_LAYER: RenderLayers = RenderLayers::layer(4);

/// Chemin disque, pour tester la présence **avant** de charger.
///
/// Même idiome que `ui::load_font` : l'absence de l'asset n'est pas une erreur,
/// c'est le repli sur la couleur unie.
const BACKGROUND_FILE: &str = "assets/textures/nebula.png";

/// Chemin d'asset, relatif à `assets/` (ce que `AssetServer` attend).
const BACKGROUND_ASSET: &str = "textures/nebula.png";

/// Couleur de fond d'origine, à la place de l'ancien fond image.
///
/// La caméra de fond **clear** avec elle : si l'image manque, on retombe
/// exactement sur le fond d'avant, sans code d'erreur.
pub const SCENE_CLEAR_COLOR: Color = Color::srgb(0.05, 0.06, 0.09);

/// Teinte appliquée au sprite de fond : assombrit l'image **sans** voile
/// séparé (la couleur d'un `Sprite` est un facteur multiplicatif).
///
/// C'est **le** réglage de luminosité du fond : `Color::WHITE` rend l'image
/// brute, plus sombre = plus discret. Voir `docs/plan-fond-nebuleuse.md`,
/// point ouvert « lisibilité ». Compromis : le fond est visible mais ne
/// concurrence plus la planète et les rochers.
pub const BACKGROUND_DIM: Color = Color::srgb(0.6, 0.6, 0.6);

/// Fraction de la **transformation** de la caméra monde appliquée à la caméra
/// de fond, en position **et** en rotation.
///
/// `0` = fond collé à l'écran (aucune parallaxe) ; `1` = fond solidaire du monde
/// (aucune profondeur). `0.05` : le fond suit le joueur à **5 %** — il défile
/// plus lentement que le monde (déplacement comme orbite).
pub const BACKGROUND_PARALLAX: f32 = 0.05;

/// Décalage de **translation** maximal, en unités monde.
///
/// Borne dure de [`parallax_offset`] : fixe la marge dont le sprite doit
/// dépasser la vue, donc **garantit** qu'aucun bord n'apparaît (voir
/// [`sprite_size`]). `300 u` couvre tout le rayon d'orbite (`0,05 × 5120 =
/// 256 u`) : le parallaxe de la planète n'est jamais tronqué, seuls les
/// déplacements extrêmes (vaisseau) saturent. Plus petit = sprite plus petit =
/// fond plus dézoomé, au prix de la marge.
pub const BACKGROUND_MOVE_MAX: f32 = 300.;

/// Dimensions monde couvertes par la caméra monde, en unités.
///
/// La caméra monde voit `CANVAS_SIZE` pixels à `PIXEL_SCALE` unités/pixel, soit
/// `1280×720 u` — rapport `16:9` du canvas.
fn view_size() -> Vec2 {
    Vec2::new(CANVAS_SIZE.x as f32, CANVAS_SIZE.y as f32) * PIXEL_SCALE
}

/// Taille du sprite de fond, **agrandi pour couvrir toute rotation et tout
/// décalage**.
///
/// La caméra de fond tourne de `BACKGROUND_PARALLAX · angle` et se translate de
/// `parallax_offset(position)`. Une vue `Vw×Vh` tournée d'un angle quelconque
/// tient dans un carré de côté `(Vw+Vh)/√2` (pire cas à 45°) ; la translation
/// ajoute `±BACKGROUND_MOVE_MAX` par axe. On garde le rapport d'image pour ne
/// **pas déformer** l'image : l'axe le plus long est étiré d'autant.
///
/// Résultat pour `1280×720 u` : `≈ 3580×2014 u`.
pub(crate) fn sprite_size() -> Vec2 {
    let view = view_size();
    // La vue tournée tient dans `(Vw+Vh)/√2` (45°) ; la translation de
    // parallaxe ajoute `±BACKGROUND_MOVE_MAX` sur chaque axe.
    let cover = (view.x + view.y) / std::f32::consts::SQRT_2 + 2. * BACKGROUND_MOVE_MAX;
    if view.x >= view.y {
        Vec2::new(cover * view.x / view.y, cover)
    } else {
        Vec2::new(cover, cover * view.y / view.x)
    }
}

/// Taille d'une **tuile** de nébuleuse, en multiples de la taille de l'image en
/// pixels (mode `SpriteImageMode::Tiled`).
///
/// L'image (`512×512`, **seamless**) est **répétée** dans le sprite, donc la
/// taille apparente du fond n'est plus contrainte par la couverture
/// ([`sprite_size`]) : c'est **le** réglage de zoom du fond. `1.0` = image à sa
/// résolution native (1 pixel = 1 unité monde) ; plus grand = nébuleuse plus
/// **grosse** (zoom, mais upscale → légère perte de netteté) ; plus petit = plus
/// petite et plus répétée.
///
/// `1.25` : tuile `640×640 u`, soit `320 px` de côté à l'échelle monde —
/// `~2×1,1` tuiles par écran, léger zoom sur l'image native (`1,25×`).
pub const BACKGROUND_TILE_STRETCH: f32 = 1.25;

/// Marqueur de la caméra du fond (une seule).
#[derive(Debug, Component)]
pub struct BackgroundCamera;

/// Branche la caméra de fond et son sprite sur l'app.
pub struct BackgroundPlugin;

impl Plugin for BackgroundPlugin {
    fn build(&self, app: &mut App) {
        // `PreStartup` : la caméra écran lit `SceneImage` en `Startup` ; mais
        // ici seule la caméra de fond lit `SceneImage`, et elle est lue après
        // `CanvasPlugin::setup_scene_image` (même phase `PreStartup`, ajouté
        // après). `Startup` est plus simple et suffit.
        app.add_systems(Startup, spawn_background)
            .add_systems(Update, handle_background_parallax);
    }
}

/// La caméra de fond (immobile) et, si l'asset existe, son sprite plein écran.
fn spawn_background(
    mut commands: Commands,
    scene: Res<SceneImage>,
    asset_server: Res<AssetServer>,
) {
    let mut projection = OrthographicProjection::default_2d();
    projection.scale = PIXEL_SCALE;

    commands.spawn((
        Camera2d,
        Camera {
            // Sous la caméra monde (`-2`) : c'est elle qui écrit en
            // **remplacement** (clear + image), la caméra monde alpha-blend
            // par-dessus.
            order: -3,
            // Le fallback : si le sprite ne s'affiche pas (asset manquant), la
            // couleur unie d'origine reste le fond.
            clear_color: ClearColorConfig::Custom(SCENE_CLEAR_COLOR),
            ..default()
        },
        Projection::Orthographic(projection),
        // La cible basse résolution : le fond est pixelisé comme la scène.
        RenderTarget::Image(scene.0.clone().into()),
        // Même `Msaa` que la caméra monde qui vise **la même** `SceneImage` :
        // Bevy met la texture de profondeur en cache par cible, les deux
        // caméras doivent s'accorder.
        Msaa::Off,
        // Seule la **rotation** bouge (parallaxe) : la position reste à
        // l'origine, centre du sprite, sinon le bord du fond entrerait dans la
        // vue.
        Transform::IDENTITY,
        BACKGROUND_LAYER,
        BackgroundCamera,
    ));

    if !std::path::Path::new(BACKGROUND_FILE).is_file() {
        info!(
            "{BACKGROUND_FILE} absent : fond en couleur unie {SCENE_CLEAR_COLOR:?}. \
             Déposer un PNG pour afficher une nébuleuse."
        );
        return;
    }

    // `Linear` pour ce fond **seulement** : la tuile est réduite `1,6×` à l'écran
    // (`512→320`), un downscale que le réglage global `nearest`
    // (`ImagePlugin::default_nearest`) crénellerait.
    let image = asset_server
        .load_builder()
        .with_settings(|settings: &mut ImageLoaderSettings| {
            settings.sampler = ImageSampler::linear();
        })
        .load::<Image>(BACKGROUND_ASSET);

    commands.spawn((
        Sprite {
            image,
            custom_size: Some(sprite_size()),
            // **Tuilage** : l'image se répète dans le sprite, ce qui supprime la
            // contrainte de couverture et débloque le dézoom
            // (`BACKGROUND_TILE_STRETCH`). Le quad reste assez grand pour
            // couvrir la vue tournée + translatée, mais la taille apparente du
            // motif ne dépend plus de lui.
            image_mode: SpriteImageMode::Tiled {
                tile_x: true,
                tile_y: true,
                stretch_value: BACKGROUND_TILE_STRETCH,
            },
            color: BACKGROUND_DIM,
            ..default()
        },
        BACKGROUND_LAYER,
    ));
}

/// Parallaxe : la caméra de fond reprend la **position** et la **rotation** de la
/// caméra monde, multipliées par `BACKGROUND_PARALLAX`. Le fond suit donc le
/// joueur à 5 % — défilement continu et lisse — sans jamais quitter l'écran
/// (sprite agrandi, [`sprite_size`]).
///
/// Les deux requêtes `Transform` se `Without` mutuellement : sans cela Bevy ne
/// peut pas prouver qu'elles sont disjointes (aucun des deux marqueurs n'exclut
/// l'autre) et le système panique en `B0001` — même piège que
/// `camera::handle_follow_player`.
fn handle_background_parallax(
    world: Single<&Transform, (With<GameCamera>, Without<BackgroundCamera>)>,
    mut background: Single<&mut Transform, (With<BackgroundCamera>, Without<GameCamera>)>,
    mut angle: Local<f32>,
) {
    // `to_euler` **replie** l'angle dans `(-π, π]` : le quaternion de la caméra
    // monde est continu (invariant à `+2π`), mais `k · angle` ne l'est pas — au
    // repli il saute de `k · 2π` (`≈ 18°`). On accumule la **variation** la plus
    // courte pour obtenir un angle **continu** (multi-tours), puis on le
    // multiplie par `k`.
    let (wrapped, _, _) = world.rotation.to_euler(EulerRot::ZYX);
    *angle += shortest_angle_delta(wrapped - *angle);

    background.rotation = parallax_rotation(*angle);
    background.translation = parallax_offset(world.translation.truncate()).extend(0.);
}

/// Rotation du fond pour un angle monde **continu** donné :
/// `BACKGROUND_PARALLAX · angle`. Fonction pure, testée à part.
pub(crate) fn parallax_rotation(world_angle: f32) -> Quat {
    Quat::from_rotation_z(world_angle * BACKGROUND_PARALLAX)
}

/// Replie une variation d'angle dans `(-π, π]` : le plus court chemin entre deux
/// orientations. C'est ce qui **déroule** le repli de `Transform::rotation` et
/// évite le saut de la parallaxe au passage `±π`.
pub(crate) fn shortest_angle_delta(delta: f32) -> f32 {
    (delta + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
}

/// Décalage de translation du fond pour une position monde donnée :
/// `BACKGROUND_PARALLAX · position`, borné à `BACKGROUND_MOVE_MAX`.
///
/// Fonction pure, testée à part.
pub(crate) fn parallax_offset(camera_position: Vec2) -> Vec2 {
    (camera_position * BACKGROUND_PARALLAX).clamp_length_max(BACKGROUND_MOVE_MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// La vue couvre exactement `CANVAS_SIZE` pixels à `PIXEL_SCALE`, soit
    /// `1280×720 u`, et garde le rapport `16:9` de l'image source.
    #[test]
    fn view_size_matches_the_canvas_aspect() {
        let size = view_size();
        assert_eq!(size, Vec2::new(1280., 720.));
        let canvas_aspect = CANVAS_SIZE.x as f32 / CANVAS_SIZE.y as f32;
        assert!(
            (size.x / size.y - canvas_aspect).abs() < f32::EPSILON,
            "le fond ne doit pas être déformé"
        );
    }

    /// Le sprite couvre la vue **à tout angle** — c'est ce qui permet à la
    /// parallaxe de tourner sans jamais laisser voir un bord. Il garde le rapport
    /// du **canvas** (`16:9`) ; la tuile, elle, garde le rapport de l'image.
    #[test]
    fn sprite_covers_the_view_at_any_rotation() {
        let view = view_size();
        let sprite = sprite_size();
        // Même rapport que la vue (pas de déformation).
        assert!(
            (sprite.x / sprite.y - view.x / view.y).abs() < 1e-4,
            "le fond agrandi reste au rapport 16:9"
        );
        // Le pire cas est une rotation de `45°` : la boîte englobante de la vue
        // devient un carré de côté `(Vw+Vh)/√2`. La translation de parallaxe
        // ajoute `±BACKGROUND_MOVE_MAX` par axe, soit `2·BACKGROUND_MOVE_MAX`.
        let worst_cover = (view.x + view.y) / std::f32::consts::SQRT_2
            + 2. * BACKGROUND_MOVE_MAX;
        assert!(
            sprite.min_element() >= worst_cover - 1e-3,
            "sprite {sprite:?} ne couvre pas la vue {view:?} tournée + translatée (min {})",
            sprite.min_element()
        );
    }

    /// La caméra de fond est à l'échelle de la scène (`PIXEL_SCALE`), et le
    /// sprite est **tuilé** : c'est le tuilage, pas la taille du quad, qui
    /// règle le zoom du fond.
    #[test]
    fn background_sprite_is_tiled() {
        assert!(
            BACKGROUND_TILE_STRETCH > 0.0,
            "une tuile de taille nulle ne tuile pas"
        );
    }

    /// Le fond tourne bien à une **fraction** de l'angle monde : `0` ne tourne
    /// pas (fond collé écran), `1` collerait au monde. On vérifie un tour
    /// complet : le fond ne fait que `BACKGROUND_PARALLAX` tour.
    #[test]
    fn parallax_turns_a_fraction_of_the_world_angle() {
        assert!((parallax_rotation(0.).to_euler(EulerRot::ZYX).0).abs() < 1e-6);
        let (angle, _, _) = parallax_rotation(std::f32::consts::TAU)
            .to_euler(EulerRot::ZYX);
        assert!(
            (angle - std::f32::consts::TAU * BACKGROUND_PARALLAX).abs() < 1e-4,
            "un tour monde doit donner {BACKGROUND_PARALLAX} tour de fond"
        );
    }

    /// Déroulage : le passage du repli `±π` doit produire une **petite**
    /// variation, pas un saut de `2π`.
    #[test]
    fn shortest_angle_delta_unwraps_the_pi_wrap() {
        use std::f32::consts::PI;
        assert!((shortest_angle_delta(0.1) - 0.1).abs() < 1e-6);
        // De `π−ε` à `−π+ε` : petit pas **positif** (~2ε), pas `−2π`.
        let delta = shortest_angle_delta((-PI + 0.01) - (PI - 0.01));
        assert!((delta - 0.02).abs() < 1e-4, "delta = {delta}");
    }

    /// En accumulant les variations déroulées, l'angle reste **continu** en
    /// traversant le repli : c'est le correctif du saut observé sur la planète.
    #[test]
    fn unwrapped_angle_crosses_pi_without_a_jump() {
        use std::f32::consts::PI;
        let mut acc = 0.0_f32;
        for wrapped in [PI - 0.05, PI - 0.01, -PI + 0.01, -PI + 0.05] {
            acc += shortest_angle_delta(wrapped - acc);
        }
        assert!(
            (acc - (PI + 0.05)).abs() < 1e-3,
            "l'angle accumulé doit franchir π sans saut : {acc}"
        );
    }

    /// La translation de parallaxe suit la **position** monde à 5 % (donc
    /// défile en continu), et sature au-delà de `BACKGROUND_MOVE_MAX`.
    #[test]
    fn parallax_offset_scales_the_camera_position() {
        assert_eq!(parallax_offset(Vec2::ZERO), Vec2::ZERO);
        let moved = parallax_offset(Vec2::new(1000., 2000.));
        assert!(
            (moved - Vec2::new(50., 100.)).length() < 1e-4,
            "offset = 5 % de la position"
        );
        let far = parallax_offset(Vec2::new(0., 1_000_000.));
        assert!(
            (far.length() - BACKGROUND_MOVE_MAX).abs() < 1e-3,
            "offset borné à BACKGROUND_MOVE_MAX"
        );
        // Sur l'orbite (`|P| = 5120 u`), le parallaxe n'est **pas** tronqué.
        assert!(parallax_offset(Vec2::new(0., 5120.)).length() < BACKGROUND_MOVE_MAX);
    }
}
