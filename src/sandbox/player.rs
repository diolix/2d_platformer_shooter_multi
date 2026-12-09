//! Contrôleur **minimal et neuf** du joueur : une capsule dynamique qui marche
//! et saute le long de sa **verticale locale**, et **hérite** de la vitesse de
//! surface de son support.
//!
//! C'est le cœur du problème de référentiel : le joueur doit rester solidaire
//! d'une planète qui orbite et tourne, puis décoller avec la bonne vitesse. On
//! reste en **dynamique** (pas d'ancrage local, pas de forces fictives) et on
//! ajoute simplement la vitesse du point de contact.
//!
//! Le contact au sol et l'alignement sur la verticale vivent dans
//! [`super::transport`] : ils sont **partagés** avec le vaisseau, donc la règle
//! de §12 (« `carried` n'est réécrit que posé, jamais remis à zéro en vol »)
//! n'existe qu'à un seul endroit.

use avian2d::prelude::*;
use bevy::prelude::*;

use crate::physics::FIXED_DT;

use super::{
    GravityReceiver, SandboxSet,
    map::MapOpen,
    transport::{GroundContact, align_to_local_vertical},
};

/// Rayon de la capsule du joueur.
pub const PLAYER_RADIUS: f32 = 12.;

/// Vitesse de marche visée, en unités/s.
const WALK_SPEED: f32 = 160.;
/// Accélération / freinage de marche, en unités/s².
const WALK_ACCELERATION: f32 = 1400.;
/// Impulsion de saut au sol, en unités/s.
const JUMP_SPEED: f32 = 220.;

pub struct SandboxPlayerPlugin;

impl Plugin for SandboxPlayerPlugin {
    fn build(&self, app: &mut App) {
        // Ordre : `Align` écrit la rotation, `Ground` détecte le support avec
        // cette rotation fraîche, `Control` déplace en héritant de la vitesse du
        // support détecté. Voir `SandboxSet`.
        app.add_systems(FixedUpdate, orient_player.in_set(SandboxSet::Align))
            .add_systems(FixedUpdate, player_control.in_set(SandboxSet::Control));
    }
}

/// Le joueur unique du bac à sable.
///
/// L'état de contact est dans [`GroundContact`] et les réglages du rayoncast
/// dans [`super::transport::GroundProbe`] — un corps « qui marche sur un support
/// mobile » est une notion partagée, pas une exclusivité du joueur.
#[derive(Component, Debug, Default)]
pub struct SandboxPlayer {
    /// Évite de répéter l'impulsion de saut tant que la touche est tenue.
    pub holding_jump: bool,
}

/// Aligne le joueur sur sa verticale locale (opposé de l'accélération nette).
fn orient_player(mut players: Query<(&mut Rotation, &GravityReceiver), With<SandboxPlayer>>) {
    for (mut rotation, receiver) in &mut players {
        align_to_local_vertical(&mut rotation, receiver.net);
    }
}

/// Déplacement : marche/freinage tangents, saut, et transport par le support.
fn player_control(
    keyboard: Res<ButtonInput<KeyCode>>,
    map: Res<MapOpen>,
    mut players: Query<
        (
            &Rotation,
            &mut GroundContact,
            &mut SandboxPlayer,
            &mut LinearVelocity,
        ),
        Without<RigidBodyDisabled>,
    >,
) {
    // Carte ouverte : commandes **gelées**. On sort **avant** de retirer
    // `carried`, sinon le joueur perdrait de la vitesse à chaque frame
    // d'ouverture.
    if map.0 {
        return;
    }

    for (rotation, mut contact, mut player, mut linear_velocity) in &mut players {
        // Vitesse **propre** : on retire la vitesse transmise au tick précédent.
        linear_velocity.0 -= contact.carried;

        let right = *rotation * Vec2::X;
        let up = *rotation * Vec2::Y;

        let direction = axis(&keyboard);
        let tangential = linear_velocity.0.dot(right);
        let step = WALK_ACCELERATION * FIXED_DT;

        if direction != 0. {
            let target = direction * WALK_SPEED;
            let delta = (target - tangential).clamp(-step, step);
            linear_velocity.0 += right * delta;
        } else if tangential.abs() <= step {
            linear_velocity.0 -= right * tangential;
        } else {
            linear_velocity.0 -= right * tangential.signum() * step;
        }

        // Saut : soit posé, soit dans la fenêtre de coyote time. L'impulsion
        // « consomme » le coyote pour ne pas resauter une fois en l'air.
        let jump = keyboard.pressed(KeyCode::Space);
        if jump && !player.holding_jump && (contact.grounded.is_some() || contact.coyote > 0.) {
            linear_velocity.0 += up * JUMP_SPEED;
            contact.coyote = 0.;
        }
        player.holding_jump = jump;

        // Transport : on rend la vitesse de surface du support. Comme `carried`
        // est **mémorisé** hors contact (voir `transport`), le retrait ci-dessus
        // et ce ré-ajout restent un no-op en vol : pas de marche de vitesse.
        linear_velocity.0 += contact.carried;
    }
}

/// Axe de marche : `A`/`←` et `D`/`→`.
fn axis(keyboard: &ButtonInput<KeyCode>) -> f32 {
    if keyboard.pressed(KeyCode::KeyA) || keyboard.pressed(KeyCode::ArrowLeft) {
        -1.
    } else if keyboard.pressed(KeyCode::KeyD) || keyboard.pressed(KeyCode::ArrowRight) {
        1.
    } else {
        0.
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::{PhysicsPlugin, finish_avian, fixed_step};
    use crate::sandbox::{
        PLAYER_GROUP, SOLID_GROUP, configure_sandbox_sets,
        transport::{COYOTE_TIME, GroundProbe},
    };

    /// Montage **minimal** : pas de gravité, pas d'orbite, pas de rendu — juste
    /// le contrôleur du joueur et le contact au sol partagé.
    fn minimal_app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<ButtonInput<KeyCode>>()
            // `player_control` lit `MapOpen` (gèle les commandes) : la ressource
            // appartient à `SandboxMapPlugin`, absent de ce montage minimal.
            .init_resource::<MapOpen>()
            .add_plugins(PhysicsPlugin {
                show_debug_gizmo: false,
            })
            .add_plugins((
                crate::sandbox::transport::SandboxTransportPlugin,
                SandboxPlayerPlugin,
            ));
        finish_avian(&mut app);
        configure_sandbox_sets(&mut app);
        app
    }

    /// Support **cinématique** circulaire (rayon 100) centré à l'origine.
    fn spawn_support(app: &mut App, linear: Vec2, angular: f32) -> Entity {
        app.world_mut()
            .spawn((
                RigidBody::Kinematic,
                Collider::circle(100.),
                Position(Vec2::ZERO),
                Rotation::IDENTITY,
                LinearVelocity(linear),
                AngularVelocity(angular),
                CollisionLayers::from_bits(SOLID_GROUP, SOLID_GROUP | PLAYER_GROUP),
            ))
            .id()
    }

    /// Joueur dynamique posé juste au-dessus du support.
    fn spawn_player(app: &mut App) -> Entity {
        app.world_mut()
            .spawn((
                SandboxPlayer::default(),
                GroundContact::default(),
                GroundProbe::new(PLAYER_RADIUS),
                RigidBody::Dynamic,
                Collider::circle(PLAYER_RADIUS),
                Position(Vec2::new(0., 100. + PLAYER_RADIUS)),
                Rotation::IDENTITY,
                LinearVelocity::ZERO,
                CollisionLayers::from_bits(PLAYER_GROUP, SOLID_GROUP | PLAYER_GROUP),
                LockedAxes::ROTATION_LOCKED,
            ))
            .id()
    }

    fn velocity(app: &App, player: Entity) -> Vec2 {
        app.world().get::<LinearVelocity>(player).unwrap().0
    }

    fn contact(app: &App, player: Entity) -> &GroundContact {
        app.world().get::<GroundContact>(player).unwrap()
    }

    /// Appuie / relâche sans `InputPlugin` (le contrôle lit `pressed`).
    fn set_key(app: &mut App, key: KeyCode, down: bool) {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        if down {
            keys.press(key);
        } else {
            keys.release(key);
        }
    }

    /// Posé sur un support qui translate, le joueur hérite de sa vitesse.
    #[test]
    fn player_inherits_a_moving_support_velocity() {
        let mut app = minimal_app();
        spawn_support(&mut app, Vec2::new(50., 0.), 0.);
        let player = spawn_player(&mut app);

        for _ in 0..10 {
            fixed_step(&mut app);
        }

        let carried = contact(&app, player).carried;
        assert!(
            (carried - Vec2::new(50., 0.)).length() < 1.,
            "vitesse transmise {carried:?}"
        );
    }

    /// **Régression v4.** Sauter d'une plateforme mobile **conserve** la vitesse
    /// tangentielle héritée : `carried` n'est plus effacé au premier tick en
    /// l'air (c'était la marche de vitesse du bug).
    #[test]
    fn jumping_from_a_moving_support_keeps_the_tangential_velocity() {
        let mut app = minimal_app();
        spawn_support(&mut app, Vec2::new(50., 0.), 0.);
        let player = spawn_player(&mut app);

        for _ in 0..10 {
            fixed_step(&mut app);
        }
        assert!(contact(&app, player).grounded.is_some(), "doit être posé");
        assert!((velocity(&app, player).x - 50.).abs() < 1.);

        set_key(&mut app, KeyCode::Space, true);
        fixed_step(&mut app);
        set_key(&mut app, KeyCode::Space, false);

        // Sans gravité, le joueur reste en vol.
        for _ in 0..30 {
            fixed_step(&mut app);
        }

        assert!(contact(&app, player).grounded.is_none(), "doit être en vol");
        let v = velocity(&app, player);
        assert!(
            (v.x - 50.).abs() < 1.,
            "vitesse tangentielle perdue en vol : {v:?}"
        );
        assert!(
            (contact(&app, player).carried - Vec2::new(50., 0.)).length() < 1.,
            "`carried` doit survivre au décollage"
        );
    }

    /// **Régression v4.** Perdre le contact laisse une fenêtre de **coyote
    /// time** où le saut reste possible — et cette fenêtre est **consommée** par
    /// le saut.
    #[test]
    fn coyote_time_allows_a_jump_just_after_losing_the_ground() {
        let mut app = minimal_app();
        let support = app
            .world_mut()
            .spawn((
                RigidBody::Static,
                Collider::circle(100.),
                Position(Vec2::ZERO),
                Rotation::IDENTITY,
                CollisionLayers::from_bits(SOLID_GROUP, SOLID_GROUP | PLAYER_GROUP),
            ))
            .id();
        let player = spawn_player(&mut app);

        for _ in 0..10 {
            fixed_step(&mut app);
        }
        assert!(contact(&app, player).grounded.is_some(), "doit être posé");
        assert!(
            (contact(&app, player).coyote - COYOTE_TIME).abs() < 1e-6,
            "coyote plein au contact"
        );

        // Le sol disparaît : plus de contact, mais la fenêtre court encore.
        app.world_mut().despawn(support);
        fixed_step(&mut app);
        assert!(contact(&app, player).grounded.is_none(), "contact perdu");
        assert!(contact(&app, player).coyote > 0., "coyote entamé mais > 0");

        // Le saut est **encore** possible…
        set_key(&mut app, KeyCode::Space, true);
        let before = velocity(&app, player).y;
        fixed_step(&mut app);
        let after = velocity(&app, player).y;
        assert!(
            after - before > 100.,
            "saut coyote manqué : Δvy = {}",
            after - before
        );
        // …et il **consomme** la fenêtre (pas de second saut).
        assert_eq!(contact(&app, player).coyote, 0., "coyote consommé");
    }

    /// Le rayoncast de sol est celui du **joueur** (`12 u`), pas celui du
    /// vaisseau : un probe mal paramétré détecterait un sol trop haut ou trop
    /// bas.
    #[test]
    fn the_ground_probe_matches_the_body_radius() {
        let mut app = minimal_app();
        spawn_support(&mut app, Vec2::ZERO, 0.);
        // 120 u au-dessus de la surface : hors de la bande (~2,5 u).
        let player = app
            .world_mut()
            .spawn((
                SandboxPlayer::default(),
                GroundContact::default(),
                GroundProbe::new(PLAYER_RADIUS),
                RigidBody::Dynamic,
                Collider::circle(PLAYER_RADIUS),
                Position(Vec2::new(0., 100. + PLAYER_RADIUS + 20.)),
                Rotation::IDENTITY,
                LinearVelocity::ZERO,
                CollisionLayers::from_bits(PLAYER_GROUP, SOLID_GROUP | PLAYER_GROUP),
                LockedAxes::ROTATION_LOCKED,
            ))
            .id();

        fixed_step(&mut app);
        assert!(
            contact(&app, player).grounded.is_none(),
            "20 u au-dessus n'est pas un contact"
        );
    }
}
