//! Caméra radiale : elle suit **l'entité pilotée** et tourne avec sa verticale
//! locale (le sol reste en bas de l'écran, quelle que soit la face de la
//! planète).
//!
//! « Entité pilotée » : le vaisseau quand le joueur est à bord ([`Aboard`]), le
//! joueur sinon. Le joueur étant `RigidBodyDisabled` et caché à bord, sa
//! [`Position`] est **périmée** : suivre aveuglément le joueur laisserait la
//! caméra sur place pendant tout le vol.
//!
//! Elle **dézoome** à bord : le vaisseau est deux fois plus large qu'un piège à
//! joueur, et une manœuvre se lit mal quand on ne voit que le cockpit. Le
//! facteur [`SHIP_ZOOM_OUT`] est un **multiple entier** de [`PIXEL_SCALE`], donc
//! chaque pixel du canvas couvre toujours un nombre entier d'unités monde : le
//! rendu reste net, comme à pied.
//!
//! Elle rend dans l'image basse résolution du canvas ([`crate::canvas`]), comme
//! la caméra monde du jeu.

use avian2d::prelude::{Position, Rotation};
use bevy::{camera::RenderTarget, prelude::*};

use crate::{
    canvas::{PIXEL_SCALE, SceneImage},
    physics::FIXED_DT,
};

use super::{
    SandboxSet,
    player::SandboxPlayer,
    ship::{Aboard, SandboxShip},
};

/// Facteur de dézoom appliqué quand on pilote le vaisseau : on voit plus large
/// pour placer une manœuvre.
///
/// **Multiple entier** de [`PIXEL_SCALE`] pour rester net (chaque pixel du
/// canvas couvre un nombre entier d'unités monde). Le passer à `1.` supprime
/// tout dézoom.
pub const SHIP_ZOOM_OUT: f32 = 2.;

/// Durée de la transition à pied ⇄ à bord, en secondes.
///
/// La transition est **lissée** : un saut brutal de champ à la montée rendrait
/// la bascule illisible.
const ZOOM_TRANSITION_SECONDS: f32 = 0.25;

pub struct SandboxCameraPlugin;

impl Plugin for SandboxCameraPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_camera)
            // Le zoom est un état de **jeu**, pas de rendu : il vit dans le pas
            // fixe, donc il est reproductible (les tests le vérifient avec
            // `fixed_step`, pas avec une horloge réelle).
            .add_systems(FixedUpdate, update_zoom.in_set(SandboxSet::Control))
            // Après le pas : `Position`/`Rotation` sont à jour.
            .add_systems(PostUpdate, follow_player);
    }
}

/// Marqueur de la caméra du bac à sable.
#[derive(Component)]
pub struct SandboxCamera;

/// Échelle d'orthographe **visée** selon qu'on pilote ou non.
pub fn target_scale(aboard: bool) -> f32 {
    if aboard {
        PIXEL_SCALE * SHIP_ZOOM_OUT
    } else {
        PIXEL_SCALE
    }
}

/// Avance `current` vers `target` d'un pas, sans jamais **dépasser** la cible.
///
/// Fonction pure : c'est elle qui porte l'invariant « le zoom converge et ne
/// dépasse pas », testable sans monde Bevy.
pub fn approach_scale(current: f32, target: f32, step_seconds: f32) -> f32 {
    let t = (step_seconds / ZOOM_TRANSITION_SECONDS).clamp(0., 1.);
    current + (target - current) * t
}

fn spawn_camera(mut commands: Commands, scene: Res<SceneImage>) {
    let mut projection = OrthographicProjection::default_2d();
    projection.scale = target_scale(false);
    commands.spawn((
        Camera2d,
        Camera {
            order: -2,
            clear_color: Color::srgb(0.03, 0.04, 0.08).into(),
            ..default()
        },
        Projection::Orthographic(projection),
        RenderTarget::Image(scene.0.clone().into()),
        // Net : l'antialiasing lisserait les bords de pixel.
        Msaa::Off,
        Transform::default(),
        SandboxCamera,
    ));
}

/// Lisse l'échelle vers [`target_scale`] selon l'état de pilotage.
///
/// Tourne même carte ouverte : ce n'est qu'un champ de vision, rien n'y est
/// « joué ».
fn update_zoom(
    players: Query<Option<&Aboard>, With<SandboxPlayer>>,
    mut cameras: Query<&mut Projection, With<SandboxCamera>>,
) {
    let Ok(aboard) = players.single() else {
        return;
    };
    let Ok(mut projection) = cameras.single_mut() else {
        return;
    };
    let Projection::Orthographic(orthographic) = &mut *projection else {
        return;
    };
    orthographic.scale = approach_scale(
        orthographic.scale,
        target_scale(aboard.is_some()),
        FIXED_DT,
    );
}

fn follow_player(
    players: Query<(&Position, &Rotation, Option<&Aboard>), With<SandboxPlayer>>,
    ships: Query<(&Position, &Rotation), (With<SandboxShip>, Without<SandboxPlayer>)>,
    mut camera: Query<&mut Transform, With<SandboxCamera>>,
) {
    let Ok((position, rotation, aboard)) = players.single() else {
        return;
    };
    let Ok(mut transform) = camera.single_mut() else {
        return;
    };

    // À bord, c'est le **vaisseau** qui donne le cadre : le joueur est désactivé
    // et sa position n'est plus tenue à jour.
    let (position, rotation) = match aboard.and_then(|aboard| ships.get(aboard.0).ok()) {
        Some((ship_position, ship_rotation)) => (ship_position, ship_rotation),
        None => (position, rotation),
    };

    transform.translation.x = position.0.x;
    transform.translation.y = position.0.y;
    transform.rotation = Quat::from_rotation_z(rotation.as_radians());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::fixed_step;

    fn zoom_app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(SceneImage(Handle::default()))
            .add_plugins(SandboxCameraPlugin);
        app
    }

    fn scale(app: &mut App) -> f32 {
        let mut cameras = app
            .world_mut()
            .query_filtered::<&Projection, With<SandboxCamera>>();
        match cameras.single(app.world()).unwrap() {
            Projection::Orthographic(orthographic) => orthographic.scale,
            _ => panic!("la caméra du bac à sable est orthographique"),
        }
    }

    /// La cible est **exactement** `PIXEL_SCALE` à pied, et un multiple entier
    /// à bord (invariant de netteté du rendu pixel-perfect).
    #[test]
    fn the_target_scale_is_an_integer_multiple_of_the_pixel_scale() {
        assert_eq!(target_scale(false), PIXEL_SCALE);
        assert_eq!(target_scale(true), PIXEL_SCALE * SHIP_ZOOM_OUT);
        assert!(SHIP_ZOOM_OUT >= 1., "un « dézoom » ne doit pas zoomer");
        let ratio = target_scale(true) / target_scale(false);
        assert_eq!(ratio, ratio.round(), "ratio entier : {ratio}");
    }

    /// Le lissage **converge**, ne **dépasse** jamais, et va dans le bon sens.
    #[test]
    fn approaching_the_target_is_monotonic_and_bounded() {
        let target = target_scale(true);
        let mut current = target_scale(false);
        assert!(current < target);

        let mut previous_gap = (target - current).abs();
        for _ in 0..120 {
            current = approach_scale(current, target, FIXED_DT);
            let gap = (target - current).abs();
            assert!(current <= target + 1e-6, "dépassement : {current} > {target}");
            assert!(gap <= previous_gap + 1e-9, "le zoom s'éloigne de la cible");
            previous_gap = gap;
        }
        assert!(
            previous_gap < 0.01 * PIXEL_SCALE,
            "toujours à {previous_gap} de la cible après 2 s"
        );

        // Et le retour est symétrique : il redescend vers `PIXEL_SCALE`.
        for _ in 0..120 {
            current = approach_scale(current, target_scale(false), FIXED_DT);
        }
        assert!(
            (current - target_scale(false)).abs() < 0.01 * PIXEL_SCALE,
            "revenu à {current}"
        );
    }

    /// Le zoom suit l'état **de pilotage** : à pied on reste net, à bord on
    /// s'élargit.
    #[test]
    fn the_camera_zooms_out_when_aboard() {
        let mut app = zoom_app();
        app.update();

        let player = app.world_mut().spawn(SandboxPlayer::default()).id();
        let ship = app.world_mut().spawn(SandboxShip).id();
        app.update();

        // 30 pas : la transition est finie, on doit être à la cible.
        for _ in 0..30 {
            fixed_step(&mut app);
        }
        assert!(
            (scale(&mut app) - target_scale(false)).abs() < 1e-4,
            "à pied, la caméra garde son échelle : {}",
            scale(&mut app)
        );

        app.world_mut().entity_mut(player).insert(Aboard(ship));
        // Premier pas : le champ s'ouvre, mais **pas d'un coup**.
        fixed_step(&mut app);
        let just_aboard = scale(&mut app);
        assert!(
            just_aboard > target_scale(false) && just_aboard < target_scale(true),
            "transition brutale à l'embarquement : {just_aboard}"
        );

        for _ in 0..120 {
            fixed_step(&mut app);
        }
        assert!(
            (scale(&mut app) - target_scale(true)).abs() < 1e-3,
            "à bord, la caméra doit dézoomer : {}",
            scale(&mut app)
        );
    }
}
