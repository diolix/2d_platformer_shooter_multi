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
            .add_observer(on_spawn_explosion)
            .add_systems(Update, handle_particle_lifetime);
    }
}

const EXPLOSION_DAMAGE: f32 = 10.;

#[derive(Debug, Resource)]
struct ExplosionAssets {
    sound: Handle<AudioSource>,
    explosion_effect: Handle<EffectAsset>,
    explosion_trails_effect: Handle<EffectAsset>,
}

impl FromWorld for ExplosionAssets {
    fn from_world(world: &mut World) -> Self {
        let sound = world
            .resource_mut::<AssetServer>()
            .load("sound/explosion.mp3");
        let mut effects = world.resource_mut::<Assets<EffectAsset>>();
        let explosion_effect = effects.add(explosion_effect());
        let explosion_trails_effect = effects.add(explosion_trails_effect());
        Self {
            sound,
            explosion_effect,
            explosion_trails_effect,
        }
    }
}

#[derive(Debug, Component, Deref, DerefMut)]
struct CustomParticleLifetime(Timer);

fn handle_particle_lifetime(
    mut commands: Commands,
    time: Res<Time>,
    q: Query<(Entity, &mut CustomParticleLifetime)>,
) {
    for (entity, mut lifetime) in q {
        lifetime.tick(time.delta());
        if lifetime.is_finished() {
            commands.entity(entity).despawn();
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

    // let explosion_entity = commands
    //     .spawn((
    //         Transform::from_translation(vec3(event.position.x, event.position.y, 1.)),
    //         ParticleEffect::new(assets.explosion_effect.clone()),
    //         //CustomParticleLifetime(Timer::from_seconds(2., TimerMode::Once)),
    //     ))
    //     .id();

    // commands.spawn((
    //     //Transform::from_translation(vec3(event.position.x, event.position.y, 1.)),
    //     ParticleEffect::new(assets.explosion_trails_effect.clone()),
    //     EffectParent::new(explosion_entity),
    //     //CustomParticleLifetime(Timer::from_seconds(2., TimerMode::Once)),
    // ));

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
                client_id: player.id,
                amount: EXPLOSION_DAMAGE,
            });
        }
    }
}

fn explosion_effect() -> EffectAsset {
    let writer = ExprWriter::new();

    // Always start from the same launch point

    let init_pos = SetPositionCircleModifier {
        center: writer.lit(Vec3::ZERO).expr(),
        axis: writer.lit(Vec3::Y).expr(),
        radius: writer.lit(0.1).expr(),
        dimension: ShapeDimension::Volume,
    };

    let age = writer.lit(0.).expr();
    let init_age = SetAttributeModifier::new(Attribute::AGE, age);

    // Give a bit of variation by randomizing the lifetime per particle
    let lifetime = writer.lit(0.001).expr();
    let init_lifetime = SetAttributeModifier::new(Attribute::LIFETIME, lifetime);

    // When the rocket particle dies, it "explodes" and spawns the actual firework
    // particles. To achieve this, when a rocket particle dies, it emits spawn
    // events for its child(ren) effects.
    let update_spawn_on_die = EmitSpawnEventModifier {
        condition: EventEmitCondition::OnDie,
        count: writer.lit(500u32).expr(),
        // We use channel #1 for the explosion itself; see EffectParent
        child_index: 0,
    };

    let spawner = SpawnerSettings::once(CpuValue::Single(1.));

    EffectAsset::new(1, spawner, writer.finish())
        .with_name("explosion")
        .init(init_pos)
        .init(init_age)
        .init(init_lifetime)
        .update(update_spawn_on_die)
        .render(SizeOverLifetimeModifier {
            gradient: bevy_hanabi::Gradient::constant(Vec3::ZERO),
            screen_space_size: false,
        })
}

fn explosion_trails_effect() -> EffectAsset {
    let writer = ExprWriter::new();

    // Inherit the start position from the parent effect (the rocket particle)
    let init_pos = InheritAttributeModifier::new(Attribute::POSITION);

    // Pull the color from the parent's Attribute::U32_0.
    let rgb = writer.rand(VectorType::VEC3F) * writer.lit(0.9) + writer.lit(0.1);
    let color = rgb.vec4_xyz_w(writer.lit(1.)).pack4x8unorm();
    let init_color = SetAttributeModifier::new(Attribute::U32_0, color.expr());

    // The velocity is random in any direction
    let center = writer.attr(Attribute::POSITION);
    let speed = writer.lit(20.).uniform(writer.lit(40.));
    let dir = writer
        .rand(VectorType::VEC3F)
        .mul(writer.lit(2.0))
        .sub(writer.lit(1.0))
        .normalized();
    let init_vel = SetAttributeModifier::new(Attribute::VELOCITY, (center + dir * speed).expr());

    let age = writer.lit(0.).expr();
    let init_age = SetAttributeModifier::new(Attribute::AGE, age);

    // Give a bit of variation by randomizing the lifetime per particle
    let lifetime = writer.lit(0.2).expr();
    let init_lifetime = SetAttributeModifier::new(Attribute::LIFETIME, lifetime);

    // Add constant downward acceleration to simulate gravity
    let accel = writer.lit(Vec3::Y * -6.).expr();
    let update_accel = AccelModifier::new(accel);

    // Orient particle toward its velocity to create a cheap 1-particle trail
    let orient = OrientModifier::new(OrientMode::AlongVelocity);

    // The (CPU) spawner is unused
    let spawner = SpawnerSettings::default();

    let mut color_gradient = bevy_hanabi::Gradient::new();
    color_gradient.add_key(0.0, Vec4::new(1.0, 0.6, 0.0, 1.0));
    //color_gradient.add_key(0.6, Vec4::new(1.0, 0.6, 0.0, 0.0));
    color_gradient.add_key(1.0, Vec4::new(1.0, 0.6, 0.0, 1.0));

    EffectAsset::new(10000, spawner, writer.finish())
        .with_name("trail")
        .init(init_pos)
        .init(init_vel)
        .init(init_age)
        .init(init_lifetime)
        .init(init_color)
        //.update(update_drag)
        .update(update_accel)
        .render(SetColorModifier {
            color: Vec4::new(1.0, 0.6, 0.0, 1.0).into(),
            ..default()
        })
        .render(SetSizeModifier {
            size: vec3(0.2, 0.2, 0.2).into(),
        })
        .render(orient)
}
