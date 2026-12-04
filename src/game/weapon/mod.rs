use std::f32;

use avian2d::prelude::*;
use bevy::{input::mouse::AccumulatedMouseScroll, prelude::*};

use crate::{
    game::{
        explosion::EXPLOSION_DAMAGE, map::MapState, player::Player, projectile::spawn_grenade,
        ui::UpgradeMenuState, upgrade::Inventory, visuals::Visuals,
    },
    input::LocalInput,
};

mod laser;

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
        .add_systems(
            // Le laser lit la visée écrite juste au-dessus, dans le même tick.
            FixedUpdate,
            laser::handle_laser.after(handle_weapon_aim),
        )
        .add_systems(
            // `Update`, **pas** `FixedUpdate` : `AccumulatedMouseScroll` est remis
            // à zéro à chaque frame de rendu, donc un cran de molette lu depuis le
            // pas fixe peut tomber dans le vide quand la frame n'exécute aucun pas.
            Update,
            handle_weapon_switch,
        )
        // Seulement `Add` : le joueur est immortel, il ne meurt donc jamais.
        .add_observer(on_player_spawn);
    }
}

/// Arme active du joueur.
///
/// Le changement se fait à la molette (`handle_weapon_switch`) ; il n'y a
/// volontairement **aucun repère à l'écran** : on reconnaît l'arme à ce qu'elle
/// tire (grenade ou faisceau).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum WeaponKind {
    /// Lance-grenades : projectile explosif, à cadence `SHOOT_TIMER`.
    #[default]
    Grenade,
    /// Laser : faisceau continu à courte portée (voir `laser`).
    Laser,
}

impl WeaponKind {
    /// Passe à l'autre arme. Avec deux armes, avancer et reculer à la molette
    /// donnent le même résultat ; ce point d'entrée restera le bon le jour où il
    /// y en aura davantage.
    fn toggled(self) -> Self {
        match self {
            WeaponKind::Grenade => WeaponKind::Laser,
            WeaponKind::Laser => WeaponKind::Grenade,
        }
    }
}

/// Armes du joueur, à munitions illimitées.
///
/// La visée (`angle`) et la position du canon (`translation`) vivent ici : le
/// joueur n'a plus de visuel d'arme, il ne reste que la direction de tir.
#[derive(Debug, Component, Default)]
struct Weapon {
    kind: WeaponKind,
    shoot_step_timer: u8,
    translation: Vec2,
    angle: f32,
}

fn on_player_spawn(event: On<Add<Player>>, visuals: Res<Visuals>, mut commands: Commands) {
    commands
        .entity(event.event_target())
        .insert(Weapon::default());
    laser::spawn_laser_beam(&mut commands, &visuals);
}

fn handle_weapon_switch(
    map: Res<MapState>,
    menu: Res<UpgradeMenuState>,
    scroll: Res<AccumulatedMouseScroll>,
    mut q_player: Query<&mut Weapon, With<Player>>,
) {
    // Carte ou menu ouvert : le joueur ne peut plus agir (même règle que
    // `input`), un cran de molette ne doit donc pas changer l'arme en douce.
    if map.open || menu.open || scroll.delta.y == 0. {
        return;
    }

    for mut weapon in &mut q_player {
        weapon.kind = weapon.kind.toggled();
    }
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
    inventory: Res<Inventory>,
    mut q_player: Query<(Entity, &mut Weapon)>,
    visuals: Res<Visuals>,
    mut commands: Commands,
) {
    let input = &local_input.0;
    // Base d'`EXPLOSION_DAMAGE` plus la piste « dégât grenade » ; figé au tir,
    // puis transporté par le projectile jusqu'à l'événement d'explosion.
    let damage = EXPLOSION_DAMAGE + inventory.bonus_grenade_damage();

    for (player_entity, mut weapon) in &mut q_player {
        // Le laser ne tire pas de projectile : c'est `laser::handle_laser` qui
        // s'en charge. Le cooldown de grenade reste alors figé, pour ne pas
        // repartir avec un tir « déjà chargé » au retour sur l'arme.
        if weapon.kind != WeaponKind::Grenade {
            continue;
        }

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
            damage,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn switch_app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<MapState>()
            .init_resource::<UpgradeMenuState>()
            .init_resource::<AccumulatedMouseScroll>()
            .add_systems(Update, handle_weapon_switch);
        app
    }

    fn spawn_player(app: &mut App) -> Entity {
        app.world_mut()
            .spawn((Player::default(), Weapon::default()))
            .id()
    }

    fn scroll(app: &mut App, y: f32) {
        app.world_mut()
            .resource_mut::<AccumulatedMouseScroll>()
            .delta = Vec2::new(0., y);
    }

    /// Un cran de molette dans un sens change d'arme, dans l'autre revient.
    #[test]
    fn mouse_wheel_switches_the_weapon() {
        let mut app = switch_app();
        let player = spawn_player(&mut app);

        scroll(&mut app, 1.);
        app.update();
        assert_eq!(
            app.world().get::<Weapon>(player).unwrap().kind,
            WeaponKind::Laser
        );

        scroll(&mut app, -1.);
        app.update();
        assert_eq!(
            app.world().get::<Weapon>(player).unwrap().kind,
            WeaponKind::Grenade
        );
    }

    /// Carte ouverte : le joueur ne peut plus agir, la molette est neutralisée
    /// comme le reste des commandes.
    #[test]
    fn map_open_freezes_the_weapon_switch() {
        let mut app = switch_app();
        let player = spawn_player(&mut app);

        app.world_mut().resource_mut::<MapState>().open = true;
        scroll(&mut app, 1.);
        app.update();

        assert_eq!(
            app.world().get::<Weapon>(player).unwrap().kind,
            WeaponKind::Grenade,
            "la molette a changé d'arme alors que la carte est ouverte"
        );
    }
}
