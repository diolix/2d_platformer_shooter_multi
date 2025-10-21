use bevy::{color::palettes::css::LIGHT_GRAY, prelude::*};

use crate::{
    game::{PLAYER_HEIGHT, PLAYER_RADIUS, Player, WALL_HEIGHT, WALL_WIDTH, Wall},
    physics::PhysicPosition,
};

pub struct GameRenderPlugin;
impl Plugin for GameRenderPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(bevy_svg::prelude::SvgPlugin)
            .init_resource::<RenderAssets>()
            .add_systems(Startup, setup_cam)
            .add_systems(Update, sync_pos_with_transform)
            .add_observer(on_player_spawn)
            .add_observer(on_wall_spawn);
    }
}

#[derive(Resource)]
struct RenderAssets {
    player_mesh: Handle<Mesh>,
    player_mat: Handle<ColorMaterial>,
    wall_mesh: Handle<Mesh>,
    wall_mat: Handle<ColorMaterial>,
}

impl FromWorld for RenderAssets {
    fn from_world(world: &mut World) -> Self {
        let player_mesh = world
            .resource_mut::<Assets<Mesh>>()
            .add(Capsule2d::new(PLAYER_RADIUS, PLAYER_HEIGHT));
        let player_mat = world
            .resource_mut::<Assets<ColorMaterial>>()
            .add(Color::WHITE);

        let wall_mesh = world
            .resource_mut::<Assets<Mesh>>()
            .add(Rectangle::new(WALL_WIDTH, WALL_HEIGHT));
        let wall_mat = world
            .resource_mut::<Assets<ColorMaterial>>()
            .add(Color::from(LIGHT_GRAY));

        Self {
            player_mesh,
            player_mat,
            wall_mesh,
            wall_mat,
        }
    }
}

fn setup_cam(mut commands: Commands) {
    let mut projection = OrthographicProjection::default_2d();
    projection.scale = 0.1;
    commands.spawn((
        Camera2d,
        Projection::Orthographic(projection),
        Msaa::Sample4,
        Transform::from_xyz(0., 0., 0.),
    ));
}

fn on_player_spawn(
    add_player: On<Add, Player>,
    mut commands: Commands,
    visuals_asset: Res<RenderAssets>,
) {
    commands.entity(add_player.event_target()).insert((
        Mesh2d(visuals_asset.player_mesh.clone()),
        MeshMaterial2d(visuals_asset.player_mat.clone()),
    ));
}

fn on_wall_spawn(on_add: On<Add, Wall>, mut commands: Commands, visuals_asset: Res<RenderAssets>) {
    commands.entity(on_add.event_target()).insert((
        Mesh2d(visuals_asset.wall_mesh.clone()),
        MeshMaterial2d(visuals_asset.wall_mat.clone()),
    ));
}

fn sync_pos_with_transform(q: Query<(&mut Transform, &PhysicPosition)>) {
    for (mut transform, pos) in q {
        let pos_as_vec2: Vec2 = (**pos).into();
        transform.translation = pos_as_vec2.extend(0.);
    }
}
