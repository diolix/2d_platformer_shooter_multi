use bevy::{
    color::palettes::{
        css::LIGHT_GRAY,
        tailwind::{BLUE_400, YELLOW_400},
    },
    prelude::*,
};
use bevy_svg::prelude::{Origin, Svg, Svg2d};

use crate::{
    game_logic::{
        GUN_HEIGHT, GUN_LOCAL_X, GUN_LOCAL_Y, GUN_WIDTH, PLAYER_HEIGHT, PLAYER_RADIUS,
        PROJECTILE_RADIUS, Player, Projectile, WALL_HEIGHT, WALL_WIDTH, Wall,
    },
    physics::PhysicPosition,
};

pub struct GameRenderPlugin;
impl Plugin for GameRenderPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(bevy_svg::prelude::SvgPlugin)
            .init_resource::<RenderAssets>()
            .add_systems(Startup, setup_cam)
            .add_systems(
                Update,
                (sync_pos_with_transform, sync_rotor_rotation_with_transform),
            )
            .add_observer(on_player_spawn)
            .add_observer(on_wall_spawn)
            .add_observer(on_projectile_spawn);
    }
}

#[derive(Resource)]
struct RenderAssets {
    player_mesh: Handle<Mesh>,
    player_mat: Handle<ColorMaterial>,
    wall_mesh: Handle<Mesh>,
    wall_mat: Handle<ColorMaterial>,
    gun_mesh: Handle<Mesh>,
    gun_mat: Handle<ColorMaterial>,
    projectile_mesh: Handle<Mesh>,
    projectile_mat: Handle<ColorMaterial>,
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

        let gun_mesh = world
            .resource_mut::<Assets<Mesh>>()
            .add(Rectangle::new(GUN_WIDTH, GUN_HEIGHT));
        let gun_mat = world
            .resource_mut::<Assets<ColorMaterial>>()
            .add(Color::from(BLUE_400));

        let projectile_mesh = world
            .resource_mut::<Assets<Mesh>>()
            .add(Circle::new(PROJECTILE_RADIUS));
        let projectile_mat = world
            .resource_mut::<Assets<ColorMaterial>>()
            .add(Color::from(YELLOW_400));

        Self {
            player_mesh,
            player_mat,
            wall_mesh,
            wall_mat,
            gun_mesh,
            gun_mat,
            projectile_mesh,
            projectile_mat,
        }
    }
}

#[derive(Debug, Component)]
struct GunRotor;

fn setup_cam(mut commands: Commands, res: Res<RenderAssets>) {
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
    let rotor_id = commands
        .spawn((
            Transform::from_translation(vec3(0., GUN_LOCAL_Y, 0.)),
            GunRotor,
            ChildOf(add_player.event_target()),
        ))
        .id();

    commands.spawn((
        Transform::from_translation(vec3(GUN_LOCAL_X, 0., 1.)),
        Mesh2d(visuals_asset.gun_mesh.clone()),
        MeshMaterial2d(visuals_asset.gun_mat.clone()),
        ChildOf(rotor_id),
    ));
}

fn on_projectile_spawn(
    on_add: On<Add, Projectile>,
    mut commands: Commands,
    visuals_asset: Res<RenderAssets>,
) {
    commands.entity(on_add.event_target()).insert((
        Mesh2d(visuals_asset.projectile_mesh.clone()),
        MeshMaterial2d(visuals_asset.projectile_mat.clone()),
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

fn sync_rotor_rotation_with_transform(
    mut q_rotor: Query<(&mut Transform, &ChildOf), (Without<Player>, With<GunRotor>)>,
    q_player: Query<(Entity, &Player)>,
) {
    for (entity, player) in q_player {
        if let Some((mut transform, _)) = q_rotor
            .iter_mut()
            .find(|(_, child_of)| child_of.parent() == entity)
        {
            transform.rotation = Quat::from_rotation_z(player.gun_rotor);
        }
    }
}
