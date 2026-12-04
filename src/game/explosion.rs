use avian2d::prelude::*;
use bevy::prelude::*;
use bevy_hanabi::EffectAsset;
use bevy_hanabi::prelude::*;

use crate::game::asteroid::{ASTEROID_KNOCK_SPEED, Asteroid, AsteroidTakeDamage};

pub struct ExplosionPlugin;

impl Plugin for ExplosionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ExplosionAssets>()
            .add_observer(on_spawn_explosion);
    }
}

/// Dégâts d'une explosion sur un rocher.
///
/// À `1` depuis l'arrivée du laser : un astéroïde a `ASTEROID_MAX_HP = 2`, il
/// faut donc toujours **deux** explosions pour le casser — c'est la règle qui
/// rend le recul lisible, et elle ne bouge pas.
pub(crate) const EXPLOSION_DAMAGE: f32 = 1.;

#[derive(Debug, Resource)]
struct ExplosionAssets {
    explosion_effect: Handle<EffectAsset>,
}

impl FromWorld for ExplosionAssets {
    fn from_world(world: &mut World) -> Self {
        let effects = world.resource_mut::<Assets<EffectAsset>>();
        let explosion_effect = explosion_effect(effects);
        Self { explosion_effect }
    }
}

#[derive(Debug, Event)]
pub struct SpawnExplosion {
    pub ejection_intensity: f32,
    pub radius: f32,
    pub position: Vec2,
    /// Dégâts infligés aux rochers touchés. Porté par l'événement (et non lu
    /// depuis [`EXPLOSION_DAMAGE`]) pour que la piste « dégât grenade » du
    /// joueur (`game::upgrade`) puisse l'élever au-delà de la base.
    pub damage: f32,
}

fn on_spawn_explosion(
    event: On<SpawnExplosion>,
    mut commands: Commands,
    assets: Res<ExplosionAssets>,
    mut q: Query<(&Position, &mut LinearVelocity, &ComputedMass, Option<&Asteroid>)>,
    spatial_query: SpatialQuery,
) {
    commands.spawn((
        ParticleEffect::new(assets.explosion_effect.clone()),
        Transform::from_translation(vec3(event.position.x, event.position.y, 1.)),
    ));

    let shape = Collider::circle(event.radius);
    let filter = SpatialQueryFilter::default();

    for collider_entity in
        spatial_query.shape_intersections(&shape, event.position, Rotation::default(), &filter)
    {
        let Ok((position, mut linvel, mass, opt_asteroid)) = q.get_mut(collider_entity) else {
            continue;
        };

        let dir = (position.0 - event.position).normalize_or_zero();

        if opt_asteroid.is_some() {
            // Les rochers sont très lourds (`ASTEROID_MASS`), assez pour qu'un
            // joueur posé dessus les enfonce de quelques unités seulement.
            // `intensité × 1/masse` y donnerait ≈ `15 u/s`, invisible à côté des
            // ~`90 u/s` d'orbite : on écrit directement la vitesse de projection,
            // indépendante de la masse.
            linvel.0 += dir * ASTEROID_KNOCK_SPEED;
        } else {
            // Le joueur : impulsion -> variation de vitesse, `impulsion × 1/masse`,
            // comme rapier le faisait en interne. Il est **immortel**, donc
            // l'explosion ne fait que le secouer : aucune entité n'est jamais
            // blessée ici.
            linvel.0 += dir * event.ejection_intensity * mass.inverse();
        }

        // Seuls les rochers encaissent des dégâts : le joueur n'a pas de vie.
        if opt_asteroid.is_some() {
            commands.trigger(AsteroidTakeDamage {
                entity: collider_entity,
                amount: event.damage,
            });
        }
    }
}

#[allow(clippy::redundant_clone, clippy::type_complexity)]
fn explosion_effect(mut effects: Mut<Assets<EffectAsset>>) -> Handle<EffectAsset> {
    // Define a color gradient from red to transparent black
    let mut gradient = bevy_hanabi::Gradient::new();
    gradient.add_key(0.0, Vec4::new(1., 0., 0., 1.));
    gradient.add_key(1.0, Vec4::splat(0.));

    // Create a new expression module
    let mut module = Module::default();

    // On spawn, randomly initialize the position of the particle
    // to be over the surface of a sphere of radius 2 units.
    let init_pos = SetPositionSphereModifier {
        center: module.lit(Vec3::ZERO),
        radius: module.lit(2.),
        dimension: ShapeDimension::Surface,
    };

    // Also initialize a radial initial velocity to 6 units/sec
    // away from the (same) sphere center.
    let init_vel = SetVelocitySphereModifier {
        center: module.lit(Vec3::ZERO),
        speed: module.lit(600.),
    };

    // initialize the total lifetime of the particle, that is
    // the time for which it's simulated and rendered. this modifier
    // is almost always required, otherwise the particles won't show.
    let lifetime = module.lit(0.5); // literal value "10.0"
    let init_lifetime = SetAttributeModifier::new(Attribute::LIFETIME, lifetime);

    // every frame, add a gravity-like acceleration downward
    let init_size = SetSizeModifier {
        size: CpuValue::Single(Vec3::splat(7.)),
    };
    // create the effect asset
    #[allow(rustc::potential_query_instability)]
    let effect = EffectAsset::new(
        // Maximum number of particles alive at a time
        10000,
        // Spawn at a rate of 5 particles per second
        SpawnerSettings::once((60.).into()),
        // Move the expression module into the asset
        module,
    )
    .with_name("MyEffect")
    .init(init_pos)
    .init(init_vel)
    .init(init_lifetime)
    .render(init_size)
    // Render the particles with a color gradient over their
    // lifetime. This maps the gradient key 0 to the particle spawn
    // time, and the gradient key 1 to the particle death (10s).
    .render(ColorOverLifetimeModifier::new(gradient));
    //ColorOverLifetimeModifier::new()

    // Insert into the asset system
    effects.add(effect)
}
