use bevy::prelude::*;

use crate::physics::PhysicsPlugin;

#[cfg(all(feature = "bench", not(feature = "sandbox")))]
mod bench;
#[cfg(not(feature = "sandbox"))]
mod background;
#[cfg(not(feature = "sandbox"))]
mod camera;
mod canvas;
#[cfg(not(feature = "sandbox"))]
pub mod game;
#[cfg(not(feature = "sandbox"))]
mod input;
mod physics;
#[cfg(not(feature = "sandbox"))]
mod profile;
#[cfg(not(feature = "sandbox"))]
pub mod ui;
pub mod utils;

// Bac à sable « gravité à la Outer Wilds » : un monde multi-corps **à part**,
// monté à la place du jeu quand la feature `sandbox` est active. Voir
// `docs/plan-sandbox-gravite.md`.
#[cfg(feature = "sandbox")]
mod sandbox;

#[cfg(not(feature = "sandbox"))]
use bevy_hanabi::HanabiPlugin;
#[cfg(not(feature = "sandbox"))]
use crate::{
    background::BackgroundPlugin,
    camera::GameCameraPlugin,
    game::GamePlugin,
    input::{LocalInput, update_local_input},
    profile::LocalPlayerProfile,
};

fn main() {
    // Scènes de test « combien d'astéroïdes » : `--asteroids N` et le vsync
    // coupé (voir `docs/bench.md`). Sans la feature `bench`, rien de tout cela
    // n'est compilé et le binaire est le jeu livré.
    #[cfg(all(feature = "bench", not(feature = "sandbox")))]
    let bench_config = bench::BenchConfig::from_args(std::env::args());

    // `ImagePlugin::default_nearest()` : sans lui, l'upscale du canvas interpole
    // et le pixel art devient flou.
    #[cfg(feature = "sandbox")]
    let default_plugins = DefaultPlugins.set(ImagePlugin::default_nearest());
    #[cfg(all(not(feature = "sandbox"), feature = "bench"))]
    let default_plugins = DefaultPlugins
        .set(ImagePlugin::default_nearest())
        .set(bench::window_plugin());
    #[cfg(all(not(feature = "sandbox"), not(feature = "bench")))]
    let default_plugins = DefaultPlugins.set(ImagePlugin::default_nearest());

    let mut app = App::new();

    // Bac à sable : sa propre scène, aucun plugin de gameplay du jeu livré.
    #[cfg(feature = "sandbox")]
    app.add_plugins((
        default_plugins,
        PhysicsPlugin {
            show_debug_gizmo: false,
        },
        canvas::CanvasPlugin,
        sandbox::SandboxPlugin,
    ));

    // Jeu livré, inchangé.
    #[cfg(not(feature = "sandbox"))]
    app.add_plugins((
        default_plugins,
        HanabiPlugin,
        PhysicsPlugin {
            show_debug_gizmo: false,
        },
        GameCameraPlugin,
        canvas::CanvasPlugin,
        BackgroundPlugin,
        GamePlugin,
    ))
    // `Time<Fixed>` est réglé sur `FIXED_DT` par `PhysicsPlugin` : un tick
    // fixe = un pas physique.
    .init_resource::<LocalInput>()
    .init_resource::<LocalPlayerProfile>()
    .add_systems(FixedPreUpdate, update_local_input);

    // Écrit *après* l'ajout des plugins : `GamePlugin` fait
    // `init_resource::<AsteroidSpawnPlan>` (`Default`), un plan déjà posé
    // n'aurait pas été réécrit par lui.
    #[cfg(all(feature = "bench", not(feature = "sandbox")))]
    {
        app.insert_resource(bench_config)
            .insert_resource(bench_config.plan())
            .add_plugins(bench::BenchDiagnosticsPlugin);
    }

    app.run();
}

#[cfg(all(test, not(feature = "sandbox")))]
mod tests {
    use super::*;
    use crate::physics::{finish_avian, fixed_step};
    use avian2d::prelude::Position;
    use bevy::{
        asset::AssetPlugin,
        input::mouse::AccumulatedMouseScroll,
        window::{PrimaryWindow, Window},
    };

    /// Montage **réel** de l'app (sans le rendu), en version headless.
    ///
    /// Il initialise tous les systèmes, donc il attrape les conflits d'accès
    /// B0001 qu'un `cargo check` ne voit pas. Réutilisé par le fumage et par le
    /// banc headless.
    fn headless_app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(AssetPlugin::default())
            .init_asset::<Mesh>()
            .init_asset::<ColorMaterial>()
            .init_asset::<bevy_hanabi::EffectAsset>()
            // `CanvasPlugin::setup_scene_image` crée une `Image` cible de rendu
            // dès `PreStartup` : le type doit être initialisé sans rendu.
            .init_asset::<Image>()
            // L'avatar du joueur est un `Sprite` à atlas : le layout de la
            // planche de marche vit dans `Assets<TextureAtlasLayout>`, un type
            // enregistré par `ImagePlugin` — absent d'un montage headless.
            .init_asset::<bevy::image::TextureAtlasLayout>()
            // `UiPlugin::load_font` charge un `Font` : le type doit être
            // initialisé même si aucun `TextPlugin` (donc aucun loader `.ttf`)
            // n'est présent en headless.
            .init_asset::<bevy::text::Font>()
            .add_plugins(PhysicsPlugin {
                show_debug_gizmo: false,
            })
            .add_plugins(GameCameraPlugin)
            .add_plugins(canvas::CanvasPlugin)
            .add_plugins(crate::background::BackgroundPlugin)
            .add_plugins(GamePlugin)
            // `UiPlugin` installe `SfxPlugin`, qui ajoute
            // `play_queued_audio_system` : ce système exige les ressources
            // d'`AudioPlugin` (`AudioOutput`, `GlobalVolume`...). Sans lui, ce
            // test headless paniquerait sur ressource manquante.
            .add_plugins(bevy::audio::AudioPlugin::default())
            .init_resource::<LocalInput>()
            .init_resource::<LocalPlayerProfile>()
            // `InputPlugin` n'est pas dans `MinimalPlugins` : on pose les
            // ressources d'entrée à la main pour l'entrée et la carte. La molette
            // sert au changement d'arme (`handle_weapon_switch`).
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<AccumulatedMouseScroll>()
            .add_systems(FixedPreUpdate, update_local_input);
        finish_avian(&mut app);

        // Une fenêtre primaire : la carte et l'entrée la lisent.
        app.world_mut().spawn((Window::default(), PrimaryWindow));
        app
    }

    /// Fume-teste le montage **réel** de l'app (sans le rendu), en version
    /// headless : il initialise tous les systèmes, donc il attrape les conflits
    /// d'accès B0001 qu'un `cargo check` ne voit pas.
    ///
    /// C'est le garde-fou de la carte : sa seconde caméra a déjà forcé
    /// `handle_follow_player` à rendre ses requêtes prouvablement disjointes.
    #[test]
    fn app_starts_without_query_conflicts() {
        let mut app = headless_app();

        // Plan réduit : le montage réel ferait naître `25 600` rochers, ce qui
        // est inutilement lent pour un simple fumage. Le défaut est couvert par
        // les tests de répartition de `game::asteroid`.
        app.insert_resource(crate::game::AsteroidSpawnPlan::from_total(64));

        // `Startup` / `PostStartup`, puis un tick fixe, puis `Update` : de quoi
        // initialiser chaque système au moins une fois.
        app.update();
        fixed_step(&mut app);
        app.update();
    }

    /// Le montage du canvas pixel-perfect, prouvé sans fenêtre.
    ///
    /// Un agent ne valide jamais un rendu à l'œil (`AGENTS.md`) : ce test est la
    /// preuve **lisible** que le monde rend dans une image basse résolution, que
    /// la caméra écran — et elle seule — porte l'UI, et que la caméra monde est
    /// bien à `PIXEL_SCALE` unités par pixel du canvas.
    #[test]
    fn canvas_is_a_low_resolution_render_target() {
        use crate::canvas::{PIXEL_SCALE, SCREEN_LAYER, ScreenCamera};
        use crate::camera::GameCamera;
        use bevy::{
            camera::{RenderTarget, visibility::RenderLayers},
            ui::IsDefaultUiCamera,
        };

        let mut app = headless_app();
        // Plan réduit : on ne teste pas la ceinture ici.
        app.insert_resource(crate::game::AsteroidSpawnPlan::from_total(64));
        app.update();

        // Une seule caméra écran, sur la couche dédiée, et c'est elle qui cible
        // l'UI (sinon le HUD rendrait dans le canvas, illisible).
        let screen_cameras = app
            .world_mut()
            .query_filtered::<Entity, With<ScreenCamera>>()
            .iter(app.world())
            .collect::<Vec<_>>();
        assert_eq!(screen_cameras.len(), 1, "exactement une caméra écran");
        let screen = screen_cameras[0];
        assert!(
            app.world().get::<IsDefaultUiCamera>(screen).is_some(),
            "la caméra écran doit porter l'UI"
        );
        assert_eq!(app.world().get::<RenderLayers>(screen), Some(&SCREEN_LAYER));

        // La caméra de jeu rend dans une image, pas la fenêtre, sans antialiasing
        // multi-échantillons (sinon les bords de pixel seraient lissés), et à
        // l'échelle monde par pixel du canvas.
        let world_camera = app
            .world_mut()
            .query_filtered::<Entity, With<GameCamera>>()
            .single(app.world())
            .expect("la caméra de jeu doit exister");
        assert!(matches!(
            app.world().get::<RenderTarget>(world_camera),
            Some(RenderTarget::Image(_))
        ));
        assert_eq!(
            app.world().get::<Msaa>(world_camera),
            Some(&Msaa::Off)
        );
        let Projection::Orthographic(ortho) = app
            .world()
            .get::<Projection>(world_camera)
            .expect("la caméra monde doit avoir une projection")
        else {
            panic!("projection orthographique attendue");
        };
        assert_eq!(ortho.scale, PIXEL_SCALE);

        // Aucun sprite sur la couche monde (`0`) **sauf le joueur** : la scène
        // reste mesh, à l'exception de l'avatar du joueur (deux PNG, voir
        // `docs/plan-sprite-joueur.md`). Le canvas (`3`) et le fond (`4`) sont
        // les deux autres sprites, chacun sur sa couche dédiée ; la caméra monde
        // (couche 0 par défaut) ne rend pas les leurs.
        let sprites = app
            .world_mut()
            .query_filtered::<&RenderLayers, With<Sprite>>()
            .iter(app.world())
            .collect::<Vec<_>>();
        assert_eq!(
            sprites.len(),
            3,
            "canvas, fond et joueur sont les seuls sprites"
        );
        assert!(sprites.contains(&&SCREEN_LAYER), "le canvas est sur la couche écran");
        assert!(
            sprites.contains(&&crate::background::BACKGROUND_LAYER),
            "le fond est sur sa couche dédiée"
        );
        // Le joueur porte `RenderLayers` **explicitement** : sans ce composant,
        // il échapperait à ce test tout en restant dans la scène.
        assert_eq!(
            sprites
                .iter()
                .filter(|layers| ***layers == RenderLayers::layer(0))
                .count(),
            1,
            "le joueur est le seul sprite de la couche monde (`0`)"
        );

        // Invariant anti-crash : Bevy cache la texture de profondeur par
        // `camera.target` (`bevy_core_pipeline::core_2d`), donc toutes les
        // caméras qui visent **la fenêtre** doivent partager le même `Msaa`.
        // Un `Msaa::Off` sur la caméra écran face aux radars en `Sample4` a
        // déjà fait tomber le rendu (incompatibilité de nombre d'échantillons).
        let mut window_msaa: Option<Msaa> = None;
        let mut cameras = app.world_mut().query::<(&Msaa, &RenderTarget)>();
        for (msaa, target) in cameras.iter(app.world()) {
            if matches!(target, RenderTarget::Image(_)) {
                continue;
            }
            match window_msaa {
                None => window_msaa = Some(*msaa),
                Some(existing) => assert_eq!(
                    existing, *msaa,
                    "les caméras qui visent la fenêtre doivent partager le même Msaa"
                ),
            }
        }
        assert!(window_msaa.is_some(), "au moins une caméra vise la fenêtre");
    }

    /// Le fond nébuleuse est un **invariant de montage**, prouvé sans œil.
    ///
    /// Ce test fixe les trois choses qu'un rendu casserait en silence : (1) la
    /// caméra de fond est sous la caméra monde et écrit la même `SceneImage`,
    /// (2) la caméra monde **n'efface plus** sa cible — sinon elle efface le fond
    /// (cf. `game::map` sur le remplacement/alpha-blend de Bevy 0.20), et (3) le
    /// sprite de fond couvre la vue exacte, sans déformation.
    #[test]
    fn background_is_a_parallax_camera_under_the_world_camera() {
        use crate::{
            background::{BACKGROUND_LAYER, BackgroundCamera},
            camera::GameCamera,
        };
        use bevy::camera::{ClearColorConfig, RenderTarget, visibility::RenderLayers};

        let mut app = headless_app();
        // Plan réduit : on ne teste pas la ceinture ici.
        app.insert_resource(crate::game::AsteroidSpawnPlan::from_total(64));
        app.update();

        let world_camera = app
            .world_mut()
            .query_filtered::<Entity, With<GameCamera>>()
            .single(app.world())
            .expect("la caméra de jeu doit exister");
        let world_order = app
            .world()
            .get::<Camera>(world_camera)
            .expect("la caméra monde doit porter `Camera`")
            .order;

        // La caméra monde n'efface plus : c'est la caméra de fond (plus basse)
        // qui écrit en remplacement, après quoi la monde alpha-blend par-dessus.
        assert!(
            matches!(
                app.world().get::<Camera>(world_camera).unwrap().clear_color,
                ClearColorConfig::None
            ),
            "la caméra monde ne doit pas effacer le fond"
        );

        let background_camera = app
            .world_mut()
            .query_filtered::<Entity, With<BackgroundCamera>>()
            .single(app.world())
            .expect("la caméra de fond doit exister");
        let camera = app.world().get::<Camera>(background_camera).unwrap();
        assert!(
            camera.order < world_order,
            "le fond ({}) doit passer avant la caméra monde ({world_order})",
            camera.order
        );
        assert!(
            !matches!(camera.clear_color, ClearColorConfig::None),
            "la caméra de fond doit effacer sa cible (sinon elle ne remplit rien)"
        );
        assert!(matches!(
            app.world().get::<RenderTarget>(background_camera),
            Some(RenderTarget::Image(_))
        ));
        // Même cible `Image` que la caméra monde → même `Msaa` obligatoire.
        assert_eq!(app.world().get::<Msaa>(background_camera), Some(&Msaa::Off));
        assert_eq!(
            app.world().get::<RenderLayers>(background_camera),
            Some(&BACKGROUND_LAYER)
        );

        // Le sprite de fond couvre la vue **avec marge** pour la parallaxe
        // (rotation + translation, `background::sprite_size`), au rapport 16:9.
        let mut query = app
            .world_mut()
            .query_filtered::<(&Sprite, &RenderLayers), ()>();
        let fond = query
            .iter(app.world())
            .find(|(_, layers)| **layers == BACKGROUND_LAYER)
            .expect("le sprite de fond doit exister (l'asset est présent)");
        assert_eq!(fond.0.custom_size, Some(crate::background::sprite_size()));
    }

    /// Banc **headless** : coût du **pas fixe** selon le nombre de rochers.
    ///
    /// Un agent ne lance pas la fenêtre du jeu (`AGENTS.md`) ; ce banc mesure
    /// donc la **physique** sans fenêtre — c'est le suspect n°1 (`25 600` corps
    /// dynamiques). Il ne dit rien du **rendu**, qui reste une mesure fenêtrée
    /// réservée au propriétaire.
    ///
    /// À lancer à la main, en release :
    /// ```text
    /// cargo t --release --bins -- --ignored --nocapture asteroid_fixed_step_cost
    /// ```
    #[test]
    #[ignore = "banc : cargo t --release --bins -- --ignored --nocapture asteroid_fixed_step_cost"]
    fn asteroid_fixed_step_cost() {
        use std::time::Instant;

        for n in [1280usize, 5120, 12_800, 25_600] {
            let mut app = headless_app();
            app.insert_resource(crate::game::AsteroidSpawnPlan::from_total(n));

            // `Startup` + `PostStartup` (naissance des rochers), puis un tick de
            // rafraîchissement pour vider les commandes différées.
            app.update();
            app.update();

            // Le jeu démarre **amarré au vaisseau** ; le streaming étant relatif
            // au joueur, on le pose sur la ceinture pour que les rochers se
            // matérialisent.
            let player = app
                .world_mut()
                .query_filtered::<Entity, With<crate::game::player::Player>>()
                .single(app.world())
                .expect("le joueur doit exister");
            app.world_mut().get_mut::<Position>(player).unwrap().0 =
                Vec2::new(crate::game::PLANET_RADIUS + 300., 0.);

            // Laisse le champ se remplir (période de réévaluation = 0.25 s).
            for _ in 0..30 {
                fixed_step(&mut app);
            }

            let entities = app.world().entities().len();

            let steps = 240;
            let mut total = 0f32;
            let mut worst = 0f32;
            for _ in 0..steps {
                let start = Instant::now();
                fixed_step(&mut app);
                let ms = start.elapsed().as_secs_f32() * 1000.;
                total += ms;
                worst = worst.max(ms);
            }

            println!(
                "N={n:>6} | entities={entities:>6} | fixed-step avg {:.3}ms | max {:.3}ms",
                total / steps as f32,
                worst
            );
        }
    }
}
