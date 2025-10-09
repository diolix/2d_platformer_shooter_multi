use bevy::prelude::*;

use crate::{PlayerRole, physics::PhysicPosition};

pub struct CustomRenderPlugin;
impl Plugin for CustomRenderPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<RenderAssets>()
            .add_systems(Startup, setup_cam)
            .add_systems(Update, sync_pos_with_transform)
            .add_observer(on_player_spawn);
    }
}

#[derive(Resource)]
struct RenderAssets {
    player_mesh: Handle<Mesh>,
    player_mat: Handle<ColorMaterial>,
}

impl FromWorld for RenderAssets {
    fn from_world(world: &mut World) -> Self {
        let mesh = world.resource_mut::<Assets<Mesh>>().add(Circle::new(1.));
        let mat = world
            .resource_mut::<Assets<ColorMaterial>>()
            .add(Color::WHITE);

        Self {
            player_mesh: mesh,
            player_mat: mat,
        }
    }
}

fn setup_cam(mut commands: Commands) {
    let mut projection = OrthographicProjection::default_2d();
    projection.scale = 0.07;
    commands.spawn((
        Camera2d,
        Projection::Orthographic(projection),
        Transform::from_xyz(0., 0., -1.),
    ));
}

fn on_player_spawn(
    t: Trigger<OnAdd, PlayerRole>,
    mut commands: Commands,
    visuals_asset: Res<RenderAssets>,
) {
    commands.entity(t.target()).insert((
        Mesh2d(visuals_asset.player_mesh.clone()),
        MeshMaterial2d(visuals_asset.player_mat.clone()),
    ));
}

fn sync_pos_with_transform(q: Query<(&mut Transform, &PhysicPosition)>) {
    for (mut transform, pos) in q {
        let pos_as_vec2: Vec2 = (**pos).into();
        transform.translation = pos_as_vec2.extend(0.);
    }
}
