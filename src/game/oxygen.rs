//! L'**oxygène** : le minuteur qui borne un séjour sur la planète.
//!
//! Le joueur respire **sur la planète** et seulement là : `OXYGEN_DRAIN_PER_SECOND`
//! est retiré à chaque pas fixe tant que [`PlayerLocation::Planet`] est actif,
//! et le réservoir se **recharge** (vite) dès qu'il est de retour dans le
//! vaisseau. La capacité de base vaut [`OXYGEN_BASE_CAPACITY`] et la piste
//! d'amélioration « Oxygene » (`game::upgrade`) l'allonge.
//!
//! À zéro, le séjour est **interrompu** : le joueur est téléporté d'office au
//! vaisseau (via l'événement `game::ship::TeleportPlayer`). Le joueur étant
//! immortel (`AGENTS.md`), c'est la seule sanction possible — un retour forcé,
//! jamais une mort.
//!
//! Le minuteur tourne en `FixedUpdate` (comme le fuel du jetpack) mais **gèle
//! tant que la carte plein écran est ouverte** : les commandes sont alors
//! verrouillées, on ne punit donc pas la lecture d'une carte qu'on a soi-même
//! demandée.

use bevy::prelude::*;

use crate::{
    game::{
        map::MapState,
        player::Player,
        ship::{PlayerLocation, TeleportPlayer},
        upgrade::Inventory,
    },
    physics::FIXED_DT,
};

pub struct OxygenPlugin;

impl Plugin for OxygenPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(FixedUpdate, update_oxygen);
    }
}

/// Durée de base d'un plein, en secondes (niveau `0` de la piste « Oxygene »).
pub const OXYGEN_BASE_CAPACITY: f32 = 60.;
/// Oxygène consommé par seconde **sur la planète**.
const OXYGEN_DRAIN_PER_SECOND: f32 = 1.;
/// Oxygène rechargé par seconde **dans le vaisseau** (plein en 2 s à la base).
const OXYGEN_RECHARGE_PER_SECOND: f32 = 30.;

/// Fait vivre le réservoir : consommation sur la planète, recharge au vaisseau,
/// et retour forcé quand il tombe à zéro.
fn update_oxygen(
    location: Res<PlayerLocation>,
    map: Res<MapState>,
    inventory: Option<Res<Inventory>>,
    mut q_player: Query<&mut Player>,
    mut commands: Commands,
) {
    // `Option` : les tests headless qui montent `OxygenPlugin` sans inventaire
    // n'en ont pas besoin (même motif que `recharge_player_fuel`).
    let capacity = OXYGEN_BASE_CAPACITY + inventory.map_or(0., |inventory| inventory.extra_oxygen());

    for mut player in &mut q_player {
        match *location {
            PlayerLocation::Ship => {
                player.oxygen =
                    (player.oxygen + OXYGEN_RECHARGE_PER_SECOND * FIXED_DT).min(capacity);
            }
            PlayerLocation::Planet => {
                // Carte ouverte : les commandes sont verrouillées, la jauge
                // gèle aussi pour ne pas forcer un retour pendant la lecture.
                if map.open {
                    continue;
                }

                player.oxygen = (player.oxygen - OXYGEN_DRAIN_PER_SECOND * FIXED_DT).max(0.);

                if player.oxygen <= 0. {
                    commands.trigger(TeleportPlayer {
                        to: PlayerLocation::Ship,
                    });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        game::{
            map::MapState,
            ship::{SHIP_DOCK, on_teleport_player},
            upgrade::Inventory,
        },
        physics::fixed_step,
    };

    /// App minimale : l'oxygène, sans physique ni assets. Le lieu est piloté par
    /// la ressource, donc un simple `fixed_step` suffit à faire tourner le
    /// minuteur.
    fn oxygen_app(location: PlayerLocation) -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            // `Time<Fixed>` doit être réglé sur `FIXED_DT` : sans `PhysicsPlugin`,
            // `MinimalPlugins` le laisse au défaut de Bevy (`1/64`) et
            // `fixed_step` ferait alors tourner la boucle fixe plus d'une fois par
            // appel, faussant le compte de ticks.
            .insert_resource(Time::<Fixed>::from_seconds(crate::physics::FIXED_DT as f64))
            .insert_resource(location)
            .init_resource::<MapState>()
            .init_resource::<Inventory>()
            .add_plugins(OxygenPlugin)
            // Le retour forcé déclenche `TeleportPlayer` : sans observateur,
            // l'événement n'aurait aucune cible et le test ne verrait rien.
            .add_observer(on_teleport_player);
        app
    }

    fn spawn_player(app: &mut App, oxygen: f32) -> Entity {
        let mut player = Player::new();
        player.oxygen = oxygen;
        app.world_mut()
            .spawn((
                player,
                avian2d::prelude::Position(Vec2::ZERO),
                avian2d::prelude::LinearVelocity::ZERO,
                avian2d::prelude::Rotation::default(),
                crate::game::gravity::Orbiter::new(0.06),
            ))
            .id()
    }

    /// Sur la planète, le réservoir se vide de 1 par seconde simulée.
    #[test]
    fn oxygen_drains_on_the_planet() {
        let mut app = oxygen_app(PlayerLocation::Planet);
        let player = spawn_player(&mut app, OXYGEN_BASE_CAPACITY);

        for _ in 0..60 {
            fixed_step(&mut app);
        }

        let oxygen = app.world().get::<Player>(player).unwrap().oxygen;
        assert!(
            (oxygen - (OXYGEN_BASE_CAPACITY - OXYGEN_DRAIN_PER_SECOND)).abs() < 1e-3,
            "après 1 s sur la planète, il doit rester 59 s : {oxygen}"
        );
    }

    /// Dans le vaisseau, le réservoir se recharge (et bute sur la capacité).
    #[test]
    fn oxygen_recharges_in_the_ship() {
        let mut app = oxygen_app(PlayerLocation::Ship);
        let player = spawn_player(&mut app, 0.);

        for _ in 0..120 {
            fixed_step(&mut app);
        }

        let oxygen = app.world().get::<Player>(player).unwrap().oxygen;
        assert!(
            oxygen > 0.,
            "l'oxygène doit remonter dans le vaisseau : {oxygen}"
        );
        assert!(
            oxygen <= OXYGEN_BASE_CAPACITY + 1e-3,
            "le réservoir ne doit pas dépasser la capacité de base : {oxygen}"
        );
    }

    /// Carte ouverte : la jauge **gèle**, même sur la planète.
    #[test]
    fn oxygen_is_paused_while_the_map_is_open() {
        let mut app = oxygen_app(PlayerLocation::Planet);
        app.world_mut().resource_mut::<MapState>().open = true;
        let player = spawn_player(&mut app, 10.);

        for _ in 0..60 {
            fixed_step(&mut app);
        }

        let oxygen = app.world().get::<Player>(player).unwrap().oxygen;
        assert!(
            (oxygen - 10.).abs() < 1e-3,
            "la jauge doit geler carte ouverte : {oxygen}"
        );
    }

    /// Réservoir vide : le joueur est **ramené au vaisseau** d'office, et le
    /// lieu bascule avec lui.
    #[test]
    fn empty_oxygen_forces_a_return_to_the_ship() {
        let mut app = oxygen_app(PlayerLocation::Planet);
        let player = spawn_player(&mut app, 0.5);

        for _ in 0..120 {
            fixed_step(&mut app);
        }

        let position = app
            .world()
            .get::<avian2d::prelude::Position>(player)
            .unwrap()
            .0;
        assert!(
            (position - SHIP_DOCK).length() < 1e-3,
            "le joueur doit être téléporté au vaisseau : {position:?} vs {SHIP_DOCK:?}"
        );
        assert_eq!(
            *app.world().resource::<PlayerLocation>(),
            PlayerLocation::Ship,
            "le lieu doit basculer avec le téléport"
        );
    }
}
