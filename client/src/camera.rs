use bevy::prelude::*;

use crate::game::player::Player;

pub struct GameCameraPlugin;

impl Plugin for GameCameraPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_camera)
            .add_systems(Update, handle_follow_player)
            .add_observer(on_player_spawn)
            .add_observer(on_player_despawn);
    }
}

fn spawn_camera(mut commands: Commands) {
    let mut projection = OrthographicProjection::default_2d();
    projection.scale = 1.;
    commands.spawn((
        Camera2d,
        Camera {
            // Fond uni sombre, à la place de l'ancien fond image.
            clear_color: Color::srgb(0.05, 0.06, 0.09).into(),
            ..default()
        },
        Projection::Orthographic(projection),
        Msaa::Sample4,
        Transform::from_xyz(0., 0., 0.),
        FollowEntity(None),
    ));
}

#[derive(Debug, Component, Deref, DerefMut)]
struct FollowEntity(Option<Entity>);

fn handle_follow_player(
    q_camera: Single<(&mut Transform, &FollowEntity), With<Camera>>,
    q_transforms: Query<&Transform, Without<Camera>>,
) {
    let (mut camera_transform, follow) = q_camera.into_inner();
    if let Some(entity) = **follow {
        let other_transform = match q_transforms.get(entity) {
            Ok(transform) => transform,
            Err(_) => return,
        };
        camera_transform.translation.x = other_transform.translation.x;
        camera_transform.translation.y = other_transform.translation.y;
        let (angle, _, _) = other_transform.rotation.to_euler(EulerRot::ZYX);
        camera_transform.rotation = Quat::from_rotation_z(angle);
    }
}

/// En solo, la caméra suit simplement le joueur (il n'y en a qu'un).
fn on_player_spawn(event: On<Add<Player>>, mut camera_follow: Single<&mut FollowEntity>) {
    ***camera_follow = Some(event.event_target());
}

fn on_player_despawn(event: On<Despawn<Player>>, mut camera_follow: Single<&mut FollowEntity>) {
    if ***camera_follow == Some(event.event_target()) {
        ***camera_follow = None;
    }
}
