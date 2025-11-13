use bevy::{color::palettes::tailwind::GREEN_400, prelude::*};
use bevy_svg::prelude::{Origin, Svg2d};
use nalgebra::Vector2;
use rapier2d::prelude::{ColliderBuilder, RigidBody, RigidBodyBuilder};

use crate::{
    SVG_SCALE,
    physics::{PhysicPosition, PhysicsStates},
};

pub struct ScaleTestsPlugin;
impl Plugin for ScaleTestsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, startup)
            .add_systems(Update, physic_collider_gizmo);
    }
}

fn startup(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut physics: ResMut<PhysicsStates>,
) {
    commands.spawn((
        Transform {
            translation: vec3(0., 20., 0.),
            scale: vec3(SVG_SCALE, SVG_SCALE, 1.),
            ..default()
        },
        physics.register_rb(
            RigidBodyBuilder::dynamic()
                //.lock_rotations()
                .translation(Vector2::new(0., 20.))
                .build(),
            ColliderBuilder::capsule_y(1., 1.).build(),
        ),
        Svg2d(asset_server.load("sprite/test_capsule.svg")),
        Origin::TopLeft,
        PhysicPosition {
            translation: Vector2::new(0., 20.),
            interpolation_factor: 20.,
            offset: Vector2::new(-1., 2.),
        },
    ));

    physics.register_rb(
        RigidBodyBuilder::dynamic()
            //.lock_rotations()
            .translation(Vector2::new(1., -5.))
            .build(),
        ColliderBuilder::capsule_y(2., 1.).build(),
    );

    physics.register_rb(
        RigidBodyBuilder::fixed()
            .translation(Vector2::new(0., -25.))
            .build(),
        ColliderBuilder::cuboid(50., 5.).build(),
    );
}

fn physic_collider_gizmo(physic: Res<PhysicsStates>, mut gizmos: Gizmos) {
    let color = Color::from(GREEN_400);
    for (_, collider) in physic.colliders.iter() {
        let translation = collider.position().translation;
        let translation = vec2(translation.x, translation.y);
        let rotation = Rot2::radians(collider.rotation().angle());
        let isometry = Isometry2d::new(translation, rotation);
        match collider.shape().as_typed_shape() {
            rapier2d::prelude::TypedShape::Ball(ball) => {
                gizmos.circle_2d(isometry, ball.radius, color);
            }
            rapier2d::prelude::TypedShape::Cuboid(cuboid) => {
                let half_extents = cuboid.half_extents;
                gizmos.rect_2d(
                    isometry,
                    vec2(half_extents.x * 2., half_extents.y * 2.),
                    color,
                );
            }
            rapier2d::prelude::TypedShape::Capsule(capsule) => {
                let radius = capsule.radius;
                let height = capsule.segment.b.y;

                let end_pos_rotated = collider.rotation() * Vector2::new(0., -height);
                let start_pos_rotated = collider.rotation() * Vector2::new(0., height);
                let translation = isometry.translation;

                gizmos.circle_2d(
                    Isometry2d::from_translation(
                        vec2(start_pos_rotated.x, start_pos_rotated.y) + translation,
                    ),
                    radius,
                    color,
                );

                let end_isometry = Isometry2d::from_translation(
                    vec2(end_pos_rotated.x, end_pos_rotated.y) + translation,
                );
                gizmos.circle_2d(end_isometry, radius, color);

                gizmos.rect_2d(isometry, vec2(radius * 2., height * 2.), color);
            }
            _ => (),
        }
    }
}
