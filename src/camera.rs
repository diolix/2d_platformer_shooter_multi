use bevy::prelude::*;

use crate::game::player::Player;

pub struct GameCameraPlugin;

/// Marqueur de la caméra de jeu : la carte (`game::map`) ajoute une seconde
/// caméra, et les requêtes `Single<.., With<Camera>>` doivent viser celle-ci
/// explicitement.
#[derive(Debug, Component)]
pub struct GameCamera;

impl Plugin for GameCameraPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_camera)
            .add_systems(Update, handle_follow_player)
            .add_observer(on_player_spawn);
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
        GameCamera,
        // Cible de l'UI (`bevy_ui`). Sans ce marqueur, `bevy_ui` choisit la
        // caméra d'ordre le plus haut — ici la minimap (`order 1`), puis la
        // carte (`order 2`) — et le HUD s'afficherait **dans le viewport de la
        // minimap**. Le menu n'est ouvert que si la carte est fermée, et la
        // caméra de jeu n'est éteinte que par la carte (voir
        // `map::sync_overlay_cameras`), donc l'UI est toujours visible quand on
        // la veut.
        IsDefaultUiCamera,
    ));
}

#[derive(Debug, Component, Deref, DerefMut)]
struct FollowEntity(Option<Entity>);

fn handle_follow_player(
    q_camera: Single<(&mut Transform, &FollowEntity), With<GameCamera>>,
    // `Without<GameCamera>` rend cette requête **prouvablement disjointe** de
    // `q_camera` (un `With<T>` et un `Without<T>` sur le même `T`). Avec
    // `Without<Camera>`, Bevy ne peut plus le prouver depuis que la caméra de jeu
    // est marquée `GameCamera` (la carte est une seconde `Camera`), et le système
    // panique avec B0001.
    q_transforms: Query<&Transform, Without<GameCamera>>,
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
///
/// Rien ne la détache : le joueur est immortel, il n'est jamais désinséré.
fn on_player_spawn(event: On<Add<Player>>, mut camera_follow: Single<&mut FollowEntity>) {
    ***camera_follow = Some(event.event_target());
}
