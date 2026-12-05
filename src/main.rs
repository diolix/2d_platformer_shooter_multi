use bevy::prelude::*;
use bevy_hanabi::HanabiPlugin;

use crate::{
    camera::GameCameraPlugin,
    game::GamePlugin,
    input::{LocalInput, update_local_input},
    physics::PhysicsPlugin,
    profile::LocalPlayerProfile,
};

#[cfg(feature = "bench")]
mod bench;
mod camera;
pub mod game;
mod input;
mod physics;
mod profile;
pub mod ui;
pub mod utils;

fn main() {
    // Scènes de test « combien d'astéroïdes » : `--asteroids N` et le vsync
    // coupé (voir `docs/bench.md`). Sans la feature `bench`, rien de tout cela
    // n'est compilé et le binaire est le jeu livré.
    #[cfg(feature = "bench")]
    let bench_config = bench::BenchConfig::from_args(std::env::args());

    #[cfg(feature = "bench")]
    let default_plugins = DefaultPlugins.set(bench::window_plugin());
    #[cfg(not(feature = "bench"))]
    let default_plugins = DefaultPlugins;

    let mut app = App::new();
    app.add_plugins((
        default_plugins,
        HanabiPlugin,
        PhysicsPlugin {
            show_debug_gizmo: false,
        },
        GameCameraPlugin,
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
    #[cfg(feature = "bench")]
    {
        app.insert_resource(bench_config)
            .insert_resource(bench_config.plan())
            .add_plugins(bench::BenchDiagnosticsPlugin);
    }

    app.run();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::{finish_avian, fixed_step};
    use bevy::{
        asset::AssetPlugin,
        input::mouse::AccumulatedMouseScroll,
        window::{PrimaryWindow, Window},
    };

    /// Fume-teste le montage **réel** de l'app (sans le rendu), en version
    /// headless : il initialise tous les systèmes, donc il attrape les conflits
    /// d'accès B0001 qu'un `cargo check` ne voit pas.
    ///
    /// C'est le garde-fou de la carte : sa seconde caméra a déjà forcé
    /// `handle_follow_player` à rendre ses requêtes prouvablement disjointes.
    #[test]
    fn app_starts_without_query_conflicts() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(AssetPlugin::default())
            .init_asset::<Mesh>()
            .init_asset::<ColorMaterial>()
            .init_asset::<bevy_hanabi::EffectAsset>()
            // `UiPlugin::load_font` charge un `Font` : le type doit être
            // initialisé même si aucun `TextPlugin` (donc aucun loader `.ttf`)
            // n'est présent en headless.
            .init_asset::<bevy::text::Font>()
            .add_plugins(PhysicsPlugin {
                show_debug_gizmo: false,
            })
            .add_plugins(GameCameraPlugin)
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

        // `Startup` / `PostStartup`, puis un tick fixe, puis `Update` : de quoi
        // initialiser chaque système au moins une fois.
        app.update();
        fixed_step(&mut app);
        app.update();
    }
}
