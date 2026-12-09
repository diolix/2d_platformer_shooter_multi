//! Vaisseau **pilotable** du bac à sable.
//!
//! Un rectangle dynamique **pesant** (il subit la somme des champs de gravité),
//! qui **s'oriente tout seul** sur sa verticale locale — comme le joueur — et
//! que l'on pousse en **accélération locale** :
//!
//! ```text
//!     ^ W
//!     |
//! A <-o-> D
//!     |
//!     v S
//! ```
//!
//! La poussée est une **accélération**, pas une force : elle ne dépend donc pas
//! de la masse du vaisseau — exactement le `ForceMode.Acceleration` d'Outer
//! Wilds (`OWRigidbody.AddLocalAcceleration`).
//!
//! **Aucune dynamique angulaire.** Le vaisseau porte
//! [`LockedAxes::ROTATION_LOCKED`] : son orientation est **écrite** par
//! [`orient_ship`], jamais par le solveur de contacts. Sans ce verrou, les deux
//! se disputeraient la rotation et le vaisseau tremblerait. Conséquence :
//! `ConstantTorque`, `ConstantAngularAcceleration` et `AngularDamping` restent
//! inutilisés (voir §14.2 du plan).
//!
//! Le joueur monte à bord avec `F` **à portée** ; il est alors **retiré du
//! monde** ([`RigidBodyDisabled`], donc plus intégré, plus de colliders dans
//! l'arbre) et **caché**, jusqu'à ce qu'il en sorte avec `F`.

use avian2d::prelude::*;
use bevy::prelude::*;

use super::{
    GravityReceiver, PLAYER_GROUP, SOLID_GROUP, SandboxSet,
    player::{PLAYER_RADIUS, SandboxPlayer},
    transport::{GroundContact, GroundProbe, align_to_local_vertical, surface_velocity},
};

/// Longueur du vaisseau, le long de l'axe local `+X`, en unités.
pub const SHIP_LENGTH: f32 = 56.;
/// Largeur du vaisseau, le long de l'axe local `+Y`, en unités.
pub const SHIP_WIDTH: f32 = 28.;

/// Accélération de poussée maximale, en unités/s².
///
/// **Accélération**, donc indépendante de la masse : c'est le point de fidélité
/// à Outer Wilds, et ce que vérifie `thrust_is_independent_of_mass`.
pub const SHIP_THRUST: f32 = 900.;

/// Plafond de vitesse, en unités/s. Aucun amortissement : relâcher la poussée
/// **conserve** la vitesse.
pub const SHIP_MAX_SPEED: f32 = 3_000.;

/// Marge d'entrée au-delà des deux rayons, en unités.
pub const SHIP_BOARD_RANGE: f32 = 40.;

/// Marge de sortie au-delà des deux rayons, en unités.
pub const SHIP_EXIT_MARGIN: f32 = 6.;

/// Marqueur du vaisseau du bac à sable.
#[derive(Component)]
pub struct SandboxShip;

/// Flamme, enfant du vaisseau : allumée seulement quand il pousse.
#[derive(Component)]
pub struct ShipFlame;

/// Posé sur le **joueur** pendant le pilotage : contient le vaisseau piloté.
///
/// Source unique de vérité — aucun état dupliqué des deux côtés.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Aboard(pub Entity);

/// Distance maximale, entre les **centres**, pour monter à bord.
pub fn board_reach() -> f32 {
    SHIP_WIDTH / 2. + PLAYER_RADIUS + SHIP_BOARD_RANGE
}

/// Décalage, le long de la verticale locale du vaisseau, où le joueur est
/// reposé à la sortie.
///
/// Il garantit que les deux colliders ne se chevauchent pas au tick suivant :
/// sans lui, le vaisseau et le joueur se repousseraient violemment.
pub fn exit_offset() -> f32 {
    SHIP_WIDTH / 2. + PLAYER_RADIUS + SHIP_EXIT_MARGIN
}

/// Poussée **locale** demandée pour ce tick : `x` latéral, `y` le long de la
/// verticale locale.
///
/// Normalisée si la diagonale dépasse 1 (comme OW), pour ne pas aller plus vite
/// en diagonale. Fonction **pure**, donc testable sans clavier.
pub fn thrust_axis(x: f32, y: f32) -> Vec2 {
    let axis = Vec2::new(x, y);
    if axis.length_squared() > 1. {
        axis.normalize()
    } else {
        axis
    }
}

pub struct SandboxShipPlugin;

impl Plugin for SandboxShipPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(FixedUpdate, orient_ship.in_set(SandboxSet::Align))
            .add_systems(FixedUpdate, ship_control.in_set(SandboxSet::Control))
            // `F` est un **événement discret**, lu dans `Update` — comme la
            // molette de la carte. Un appui lu depuis `FixedUpdate` pourrait
            // tomber entre deux pas et être perdu.
            .add_systems(Update, toggle_aboard);
    }
}

/// Aligne le vaisseau sur sa verticale locale, à taux borné.
fn orient_ship(mut ships: Query<(&mut Rotation, &GravityReceiver), With<SandboxShip>>) {
    for (mut rotation, receiver) in &mut ships {
        align_to_local_vertical(&mut rotation, receiver.net);
    }
}

/// Poussée du vaisseau piloté, et flamme associée.
///
/// **La carte `M` ne gèle pas le vaisseau.** Le joueur à pied, lui, reste figé
/// (`player::player_control`) : lire la carte ne doit pas faire marcher dans le
/// vide, mais piloter en la consultant est le geste attendu — le vaisseau est un
/// engin de navigation, et la carte est son instrument. C'est aussi pour ça
/// qu'elle suit l'entité pilotée et non le joueur.
fn ship_control(
    keyboard: Res<ButtonInput<KeyCode>>,
    piloted: Query<&Aboard, With<SandboxPlayer>>,
    mut ships: Query<
        (
            Entity,
            &Rotation,
            &GroundContact,
            &Children,
            &mut LinearVelocity,
            &mut ConstantLinearAcceleration,
        ),
        With<SandboxShip>,
    >,
    mut flames: Query<&mut Visibility, With<ShipFlame>>,
) {
    let piloting = piloted.iter().next().map(|aboard| aboard.0);
    let local = axis(&keyboard);

    for (entity, rotation, contact, children, mut velocity, mut acceleration) in &mut ships {
        // Vitesse **propre** : on retire la vitesse transmise par le support au
        // tick précédent (même correctif que le joueur, §12). Comme `carried`
        // n'est pas remis à zéro hors contact, le retrait/ré-ajout est un no-op
        // en vol : l'élan est conservé.
        velocity.0 -= contact.carried;

        let pushing = piloting == Some(entity) && local.length_squared() > 0.;
        if pushing {
            // Poussée dans le repère **local** du vaisseau : son `+Y` est la
            // verticale locale, son `+X` le latéral.
            let right = *rotation * Vec2::X;
            let up = *rotation * Vec2::Y;
            acceleration.0 += (right * local.x + up * local.y) * SHIP_THRUST;
        }

        velocity.0 += contact.carried;

        for child in children.iter() {
            if let Ok(mut visibility) = flames.get_mut(child) {
                *visibility = if pushing {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                };
            }
        }
    }
}

/// Monte à bord du vaisseau **le plus proche à portée**, ou en descend.
///
/// Un `F` hors portée ne fait **rien** : pas de montée accidentelle.
fn toggle_aboard(
    mut commands: Commands,
    keyboard: Res<ButtonInput<KeyCode>>,
    mut players: Query<(Entity, &Position, &mut GroundContact, Option<&Aboard>), With<SandboxPlayer>>,
    ships: Query<
        (Entity, &Position, &Rotation, &LinearVelocity, &AngularVelocity),
        (With<SandboxShip>, Without<SandboxPlayer>),
    >,
) {
    if !keyboard.just_pressed(KeyCode::KeyF) {
        return;
    }
    let Ok((player, position, mut contact, aboard)) = players.single_mut() else {
        return;
    };

    // --- Descente ------------------------------------------------------------
    if let Some(aboard) = aboard {
        let mut exit_position = position.0;
        let mut exit_rotation = Rotation::IDENTITY;
        let mut carried = Vec2::ZERO;
        if let Ok((_, ship_position, ship_rotation, ship_velocity, ship_angular)) =
            ships.get(aboard.0)
        {
            let up = *ship_rotation * Vec2::Y;
            exit_position = ship_position.0 + up * exit_offset();
            exit_rotation = *ship_rotation;
            // Le joueur repart avec la vitesse **du point de sortie** (donc
            // rotation comprise), et `carried` amorcé pareil.
            carried = surface_velocity(
                ship_position.0,
                ship_velocity.0,
                ship_angular.0,
                exit_position,
            );
        }
        contact.grounded = None;
        contact.coyote = 0.;
        contact.carried = carried;

        commands
            .entity(player)
            .remove::<(Aboard, RigidBodyDisabled)>()
            .insert((
                Position(exit_position),
                exit_rotation,
                LinearVelocity(carried),
                Visibility::Inherited,
            ));
        return;
    }

    // --- Montée --------------------------------------------------------------
    let reach = board_reach();
    let nearest = ships
        .iter()
        .map(|(entity, ship, ..)| (entity, ship.0.distance(position.0)))
        .filter(|(_, distance)| *distance <= reach)
        .min_by(|a, b| a.1.total_cmp(&b.1));
    let Some((ship, _)) = nearest else {
        return;
    };

    // `RigidBodyDisabled` retire le corps du solveur **et** ses colliders de
    // l'arbre ; `Visibility::Hidden` le cache. Les deux sont nécessaires.
    commands
        .entity(player)
        .insert((Aboard(ship), RigidBodyDisabled, Visibility::Hidden));
}

/// Lit la poussée locale dans le clavier : `A`/`←`, `D`/`→`, `W`/`↑`, `S`/`↓`.
fn axis(keyboard: &ButtonInput<KeyCode>) -> Vec2 {
    let x = match (
        keyboard.pressed(KeyCode::KeyA) || keyboard.pressed(KeyCode::ArrowLeft),
        keyboard.pressed(KeyCode::KeyD) || keyboard.pressed(KeyCode::ArrowRight),
    ) {
        (true, false) => -1.,
        (false, true) => 1.,
        _ => 0.,
    };
    let y = match (
        keyboard.pressed(KeyCode::KeyW) || keyboard.pressed(KeyCode::ArrowUp),
        keyboard.pressed(KeyCode::KeyS) || keyboard.pressed(KeyCode::ArrowDown),
    ) {
        (true, false) => 1.,
        (false, true) => -1.,
        _ => 0.,
    };
    thrust_axis(x, y)
}

/// Un vaisseau et sa flamme — bundle partagé par le montage et les tests.
pub fn ship_bundle(
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<ColorMaterial>,
) -> impl Bundle {
    (
        SandboxShip,
        GravityReceiver::default(),
        GroundContact::default(),
        GroundProbe::new(SHIP_WIDTH / 2.),
        RigidBody::Dynamic,
        Collider::rectangle(SHIP_LENGTH, SHIP_WIDTH),
        // Dans le groupe **solide** (le vaisseau est un support où l'on peut se
        // poser) **et** dans le groupe joueur (il collisionne avec lui).
        CollisionLayers::from_bits(SOLID_GROUP | PLAYER_GROUP, SOLID_GROUP | PLAYER_GROUP),
        LinearVelocity::ZERO,
        AngularVelocity(0.),
        MaxLinearSpeed(SHIP_MAX_SPEED),
        // L'orientation est écrite par `orient_ship`, jamais par le solveur.
        LockedAxes::ROTATION_LOCKED,
        Mesh2d(meshes.add(Rectangle::new(SHIP_LENGTH, SHIP_WIDTH))),
        MeshMaterial2d(materials.add(ColorMaterial::from(Color::srgb(0.80, 0.52, 0.26)))),
    )
}

/// Flamme d'un vaisseau : un petit carré sous la coque, éteint au départ.
pub fn flame_bundle(
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<ColorMaterial>,
) -> impl Bundle {
    (
        ShipFlame,
        Mesh2d(meshes.add(Rectangle::new(SHIP_WIDTH * 0.5, SHIP_WIDTH * 0.6))),
        MeshMaterial2d(materials.add(ColorMaterial::from(Color::srgb(1.0, 0.75, 0.25)))),
        Transform::from_xyz(0., -SHIP_WIDTH * 0.8, -1.),
        Visibility::Hidden,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une diagonale ne doit pas pousser plus fort qu'un axe seul.
    #[test]
    fn diagonal_thrust_is_normalized() {
        let diagonal = thrust_axis(1., 1.);
        assert!((diagonal.length() - 1.).abs() < 1e-5, "{diagonal:?}");
        assert!(thrust_axis(1., 0.).length() == 1.);
        assert!(thrust_axis(0., 0.).length() == 0.);
    }

    /// La portée d'entrée laisse un **jeu** entre les deux formes : elle est
    /// strictement plus grande que la somme des rayons.
    #[test]
    fn board_reach_exceeds_the_sum_of_radii() {
        assert!(board_reach() > SHIP_WIDTH / 2. + PLAYER_RADIUS);
    }

    /// La sortie place le joueur **entièrement dehors** : au-delà de la
    /// demi-largeur du vaisseau **et** de son propre rayon.
    #[test]
    fn exit_offset_clears_both_bodies() {
        assert!(exit_offset() > SHIP_WIDTH / 2.);
        assert!(exit_offset() - SHIP_WIDTH / 2. >= PLAYER_RADIUS);
    }
}
