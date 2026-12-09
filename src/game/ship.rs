//! La scène « vaisseau » : une salle fermée posée **loin de la planète**, sa
//! gravité locale, et le téléport `T` qui relie les deux lieux.
//!
//! # Un seul monde, deux lieux
//!
//! Le projet n'a **aucune** machine à états de scènes (`States` / `OnEnter`) :
//! la ceinture d'astéroïdes doit continuer de tourner pendant la visite du
//! vaisseau. Le « second niveau » est donc un simple **lieu** : le joueur est
//! déplacé par sa `Position`, rien d'autre n'est monté ni démonté.
//!
//! # Hors de tout
//!
//! [`SHIP_CENTER`] est au-delà de `10000`, le rayon du champ de gravité
//! planétaire (`game::setup_level`) : le vaisseau ne subit donc **aucune**
//! attraction de la planète. Il est aussi hors de toute fenêtre locale du radar
//! (`RADAR_RADIUS` = `1500 u`), donc **invisible sur la carte** : il n'apparaît
//! sur la minimap que par l'**indicateur de repère** (voir `game::map`). Sa
//! propre gravité vient de [`crate::game::gravity::LocalGravity`].
//!
//! # Le téléport
//!
//! `T` (lu dans `Update`, pas dans le pas fixe : `just_pressed` est remis à zéro
//! à chaque frame de rendu) bascule le [`PlayerLocation`] et déplace le joueur.
//! Il est ignoré sur une surcouche ouverte et soumis à un court temps de
//! recharge ([`TELEPORT_COOLDOWN_SECONDS`]) pour éviter le spam. Le **retour
//! forcé** de l'oxygène (`game::oxygen`) déclenche le même événement
//! [`TeleportPlayer`], sans passer par la recharge.

use avian2d::prelude::*;
use bevy::prelude::*;

use crate::{
    game::{
        PLAYER_SPAWN,
        gravity::{LocalGravity, Orbiter},
        map::MapState,
        player::{PLAYER_RADIUS, Player},
        ui::UpgradeMenuState,
    },
};

pub struct ShipPlugin;

impl Plugin for ShipPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PlayerLocation>()
            .init_resource::<TeleportCooldown>()
            .add_systems(Startup, spawn_ship)
            .add_systems(Update, handle_teleport_input)
            .add_observer(on_teleport_player);
    }
}

/// Lieu où se trouve l'unique joueur.
///
/// Pilote l'oxygène (`game::oxygen`), le sens du téléport et l'ouverture du menu
/// d'améliorations (`game::ui`).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Resource)]
pub enum PlayerLocation {
    /// Amarré dans le vaisseau : oxygène qui remonte, menu ouvert, gravité
    /// locale.
    #[default]
    Ship,
    /// Sur la planète : oxygène qui descend, gravité planétaire.
    Planet,
}

/// Demande de téléport. Émis par `T` et par le retour forcé de l'oxygène.
#[derive(Debug, Event)]
pub struct TeleportPlayer {
    pub to: PlayerLocation,
}

/// Temps restant avant de pouvoir réutiliser `T`, en secondes.
#[derive(Debug, Default, Resource)]
pub(crate) struct TeleportCooldown(pub(crate) f32);

/// Centre du vaisseau, en unités monde.
///
/// Hors du champ de gravité de la planète (`10000`) et hors de toute fenêtre
/// locale du radar (`RADAR_RADIUS` = `1500 u`) : aucune attraction planétaire,
/// et le vaisseau n'est montré que par l'indicateur de repère de la minimap.
pub(crate) const SHIP_CENTER: Vec2 = Vec2::new(0., 13000.);

/// Demi-tailles de l'**intérieur** de la salle.
const ROOM_HALF_EXTENTS: Vec2 = Vec2::new(450., 250.);
/// Épaisseur des parois.
const WALL_THICKNESS: f32 = 40.;
/// Sens et force de la gravité locale, mêmes unités que `Orbit`.
const SHIP_GRAVITY_DIRECTION: Vec2 = Vec2::NEG_Y;
const SHIP_GRAVITY_FORCE: f32 = 2025000.;
/// Teinte des parois du vaisseau.
const SHIP_COLOR: Color = Color::srgb(0.28, 0.32, 0.40);

/// Point d'arrivée du joueur dans le vaisseau : au sol, au centre.
pub(crate) const SHIP_DOCK: Vec2 = Vec2::new(
    SHIP_CENTER.x,
    SHIP_CENTER.y - ROOM_HALF_EXTENTS.y + PLAYER_RADIUS + 10.,
);

/// Recharge du téléport, en secondes.
const TELEPORT_COOLDOWN_SECONDS: f32 = 2.;

/// Monte la salle : quatre parois solides (`terrain_layers()`, donc le joueur
/// s'y pose et `is_grounded` s'y allume) et la gravité locale qui la remplit.
fn spawn_ship(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    let wall_material = materials.add(ColorMaterial::from(SHIP_COLOR));
    let unit = meshes.add(Rectangle::new(1., 1.));

    let half = ROOM_HALF_EXTENTS;
    let outer_x = half.x + WALL_THICKNESS;

    // Une paroi : collider `1 × 1` mis à l'échelle par le `Transform` (Avian
    // reporte `Transform.scale` sur le collider, comme pour la planète), un mesh
    // unitaire, et `terrain_layers()` pour que le joueur s'y arrête.
    let mut spawn_wall = |center: Vec2, size: Vec2| {
        commands.spawn((
            Transform {
                translation: vec3(center.x, center.y, 1.),
                scale: vec3(size.x, size.y, 1.),
                ..default()
            },
            Mesh2d(unit.clone()),
            MeshMaterial2d(wall_material.clone()),
            RigidBody::Static,
            Collider::rectangle(1., 1.),
            crate::game::terrain_layers(),
            Position(center),
        ));
    };

    // Sol, plafond, murs gauche et droit.
    spawn_wall(
        Vec2::new(SHIP_CENTER.x, SHIP_CENTER.y - half.y - WALL_THICKNESS * 0.5),
        Vec2::new(2. * outer_x, WALL_THICKNESS),
    );
    spawn_wall(
        Vec2::new(SHIP_CENTER.x, SHIP_CENTER.y + half.y + WALL_THICKNESS * 0.5),
        Vec2::new(2. * outer_x, WALL_THICKNESS),
    );
    spawn_wall(
        Vec2::new(SHIP_CENTER.x - half.x - WALL_THICKNESS * 0.5, SHIP_CENTER.y),
        Vec2::new(WALL_THICKNESS, 2. * half.y),
    );
    spawn_wall(
        Vec2::new(SHIP_CENTER.x + half.x + WALL_THICKNESS * 0.5, SHIP_CENTER.y),
        Vec2::new(WALL_THICKNESS, 2. * half.y),
    );

    // La gravité locale remplit exactement l'intérieur de la salle.
    commands.spawn((
        Name::new("ship"),
        LocalGravity {
            direction: SHIP_GRAVITY_DIRECTION,
            force_intensity: SHIP_GRAVITY_FORCE,
            half_extents: half,
        },
        Position(SHIP_CENTER),
    ));
}

/// `T` bascule le lieu, sur recharge et hors surcouche.
fn handle_teleport_input(
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    mut cooldown: ResMut<TeleportCooldown>,
    location: Res<PlayerLocation>,
    map: Res<MapState>,
    menu: Res<UpgradeMenuState>,
    mut commands: Commands,
) {
    cooldown.0 = (cooldown.0 - time.delta_secs()).max(0.);

    if !keys.just_pressed(KeyCode::KeyT) || map.open || menu.open || cooldown.0 > 0. {
        return;
    }

    let to = match *location {
        PlayerLocation::Ship => PlayerLocation::Planet,
        PlayerLocation::Planet => PlayerLocation::Ship,
    };
    cooldown.0 = TELEPORT_COOLDOWN_SECONDS;
    commands.trigger(TeleportPlayer { to });
}

/// Déplace le joueur vers le lieu demandé.
///
/// Un téléport n'est **pas** un déplacement physique : on écrit la `Position`
/// directement, on annule la vitesse et la rotation, on remet à zéro la vitesse
/// héritée du support (`Player::reset_carried`) et on sort l'orbiteur de son
/// orbite (`Orbiter::leave_orbit`). Sans ce dernier point,
/// `handle_orbiter_orientation` continuerait à faire pivoter le joueur vers la
/// planète depuis le vaisseau.
pub(crate) fn on_teleport_player(
    event: On<TeleportPlayer>,
    mut location: ResMut<PlayerLocation>,
    mut q_player: Query<(
        &mut Position,
        &mut LinearVelocity,
        &mut Rotation,
        &mut Orbiter,
        &mut Player,
    )>,
) {
    let Some((mut position, mut velocity, mut rotation, mut orbiter, mut player)) =
        q_player.iter_mut().next()
    else {
        // Pas de joueur : le lieu suit quand même, pour rester cohérent si un
        // système (test, futur lot) déclenche le téléport sans joueur monté.
        *location = event.to;
        return;
    };

    let destination = match event.to {
        PlayerLocation::Ship => SHIP_DOCK,
        PlayerLocation::Planet => PLAYER_SPAWN,
    };

    position.0 = destination;
    velocity.0 = Vec2::ZERO;
    *rotation = Rotation::default();
    orbiter.leave_orbit();
    player.reset_carried();
    player.is_holding_jump_input = false;

    *location = event.to;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::map::MapState;

    /// Le vaisseau doit être **hors** du champ de gravité planétaire, sinon le
    /// joueur y serait tiré vers la planète.
    #[test]
    fn ship_is_outside_the_planet_gravity_field() {
        assert!(
            SHIP_CENTER.length() > 10000.,
            "le vaisseau ({}) doit être au-delà du champ de gravité (10000)",
            SHIP_CENTER.length()
        );
    }

    /// Et hors de toute fenêtre locale du radar centrée sur la planète, pour que
    /// le vaisseau ne soit montré que par l'indicateur de repère.
    #[test]
    fn ship_is_outside_the_local_radar_window() {
        assert!(
            SHIP_CENTER.length() > crate::game::map::RADAR_RADIUS,
            "le vaisseau ne doit pas apparaître dans une fenêtre locale de la carte"
        );
    }

    /// Le sol de la salle tient le joueur : la gravité locale le fait tomber et
    /// le `Collider::rectangle(1., 1.)` mis à l'échelle par le `Transform`
    /// l'arrête bien au sol (même hypothèse que la planète, mais pour un
    /// rectangle).
    #[test]
    fn player_rests_on_the_ship_floor() {
        use crate::physics::{PhysicsPlugin, finish_avian, fixed_step};

        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(PhysicsPlugin {
                show_debug_gizmo: false,
            })
            .add_plugins(crate::game::gravity::GravityPlugin);
        finish_avian(&mut app);

        // Reproduit `spawn_ship` : un sol large d'une épaisseur, collider
        // unitaire mis à l'échelle.
        let floor_center = Vec2::new(
            SHIP_CENTER.x,
            SHIP_CENTER.y - ROOM_HALF_EXTENTS.y - WALL_THICKNESS * 0.5,
        );
        app.world_mut().spawn((
            Transform {
                translation: vec3(floor_center.x, floor_center.y, 1.),
                scale: vec3(
                    2. * (ROOM_HALF_EXTENTS.x + WALL_THICKNESS),
                    WALL_THICKNESS,
                    1.,
                ),
                ..default()
            },
            RigidBody::Static,
            Collider::rectangle(1., 1.),
            crate::game::terrain_layers(),
            Position(floor_center),
        ));
        app.world_mut().spawn((
            LocalGravity {
                direction: SHIP_GRAVITY_DIRECTION,
                force_intensity: SHIP_GRAVITY_FORCE,
                half_extents: ROOM_HALF_EXTENTS,
            },
            Position(SHIP_CENTER),
        ));

        let player = app
            .world_mut()
            .spawn((
                Player::new(),
                RigidBody::Dynamic,
                Collider::capsule(PLAYER_RADIUS, crate::game::player::PLAYER_HEIGHT),
                CollisionLayers::from_bits(
                    crate::game::PLAYER_COLLISION_GROUP,
                    crate::game::TERRAIN_COLLISION_GROUP | crate::game::PLAYER_COLLISION_GROUP,
                ),
                LockedAxes::ROTATION_LOCKED,
                Position(SHIP_DOCK),
                Rotation::default(),
                Orbiter::new(0.06),
            ))
            .id();

        for _ in 0..120 {
            fixed_step(&mut app);
        }

        let y = app.world().get::<Position>(player).unwrap().0.y;
        let floor_top = floor_center.y + WALL_THICKNESS * 0.5;
        let half_height = PLAYER_RADIUS + crate::game::player::PLAYER_HEIGHT * 0.5;
        assert!(
            y > floor_top && y < floor_top + 2. * half_height + 5.,
            "le joueur doit se poser sur le sol du vaisseau : y={y}, sol={floor_top}"
        );
    }

    fn teleport_app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<PlayerLocation>()
            .add_observer(on_teleport_player);
        app
    }

    fn spawn_player(app: &mut App) -> Entity {
        app.world_mut()
            .spawn((
                Player::new(),
                Position(Vec2::new(1., 2.)),
                LinearVelocity(Vec2::new(3., 4.)),
                Rotation::radians(1.),
                Orbiter::new(0.06),
            ))
            .id()
    }

    /// Téléporter vers la planète place le joueur sur `PLAYER_SPAWN`, annule sa
    /// vitesse et bascule le lieu.
    #[test]
    fn teleporting_to_the_planet_moves_the_player() {
        let mut app = teleport_app();
        let player = spawn_player(&mut app);

        app.world_mut().trigger(TeleportPlayer {
            to: PlayerLocation::Planet,
        });
        app.update();

        assert_eq!(
            app.world().get::<Position>(player).unwrap().0,
            PLAYER_SPAWN
        );
        assert_eq!(
            app.world().get::<LinearVelocity>(player).unwrap().0,
            Vec2::ZERO
        );
        assert_eq!(
            *app.world().resource::<PlayerLocation>(),
            PlayerLocation::Planet
        );
    }

    /// Et vers le vaisseau, sur `SHIP_DOCK`.
    #[test]
    fn teleporting_to_the_ship_lands_on_the_dock() {
        let mut app = teleport_app();
        app.world_mut().insert_resource(PlayerLocation::Planet);
        let player = spawn_player(&mut app);

        app.world_mut().trigger(TeleportPlayer {
            to: PlayerLocation::Ship,
        });
        app.update();

        assert_eq!(app.world().get::<Position>(player).unwrap().0, SHIP_DOCK);
        assert_eq!(
            *app.world().resource::<PlayerLocation>(),
            PlayerLocation::Ship
        );
    }

    /// Après un téléport, la recharge empêche un second `T` immédiat.
    #[test]
    fn teleport_has_a_cooldown() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Time>()
            .init_resource::<PlayerLocation>()
            .init_resource::<TeleportCooldown>()
            .init_resource::<MapState>()
            .init_resource::<UpgradeMenuState>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_observer(on_teleport_player)
            .add_systems(Update, handle_teleport_input);

        // Premier appui : le lieu bascule.
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyT);
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .release(KeyCode::KeyT);
        assert_eq!(
            *app.world().resource::<PlayerLocation>(),
            PlayerLocation::Planet
        );
        assert!(app.world().resource::<TeleportCooldown>().0 > 0.);

        // Second appui immédiat : bloqué par la recharge.
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyT);
        app.update();
        assert_eq!(
            *app.world().resource::<PlayerLocation>(),
            PlayerLocation::Planet,
            "la recharge doit bloquer le second téléport"
        );
    }
}
