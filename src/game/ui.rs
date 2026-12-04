//! Les deux surfaces d'UI ajoutées par l'économie : le **compteur de minerai**
//! et le **menu d'améliorations**.
//!
//! C'est la première UI `bevy_ui` du projet (l'agrégat `ui` était déjà compilé
//! mais inutilisé). Elle ne charge **aucun fichier d'asset** : la police est
//! celle par défaut, embarquée dans Bevy (`default_font`).
//!
//! - Le compteur est un nœud de texte en haut à gauche, permanent.
//! - Le menu s'ouvre et se ferme avec `Tab` (lu dans `Update`, pas dans le pas
//!   fixe). Il est **mutuellement exclusif** avec la carte : ouvrir le menu
//!   ferme la carte (`map::sync_overlay_cameras` règle alors les caméras).
//! - Tant qu'une surcouche est ouverte, le joueur ne peut plus agir : la même
//!   règle que la carte est appliquée à `input::update_local_input` et à la
//!   molette (`weapon::handle_weapon_switch`).
//!
//! Le menu n'existe que lorsqu'il est ouvert : il est **créé** à l'ouverture et
//! **désinséré** à la fermeture, donc ses lignes ne captent jamais un clic de
//! tir quand le jeu tourne. Le compteur, lui, est marqué [`Pickable::IGNORE`] :
//! il est dans le coin où l'on vise au clic gauche.

use bevy::prelude::*;

use crate::game::{
    map::MapState,
    upgrade::{Inventory, UpgradeKind},
};

pub struct UpgradeUiPlugin;

impl Plugin for UpgradeUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<UpgradeMenuState>()
            .add_systems(Startup, spawn_minerals_hud)
            .add_systems(Update, (toggle_upgrade_menu, sync_inventory_ui));
    }
}

/// État du menu d'améliorations. `open` pilote sa présence et, via
/// `map::sync_overlay_cameras`, l'activité des caméras.
#[derive(Debug, Default, Resource)]
pub struct UpgradeMenuState {
    pub open: bool,
}

/// Marqueur du texte du compteur de minerai.
#[derive(Debug, Component)]
struct MineralsHud;

/// Marqueur de la racine du menu (le nœud plein écran désinséré à la fermeture).
///
/// `pub(crate)` : le type apparaît dans la signature de `toggle_upgrade_menu`,
/// que la carte référence pour ordonner `sync_overlay_cameras`.
#[derive(Debug, Component)]
pub(crate) struct UpgradeMenuRoot;

/// Ligne cliquable d'une piste : porte le texte et reçoit le clic.
#[derive(Debug, Component)]
struct UpgradeRow(UpgradeKind);

const HUD_FONT_SIZE: f32 = 18.;
const TITLE_FONT_SIZE: f32 = 28.;
const ROW_FONT_SIZE: f32 = 20.;

/// Titre du menu. **ASCII pur** : la police par défaut embarquée dans Bevy
/// (`FiraMono-subset.ttf`) ne couvre que `U+0020..=U+007E`, donc « Améliorations »
/// s'afficherait sans les `é`. Même règle pour tous les textes ci-dessous
/// (voir le test `rendered_strings_are_ascii`).
const MENU_TITLE: &str = "Ameliorations";

const TEXT_COLOR: Color = Color::WHITE;
const ROW_BACKGROUND: Color = Color::srgba(0.15, 0.17, 0.22, 0.9);
const MENU_BACKGROUND: Color = Color::srgba(0.03, 0.04, 0.06, 0.85);

fn minerals_label(minerals: u32) -> String {
    format!("Minerai : {minerals}")
}

fn row_label(inventory: &Inventory, kind: UpgradeKind) -> String {
    format!(
        "{} - niveau {} (prochain : {} minerai)",
        kind.label(),
        inventory.level(kind),
        inventory.cost(kind),
    )
}

/// Compteur permanent, en haut à gauche (la minimap occupe le haut à droite).
fn spawn_minerals_hud(mut commands: Commands) {
    commands.spawn((
        MineralsHud,
        Text::new(minerals_label(0)),
        TextFont {
            font_size: FontSize::Px(HUD_FONT_SIZE),
            ..default()
        },
        TextColor(TEXT_COLOR),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(12.),
            left: Val::Px(12.),
            ..default()
        },
        // Ne doit pas capter le clic de tir qui vise dans ce coin.
        Pickable::IGNORE,
    ));
}

/// `Tab` bascule le menu ; ouvrir ferme la carte (une seule surcouche à la fois).
pub(crate) fn toggle_upgrade_menu(
    keys: Res<ButtonInput<KeyCode>>,
    mut state: ResMut<UpgradeMenuState>,
    mut map: ResMut<MapState>,
    inventory: Res<Inventory>,
    q_menu: Query<Entity, With<UpgradeMenuRoot>>,
    mut commands: Commands,
) {
    if !keys.just_pressed(KeyCode::Tab) {
        return;
    }

    state.open = !state.open;

    if state.open {
        map.open = false;
        spawn_menu(&mut commands, &inventory);
    } else {
        for entity in &q_menu {
            commands.entity(entity).despawn();
        }
    }
}

fn spawn_menu(commands: &mut Commands, inventory: &Inventory) {
    commands
        .spawn((
            UpgradeMenuRoot,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.),
                height: Val::Percent(100.),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                row_gap: Val::Px(8.),
                ..default()
            },
            BackgroundColor(MENU_BACKGROUND),
        ))
        .with_children(|parent| {
            parent.spawn((
                Text::new(MENU_TITLE),
                TextFont {
                    font_size: FontSize::Px(TITLE_FONT_SIZE),
                    ..default()
                },
                TextColor(TEXT_COLOR),
                Pickable::IGNORE,
            ));

            for kind in UpgradeKind::ALL {
                parent
                    .spawn((
                        UpgradeRow(kind),
                        Text::new(row_label(inventory, kind)),
                        TextFont {
                            font_size: FontSize::Px(ROW_FONT_SIZE),
                            ..default()
                        },
                        TextColor(TEXT_COLOR),
                        Node {
                            padding: UiRect::all(Val::Px(8.)),
                            ..default()
                        },
                        BackgroundColor(ROW_BACKGROUND),
                    ))
                    .observe(on_upgrade_row_click);
            }
        });
}

/// Achète la piste de la ligne cliquée. Un clic sans solde suffisant ne fait
/// rien (`Inventory::buy` renvoie `false`).
fn on_upgrade_row_click(
    event: On<PointerClick>,
    q_row: Query<&UpgradeRow>,
    mut inventory: ResMut<Inventory>,
) {
    let Ok(row) = q_row.get(event.entity) else {
        return;
    };

    inventory.buy(row.0);
}

/// Rafraîchit le compteur et les lignes quand l'inventaire change (gain de
/// minerai, achat d'un niveau).
fn sync_inventory_ui(
    inventory: Res<Inventory>,
    mut q_hud: Query<&mut Text, (With<MineralsHud>, Without<UpgradeRow>)>,
    mut q_row: Query<(&UpgradeRow, &mut Text), Without<MineralsHud>>,
) {
    if !inventory.is_changed() {
        return;
    }

    for mut text in &mut q_hud {
        text.0 = minerals_label(inventory.minerals());
    }

    for (row, mut text) in &mut q_row {
        text.0 = row_label(&inventory, row.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tous les textes affichés doivent tenir dans le sous-ensemble ASCII de la
    /// police embarquée, sans quoi ils s'afficheraient avec des trous.
    #[test]
    fn rendered_strings_are_ascii() {
        let inventory = Inventory::default();

        assert!(MENU_TITLE.is_ascii(), "le titre doit rester ASCII");
        assert!(
            minerals_label(0).is_ascii(),
            "le compteur doit rester ASCII"
        );
        for kind in UpgradeKind::ALL {
            assert!(
                row_label(&inventory, kind).is_ascii(),
                "la ligne {:?} doit rester ASCII",
                kind
            );
        }
    }

    /// Ouvrir le menu ferme la carte, et le fermer laisse la carte fermée : une
    /// seule surcouche à la fois.
    #[test]
    fn opening_the_menu_closes_the_map() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<UpgradeMenuState>()
            .init_resource::<MapState>()
            .init_resource::<Inventory>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_systems(Update, toggle_upgrade_menu);

        app.world_mut().resource_mut::<MapState>().open = true;

        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Tab);
        app.update();

        assert!(app.world().resource::<UpgradeMenuState>().open);
        assert!(
            !app.world().resource::<MapState>().open,
            "ouvrir le menu doit fermer la carte"
        );
    }
}
