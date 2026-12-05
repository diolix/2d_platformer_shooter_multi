//! Effets de particules du **minage** : impact du faisceau et destruction.
//!
//! Porté de `docs/RAPPORT-minage.md` (désassemblage d'un autre jeu), sans en
//! copier les assets : ce projet n'a qu'un seul fichier (`assets/fonts/...`), donc
//! les deux systèmes de particules du rapport — l'éclat d'impact animé de 9
//! frames et la bulle de destruction — sont **approximés** par des quads Hanabi
//! non texturés en blending **additif** (`bevy_hanabi::AlphaMode::Add`).
//!
//! Le rapport distingue deux moments :
//!
//! - **impact** : un éclat au point de touche, à chaque coup. Ici le laser est
//!   *continu* et ne verse un dégât que par tranche de jauge (`ASTEROID_BREAK_GAUGE`
//!   à `LASER_BREAK_PER_SECOND`, soit ≈ 2 s) : le flux d'étincelles crépite donc
//!   **en continu** tant que le faisceau mord un rocher (`HIT_STREAM_INTERVAL`),
//!   et un éclat plus marqué souligne chaque tranche franchie (`burst`).
//! - **destruction** : un jet de particules quand les PV tombent à zéro, quelle
//!   que soit l'arme qui a porté le coup. L'explosion du lance-grenades garde son
//!   propre effet (`game::explosion`) : les deux se superposent sur un kill à la
//!   grenade, c'est voulu.
//!
//! Aucun retour de gameplay n'est produit ici : ces effets sont **purement
//! visuels**, l'économie de minerai reste dans `game::asteroid`.

use bevy::prelude::*;
use bevy_hanabi::prelude::*;
use bevy_hanabi::{AlphaMode, EffectAsset};

/// Profondeur `z` des effets de minage.
///
/// **Au-dessus** du faisceau laser (`z = 3`, voir `game::weapon::laser`) pour que
/// les étincelles se lisent par-dessus le trait. La carte et la minimap vivent
/// sur leurs propres couches de rendu, ce `z` ne les concerne pas.
const MINING_VFX_Z: f32 = 4.;

/// Cadence du flux d'étincelles tant que le faisceau mord un astéroïde, en
/// secondes. `0.08 s` = ≈ 12 éclats par seconde : assez dense pour lire un
/// crépitement continu, assez léger pour ne pas noyer le faisceau.
pub(crate) const HIT_STREAM_INTERVAL: f32 = 0.08;

pub struct MiningVfxPlugin;

impl Plugin for MiningVfxPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MiningVfxAssets>()
            .add_observer(on_mining_hit)
            .add_observer(on_asteroid_shatter)
            .add_systems(Update, despawn_finished_vfx);
    }
}

/// Durée de vie d'une instance d'effet avant désinsértion.
///
/// Hanabi **ne désinsère pas** une instance `SpawnerSettings::once` quand ses
/// particules sont mortes : l'entité conserve ses tampons GPU (voir
/// `bevy_hanabi` `examples/demo/activate.txt`). Sans ce nettoyage, le
/// crépitement (`HIT_STREAM_INTERVAL`, ≈ 12 instances/s) ferait grossir la scène
/// sans fin. La durée dépasse la vie des particules, pour qu'elles aient le
/// temps de finir leur fondu.
#[derive(Debug, Component)]
struct MiningVfxLifetime(Timer);

fn despawn_finished_vfx(
    time: Res<Time>,
    mut q: Query<(Entity, &mut MiningVfxLifetime)>,
    mut commands: Commands,
) {
    for (entity, mut lifetime) in &mut q {
        if lifetime.0.tick(time.delta()).is_finished() {
            commands.entity(entity).despawn();
        }
    }
}

/// Éclat d'impact du faisceau, au point de touche.
///
/// Émis par `game::weapon::laser`. `burst = false` pour le crépitement continu,
/// `true` pour l'éclat accentué de la tranche de jauge franchie.
#[derive(Debug, Event)]
pub(crate) struct MiningHit {
    pub position: Vec2,
    pub burst: bool,
}

/// Destruction d'un astéroïde, à sa position.
///
/// Émis par `game::asteroid` sur la transition des PV vers zéro, pour **toutes**
/// les causes (laser comme explosion).
#[derive(Debug, Event)]
pub(crate) struct AsteroidShatter {
    pub position: Vec2,
}

/// Poignées des trois effets de minage.
#[derive(Debug, Resource)]
pub(crate) struct MiningVfxAssets {
    /// Crépitement continu du faisceau : petit burst régulier.
    pub(crate) hit_stream: Handle<EffectAsset>,
    /// Éclat accentué d'une tranche de jauge franchie : burst plus nourri.
    pub(crate) hit_burst: Handle<EffectAsset>,
    /// Jet de destruction de l'astéroïde.
    pub(crate) shatter: Handle<EffectAsset>,
}

impl FromWorld for MiningVfxAssets {
    fn from_world(world: &mut World) -> Self {
        let mut effects = world.resource_mut::<Assets<EffectAsset>>();
        Self {
            hit_stream: hit_effect(&mut effects, "mining_hit_stream", 5., 90., 2.5, 0.18),
            hit_burst: hit_effect(&mut effects, "mining_hit_burst", 16., 150., 3.5, 0.3),
            shatter: shatter_effect(&mut effects),
        }
    }
}

fn on_mining_hit(event: On<MiningHit>, assets: Res<MiningVfxAssets>, mut commands: Commands) {
    let (effect, lifetime) = if event.burst {
        (assets.hit_burst.clone(), 0.5)
    } else {
        (assets.hit_stream.clone(), 0.3)
    };
    commands.spawn((
        ParticleEffect::new(effect),
        Transform::from_translation(vec3(event.position.x, event.position.y, MINING_VFX_Z)),
        MiningVfxLifetime(Timer::from_seconds(lifetime, TimerMode::Once)),
    ));
}

fn on_asteroid_shatter(
    event: On<AsteroidShatter>,
    assets: Res<MiningVfxAssets>,
    mut commands: Commands,
) {
    commands.spawn((
        ParticleEffect::new(assets.shatter.clone()),
        Transform::from_translation(vec3(event.position.x, event.position.y, MINING_VFX_Z)),
        MiningVfxLifetime(Timer::from_seconds(1.5, TimerMode::Once)),
    ));
}

/// Éclat d'impact : `count` particules projetées d'un point, courte vie, dégradé
/// chaud blanc → orange → transparent, en blending additif.
///
/// Les paramètres de rendu (nombre, taille, vitesse, durée de vie) sont des
/// **points ouverts** : ils ne se jugent qu'à l'œil, et l'agent ne lance jamais le
/// jeu (voir `AGENTS.md`).
fn hit_effect(
    effects: &mut Assets<EffectAsset>,
    name: &'static str,
    count: f32,
    speed: f32,
    size: f32,
    lifetime: f32,
) -> Handle<EffectAsset> {
    let mut module = Module::default();

    // Départ à la surface d'une petite sphère, pour éviter que tout parte du
    // même pixel.
    let init_pos = SetPositionSphereModifier {
        center: module.lit(Vec3::ZERO),
        radius: module.lit(2.),
        dimension: ShapeDimension::Surface,
    };
    let init_vel = SetVelocitySphereModifier {
        center: module.lit(Vec3::ZERO),
        speed: module.lit(speed),
    };
    let init_lifetime = SetAttributeModifier::new(Attribute::LIFETIME, module.lit(lifetime));
    let init_size = SetSizeModifier {
        size: CpuValue::Single(Vec3::splat(size)),
    };

    let mut gradient = bevy_hanabi::Gradient::new();
    gradient.add_key(0.0, Vec4::new(1., 0.95, 0.7, 1.));
    gradient.add_key(0.4, Vec4::new(1., 0.5, 0.15, 1.));
    gradient.add_key(1.0, Vec4::new(1., 0.15, 0., 0.));

    effects.add(
        EffectAsset::new(
            // Capacité : quelques dizaines suffisent pour un burst court.
            256,
            SpawnerSettings::once(count.into()),
            module,
        )
        .with_name(name)
        .with_alpha_mode(AlphaMode::Add)
        .init(init_pos)
        .init(init_vel)
        .init(init_lifetime)
        .render(init_size)
        .render(ColorOverLifetimeModifier::new(gradient)),
    )
}

/// Jet de destruction : `40` particules comme le rapport, dispersées, tailles et
/// vitesses variées, plus longue vie, dégradé clair → transparent, additif.
fn shatter_effect(effects: &mut Assets<EffectAsset>) -> Handle<EffectAsset> {
    let mut module = Module::default();

    let init_pos = SetPositionSphereModifier {
        center: module.lit(Vec3::ZERO),
        radius: module.lit(6.),
        dimension: ShapeDimension::Volume,
    };
    let init_vel = SetVelocitySphereModifier {
        center: module.lit(Vec3::ZERO),
        speed: module.lit(220.),
    };
    let init_lifetime = SetAttributeModifier::new(Attribute::LIFETIME, module.lit(1.1));
    let init_size = SetSizeModifier {
        size: CpuValue::Uniform((Vec3::splat(3.), Vec3::splat(9.))),
    };

    let mut gradient = bevy_hanabi::Gradient::new();
    gradient.add_key(0.0, Vec4::new(0.9, 0.85, 0.7, 1.));
    gradient.add_key(0.35, Vec4::new(0.8, 0.6, 0.4, 1.));
    gradient.add_key(1.0, Vec4::new(0.6, 0.4, 0.25, 0.));

    effects.add(
        EffectAsset::new(
            512,
            SpawnerSettings::once(40_f32.into()),
            module,
        )
        .with_name("mining_shatter")
        .with_alpha_mode(AlphaMode::Add)
        .init(init_pos)
        .init(init_vel)
        .init(init_lifetime)
        .render(init_size)
        .render(ColorOverLifetimeModifier::new(gradient)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::asset::AssetPlugin;

    fn vfx_app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(AssetPlugin::default())
            .init_asset::<EffectAsset>()
            .add_plugins(MiningVfxPlugin);
        app
    }

    fn count_effect(app: &mut App, handle: &Handle<EffectAsset>) -> usize {
        app.world_mut()
            .query::<&ParticleEffect>()
            .iter(app.world())
            .filter(|effect| effect.handle == *handle)
            .count()
    }

    /// Les trois effets sont bien construits, et chacun porte le blending
    /// additif — c'est la propriété qui distingue ces effets de l'explosion
    /// opaque par défaut.
    #[test]
    fn the_three_effects_are_additive() {
        let mut app = vfx_app();
        app.update();

        let assets = app.world().resource::<MiningVfxAssets>();
        let library = app.world().resource::<Assets<EffectAsset>>();
        for handle in [
            &assets.hit_stream,
            &assets.hit_burst,
            &assets.shatter,
        ] {
            let effect = library
                .get(handle)
                .expect("l'effet de minage doit être enregistré");
            assert_eq!(
                effect.alpha_mode,
                AlphaMode::Add,
                "un effet de minage n'est pas additif"
            );
        }
    }

    /// Un impact de flux et un burst de dégât produisent chacun leur effet, à la
    /// position demandée.
    #[test]
    fn hits_spawn_the_matching_effect_at_the_hit_point() {
        let mut app = vfx_app();
        app.update();
        let (stream, burst) = {
            let assets = app.world().resource::<MiningVfxAssets>();
            (assets.hit_stream.clone(), assets.hit_burst.clone())
        };

        app.world_mut().trigger(MiningHit {
            position: Vec2::new(12., -8.),
            burst: false,
        });
        app.world_mut().trigger(MiningHit {
            position: Vec2::new(12., -8.),
            burst: true,
        });
        app.update();

        assert_eq!(count_effect(&mut app, &stream), 1, "le crépitement n'est pas né");
        assert_eq!(count_effect(&mut app, &burst), 1, "le burst de dégât n'est pas né");

        let transform = app
            .world_mut()
            .query::<(&ParticleEffect, &Transform)>()
            .iter(app.world())
            .find(|(effect, _)| effect.handle == stream)
            .map(|(_, transform)| transform.translation)
            .expect("le crépitement doit avoir un Transform");
        assert_eq!(transform.truncate(), Vec2::new(12., -8.));
        assert_eq!(transform.z, MINING_VFX_Z);
    }

    /// La destruction produit son propre effet, à la position du rocher.
    #[test]
    fn destruction_spawns_the_shatter_effect() {
        let mut app = vfx_app();
        app.update();
        let shatter = app.world().resource::<MiningVfxAssets>().shatter.clone();

        app.world_mut().trigger(AsteroidShatter {
            position: Vec2::new(-40., 3.),
        });
        app.update();

        assert_eq!(
            count_effect(&mut app, &shatter),
            1,
            "le jet de destruction n'est pas né"
        );
    }

    /// Hanabi **ne désinsère pas** une instance `SpawnerSettings::once` quand ses
    /// particules meurent : sans le nettoyage, le crépitement ferait grossir la
    /// scène sans fin. On vérifie qu'une instance finit par partir.
    #[test]
    fn one_shot_effects_are_despawned_after_their_lifetime() {
        use bevy::ecs::system::RunSystemOnce;

        let mut app = vfx_app();
        app.update();
        app.world_mut().trigger(MiningHit {
            position: Vec2::ZERO,
            burst: false,
        });
        app.update();
        let count = {
            let world = app.world_mut();
            world.query::<&ParticleEffect>().iter(world).count()
        };
        assert_eq!(count, 1, "l'effet one-shot n'est pas né");

        // Fait vieillir le temps au-delà de la durée de vie, puis rejoue le
        // nettoyage seul (un `app.update()` réinitialiserait le delta).
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(core::time::Duration::from_secs_f32(1.0));
        app.world_mut()
            .run_system_once(despawn_finished_vfx)
            .expect("le nettoyage doit tourner");

        let count = {
            let world = app.world_mut();
            world.query::<&ParticleEffect>().iter(world).count()
        };
        assert_eq!(count, 0, "l'effet one-shot n'a pas été nettoyé");
    }

    /// L'éclat de destruction est positionné dans le monde : il n'est pas
    /// accroché à une entité mobile, et il garde la position du cadavre.
    #[test]
    fn shatter_uses_a_world_position() {
        let mut app = vfx_app();
        app.update();
        let shatter = app.world().resource::<MiningVfxAssets>().shatter.clone();

        app.world_mut().trigger(AsteroidShatter {
            position: Vec2::new(100., -200.),
        });
        app.update();

        let translation = app
            .world_mut()
            .query::<(&ParticleEffect, &Transform)>()
            .iter(app.world())
            .find(|(effect, _)| effect.handle == shatter)
            .map(|(_, transform)| transform.translation)
            .expect("la destruction doit avoir un Transform");
        assert_eq!(translation.truncate(), Vec2::new(100., -200.));
    }

    /// Le plugin n'a besoin d'aucune entité pour tourner : son unique dépendance
    /// est l'asset `EffectAsset`, et il n'y a pas de système de tick à monter.
    #[test]
    fn plugin_mounts_without_scene() {
        let app = vfx_app();
        assert!(app.world().get_resource::<MiningVfxAssets>().is_some());
    }
}
