//! Les deux briques de **mouvement** partagées par le joueur et le vaisseau.
//!
//! Elles ne sont partagées que par ce qui a une raison de l'être :
//!
//! - le **contact au sol** — un rayoncast le long de la verticale locale, la
//!   **mémoire** de la vitesse transmise par le support (`carried`) et la fenêtre
//!   de *coyote time*. C'est le correctif de §12 du plan, et c'est précisément la
//!   logique dont la duplication avait produit un bug de marche de vitesse ;
//! - l'**alignement** de la rotation sur la verticale locale, à taux borné.
//!
//! Le rayon de détection est **paramétré** ([`GroundProbe`]) : le joueur fait
//! `12 u`, le vaisseau `14 u` de demi-largeur, et un offset codé en dur serait
//! faux pour l'autre.

use std::f32::consts::FRAC_PI_2;

use avian2d::prelude::*;
use bevy::prelude::*;

use crate::{physics::FIXED_DT, utils::wrap_angle};

use super::SOLID_GROUP;

/// Branche le **contact au sol partagé** (joueur et vaisseau).
///
/// Un seul système pour les deux : la règle de §12 n'existe qu'ici.
pub struct SandboxTransportPlugin;

impl Plugin for SandboxTransportPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            FixedUpdate,
            update_ground_contact.in_set(super::SandboxSet::Ground),
        );
    }
}

/// Distance maximale parcourue par la balle de détection.
///
/// La bande de détection vaut `REACH + TARGET_DISTANCE` ; elle reste **nette**
/// (~2,5 u), contre ~13 u mesurés en v3 (`target_distance: 8.`). La tolérance au
/// saut ne dépend pas de la bande : c'est [`COYOTE_TIME`].
pub const GROUND_REACH: f32 = 1.;

/// Séparation à laquelle Avian considère les formes **en contact**.
pub const GROUND_TARGET_DISTANCE: f32 = 1.5;

/// Fenêtre de tolérance après avoir **perdu** le contact, en secondes.
///
/// Découplée de la bande de détection : c'est elle qui rattrape un contact
/// manqué un tick (surface bombée, support mobile, chute rapide).
pub const COYOTE_TIME: f32 = 0.1;

/// Sous cette accélération nette, on considère être en **zéro-g** : on **fige**
/// l'orientation courante. C'est le garde-fou du point neutre entre deux corps,
/// où `|a_net| -> 0` et `normalize(0)` est indéfini (NaN).
pub const FIELD_STRENGTH_THRESHOLD: f32 = 1.;

/// Vitesse de rotation vers la verticale locale, en degrés par seconde :
/// minimale quand on est déjà presque aligné, maximale quand on est très
/// désaligné (même schéma que `AlignPlayerWithForce.StartAlignment`).
const ALIGN_MIN_DEGREES_PER_SECOND: f32 = 5.;
const ALIGN_MAX_DEGREES_PER_SECOND: f32 = 150.;
/// Désalignement (degrés) au-delà duquel on tourne au maximum.
const ALIGN_FULL_SPEED_ANGLE: f32 = 90.;

/// État de contact d'un corps mobile avec un support **mobile**.
///
/// C'est le correctif de §12 mis en composant : `carried` n'est **réécrit que
/// posé**, et il est conservé tel quel en vol.
#[derive(Component, Debug, Default)]
pub struct GroundContact {
    /// Entité du support sous les pieds, si le rayoncast a touché.
    pub grounded: Option<Entity>,
    /// Vitesse de surface transmise au tick précédent (retirée avant de calculer
    /// la vitesse **propre**, puis ré-ajoutée).
    pub carried: Vec2,
    /// Temps restant de *coyote time*, en secondes.
    pub coyote: f32,
}

/// Réglages du rayoncast de sol, propres à la **taille** du corps.
///
/// Ce n'est **pas** le collider : c'est un cercle de rayon caractéristique,
/// suffisant pour la détection. Pour un rectangle dont la verticale locale est
/// `+Y`, prendre `largeur / 2` donne exactement la profondeur du bas de la
/// forme.
#[derive(Component, Clone, Copy, Debug)]
pub struct GroundProbe {
    pub radius: f32,
}

impl GroundProbe {
    pub fn new(radius: f32) -> Self {
        Self { radius }
    }
}

/// Vitesse du point `point` d'un solide qui translate (`linear`) et tourne
/// (`angular`) : `v + ω × r`, avec `r = point - center`.
///
/// En 2D, le produit vectoriel `ω × r` vaut `ω · perp(r) = ω · (-r.y, r.x)`.
/// Fonction **pure**, donc testable sans Avian.
pub fn surface_velocity(center: Vec2, linear: Vec2, angular: f32, point: Vec2) -> Vec2 {
    let r = point - center;
    linear + Vec2::new(-angular * r.y, angular * r.x)
}

/// Aligne `rotation` sur la **verticale locale** (opposée de l'accélération
/// nette), à **vitesse bornée** en degrés/seconde.
///
/// Sous [`FIELD_STRENGTH_THRESHOLD`], on ne touche à rien : c'est ce qui évite le
/// NaN et l'oscillation au point neutre entre deux corps.
pub fn align_to_local_vertical(rotation: &mut Rotation, net: Vec2) {
    if net.length() <= FIELD_STRENGTH_THRESHOLD {
        return;
    }

    // Le « haut » est opposé à l'accélération : le sol est sous les pieds.
    let up = -net.normalize();
    // La rotation locale `+Y` doit pointer le long de `up`.
    let target = up.y.atan2(up.x) - FRAC_PI_2;

    let current = rotation.as_radians();
    let error = wrap_angle(target - current);
    let t = (1. - error.to_degrees().abs() / ALIGN_FULL_SPEED_ANGLE).clamp(0., 1.);
    let degrees_per_second = ALIGN_MAX_DEGREES_PER_SECOND
        + (ALIGN_MIN_DEGREES_PER_SECOND - ALIGN_MAX_DEGREES_PER_SECOND) * t;
    let step = degrees_per_second.to_radians() * FIXED_DT;

    *rotation = Rotation::radians(current + error.clamp(-step, step));
}

/// Met à jour le contact au sol de **tous** les corps à [`GroundContact`].
///
/// Un seul système pour le joueur et le vaisseau : la règle de §12 (« `carried`
/// n'est réécrit que posé ») n'existe donc qu'à un endroit.
///
/// Les corps `RigidBodyDisabled` sont ignorés : un corps retiré du monde n'a pas
/// de support à détecter.
pub fn update_ground_contact(
    spatial_query: SpatialQuery,
    mut bodies: Query<
        (Entity, &Position, &Rotation, &GroundProbe, &mut GroundContact),
        Without<RigidBodyDisabled>,
    >,
    // Tout corps mobile peut servir de support (planète cinématique, vaisseau,
    // joueur). Le filtre de `cast_shape` exclut déjà le corps de lui-même.
    supports: Query<(&Position, &LinearVelocity, &AngularVelocity)>,
) {
    for (entity, position, rotation, probe, mut contact) in &mut bodies {
        let ball = Collider::circle(probe.radius);
        let direction = *rotation * Vec2::NEG_Y;
        let filter = SpatialQueryFilter::from_mask(SOLID_GROUP).with_excluded_entities([entity]);

        let hit = Dir2::new(direction).ok().and_then(|dir| {
            spatial_query.cast_shape(
                &ball,
                position.0,
                *rotation,
                dir,
                &ShapeCastConfig {
                    max_distance: GROUND_REACH,
                    target_distance: GROUND_TARGET_DISTANCE,
                    ..default()
                },
                &filter,
            )
        });

        contact.grounded = hit.map(|hit| hit.entity);
        contact.coyote = if contact.grounded.is_some() {
            COYOTE_TIME
        } else {
            (contact.coyote - FIXED_DT).max(0.)
        };

        // `carried` n'est **réécrit que posé**. Hors contact on garde la dernière
        // valeur, donc le retrait/ré-ajout du contrôle reste un no-op en vol :
        // c'est ce qui supprime la marche de vitesse de §12.
        if let Some((center, velocity, angular)) =
            contact.grounded.and_then(|entity| supports.get(entity).ok())
        {
            contact.carried = surface_velocity(center.0, velocity.0, angular.0, position.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Translation pure : la vitesse de surface est la vitesse linéaire, partout.
    #[test]
    fn surface_velocity_pure_translation() {
        let velocity = surface_velocity(Vec2::ZERO, Vec2::new(50., 0.), 0., Vec2::new(0., 10.));
        assert_eq!(velocity, Vec2::new(50., 0.));
    }

    /// Rotation pure : la vitesse est tangentielle et de norme `|ω|·r`.
    #[test]
    fn surface_velocity_pure_rotation() {
        let velocity = surface_velocity(Vec2::ZERO, Vec2::ZERO, 2., Vec2::new(0., 10.));
        // ω × r = 2 · perp((0,10)) = 2 · (-10, 0) = (-20, 0).
        assert!((velocity - Vec2::new(-20., 0.)).length() < 1e-4, "{velocity:?}");
        assert!(velocity.dot(Vec2::new(0., 10.)).abs() < 1e-4, "tangentielle");
    }

    /// Sous le seuil de champ, l'orientation est **figée** : aucune écriture,
    /// donc aucun NaN possible (`normalize(0)`).
    #[test]
    fn alignment_freezes_in_zero_g() {
        let mut rotation = Rotation::radians(0.7);
        let before = rotation.as_radians();
        for net in [Vec2::ZERO, Vec2::new(0.5, -0.5)] {
            align_to_local_vertical(&mut rotation, net);
            assert_eq!(rotation.as_radians(), before, "figée sous le seuil");
            assert!(rotation.as_radians().is_finite(), "pas de NaN");
        }
    }

    /// Loin du seuil, l'alignement va bien vers la verticale locale, et il est
    /// **borné** : jamais plus que la vitesse maximale par tick.
    #[test]
    fn alignment_is_bounded_and_converges() {
        let mut rotation = Rotation::IDENTITY;
        // Accélération vers +y : la verticale locale est **-y**, donc le repère
        // doit faire un demi-tour.
        let net = Vec2::new(0., 700.);
        let max_step = ALIGN_MAX_DEGREES_PER_SECOND.to_radians() * FIXED_DT;

        let mut previous = rotation.as_radians();
        let mut turned = 0.;
        for _ in 0..600 {
            align_to_local_vertical(&mut rotation, net);
            let step = wrap_angle(rotation.as_radians() - previous);
            // Borne **haute** seulement : le `clamp` borne le pas, mais le
            // dernier pas se réduit à l'erreur restante, donc peut être plus
            // petit que la vitesse minimale.
            assert!(step.abs() <= max_step + 1e-4, "pas de {step} > {max_step}");
            turned += step.abs();
            previous = rotation.as_radians();
        }
        // La rotation locale `+Y` finit opposée à `net`, soit `-Y`.
        let up = rotation * Vec2::Y;
        assert!(
            (up - Vec2::NEG_Y).length() < 1e-3,
            "verticale locale {up:?}"
        );
        assert!(turned > 3., "a bien tourné : {turned}");
    }
}
