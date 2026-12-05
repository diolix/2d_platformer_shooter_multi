//! Briques de mouvement pures : un ressort amorti et un bruit déterministe.
//!
//! Aucune dépendance — ni `rand`, ni crate d'animation. Testables sans app Bevy.
//!
//! Porté depuis `../texture-shader/src/ui/motion.rs` (voir
//! `docs/plan-boutons.md`).

/// Raideur et amortissement d'un [`Spring`].
#[derive(Clone, Copy, Debug)]
pub struct SpringParams {
    /// Raideur : plus grand = retour plus nerveux.
    pub stiffness: f32,
    /// Amortissement : `2·√stiffness` ≈ critique ; en dessous, ça oscille.
    pub damping: f32,
}

impl Default for SpringParams {
    fn default() -> Self {
        Self {
            stiffness: 320.0,
            damping: 18.0,
        }
    }
}

/// Ressort amorti scalaire, au repos en `0`.
///
/// On l'anime par impulsions de vitesse ([`impulse`](Self::impulse)) : c'est
/// robuste au re-clic en cours d'animation, contrairement à un tween one-shot.
#[derive(Clone, Copy, Debug, Default)]
pub struct Spring {
    /// Position courante.
    pub value: f32,
    /// Vitesse courante.
    pub velocity: f32,
}

impl Spring {
    /// Ajoute de la vitesse (une « poussée »).
    pub fn impulse(&mut self, velocity: f32) {
        self.velocity += velocity;
    }

    /// Avance d'un pas `dt` vers le repos et renvoie la position.
    ///
    /// Intégré en sous-pas d'au plus `1/240 s` : un `dt` long ne fait pas
    /// diverger le ressort aux framerates bas.
    pub fn step(&mut self, dt: f32, params: SpringParams) -> f32 {
        const MAX_STEP: f32 = 1.0 / 240.0;
        // Un `dt` aberrant (frame hitch) ne doit pas faire exploser la valeur.
        let mut remaining = dt.clamp(0.0, 0.25);
        while remaining > 0.0 {
            let h = remaining.min(MAX_STEP);
            let accel = -params.stiffness * self.value - params.damping * self.velocity;
            self.velocity += accel * h;
            self.value += self.velocity * h;
            remaining -= h;
        }
        self.value
    }
}

/// Bruit pseudo-aléatoire déterministe, dans `[-1, 1]`.
///
/// xorshift32 : suffisant pour varier un pitch, et sans dépendance `rand`.
/// `state` doit être amorcé **non nul**.
pub fn jitter(state: &mut u32) -> f32 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *state = x;
    // u32 → [0, 1] → [-1, 1]
    (x as f32 / u32::MAX as f32).mul_add(2.0, -1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_settles_to_rest() {
        let mut spring = Spring::default();
        spring.impulse(1.6);
        for _ in 0..240 {
            spring.step(1.0 / 60.0, SpringParams::default());
        }
        assert!(spring.value.abs() < 1e-3, "valeur = {}", spring.value);
    }

    #[test]
    fn spring_is_stable_at_low_framerate() {
        let mut spring = Spring::default();
        spring.impulse(10.0);
        for _ in 0..120 {
            let v = spring.step(0.1, SpringParams::default());
            assert!(v.is_finite());
            assert!(v.abs() < 10.0, "valeur = {v}");
        }
    }

    #[test]
    fn jitter_is_in_range_and_deterministic() {
        let mut a = 0x9E37_79B9;
        let mut b = 0x9E37_79B9;
        for _ in 0..1_000 {
            let x = jitter(&mut a);
            assert!((-1.0..=1.0).contains(&x), "x = {x}");
            assert_eq!(x, jitter(&mut b));
        }
    }
}
