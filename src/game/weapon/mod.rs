use std::f32;

use avian2d::prelude::*;
use bevy::prelude::*;

use crate::{
    game::{player::Player, projectile::spawn_grenade, visuals::Visuals},
    input::LocalInput,
};

// Vitesse ×15 : voir le commentaire des constantes dans `game::player`.
pub(crate) const PROJECTILE_SPEED: f32 = 2250.;
const SHOOT_TIMER: u8 = 60;
const WEAPON_LOCAL_Y: f32 = 0.;
const WEAPON_LOCAL_X: f32 = 0.;
// Décalage du canon le long de la direction de visée, en unités locales : la
// grenade naît juste devant le joueur et non dans son collider.
const MUZZLE_OFFSET: f32 = 10.;

pub struct WeaponPlugin;

impl Plugin for WeaponPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            // Avant le pas : visée et tir (spawn de projectile) lisent l'état du
            // tick et écrivent leurs intentions.
            FixedUpdate,
            (handle_weapon_aim, handle_shoot),
        )
        // Seulement `Add` : le joueur est immortel, il ne meurt donc jamais.
        .add_observer(on_player_spawn);
    }
}

/// Arme unique du joueur : le lance-grenades, à munitions illimitées.
///
/// La visée (`angle`) et la position du canon (`translation`) vivent ici : le
/// joueur n'a plus de visuel d'arme, il ne reste que la direction de tir.
#[derive(Debug, Component, Default)]
struct Weapon {
    shoot_step_timer: u8,
    translation: Vec2,
    angle: f32,
}

fn on_player_spawn(event: On<Add<Player>>, mut commands: Commands) {
    commands
        .entity(event.event_target())
        .insert(Weapon::default());
}

fn handle_weapon_aim(
    local_input: Res<LocalInput>,
    mut q_player: Query<(&Rotation, &Position, &mut Weapon)>,
) {
    let input = &local_input.0;

    for (rotation, position, mut weapon) in &mut q_player {
        weapon.translation =
            *rotation * Vec2::new(WEAPON_LOCAL_X, WEAPON_LOCAL_Y) + position.0;

        let weapon_direction = input.mouse_pos - weapon.translation;
        weapon.angle = weapon_direction.y.atan2(weapon_direction.x);
    }
}

fn handle_shoot(
    local_input: Res<LocalInput>,
    mut q_player: Query<(Entity, &mut Weapon)>,
    visuals: Res<Visuals>,
    mut commands: Commands,
) {
    let input = &local_input.0;

    for (player_entity, mut weapon) in &mut q_player {
        if weapon.shoot_step_timer > 0 {
            weapon.shoot_step_timer -= 1;
            continue;
        }

        if !input.shoot {
            continue;
        }

        weapon.shoot_step_timer = SHOOT_TIMER;

        let direction = Vec2::new(weapon.angle.cos(), weapon.angle.sin());
        let muzzle_pos = weapon.translation + (direction * MUZZLE_OFFSET);

        spawn_grenade(
            &mut commands,
            &visuals,
            muzzle_pos + direction,
            direction * PROJECTILE_SPEED,
            vec![player_entity],
        );
    }
}
