use bevy::{color::palettes::tailwind::BLUE_400, prelude::*};
use bevy_rand::prelude::WyRand;
use nalgebra::Vector2;
use rand_core::RngCore;

use crate::{
    ValidInputSchedule,
    game::{Player, projectile::laser::ShootLaser},
    network::CurrentStepInputs,
    physics::{PhysicPosition, RigidBodyComp},
};

const SHOOT_TIMER: u8 = 60;
const PROJECTILE_SPAWN_DISTANCE: f32 = 2.;
const PROJECTILE_SPEED: f32 = 50.;
const GUN_WIDTH: f32 = 1.5;
const GUN_HEIGHT: f32 = 0.5;
const GUN_LOCAL_Y: f32 = 0.5;
const GUN_LOCAL_X: f32 = 1.;

pub struct WeaponPlugin;

impl Plugin for WeaponPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WeaponAsset>()
            .add_systems(ValidInputSchedule, (apply_gun_rotation, handle_shoot))
            .add_systems(Update, sync_rotor_rotation_with_transform)
            .add_observer(on_player_spawn);
    }
}

#[derive(Debug, Resource)]
struct WeaponAsset {
    mesh: Handle<Mesh>,
    mat: Handle<ColorMaterial>,
}

impl FromWorld for WeaponAsset {
    fn from_world(world: &mut World) -> Self {
        let mesh = world
            .resource_mut::<Assets<Mesh>>()
            .add(Rectangle::new(GUN_WIDTH, GUN_HEIGHT));
        let mat = world
            .resource_mut::<Assets<ColorMaterial>>()
            .add(Color::from(BLUE_400));

        Self { mesh, mat }
    }
}

#[derive(Debug, Component, Default)]
struct PlayerWeapon {
    rotor: f32,
    shoot_step_timer: u8,
}

#[derive(Component)]
struct WeaponRotorMarker;

fn on_player_spawn(add_player: On<Add, Player>, mut commands: Commands, assets: Res<WeaponAsset>) {
    commands
        .entity(add_player.event_target())
        .insert(PlayerWeapon::default());

    let rotor_id = commands
        .spawn((
            Transform::from_translation(vec3(0., GUN_LOCAL_Y, 0.)),
            WeaponRotorMarker,
            ChildOf(add_player.event_target()),
        ))
        .id();

    commands.spawn((
        Transform::from_translation(vec3(GUN_LOCAL_X, 0., 1.)),
        Mesh2d(assets.mesh.clone()),
        MeshMaterial2d(assets.mat.clone()),
        ChildOf(rotor_id),
    ));
}

fn sync_rotor_rotation_with_transform(
    mut q_rotor: Query<(&mut Transform, &ChildOf), (Without<Player>, With<WeaponRotorMarker>)>,
    q_player: Query<(Entity, &PlayerWeapon)>,
) {
    for (entity, weapon) in q_player {
        if let Some((mut transform, _)) = q_rotor
            .iter_mut()
            .find(|(_, child_of)| child_of.parent() == entity)
        {
            transform.rotation = Quat::from_rotation_z(weapon.rotor);
        }
    }
}

fn apply_gun_rotation(
    q_player: Query<(&mut PlayerWeapon, &Player)>,
    inputs: Res<CurrentStepInputs>,
) {
    for (mut weapon, player) in q_player {
        let input = inputs.get_input(&player.id);
        weapon.rotor = input.gun_rotation;
    }
}

fn handle_shoot(
    inputs: Res<CurrentStepInputs>,
    q_player: Query<(&Player, &mut PlayerWeapon, &PhysicPosition, &RigidBodyComp)>,
    mut commands: Commands,
    mut rand: Single<&mut WyRand>,
) {
    for (player, mut weapon, physic_pos, rbc) in q_player {
        if weapon.shoot_step_timer > 0 {
            weapon.shoot_step_timer -= 1;
            continue;
        }

        let input = inputs.get_input(&player.id);
        if !input.shoot {
            continue;
        }

        info!("rand number {}", rand.next_u64());

        weapon.shoot_step_timer = SHOOT_TIMER;

        let rotor_pos = Vector2::new(physic_pos.x, physic_pos.y + GUN_LOCAL_Y);
        let direction = Vector2::new(weapon.rotor.cos(), weapon.rotor.sin());
        let projectile_translation = rotor_pos + direction * PROJECTILE_SPAWN_DISTANCE;
        let lin_vel = direction * PROJECTILE_SPEED;

        commands.trigger(ShootLaser {
            translation: projectile_translation,
            lin_vel,
            ignore: vec![rbc.coll_handle],
        });
    }
}
