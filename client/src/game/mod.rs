use bevy::prelude::*;
use nalgebra::Vector2;
use rapier2d::prelude::{ColliderBuilder, Group, InteractionGroups, RigidBodyBuilder};

use crate::{
    GlobalState, PlayerClient,
    game::{
        explosion::ExplosionPlugin,
        player::{Player, PlayerPlugin, SpawnPlayer},
        projectile::ProjectilePlugin,
        weapon::{SpawnWeaponPickup, WeaponPlugin},
    },
    physics::{PhysicsStates, RigidBodyComp, SensorComp},
};

mod explosion;
pub mod player;
mod projectile;
mod weapon;

pub struct GamePlugin;

impl Plugin for GamePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            WeaponPlugin,
            ExplosionPlugin,
            ProjectilePlugin,
            PlayerPlugin,
        ))
        .init_resource::<WallAsset>()
        .add_systems(OnEnter(GlobalState::InMatch), setup_level)
        .add_systems(OnEnter(GlobalState::InLocalTesting), setup_level)
        .add_systems(OnExit(GlobalState::InMatch), despawn_level);
    }
}

pub const PLAYER_COLLISION_GROUP: Group = Group::GROUP_1;
pub const WEAPON_PICKUP_COLLISION_GROUP: Group = Group::GROUP_2;
pub const TERRAIN_COLLISION_GROUP: Group = Group::GROUP_3;
pub const PROJECTILE_COLLISION_GROUP: Group = Group::GROUP_4;

pub const GRAVITY: Vector2<f32> = Vector2::new(0., -9.81);

const SPACE_BETWEEN_PLAYERS: f32 = 30.;
const PLAYER_Y_POS: f32 = 0.;

//Walls
const WALL_POS: Vector2<f32> = Vector2::new(0., -20.);
const WALL_HEIGHT: f32 = 4.;
const WALL_WIDTH: f32 = 110.;

#[derive(Debug, Resource)]
struct WallAsset {
    mesh: Handle<Mesh>,
    mat: Handle<ColorMaterial>,
}

impl FromWorld for WallAsset {
    fn from_world(world: &mut World) -> Self {
        let mesh = world
            .resource_mut::<Assets<Mesh>>()
            .add(Rectangle::new(WALL_WIDTH, WALL_HEIGHT));
        let mat = world
            .resource_mut::<Assets<ColorMaterial>>()
            .add(Color::WHITE);

        Self { mesh, mat }
    }
}

fn despawn_level(
    mut commands: Commands,
    mut physics_state: ResMut<PhysicsStates>,
    q_rb: Query<(Entity, &RigidBodyComp)>,
    q_sensor: Query<(Entity, &SensorComp), Without<RigidBodyComp>>,
) {
    for (entity, rbc) in q_rb {
        commands.entity(entity).despawn();
        physics_state.remove_rb(rbc.rb_handle);
    }

    for (entity, sensor) in q_sensor {
        commands.entity(entity).despawn();
        physics_state.remove_sensor(sensor.coll_handle);
    }
}

fn setup_level(
    mut commands: Commands,
    mut physics_state: ResMut<PhysicsStates>,
    q: Query<&PlayerClient>,
    assets: Res<WallAsset>,
) {
    info!("setup level");
    let mut position = Vector2::new(-SPACE_BETWEEN_PLAYERS, PLAYER_Y_POS);
    for player_client in q.iter() {
        info!("spawn player {}", player_client.id);
        commands.trigger(SpawnPlayer {
            client_id: player_client.id,
            translation: position,
        });
        position.x += SPACE_BETWEEN_PLAYERS;
    }

    //spawn wall
    commands.spawn((
        Transform::from_translation(vec3(WALL_POS.x, WALL_POS.y, 0.)),
        Mesh2d(assets.mesh.clone()),
        MeshMaterial2d(assets.mat.clone()),
        physics_state.register_rb(
            RigidBodyBuilder::fixed().translation(WALL_POS).build(),
            ColliderBuilder::cuboid(WALL_WIDTH / 2., WALL_HEIGHT / 2.)
                .collision_groups(InteractionGroups::new(
                    TERRAIN_COLLISION_GROUP,
                    PLAYER_COLLISION_GROUP,
                ))
                .build(),
        ),
    ));

    //spawn weapon pick up
    commands.trigger(SpawnWeaponPickup {
        pos: Vector2::new(0., -5.),
    });
}
