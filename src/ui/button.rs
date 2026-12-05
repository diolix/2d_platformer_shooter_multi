//! Le widget bouton : apparence, profondeur, états et retour animé.
//!
//! Trois entités par bouton : la **racine** (picking + état), la **face** (seule
//! animée : couleur, ombre, `UiTransform`) et le **label** (jamais mis à
//! l'échelle, pour rester droit pendant le squash).
//!
//! Porté depuis `../texture-shader/src/ui/button.rs` (voir
//! `docs/plan-boutons.md`).
//!
//! L'état d'interaction vient de composants Bevy existants — `Hovered`
//! (picking), `Pressed` et `InteractionDisabled` (`bevy_ui`) — complétés par des
//! **impulsions** posées par observateurs ([`on_activate`],
//! [`on_press_refused`]) : le pop et le clic partent sur l'activation réelle
//! (`Activate`), pas sur un simple relâchement (qui peut être annulé).

use bevy::{
    color::Mix,
    picking::{Pickable, hover::Hovered},
    prelude::*,
    text::FontSize,
    ui::{BoxShadow, InteractionDisabled, Pressed, Val2},
    ui_widgets::{Activate, Button},
};

use super::motion::Spring;
use crate::ui::{UiFont, UiTheme};

/// Marque un bouton de la librairie.
#[derive(Component)]
pub struct UiButton;

/// Marque la face animée d'un bouton (enfant de [`UiButton`]).
#[derive(Component)]
pub struct Face;

/// Marque le porteur du label (enfant de [`UiButton`], **jamais** animé).
#[derive(Component)]
pub struct Label;

/// État animé d'un bouton, écrit par [`animate_faces`].
#[derive(Component, Default)]
pub struct ButtonFeedback {
    hover: f32,
    press: f32,
    flash: f32,
    pop: Spring,
    /// Amplitude restante de l'anticipation, `1 -> 0`.
    lift: f32,
    /// Amplitude restante de la secousse de refus, `1 -> 0`.
    refuse: f32,
    refuse_clock: f32,
    was_hovered: bool,
    was_pressed: bool,
    last_tick: f32,

    /// Vrai une seule frame au début d'un survol (tick), lu par `sfx`.
    pub hover_started: bool,
    /// Vrai une seule frame au début d'un enfoncement, lu par `sfx`.
    pub press_started: bool,
    /// Vrai une seule frame à l'activation réelle, lu par `sfx`.
    pub activated: bool,
    /// Vrai une seule frame à une tentative sur bouton désactivé, lu par `sfx`.
    pub refused: bool,
}

/// Bundle prêt à `spawn`, sur le modèle du `button()` de
/// `examples/ui/widgets/button.rs`.
///
/// L'appelant attache l'action et, s'il veut un bouton inerte (mais qui
/// **secoue** quand on insiste), `InteractionDisabled` :
///
/// ```ignore
/// parent.spawn((
///     ui::button(&theme, &font, "JOUER"),
///     observe(|_: On<Activate>| { /* … */ }),
/// ));
/// ```
pub fn button(theme: &UiTheme, font: &UiFont, label: &str) -> impl Bundle {
    (
        UiButton,
        Button,
        Hovered::default(),
        ButtonFeedback::default(),
        // Taille dérivée du contenu + padding : `button_width` / `button_height`
        // sont des **minimums**, pas des tailles fixes, sinon le padding interne
        // n'aurait aucun effet (le libellé est centré).
        Node {
            min_width: px(theme.button_width),
            min_height: px(theme.button_height),
            padding: UiRect::axes(px(theme.button_padding.x), px(theme.button_padding.y)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        children![
            // Face : SEULE entité animée. Porte la couleur, la bordure, l'ombre
            // et le `UiTransform`. `Pickable::IGNORE` : le pointeur doit
            // atteindre la racine, pas elle.
            (
                Face,
                Pickable::IGNORE,
                Node {
                    position_type: PositionType::Absolute,
                    left: px(0),
                    top: px(0),
                    width: percent(100),
                    height: percent(100),
                    border: UiRect::all(px(theme.button_border)),
                    ..default()
                },
                BackgroundColor(theme.bg),
                BorderColor::all(theme.border),
                BoxShadow::new(
                    theme.shadow_color,
                    px(theme.shadow_offset.x),
                    px(theme.shadow_offset.y),
                    px(theme.shadow_spread),
                    px(0), // pas de flou : ombre dure, « pixel ».
                ),
                UiTransform::IDENTITY,
            ),
            // Label : frère de la face, donc hors du squash. En **flux** (pas
            // absolu) pour que sa taille compte dans celle du bouton et que le
            // padding de la racine s'applique.
            (
                Label,
                Pickable::IGNORE,
                Node {
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                children![(
                    Text::new(label),
                    TextFont {
                        font: font.source.clone(),
                        font_size: FontSize::Px(theme.font_size),
                        font_smoothing: font.smoothing,
                        ..default()
                    },
                    TextColor(theme.text),
                )],
            ),
        ],
    )
}

/// Branche les observateurs de juice sur l'app.
///
/// Ils sont **globaux** mais filtrés par la présence de [`ButtonFeedback`] :
/// les boutons du panneau (socle) n'en portent pas et ne déclenchent rien.
pub fn register_observers(app: &mut App) {
    app.add_observer(on_activate).add_observer(on_press_refused);
}

/// Activation réelle : pop (ressort) + flash + son de clic.
fn on_activate(activate: On<Activate>, theme: Res<UiTheme>, mut buttons: Query<&mut ButtonFeedback>) {
    let Ok(mut feedback) = buttons.get_mut(activate.entity) else {
        return;
    };
    feedback.pop.impulse(theme.pop_impulse);
    feedback.flash = 1.0;
    feedback.activated = true;
}

/// Tentative de clic sur un bouton **désactivé** : secousse + son de refus.
///
/// Le `Button` de Bevy n'insère ni `Pressed` ni `Activate` quand
/// `InteractionDisabled` est posé, mais le `PointerPress` reste émis : c'est ce
/// qui rend le refus possible sans jamais activer le bouton.
fn on_press_refused(
    press: On<PointerPress>,
    mut buttons: Query<(&mut ButtonFeedback, Has<InteractionDisabled>)>,
) {
    let Ok((mut feedback, disabled)) = buttons.get_mut(press.entity) else {
        return;
    };
    if disabled {
        feedback.refuse = 1.0;
        feedback.refuse_clock = 0.0;
        feedback.refused = true;
    }
}

/// Échelle de la face à partir des progressions. Pure, testable.
fn face_scale(theme: &UiTheme, hover: f32, press: f32, lift: f32, pop: f32) -> Vec2 {
    let base = 1.0 + hover * theme.hover_gain;
    Vec2::new(
        base + press * theme.squash_x - lift,
        base - press * theme.squash_y + lift,
    ) + Vec2::splat(pop)
}

/// Décalage X de la secousse de refus pour `t` dans `0..1`. Pure, testable.
fn refuse_offset(theme: &UiTheme, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    // Trois demi-pas en dents de scie, amplitude qui s'éteint.
    let dir = if ((t * 3.0).floor() as i32) % 2 == 0 {
        1.0
    } else {
        -1.0
    };
    dir * theme.refuse_amplitude * (1.0 - t)
}

/// Anime toutes les faces : survol, enfoncement (squash + appui), pop, flash et
/// refus.
///
/// Les transitions (`hover_started`, `press_started`, `activated`, `refused`)
/// sont exposées sur [`ButtonFeedback`] pour que `sfx` joue **après** ce système.
#[allow(clippy::type_complexity)]
pub fn animate_faces(
    time: Res<Time>,
    theme: Res<UiTheme>,
    mut faces: Query<
        (
            &ChildOf,
            &mut UiTransform,
            &mut BackgroundColor,
            &mut BorderColor,
            &mut BoxShadow,
        ),
        With<Face>,
    >,
    mut buttons: Query<
        (
            &mut ButtonFeedback,
            &Hovered,
            Has<Pressed>,
            Has<InteractionDisabled>,
        ),
        With<UiButton>,
    >,
) {
    let dt = time.delta_secs();
    let now = time.elapsed_secs();
    // Lissage exponentiel : indépendant du framerate.
    let k_hover = 1.0 - (-theme.hover_rate * dt).exp();
    let k_press = 1.0 - (-theme.press_rate * dt).exp();

    for (child_of, mut transform, mut bg, mut border, mut shadow) in &mut faces {
        let Ok((mut feedback, hovered, pressed, disabled)) = buttons.get_mut(child_of.parent())
        else {
            continue;
        };

        // Un bouton désactivé ne s'anime pas : ni survol, ni appui.
        let is_hovered = hovered.get() && !disabled;
        let is_pressed = pressed && !disabled;

        // Tick de survol : front montant, filtré par l'anti-rebond.
        feedback.hover_started =
            is_hovered && !feedback.was_hovered && (now - feedback.last_tick) >= theme.tick_throttle;
        if feedback.hover_started {
            feedback.last_tick = now;
        }
        feedback.press_started = is_pressed && !feedback.was_pressed;
        feedback.was_hovered = is_hovered;
        feedback.was_pressed = is_pressed;

        // Progressions lissées + anticipation (bref étirement avant l'appui).
        let hover_target = if is_hovered { 1.0 } else { 0.0 };
        let press_target = if is_pressed { 1.0 } else { 0.0 };
        feedback.hover += (hover_target - feedback.hover) * k_hover;
        feedback.press += (press_target - feedback.press) * k_press;
        if feedback.press_started {
            feedback.lift = 1.0;
        }
        feedback.lift = (feedback.lift - dt / theme.anticipate_time).max(0.0);
        let lift = feedback.lift * theme.anticipate;

        // Pop (ressort) ; flash qui s'éteint.
        let pop = feedback.pop.step(dt, theme.spring);
        feedback.flash = (feedback.flash - dt / theme.flash_time).max(0.0);

        // Secousse de refus.
        let mut refuse_x = 0.0;
        if feedback.refuse > 0.0 {
            feedback.refuse_clock += dt;
            let t = feedback.refuse_clock / theme.refuse_time;
            if t >= 1.0 {
                feedback.refuse = 0.0;
            } else {
                refuse_x = refuse_offset(&theme, t);
            }
        }

        // Face : squash/stretch non uniforme + enfoncement.
        transform.scale = face_scale(&theme, feedback.hover, feedback.press, lift, pop);
        let sink = feedback.press * theme.press_sink - lift * theme.press_sink;
        transform.translation = Val2::px(refuse_x, sink);

        // Ombre : elle se referme à l'appui (« la face rentre dans son ombre »).
        if let Some(style) = shadow.0.first_mut() {
            style.y_offset = px(theme.shadow_offset.y * (1.0 - feedback.press));
            style.spread_radius = px(theme.shadow_spread * (1.0 - feedback.press));
        }

        // Palette : fond + bordure, puis flash.
        let (base, hover_color, press_color) = if disabled {
            (theme.bg_disabled, theme.bg_disabled, theme.bg_disabled)
        } else {
            (theme.bg, theme.bg_hover, theme.bg_press)
        };
        let fill = base
            .mix(&hover_color, feedback.hover)
            .mix(&press_color, feedback.press)
            .mix(&theme.flash_color, feedback.flash * 0.8);
        bg.0 = fill;

        let edge = if disabled {
            theme.border_disabled
        } else {
            theme.border.mix(&theme.border_hover, feedback.hover)
        };
        *border = BorderColor::all(edge.mix(&theme.flash_color, feedback.flash * 0.5));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_scale_is_one() {
        let theme = UiTheme::default();
        let scale = face_scale(&theme, 0.0, 0.0, 0.0, 0.0);
        assert!((scale - Vec2::ONE).length() < f32::EPSILON);
    }

    #[test]
    fn press_widens_and_flattens_the_face() {
        let theme = UiTheme::default();
        let idle = face_scale(&theme, 0.0, 0.0, 0.0, 0.0);
        let pressed = face_scale(&theme, 0.0, 1.0, 0.0, 0.0);
        assert!(pressed.x > idle.x, "la face s'étale en largeur");
        assert!(pressed.y < idle.y, "la face s'écrase en hauteur");
    }

    #[test]
    fn hover_grows_and_pop_overshoots() {
        let theme = UiTheme::default();
        let idle = face_scale(&theme, 0.0, 0.0, 0.0, 0.0);
        let hovered = face_scale(&theme, 1.0, 0.0, 0.0, 0.0);
        let popping = face_scale(&theme, 1.0, 0.0, 0.0, 0.08);
        assert!(hovered.x > idle.x);
        assert!(popping.x > hovered.x && popping.y > hovered.y);
    }

    #[test]
    fn refuse_shakes_then_settles() {
        let theme = UiTheme::default();
        // Départ franc, alternance de signe, retour au repos.
        assert!(refuse_offset(&theme, 0.0).abs() > 0.0);
        assert!(refuse_offset(&theme, 0.1) * refuse_offset(&theme, 0.4) < 0.0);
        assert!(refuse_offset(&theme, 1.0).abs() < f32::EPSILON);
    }
}
