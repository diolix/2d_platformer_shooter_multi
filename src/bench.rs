//! Banc de mesure : **combien d'astéroïdes le jeu encaisse avant de lâcher**.
//!
//! Compilé uniquement sous la feature `bench` (voir `Cargo.toml`) et documenté
//! par `docs/bench.md`. Sans elle, le binaire est exactement le jeu livré et la
//! Definition of Done (`cargo c` / `cargo t`) ne compile pas une ligne d'ici.
//!
//! ## Ce que le banc ne fait pas
//!
//! Il ne mesure rien tout seul, et **un agent ne le lance pas** : `AGENTS.md`
//! réserve la mesure et le jugement visuel au propriétaire du projet. Le banc
//! fournit le montage et les chiffres, l'humain lance `cargo rr --features bench`
//! et lit la sortie.
//!
//! ## Ce qu'il branche
//!
//! - `--asteroids N` remplace le plan de spawn par défaut par un total arbitraire
//!   (voir [`crate::game::AsteroidSpawnPlan::from_total`]).
//! - le **vsync est coupé** : sinon le frame time est plafonné au rafraîchissement
//!   de l'écran et la courbe « coût vs N » se lit en marches.
//! - une ligne de métriques par seconde : fps, frame time (lissé), **`max`** (le
//!   plus long frame time de la seconde, donc le pic), nombre d'entités, et le
//!   temps CPU du **pas fixe** (orbite + Avian + butée de plafond). C'est le pic
//!   qui décide si 60 fps tiennent ; le pas fixe dit si la limite est le rendu ou
//!   la physique.
//!
//! ## Pièges de lecture
//!
//! `entity_count` compte environ **3 entités par rocher** : le rocher plus ses
//! deux points de carte (carte plein écran et minimap, `game::map`). Et si une
//! frame dépasse `FIXED_DT`, Bevy exécute **plusieurs** pas fixes dans la même
//! frame : la chute est une falaise, pas une pente.

use std::time::{Duration, Instant};

use bevy::{
    diagnostic::{DiagnosticsStore, EntityCountDiagnosticsPlugin, FrameTimeDiagnosticsPlugin},
    prelude::*,
    window::{PresentMode, Window, WindowPlugin},
};

use crate::game::AsteroidSpawnPlan;

/// Plafond dur du nombre de rochers demandable par `--asteroids`.
///
/// Au-delà, les graines `u32` de `asteroid_slots_with` finiraient par se tronquer
/// (`cluster * cluster_size + member` casté en `u32`), donc des rochers naîtraient
/// superposés — et une telle scène n'a de toute façon plus rien à voir avec le
/// jeu. La demande est ramenée au plafond avec un `warn!`.
pub const BENCH_MAX_ASTEROIDS: usize = 50_000;

/// Période du rapport de métriques.
const REPORT_PERIOD: Duration = Duration::from_secs(1);

/// Configuration lue sur la ligne de commande.
#[derive(Debug, Clone, Copy, Resource)]
pub struct BenchConfig {
    count: usize,
}

impl BenchConfig {
    /// Lit `--asteroids N` (ou `--asteroids=N`) dans les arguments, en ignorant
    /// le nom du programme.
    ///
    /// Toute autre entrée est ignorée. Une valeur illisible ou nulle laisse le
    /// total **par défaut** (le niveau livré, `1280`), un total trop grand est
    /// ramené au plafond. Dans les deux cas un `warn!` le dit : jamais de
    /// panique, jamais de silence.
    pub fn from_args(args: impl IntoIterator<Item = String>) -> Self {
        let default = AsteroidSpawnPlan::default().total();
        let mut count = default;
        let mut iter = args.into_iter().skip(1);

        while let Some(arg) = iter.next() {
            let Some(rest) = arg.strip_prefix("--asteroids") else {
                continue;
            };

            let value = if let Some(value) = rest.strip_prefix('=') {
                Some(value.to_owned())
            } else if rest.is_empty() {
                iter.next()
            } else {
                warn!("argument inconnu {arg:?} ignoré");
                continue;
            };

            let Some(value) = value else {
                warn!("--asteroids attend un nombre, rien reçu ; {default} rochers");
                continue;
            };

            match value.parse::<usize>() {
                Ok(0) => warn!("--asteroids 0 ignoré (au moins 1) ; {default} rochers"),
                Ok(n) => count = n,
                Err(_) => warn!("--asteroids {value:?} illisible ; {default} rochers"),
            }
        }

        if count > BENCH_MAX_ASTEROIDS {
            warn!(
                "--asteroids {count} dépasse le plafond {BENCH_MAX_ASTEROIDS} ; ramené au plafond"
            );
            count = BENCH_MAX_ASTEROIDS;
        }

        Self { count }
    }

    /// Total demandé, déjà borné au plafond.
    pub fn count(&self) -> usize {
        self.count
    }

    /// Plan de spawn correspondant à ce total.
    pub fn plan(&self) -> AsteroidSpawnPlan {
        AsteroidSpawnPlan::from_total(self.count)
    }
}

/// `WindowPlugin` du banc : vsync **coupé**.
///
/// Sans cela, le frame time est plafonné au rafraîchissement de l'écran : sur un
/// écran 60 Hz, la mesure plafonne à `16.6 ms` et ne montre aucune marge. Le mode
/// normal du jeu garde `AutoVsync`, on ne touche au réglage qu'ici.
pub fn window_plugin() -> WindowPlugin {
    WindowPlugin {
        primary_window: Some(Window {
            present_mode: PresentMode::AutoNoVsync,
            ..default()
        }),
        ..default()
    }
}

/// Diagnostics du banc : fps, frame time, entités, et temps du pas fixe.
pub struct BenchDiagnosticsPlugin;

impl Plugin for BenchDiagnosticsPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            FrameTimeDiagnosticsPlugin::default(),
            EntityCountDiagnosticsPlugin::default(),
        ))
        .init_resource::<FixedStepStopwatch>()
        .init_resource::<BenchReporter>()
        .add_systems(Startup, log_bench_start)
        .add_systems(FixedFirst, start_fixed_step_stopwatch)
        .add_systems(FixedLast, stop_fixed_step_stopwatch)
        .add_systems(Update, report_bench_metrics);
    }
}

fn log_bench_start(config: Res<BenchConfig>) {
    let plan = config.plan();
    info!(
        "bench : {} rochers demandés -> {} réels ({} amas × {} + {} solitaires), vsync coupé",
        config.count(),
        plan.total(),
        plan.clusters,
        plan.cluster_size,
        plan.lone
    );
}

/// Chronomètre du pas fixe : `FixedFirst` le démarre, `FixedLast` le referme.
///
/// La fenêtre couvre donc l'orbite (`handle_asteroid_orbit`), le pas Avian et la
/// butée de plafond — tout le monde physique d'un tick fixe.
#[derive(Resource, Default)]
struct FixedStepStopwatch {
    started: Option<Instant>,
    last: Duration,
}

fn start_fixed_step_stopwatch(mut stopwatch: ResMut<FixedStepStopwatch>) {
    stopwatch.started = Some(Instant::now());
}

fn stop_fixed_step_stopwatch(mut stopwatch: ResMut<FixedStepStopwatch>) {
    if let Some(started) = stopwatch.started.take() {
        stopwatch.last = started.elapsed();
    }
}

#[derive(Resource)]
struct BenchReporter {
    timer: Timer,
    /// Plus long frame time (ms) de la fenêtre courante.
    worst_frame_ms: f32,
}

impl Default for BenchReporter {
    fn default() -> Self {
        Self {
            timer: Timer::new(REPORT_PERIOD, TimerMode::Repeating),
            worst_frame_ms: 0.,
        }
    }
}

fn report_bench_metrics(
    time: Res<Time>,
    mut reporter: ResMut<BenchReporter>,
    diagnostics: Res<DiagnosticsStore>,
    stopwatch: Res<FixedStepStopwatch>,
) {
    // Le **pic**, pas la moyenne : un fps lissé à 70 avec une frame à 25 ms cache
    // précisément ce qui casse les 60 fps. On suit donc le plus long frame time
    // de la fenêtre, à chaque frame.
    let current_frame_ms = diagnostics
        .get(&FrameTimeDiagnosticsPlugin::FRAME_TIME)
        .and_then(|d| d.value())
        .unwrap_or(0.) as f32;
    reporter.worst_frame_ms = reporter.worst_frame_ms.max(current_frame_ms);

    reporter.timer.tick(time.delta());
    if !reporter.timer.just_finished() {
        return;
    }

    // `smoothed` pour fps et frame time (une frame isolée ne dit rien),
    // `value` pour le compte d'entités (il est déjà stable).
    let fps = diagnostics
        .get(&FrameTimeDiagnosticsPlugin::FPS)
        .and_then(|d| d.smoothed())
        .unwrap_or(0.);
    let frame_time_ms = diagnostics
        .get(&FrameTimeDiagnosticsPlugin::FRAME_TIME)
        .and_then(|d| d.smoothed())
        .unwrap_or(0.);
    let entities = diagnostics
        .get(&EntityCountDiagnosticsPlugin::ENTITY_COUNT)
        .and_then(|d| d.value())
        .unwrap_or(0.);
    // Remis à zéro pour la fenêtre suivante.
    let worst_frame_ms = std::mem::take(&mut reporter.worst_frame_ms);

    info!(
        "fps {fps:.1} | frame {frame_time_ms:.1}ms | max {worst_frame_ms:.1}ms | entities {entities:.0} | fixed-step {:.2}ms",
        stopwatch.last.as_secs_f64() * 1000.
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Les arguments tels que les reçoit `main` : le nom du programme en tête.
    fn args(list: &[&str]) -> Vec<String> {
        std::iter::once("space_incremental".to_owned())
            .chain(list.iter().map(|arg| (*arg).to_owned()))
            .collect()
    }

    fn default_count() -> usize {
        AsteroidSpawnPlan::default().total()
    }

    #[test]
    fn without_flag_the_level_is_the_shipped_one() {
        assert_eq!(BenchConfig::from_args(args(&[])).count(), default_count());
        assert_eq!(
            BenchConfig::from_args(args(&[])).plan(),
            AsteroidSpawnPlan::default()
        );
    }

    #[test]
    fn reads_space_and_equals_forms() {
        assert_eq!(BenchConfig::from_args(args(&["--asteroids", "1280"])).count(), 1280);
        assert_eq!(BenchConfig::from_args(args(&["--asteroids=2560"])).count(), 2560);
    }

    #[test]
    fn unrelated_arguments_are_ignored() {
        let config = BenchConfig::from_args(args(&["--foo", "bar", "--asteroids", "640", "-v"]));
        assert_eq!(config.count(), 640);
    }

    #[test]
    fn bad_values_fall_back_to_the_default() {
        for list in [
            vec!["--asteroids", "abc"],
            vec!["--asteroids", "0"],
            vec!["--asteroids"],
            vec!["--asteroids="],
        ] {
            assert_eq!(
                BenchConfig::from_args(args(&list)).count(),
                default_count(),
                "arguments {list:?}"
            );
        }
    }

    #[test]
    fn count_is_capped_at_the_ceiling() {
        let config = BenchConfig::from_args(args(&["--asteroids", "999999999"]));
        assert_eq!(config.count(), BENCH_MAX_ASTEROIDS);
        assert_eq!(config.plan().total(), BENCH_MAX_ASTEROIDS);
    }
}
