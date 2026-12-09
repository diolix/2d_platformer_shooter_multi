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
//!   à `LASER_BREAK_PER_SECOND`, soit ≈ 1 s) : le flux d'étincelles crépite donc
//!   **en continu** tant que le faisceau mord un rocher (`HIT_STREAM_INTERVAL`),
//!   et un éclat plus marqué souligne chaque tranche franchie (`burst`).
//! - **destruction** : un jet de particules quand les PV tombent à zéro, quelle
//!   que soit l'arme qui a porté le coup. L'explosion du lance-grenades garde son
//!   propre effet (`game::explosion`) : les deux se superposent sur un kill à la
//!   grenade, c'est voulu.
//!
//! S'y ajoute un **flash blanc du rocher** à chaque coup non létal : un calque
//! enfant, au mesh du rocher, adossé à un unique matériau blanc partagé dont
//! l'alpha fond avec le temps. Aucun shader (le rapport ne décrit qu'un shader
//! `sh_plasma` qui *rougit* le plasma, il ne blanchit pas le bloc).
//!
//! Aucun retour de gameplay n'est produit ici : ces effets sont **purement
//! visuels**, l'économie de minerai reste dans `game::asteroid`.

use bevy::prelude::*;
use bevy_hanabi::prelude::*;
use bevy_hanabi::{AlphaMode, EffectAsset};

use crate::game::visuals::Visuals;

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

/// Durée du flash blanc d'un astéroïde qui encaisse un coup **non létal**.
///
/// Assez court pour ne pas masquer la couleur du rocher : c'est un tic visuel
/// d'impact, pas un état.
const DAMAGE_FLASH_SECONDS: f32 = 0.12;

/// Décalage `z` du calque de flash, **relatif** au rocher (`z = 1`).
///
/// Le flash est un enfant du rocher, donc sa translation est locale : `+0.5` le
/// pose devant le mesh, tout en restant sous le faisceau (`z = 3`).
const DAMAGE_FLASH_Z: f32 = 0.5;

pub struct MiningVfxPlugin;

impl Plugin for MiningVfxPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MiningVfxAssets>()
            .add_observer(on_mining_hit)
            .add_observer(on_asteroid_shatter)
            .add_observer(on_asteroid_damaged)
            .add_systems(Update, (despawn_finished_vfx, fade_damage_flashes));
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

/// Calque blanc posé sur un astéroïde qui vient d'encaisser un coup non létal.
///
/// Monté en **enfant** du rocher (il le suit dans ses déplacements) ; sa
/// géométrie est celle du mesh du rocher, son matériau est le blanc partagé
/// `MiningVfxAssets::flash_material`, dont l'alpha est le **maximum** des flashs
/// en cours. Désinséré quand le timer est fini.
#[derive(Debug, Component)]
struct DamageFlash(Timer);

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

/// Un astéroïde vient d'encaisser un coup qui ne l'a **pas** tué.
///
/// Émis par `game::asteroid` sur toute baisse de PV qui laisse le rocher en vie
/// (tranche de jauge du laser comme explosion) : c'est le déclencheur du flash
/// blanc. Un coup létal émet `AsteroidShatter`, pas ceci.
#[derive(Debug, Event)]
pub(crate) struct AsteroidDamaged {
    pub entity: Entity,
}

/// Poignées des effets de minage et du blanc partagé du flash.
#[derive(Debug, Resource)]
pub(crate) struct MiningVfxAssets {
    /// Crépitement continu du faisceau : petit burst régulier.
    pub(crate) hit_stream: Handle<EffectAsset>,
    /// Éclat accentué d'une tranche de jauge franchie : burst plus nourri.
    pub(crate) hit_burst: Handle<EffectAsset>,
    /// Jet de destruction de l'astéroïde.
    pub(crate) shatter: Handle<EffectAsset>,
    /// Blanc partagé du flash de dégât, s'il y a un stock de `ColorMaterial`.
    ///
    /// Un **seul** matériau pour tous les flashes : pas d'allocation par impact,
    /// et donc aucun asset à nettoyer quand un rocher meurt avec un flash en
    /// cours. L'alpha est piloté par `fade_damage_flashes`.
    flash_material: Option<Handle<ColorMaterial>>,
}

impl FromWorld for MiningVfxAssets {
    fn from_world(world: &mut World) -> Self {
        let (hit_stream, hit_burst, shatter) = {
            let mut effects = world.resource_mut::<Assets<EffectAsset>>();
            (
                hit_effect(&mut effects, "mining_hit_stream", 5., 90., 2.5, 0.18),
                hit_effect(&mut effects, "mining_hit_burst", 16., 150., 3.5, 0.3),
                shatter_effect(&mut effects),
            )
        };
        // Le flash n'existe que si un stock de `ColorMaterial` est monté
        // (`ColorMaterialPlugin` le fournit). Les tests headless de physique qui
        // montent `MiningVfxPlugin` sans lui retombent sur `None` : pas de flash,
        // pas de panique.
        let flash_material = world
            .get_resource_mut::<Assets<ColorMaterial>>()
            .map(|mut materials| {
                // `Default` pose `AlphaMode2d::Blend` (là où `From` poserait
                // `Opaque` sur un blanc opaque) : le fondu est possible.
                materials.add(ColorMaterial {
                    color: Color::srgba(1., 1., 1., 0.),
                    ..default()
                })
            });
        Self {
            hit_stream,
            hit_burst,
            shatter,
            flash_material,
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

/// Pose le calque blanc sur le rocher touché, en enfant pour qu'il le suive.
///
/// Le mesh vient du rocher **lui-même** (`Mesh2d`) : un rocher doré est plus
/// grand, et un calque au mesh normal (`visuals.asteroid_mesh`) serait à la
/// mauvaise taille. Repli sur `visuals.asteroid_mesh` quand l'entité n'a pas de
/// `Mesh2d` — c'est le cas des tests headless de dégâts, qui montent
/// `MiningVfxPlugin` sans passer par `spawn_asteroid`. `Visuals` reste optionnel
/// pour ces mêmes tests.
fn on_asteroid_damaged(
    event: On<AsteroidDamaged>,
    visuals: Option<Res<Visuals>>,
    assets: Res<MiningVfxAssets>,
    q_mesh: Query<&Mesh2d>,
    mut commands: Commands,
) {
    let Some(material) = assets.flash_material.clone() else {
        return;
    };
    let mesh = match q_mesh.get(event.entity) {
        Ok(entity_mesh) => entity_mesh.0.clone(),
        Err(_) => match visuals {
            Some(visuals) => visuals.asteroid_mesh.clone(),
            None => return,
        },
    };
    commands.entity(event.entity).with_children(|parent| {
        parent.spawn((
            Mesh2d(mesh),
            MeshMaterial2d(material),
            Transform::from_xyz(0., 0., DAMAGE_FLASH_Z),
            DamageFlash(Timer::from_seconds(DAMAGE_FLASH_SECONDS, TimerMode::Once)),
        ));
    });
}

/// Fait fondre le blanc de tous les flashes en cours et les désinsère une fois
/// leurs timers finis.
///
/// L'alpha du matériau partagé vaut le **maximum** des flashs en cours : deux
/// impacts simultanés (une explosion) clignotent donc ensemble, ce qui est le
/// rendu voulu ; avec une vie de `DAMAGE_FLASH_SECONDS`, décaler les flashes
/// n'aurait aucun intérêt visuel.
fn fade_damage_flashes(
    time: Res<Time>,
    assets: Res<MiningVfxAssets>,
    mut materials: Option<ResMut<Assets<ColorMaterial>>>,
    mut q: Query<(Entity, &mut DamageFlash)>,
    mut commands: Commands,
) {
    let Some(handle) = assets.flash_material.clone() else {
        // Pas de stock de `ColorMaterial` (test headless) : rien à fondre.
        return;
    };

    let mut alpha = 0.0_f32;
    let mut finished = Vec::new();
    for (entity, mut flash) in &mut q {
        flash.0.tick(time.delta());
        if flash.0.is_finished() {
            finished.push(entity);
        } else {
            alpha = alpha.max(flash.0.fraction_remaining());
        }
    }

    if let Some(materials) = materials.as_mut() {
        if let Some(mut material) = materials.get_mut(&handle) {
            material.color = Color::srgba(1., 1., 1., alpha);
        }
    }
    for entity in finished {
        commands.entity(entity).despawn();
    }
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
    use bevy::color::Alpha;

    fn vfx_app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(AssetPlugin::default())
            .init_asset::<EffectAsset>()
            .add_plugins(MiningVfxPlugin);
        app
    }

    /// Même montage que `vfx_app`, plus le nécessaire au flash : le stock de
    /// `ColorMaterial` et les meshes/matériaux de `Visuals`.
    fn flash_app() -> App {
        use crate::game::planet::PlanetMaterial;

        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(AssetPlugin::default())
            .init_asset::<Mesh>()
            .init_asset::<EffectAsset>()
            .init_asset::<ColorMaterial>()
            .init_asset::<PlanetMaterial>()
            .init_resource::<Visuals>()
            .add_plugins(MiningVfxPlugin);
        app
    }

    fn flash_handle(app: &App) -> Handle<ColorMaterial> {
        app.world()
            .resource::<MiningVfxAssets>()
            .flash_material
            .clone()
            .expect("le stock de ColorMaterial doit fournir un blanc partagé")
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

    /// Un coup non létal pose un calque blanc **enfant** du rocher (il le suit
    /// dans ses déplacements), branché sur le blanc partagé.
    #[test]
    fn a_damaged_rock_gets_a_white_flash_child() {
        let mut app = flash_app();
        app.update();
        let rock = app.world_mut().spawn(()).id();

        app.world_mut().trigger(AsteroidDamaged { entity: rock });
        app.update();

        let handle = flash_handle(&app);
        let (parent, material) = {
            let world = app.world_mut();
            world
                .query::<(&ChildOf, &MeshMaterial2d<ColorMaterial>)>()
                .iter(world)
                .next()
                .map(|(child_of, material)| (child_of.parent(), material.0.clone()))
                .expect("le calque de flash n'est pas né")
        };
        assert_eq!(parent, rock, "le flash n'est pas accroché au rocher touché");
        assert_eq!(material, handle, "le flash n'utilise pas le blanc partagé");

        let alpha = app
            .world()
            .resource::<Assets<ColorMaterial>>()
            .get(&handle)
            .expect("le blanc partagé doit exister")
            .color
            .alpha();
        assert!(
            alpha > 0.9,
            "un impact frais doit être quasi opaque (alpha = {alpha})"
        );
    }

    /// Le calque de flash reprend le **mesh du rocher touché** : un rocher doré,
    /// plus grand, doit avoir un flash à sa taille, pas un calque du mesh normal.
    #[test]
    fn the_flash_inherits_the_touched_rock_mesh() {
        let mut app = flash_app();
        app.update();

        let touched_mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(Circle::new(30.));
        let rock = app
            .world_mut()
            .spawn(Mesh2d(touched_mesh.clone()))
            .id();

        app.world_mut().trigger(AsteroidDamaged { entity: rock });
        app.update();

        let flash_mesh = {
            let world = app.world_mut();
            world
                .query::<(&ChildOf, &Mesh2d)>()
                .iter(world)
                .find(|(child_of, _)| child_of.parent() == rock)
                .map(|(_, mesh)| mesh.0.clone())
                .expect("le calque de flash n'est pas né")
        };
        assert_eq!(
            flash_mesh, touched_mesh,
            "le flash doit reprendre le mesh du rocher touché"
        );
    }

    /// Le flash se fond avec le temps, puis est désinséré et le blanc partagé
    /// redevient transparent.
    #[test]
    fn the_flash_fades_and_is_despawned() {
        use bevy::ecs::system::RunSystemOnce;

        let mut app = flash_app();
        app.update();
        let rock = app.world_mut().spawn(()).id();
        app.world_mut().trigger(AsteroidDamaged { entity: rock });
        app.update();

        let handle = flash_handle(&app);

        // Fait vieillir le temps au-delà de la durée, puis rejoue le fondu seul
        // (un `app.update()` réinitialiserait le delta).
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(core::time::Duration::from_secs_f32(
                DAMAGE_FLASH_SECONDS + 0.1,
            ));
        app.world_mut()
            .run_system_once(fade_damage_flashes)
            .expect("le fondu doit tourner");
        app.world_mut().flush();

        let remaining = {
            let world = app.world_mut();
            world.query::<&DamageFlash>().iter(world).count()
        };
        assert_eq!(remaining, 0, "le calque de flash n'a pas été nettoyé");

        let alpha = app
            .world()
            .resource::<Assets<ColorMaterial>>()
            .get(&handle)
            .expect("le blanc partagé doit exister")
            .color
            .alpha();
        assert_eq!(alpha, 0.0, "le blanc doit finir transparent");
    }

    /// Le plugin n'a besoin d'aucune entité pour tourner : son unique dépendance
    /// est l'asset `EffectAsset`, et il n'y a pas de système de tick à monter.
    #[test]
    fn plugin_mounts_without_scene() {
        let app = vfx_app();
        assert!(app.world().get_resource::<MiningVfxAssets>().is_some());
    }
}
