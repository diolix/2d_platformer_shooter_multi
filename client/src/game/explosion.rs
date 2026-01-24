use bevy::prelude::*;
use bevy_hanabi::EffectAsset;
use bevy_hanabi::prelude::*;
use nalgebra::Vector2;

use crate::game::player::Player;
use crate::game::player::PlayerTakeDamage;
use crate::physics::PhysicPosition;
use crate::physics::PhysicsStates;
use crate::physics::RigidBodyComp;

pub struct ExplosionPlugin;

impl Plugin for ExplosionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ExplosionAssets>()
            .add_observer(on_spawn_explosion);
    }
}

const EXPLOSION_DAMAGE: f32 = 10.;

#[derive(Debug, Resource)]
struct ExplosionAssets {
    sound: Handle<AudioSource>,
    explosion_effect: Handle<EffectAsset>,
}

impl FromWorld for ExplosionAssets {
    fn from_world(world: &mut World) -> Self {
        let sound = world
            .resource_mut::<AssetServer>()
            .load("sound/explosion.mp3");
        let effects = world.resource_mut::<Assets<EffectAsset>>();
        let explosion_effect = (explosion_effect(effects));
        Self {
            sound,
            explosion_effect,
        }
    }
}

#[derive(Debug, Event)]
pub struct SpawnExplosion {
    pub ejection_intensity: f32,
    pub radius: f32,
    pub position: Vector2<f32>,
}

fn on_spawn_explosion(
    event: On<SpawnExplosion>,
    mut commands: Commands,
    assets: Res<ExplosionAssets>,
    mut q: Query<(&PhysicPosition, &RigidBodyComp, &Player)>,
    mut physics: ResMut<PhysicsStates>,
) {
    commands.spawn((
        AudioPlayer::new(assets.sound.clone()),
        PlaybackSettings::DESPAWN,
    ));

    commands.spawn((
        ParticleEffect::new(assets.explosion_effect.clone()),
        Transform::from_translation(vec3(event.position.x, event.position.y, 1.)),
    ));

    let shape = rapier2d::prelude::Ball::new(event.radius);

    for coll_handle in physics.intersection_shape(&shape, event.position, vec![]) {
        let coll = &physics.colliders[coll_handle];
        let coll_parent = match coll.parent() {
            Some(rb) => rb,
            None => continue,
        };

        let rb = &mut physics.bodies[coll_parent];
        let dir = (rb.translation() - event.position).normalize();
        rb.apply_impulse(dir * event.ejection_intensity, true);

        if let Some((_, _, player)) = q
            .iter_mut()
            .find(|(_, rbc, _)| rbc.coll_handle == coll_handle)
        {
            commands.trigger(PlayerTakeDamage {
                client_id: player.id.clone(),
                amount: EXPLOSION_DAMAGE,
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
