use bevy::prelude::*;

use crate::{SelfId, game::player::Player};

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
            clear_color: Color::BLACK.into(),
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

fn on_player_spawn(
    event: On<Add<Player>>,
    self_id: Res<SelfId>,
    mut camera_follow: Single<&mut FollowEntity>,
    q_player: Query<&Player>,
) {
    let player = q_player.get(event.event_target()).unwrap();
    if player.id == **self_id {
        ***camera_follow = Some(event.event_target());
    }
}

fn on_player_despawn(
    event: On<Despawn<Player>>,
    self_id: Res<SelfId>,
    q_player: Query<&Player>,
    mut camera_follow: Single<&mut FollowEntity>,
) {
    let player = q_player.get(event.event_target()).unwrap();
    if player.id == **self_id {
        ***camera_follow = None;
    }
}
