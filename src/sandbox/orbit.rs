//! Rails circulaires : des corps célestes **cinématiques** dont la position est
//! une **fonction pure du temps fixe**.
//!
//! Rien n'est mémorisé : `RailOrbit::local_offset(t)` et sa dérivée
//! `local_velocity(t)` suffisent. La hiérarchie (soleil → planète → lune) est
//! résolue **parents d'abord** à chaque pas.

use std::collections::HashMap;

use avian2d::prelude::*;
use bevy::prelude::*;

use super::SandboxSet;

pub struct OrbitPlugin;

impl Plugin for OrbitPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(FixedUpdate, advance_orbits.in_set(SandboxSet::Orbits));
    }
}

/// Un corps céleste : un disque solide qui porte un **champ de gravité en loi de
/// puissance**, calqué sur `GravityVolume.CalculateGravityMagnitude` d'Outer
/// Wilds (voir `docs/plan-sandbox-gravite.md` §5bis).
///
/// Le rayon du **disque** n'est pas stocké : le `Collider` et le `Mesh2d` le
/// portent déjà (voir `setup`). Ici on ne décrit que le **champ**.
#[derive(Component, Debug, Clone, Copy)]
pub struct CelestialBody {
    /// Accélération à la surface (`d == upper_surface_radius`), en u/s².
    pub surface_acceleration: f32,
    /// Rayon où commence la décroissance en loi de puissance (la surface).
    pub upper_surface_radius: f32,
    /// Rayon sous lequel l'accélération reste constante (`surface_acceleration`).
    pub lower_surface_radius: f32,
    /// Rayon sous lequel l'accélération vaut `cutoff_acceleration`.
    pub cutoff_radius: f32,
    /// Plancher d'accélération au centre du corps (évite la singularité).
    pub cutoff_acceleration: f32,
    /// Portée du champ : au-delà, le corps n'attire plus (le « volume »).
    pub field_radius: f32,
    /// Exposant de la loi de puissance (`2` = `1/r²`, `1` = `1/r`).
    pub falloff_exponent: f32,
    /// Profondeur hiérarchique : soleil `0`, planète `1`, lune `2`. Ne sert
    /// qu'à ordonner les rails (parents d'abord) ; **plus** à choisir un
    /// dominant (la gravité est une simple somme, voir `gravity`).
    pub depth: u8,
}

impl CelestialBody {
    /// Paramètre gravitationnel `mu = a_surf · R_surf^p`.
    ///
    /// Choisi pour que `mu / R_surf^p == surface_acceleration` : la courbe est
    /// donc **continue** au passage surface / loi de puissance.
    pub fn mu(&self) -> f32 {
        self.surface_acceleration * self.upper_surface_radius.powf(self.falloff_exponent)
    }

    /// Norme de l'accélération subie à la distance `d` du centre.
    ///
    /// Courbe d'Outer Wilds : `mu/d^p` au-delà de la surface, constante dans la
    /// bande basse, fondu linéaire vers `cutoff_acceleration` sous la surface,
    /// nulle au-delà de `field_radius`. **Continue** et **décroissante**.
    pub fn gravity_magnitude(&self, d: f32) -> f32 {
        if d > self.field_radius {
            0.
        } else if d > self.upper_surface_radius {
            self.mu() / d.powf(self.falloff_exponent)
        } else if d > self.lower_surface_radius {
            self.surface_acceleration
        } else if d > self.cutoff_radius {
            let span = self.lower_surface_radius - self.cutoff_radius;
            let t = if span > 0. {
                1. - (d - self.cutoff_radius) / span
            } else {
                1.
            };
            self.surface_acceleration
                + (self.cutoff_acceleration - self.surface_acceleration) * t
        } else {
            self.cutoff_acceleration
        }
    }

    /// Accélération vectorielle subie par le point `point`, dirigée vers le
    /// centre `center`.
    pub fn acceleration_at(&self, center: Vec2, point: Vec2) -> Vec2 {
        let delta = center - point;
        let d = delta.length();
        if d <= f32::EPSILON {
            return Vec2::ZERO;
        }
        delta / d * self.gravity_magnitude(d)
    }
}

/// Orbite **circulaire** autour d'un parent.
///
/// Le repère du rail est **aligné sur le monde** (pas sur la rotation du
/// parent) : la position du parent s'ajoute simplement au décalage local.
#[derive(Component, Debug, Clone, Copy)]
pub struct RailOrbit {
    pub parent: Entity,
    pub orbit_radius: f32,
    /// Période de révolution, en secondes simulées.
    pub period: f32,
    /// Angle initial, en radians.
    pub phase0: f32,
}

impl RailOrbit {
    /// Décalage du corps par rapport à son parent, à l'instant `t`.
    pub fn local_offset(&self, t: f32) -> Vec2 {
        let angle = self.phase0 + std::f32::consts::TAU * t / self.period;
        Vec2::new(angle.cos(), angle.sin()) * self.orbit_radius
    }

    /// Vitesse du corps **relative au parent**, à l'instant `t` (dérivée du
    /// décalage : tangentielle, de norme `2π·r/T`).
    pub fn local_velocity(&self, t: f32) -> Vec2 {
        let omega = std::f32::consts::TAU / self.period;
        let angle = self.phase0 + omega * t;
        Vec2::new(-angle.sin(), angle.cos()) * (self.orbit_radius * omega)
    }
}

/// Rotation propre d'un corps (le sol tourne sous le joueur).
#[derive(Component, Debug, Clone, Copy)]
pub struct Spin {
    pub angular_velocity: f32,
    pub angle0: f32,
}

impl Spin {
    /// Angle du corps à l'instant `t`.
    pub fn angle_at(&self, t: f32) -> f32 {
        self.angle0 + self.angular_velocity * t
    }
}

/// Place chaque corps céleste sur son rail, à `t = Time<Fixed>::elapsed_secs()`.
///
/// Les corps portent [`CustomPositionIntegration`] (voir `setup`) : Avian
/// n'intègre **pas** leur position depuis la vitesse. On écrit donc `Position`
/// / `Rotation` directement (téléport), et on expose la vitesse analytique dans
/// `LinearVelocity` / `AngularVelocity` pour que les contacts voient la bonne
/// vitesse relative (un joueur posé dessus est transporté proprement).
fn advance_orbits(
    time: Res<Time>,
    mut bodies: Query<(
        Entity,
        &CelestialBody,
        Option<&RailOrbit>,
        Option<&Spin>,
        &mut Position,
        &mut Rotation,
        &mut LinearVelocity,
        &mut AngularVelocity,
    )>,
) {
    let t = time.elapsed_secs();

    // Phase 1 : instantané (positions courantes), pour résoudre la hiérarchie
    // sans conflit d'emprunt (on ne peut pas lire la `Position` d'un parent en
    // tenant un `&mut` dessus).
    let mut snapshot: Vec<(Entity, u8, Option<RailOrbit>, Vec2)> = bodies
        .iter_mut()
        .map(|(entity, body, rail, _spin, position, ..)| {
            (entity, body.depth, rail.copied(), position.0)
        })
        .collect();
    snapshot.sort_by_key(|(_, depth, _, _)| *depth);

    // Phase 2 : position **et** vitesse absolues, parents d'abord.
    let mut world: HashMap<Entity, (Vec2, Vec2)> = HashMap::new();
    for (entity, _depth, rail, current) in &snapshot {
        let pose = match rail {
            Some(rail) => {
                let (parent_pos, parent_vel) = world
                    .get(&rail.parent)
                    .copied()
                    .unwrap_or((Vec2::ZERO, Vec2::ZERO));
                (
                    parent_pos + rail.local_offset(t),
                    parent_vel + rail.local_velocity(t),
                )
            }
            // Sans rail (le soleil) : on garde la position posée au spawn.
            None => (*current, Vec2::ZERO),
        };
        world.insert(*entity, pose);
    }

    // Phase 3 : écriture.
    for (entity, _body, _rail, spin, mut position, mut rotation, mut linvel, mut angvel) in
        &mut bodies
    {
        let Some((world_position, world_velocity)) = world.get(&entity).copied() else {
            continue;
        };
        position.0 = world_position;
        linvel.0 = world_velocity;
        if let Some(spin) = spin {
            *rotation = Rotation::radians(spin.angle_at(t));
            angvel.0 = spin.angular_velocity;
        } else {
            angvel.0 = 0.;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn orbit() -> RailOrbit {
        RailOrbit {
            parent: Entity::PLACEHOLDER,
            orbit_radius: 100.,
            period: 4.,
            phase0: 0.,
        }
    }

    /// Le décalage est une fonction **pure** du temps : valeurs connues.
    #[test]
    fn local_offset_is_a_pure_function_of_time() {
        let orbit = orbit();
        let quarter = orbit.local_offset(1.); // T/4 -> 90°
        assert!((quarter - Vec2::new(0., 100.)).length() < 1e-3, "{quarter:?}");
        let half = orbit.local_offset(2.); // T/2 -> 180°
        assert!((half - Vec2::new(-100., 0.)).length() < 1e-3, "{half:?}");
        // Boucle complète.
        assert!((orbit.local_offset(4.) - orbit.local_offset(0.)).length() < 1e-3);
    }

    /// La vitesse est tangente au rayon et de norme `2π·r/T`.
    #[test]
    fn local_velocity_is_tangent() {
        let orbit = orbit();
        for step in 0..8 {
            let t = step as f32 * 0.5;
            let offset = orbit.local_offset(t);
            let velocity = orbit.local_velocity(t);
            assert!(offset.dot(velocity).abs() < 1e-2, "non tangente à t={t}");
            let expected = std::f32::consts::TAU * orbit.orbit_radius / orbit.period;
            assert!((velocity.length() - expected).abs() < 1e-2);
        }
    }

    /// Après intégration par Avian, le corps reste **exactement** sur son rail
    /// (la position écrite est la position analytique, pas une intégration).
    #[test]
    fn body_stays_on_its_rail() {
        use crate::physics::{PhysicsPlugin, finish_avian, fixed_step};

        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(PhysicsPlugin {
                show_debug_gizmo: false,
            })
            .add_plugins(OrbitPlugin);
        finish_avian(&mut app);

        let sun = app
            .world_mut()
            .spawn((
                test_body(0),
                RigidBody::Kinematic,
                Position(Vec2::ZERO),
                Rotation::IDENTITY,
                LinearVelocity::ZERO,
                AngularVelocity(0.),
                CustomPositionIntegration,
            ))
            .id();

        let planet = app
            .world_mut()
            .spawn((
                test_body(1),
                RailOrbit {
                    parent: sun,
                    orbit_radius: 300.,
                    period: 6.,
                    phase0: 0.7,
                },
                RigidBody::Kinematic,
                Position(Vec2::ZERO),
                Rotation::IDENTITY,
                LinearVelocity::ZERO,
                AngularVelocity(0.),
                CustomPositionIntegration,
            ))
            .id();

        // 40 pas : 40/60 s ≈ 0.67 s simulée.
        for _ in 0..40 {
            fixed_step(&mut app);
        }

        let time = app.world().resource::<Time<Fixed>>().elapsed_secs();
        let rail = *app.world().get::<RailOrbit>(planet).unwrap();
        let expected = rail.local_offset(time);
        let actual = app.world().get::<Position>(planet).unwrap().0;
        assert!(
            (actual - expected).length() < 1e-2,
            "sur le rail : {actual:?}, attendu {expected:?}"
        );
    }

    /// Corps d'essai : surface à `50`, `a_surf = 100`, `p = 2`.
    fn test_body(depth: u8) -> CelestialBody {
        CelestialBody {
            surface_acceleration: 100.,
            upper_surface_radius: 50.,
            lower_surface_radius: 40.,
            cutoff_radius: 10.,
            cutoff_acceleration: 5.,
            field_radius: 1_000.,
            falloff_exponent: 2.,
            depth,
        }
    }

    /// La courbe est **continue** au passage surface / loi de puissance :
    /// `mu/R_surf^p == a_surf` par construction de `mu`.
    #[test]
    fn magnitude_is_continuous_across_the_surface() {
        let body = test_body(0);
        let inside = body.gravity_magnitude(49.999);
        let outside = body.gravity_magnitude(50.001);
        assert!((inside - 100.).abs() < 1e-2, "dans la bande : {inside}");
        assert!(
            (outside - inside).abs() < 0.1,
            "saut de {inside} à {outside} à la surface"
        );
    }

    /// La courbe **décroît** avec la distance **au-dessus de la surface** :
    /// approcher un corps ne fait jamais bondir la traction. (Sous la surface,
    /// c'est l'inverse : l'accélération remonte du plancher vers `a_surf`.)
    #[test]
    fn magnitude_decreases_with_distance() {
        let body = test_body(0);
        let mut previous = f32::INFINITY;
        let mut d = body.upper_surface_radius;
        while d <= body.field_radius {
            let magnitude = body.gravity_magnitude(d);
            assert!(
                magnitude <= previous + 1e-3,
                "remontée à d={d} : {previous} -> {magnitude}"
            );
            previous = magnitude;
            d += 5.;
        }
    }

    /// Au-delà de `field_radius`, plus rien ; et la valeur **à** la frontière est
    /// petite devant `surface_acceleration` (sinon on sentirait la marche).
    #[test]
    fn field_is_cut_at_its_radius() {
        let body = test_body(0);
        assert_eq!(body.gravity_magnitude(1_000.1), 0.);
        let edge = body.gravity_magnitude(1_000.);
        assert!(
            edge < body.surface_acceleration * 0.02,
            "marche de {edge} au bord"
        );
    }

    /// Sous la surface, l'accélération tombe doucement vers le plancher (pas de
    /// singularité en `d -> 0`).
    #[test]
    fn magnitude_has_a_finite_floor_at_the_center() {
        let body = test_body(0);
        assert!((body.gravity_magnitude(40.) - 100.).abs() < 1e-3, "haut du fondu");
        assert!((body.gravity_magnitude(10.) - 5.).abs() < 1e-3, "plancher");
        assert_eq!(body.gravity_magnitude(0.), 5., "pas de divergence");
    }

    /// L'accélération pointe vers le centre et a la norme de la courbe.
    #[test]
    fn acceleration_points_to_the_center() {
        let body = test_body(0);
        let a = body.acceleration_at(Vec2::ZERO, Vec2::new(100., 0.));
        assert!(a.x < 0. && a.y == 0., "dirigée vers le centre : {a:?}");
        assert!(
            (a.length() - body.gravity_magnitude(100.)).abs() < 1e-3,
            "norme incohérente"
        );
    }
}
