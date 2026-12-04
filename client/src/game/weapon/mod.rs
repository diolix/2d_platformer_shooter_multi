use std::f32;

use avian2d::prelude::*;
use bevy::prelude::*;

use crate::{
    game::{
        player::Player,
        projectile::spawn_grenade,
        visuals::{GRENADE_LAUNCHER_COLOR, Visuals},
    },
    input::LocalInput,
};

// Vitesse ×15 : voir le commentaire des constantes dans `game::player`.
pub(crate) const PROJECTILE_SPEED: f32 = 2250.;
const SHOOT_TIMER: u8 = 60;
const WEAPON_LOCAL_Y: f32 = 0.;
const WEAPON_LOCAL_X: f32 = 0.;

pub struct WeaponPlugin;

impl Plugin for WeaponPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            // Avant le pas : pose de l'arme et tir (spawn de projectile) lisent
            // l'état du tick et écrivent leurs intentions.
            FixedUpdate,
            (handle_weapon_translation_and_rotation, handle_shoot),
        )
        .add_systems(Update, interpolate_weapon_transform)
        .add_observer(on_player_spawn)
        .add_observer(on_player_despawn);
    }
}

/// Arme unique du joueur : le lance-grenades, à munitions illimitées.
#[derive(Debug, Component, Default)]
struct Weapon {
    shoot_step_timer: u8,
}

#[derive(Debug, Component)]
struct WeaponVisual {
    player_entity: Entity,
}

#[derive(Debug, Component)]
struct WeaponRotor {
    angle: f32,
    translation: Vec2,
    player_entity: Entity,
}

fn on_player_spawn(
    event: On<Add<Player>>,
    visuals: Res<Visuals>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    mut commands: Commands,
) {
    let player_entity = event.event_target();

    commands.entity(player_entity).insert(Weapon::default());

    // Le rotor est un pivot libre (position + angle) que l'arme suit : il n'est
    // pas enfant du joueur, sa transformation est écrite chaque tick.
    let rotor_entity = commands
        .spawn((
            WeaponRotor {
                angle: 0.,
                translation: Vec2::ZERO,
                player_entity,
            },
            // Le visuel d'arme est un `Mesh2d` enfant : la visibilité doit
            // pouvoir se propager depuis ce parent.
            Visibility::default(),
            Transform::default(),
        ))
        .id();

    commands.spawn((
        WeaponVisual { player_entity },
        ChildOf(rotor_entity),
        Transform {
            translation: vec3(50., -42., 1.),
            rotation: Quat::from_rotation_z(2. * f32::consts::PI),
            ..default()
        },
        Mesh2d(visuals.gun_mesh.clone()),
        MeshMaterial2d(materials.add(ColorMaterial::from(GRENADE_LAUNCHER_COLOR))),
    ));
}

fn on_player_despawn(
    event: On<Despawn<Player>>,
    q_visual: Query<(Entity, &WeaponVisual)>,
    q_rotor: Query<(Entity, &WeaponRotor)>,
    mut commands: Commands,
) {
    // Le visuel d'abord : il est enfant du rotor, le supprimer d'abord évite un
    // double despawn quand le rotor retire à son tour ses enfants.
    for (entity, weapon_visual) in q_visual {
        if weapon_visual.player_entity == event.event_target() {
            commands.entity(entity).despawn();
        }
    }

    for (entity, weapon_rotor) in q_rotor {
        if weapon_rotor.player_entity == event.event_target() {
            commands.entity(entity).despawn();
        }
    }
}

fn handle_weapon_translation_and_rotation(
    q_player: Query<(&Rotation, &Position)>,
    q_rotor: Query<&mut WeaponRotor>,
    local_input: Res<LocalInput>,
) {
    let input = &local_input.0;

    for mut weapon_rotor in q_rotor {
        let Ok((rotation, position)) = q_player.get(weapon_rotor.player_entity) else {
            continue;
        };

        weapon_rotor.translation =
            *rotation * Vec2::new(WEAPON_LOCAL_X, WEAPON_LOCAL_Y) + position.0;

        let weapon_direction = input.mouse_pos - weapon_rotor.translation;
        weapon_rotor.angle = weapon_direction.y.atan2(weapon_direction.x);
    }
}

fn interpolate_weapon_transform(
    time: Res<Time>,
    q_weapon_rotor: Query<(&mut Transform, &WeaponRotor)>,
) {
    let interpolation_factor = time.delta_secs() * 20.;
    for (mut transform, rotor) in q_weapon_rotor {
        transform.translation = transform.translation.lerp(
            vec3(rotor.translation.x, rotor.translation.y, 1.),
            interpolation_factor,
        );
        transform.rotation = Quat::from_rotation_z(rotor.angle);
    }
}

fn handle_shoot(
    local_input: Res<LocalInput>,
    mut q_player: Query<&mut Weapon>,
    q_weapon: Query<&WeaponVisual>,
    q_rotor: Query<&WeaponRotor>,
    visuals: Res<Visuals>,
    mut commands: Commands,
) {
    let input = &local_input.0;

    for weapon_visual in &q_weapon {
        let Ok(mut weapon) = q_player.get_mut(weapon_visual.player_entity) else {
            continue;
        };

        if weapon.shoot_step_timer > 0 {
            weapon.shoot_step_timer -= 1;
            continue;
        }

        if !input.shoot {
            continue;
        }

        weapon.shoot_step_timer = SHOOT_TIMER;

        let rotor = q_rotor
            .iter()
            .find(|rotor| rotor.player_entity == weapon_visual.player_entity)
            .unwrap();

        let direction = Vec2::new(rotor.angle.cos(), rotor.angle.sin());
        let rotor_pos = rotor.translation + (direction * 10.);

        spawn_grenade(
            &mut commands,
            &visuals,
            rotor_pos + direction,
            direction * PROJECTILE_SPEED,
            vec![weapon_visual.player_entity],
        );
    }
}
