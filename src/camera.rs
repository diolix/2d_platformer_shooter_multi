use bevy::{camera::{ClearColorConfig, RenderTarget}, prelude::*};

use crate::{canvas::{PIXEL_SCALE, SceneImage}, game::player::Player};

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

/// Caméra **monde** : elle rend le monde dans l'image basse résolution du
/// canvas (`canvas::SceneImage`) au lieu de la fenêtre, à `PIXEL_SCALE` unités
/// monde par pixel du canvas. C'est `canvas::ScreenCamera` qui l'affiche
/// agrandi et porte l'UI.
fn spawn_camera(mut commands: Commands, scene: Res<SceneImage>) {
    let mut projection = OrthographicProjection::default_2d();
    projection.scale = PIXEL_SCALE;
    commands.spawn((
        Camera2d,
        Camera {
            // En dessous de la caméra écran (`0`), de la minimap (`1`) et de la
            // carte (`2`). Sans importance stricte — elle rend dans une image,
            // pas la fenêtre — mais lève toute ambiguïté d'ordre.
            order: -2,
            // **Aucun** clear : le fond est écrit par la caméra de fond
            // (`background::BackgroundCamera`, ordre `-3`), qui vise la **même**
            // `SceneImage`. En Bevy 0.20, la première caméra de la cible écrit en
            // remplacement et les suivantes alpha-blendent par-dessus ; clearer ici
            // effacerait le fond à chaque frame.
            clear_color: ClearColorConfig::None,
            ..default()
        },
        Projection::Orthographic(projection),
        // La cible de rendu basse résolution : le pixel art se fait ici.
        RenderTarget::Image(scene.0.clone().into()),
        // Obligatoire pour un rendu net : l'antialiasing multi-échantillons
        // lisserait les bords de pixel.
        Msaa::Off,
        Transform::from_xyz(0., 0., 0.),
        FollowEntity(None),
        GameCamera,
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
