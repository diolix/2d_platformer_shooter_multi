//! Les deux surfaces d'UI de l'économie : le **compteur de minerai** et le
//! **graphe d'améliorations**.
//!
//! - Le compteur est un nœud de texte en haut à gauche, permanent.
//! - Le graphe s'ouvre et se ferme avec `Tab` (lu dans `Update`, pas dans le pas
//!   fixe). Il est **mutuellement exclusif** avec la carte : ouvrir le menu
//!   ferme la carte (`map::sync_overlay_cameras` règle alors les caméras).
//! - Tant qu'une surcouche est ouverte, le joueur ne peut plus agir : la même
//!   règle que la carte est appliquée à `input::update_local_input` et à la
//!   molette (`weapon::handle_weapon_switch`).
//!
//! # Le graphe, en `bevy_ui`
//!
//! Le menu n'existe que lorsqu'il est ouvert : il est **créé** à l'ouverture et
//! **désinséré** à la fermeture, donc ses nœuds ne captent jamais un clic de tir
//! quand le jeu tourne. Le compteur, lui, est marqué [`Pickable::IGNORE`] : il
//! est dans le coin où l'on vise au clic gauche.
//!
//! Chaque nœud du graphe est un **bouton** de la librairie maison
//! (`crate::ui::button`, voir `docs/plan-boutons.md`) : survol lissé, squash à
//! l'appui, pop à ressort, flash d'activation, **secousse de refus**
//! (`InteractionDisabled`) et bips synthétisés. Il porte un marqueur
//! [`SkillNodeButton`] et se positionne en absolu autour du centre de l'écran
//! (voir [`node_offset`]) ; l'achat part sur `Activate`.
//!
//! Une **arête** est un rectangle fin (`Node` de `EDGE_THICKNESS` de haut)
//! centré sur le milieu des deux nœuds et tourné par
//! [`UiTransform::rotation`] : il est `Pickable::IGNORE` et passe sous les nœuds
//! (`GlobalZIndex(-1)`). Sa couleur dit si le prérequis est acquis.
//!
//! Le graphe et la règle de déblocage vivent dans `game::upgrade` : ce module ne
//! fait que les dessiner et acheter.

use bevy::{
    picking::Pickable,
    prelude::*,
    text::{FontSize, Justify, TextLayout},
    ui::{GlobalZIndex, InteractionDisabled},
    ui_widgets::Activate,
};

use crate::{
    game::{
        map::MapState,
        player::Player,
        ship::PlayerLocation,
        upgrade::{Inventory, SkillNode},
    },
    ui::{self, UiFont, UiTheme},
};

pub struct UpgradeUiPlugin;

impl Plugin for UpgradeUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<UpgradeMenuState>()
            .add_systems(Startup, (spawn_minerals_hud, spawn_oxygen_hud, spawn_lingot_hud))
            .add_systems(
                Update,
                (toggle_upgrade_menu, sync_inventory_ui, sync_oxygen_hud),
            );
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

/// Marqueur du texte du compteur d'oxygène, sous celui du minerai.
#[derive(Debug, Component)]
struct OxygenHud;

/// Marqueur du texte du compteur de lingots, sous celui de l'oxygène.
#[derive(Debug, Component)]
struct LingotHud;

/// Marqueur de la racine du graphe (le nœud plein écran désinséré à la
/// fermeture).
///
/// `pub(crate)` : le type apparaît dans la signature de `toggle_upgrade_menu`,
/// que la carte référence pour ordonner `sync_overlay_cameras`.
#[derive(Debug, Component)]
pub(crate) struct UpgradeMenuRoot;

/// Un nœud achetable du graphe : porte le bouton et reçoit l'activation.
#[derive(Debug, Component)]
struct SkillNodeButton(SkillNode);

/// Une arête du graphe, ancrée sur son **prérequis** (l'extrémité « source »).
/// Sa couleur suit la satisfaction de ce prérequis.
#[derive(Debug, Component)]
struct SkillEdge(SkillNode);

const HUD_FONT_SIZE: f32 = 18.;
/// Décalage vertical du second compteur, pour ne pas empiler le texte.
const OXYGEN_HUD_TOP: f32 = 38.;
/// Décalage vertical du troisième compteur (les lingots), sous l'oxygène.
const LINGOT_HUD_TOP: f32 = 64.;
const TITLE_FONT_SIZE: f32 = 28.;

/// Largeur d'un nœud, en pixels logiques. Assez large pour le libellé et le
/// statut sur deux lignes (voir [`node_label`]).
const NODE_WIDTH: f32 = 230.;
/// Hauteur d'un nœud, en pixels logiques.
const NODE_HEIGHT: f32 = 66.;
/// Épaisseur d'une arête, en pixels logiques.
const EDGE_THICKNESS: f32 = 3.;

/// Arête dont le prérequis est acquis.
const EDGE_ACTIVE: Color = Color::srgb(0.55, 0.75, 0.95);
/// Arête dont le prérequis n'est pas encore acheté.
const EDGE_LOCKED: Color = Color::srgb(0.20, 0.22, 0.28);
/// Fond du nœud racine (toujours possédé).
const ROOT_BACKGROUND: Color = Color::srgb(0.22, 0.30, 0.45);

/// Titre du menu. **ASCII pur** : la police chargée (`NotoSansMono`) et le repli
/// embarqué restent volontairement limités aux textes ASCII, comme tous les
/// libellés du projet.
const MENU_TITLE: &str = "Ameliorations";

const TEXT_COLOR: Color = Color::WHITE;
const MENU_BACKGROUND: Color = Color::srgba(0.03, 0.04, 0.06, 0.85);

fn minerals_label(minerals: u32) -> String {
    format!("Minerai : {minerals}")
}

/// Compteur d'oxygène : secondes restantes. **ASCII** (une seule décimale,
/// zéro-paddée pour que le texte ne « saute » pas d'un caractère).
fn oxygen_label(oxygen: f32) -> String {
    format!("Oxygene : {oxygen:04.1} s")
}

/// Compteur de lingots, la monnaie des rochers dorés. **ASCII**.
fn lingot_label(lingots: u32) -> String {
    format!("Lingot : {lingots}")
}

/// Position du **centre** d'un nœud, en pixels logiques, relative au centre de
/// l'écran (l'axe Y descend).
///
/// Le graphe pend en grappe sous la racine : deux rangées de cinq nœuds
/// (branches du laser sur la première, économie/jetpack/oxygène sur la
/// seconde), et `Degat grenade` à côté de son prérequis `Lance-grenades`. Layout
/// fixe — la seule raison d'être de ces nombres est de laisser les arêtes
/// lisibles ; c'est un point de réglage **visuel** (non validé par un agent) :
/// à retoucher à l'œil si la fenêtre est étroite.
fn node_offset(node: SkillNode) -> Vec2 {
    match node {
        SkillNode::Vaisseau => Vec2::new(0., -210.),
        // Rangée haute : la famille du laser.
        SkillNode::LaserDamage => Vec2::new(-390., -60.),
        SkillNode::LaserRange => Vec2::new(-130., -60.),
        SkillNode::LaserWidth => Vec2::new(130., -60.),
        SkillNode::LaserPierce => Vec2::new(390., -60.),
        // Rangée du milieu : jetpack et économie.
        SkillNode::JetpackFuel => Vec2::new(-520., 90.),
        SkillNode::GrenadeUnlock => Vec2::new(-260., 90.),
        SkillNode::GrenadeCooldown => Vec2::new(0., 90.),
        SkillNode::OxygenCapacity => Vec2::new(260., 90.),
        SkillNode::AsteroidDensity => Vec2::new(520., 90.),
        // Sous son prérequis `Lance-grenades` : l'arête reste verticale.
        SkillNode::GrenadeDamage => Vec2::new(-260., 210.),
    }
}

/// Milieu, longueur et angle (radians, écran Y vers le bas) de l'arête
/// `from -> to`. Pure, testable.
fn edge_geometry(from: SkillNode, to: SkillNode) -> (Vec2, f32, f32) {
    let a = node_offset(from);
    let b = node_offset(to);
    let delta = b - a;
    (a + delta * 0.5, delta.length(), delta.y.atan2(delta.x))
}

/// Libellé d'un nœud : nom sur la première ligne, statut sur la seconde.
///
/// **ASCII pur** (voir [`SkillNode::label`]).
fn node_label(inventory: &Inventory, node: SkillNode) -> String {
    if node == SkillNode::Vaisseau {
        return format!("{}\nracine", node.label());
    }

    let status = if !inventory.prereqs_met(node) {
        "verrouille".to_string()
    } else if inventory.is_maxed(node) {
        format!("niv {} MAX", inventory.level(node))
    } else {
        format!(
            "niv {} cout {}",
            inventory.level(node),
            inventory.cost(node)
        )
    };

    format!("{}\n{status}", node.label())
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

/// Compteur d'oxygène, juste sous celui du minerai.
fn spawn_oxygen_hud(mut commands: Commands) {
    commands.spawn((
        OxygenHud,
        Text::new(oxygen_label(0.)),
        TextFont {
            font_size: FontSize::Px(HUD_FONT_SIZE),
            ..default()
        },
        TextColor(TEXT_COLOR),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(OXYGEN_HUD_TOP),
            left: Val::Px(12.),
            ..default()
        },
        Pickable::IGNORE,
    ));
}

/// Compteur de lingots, sous celui de l'oxygène.
fn spawn_lingot_hud(mut commands: Commands) {
    commands.spawn((
        LingotHud,
        Text::new(lingot_label(0)),
        TextFont {
            font_size: FontSize::Px(HUD_FONT_SIZE),
            ..default()
        },
        TextColor(TEXT_COLOR),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(LINGOT_HUD_TOP),
            left: Val::Px(12.),
            ..default()
        },
        Pickable::IGNORE,
    ));
}

/// Recopie le réservoir d'oxygène dans le compteur, chaque frame (la valeur
/// change à chaque pas fixe).
fn sync_oxygen_hud(mut q_hud: Query<&mut Text, With<OxygenHud>>, q_player: Query<&Player>) {
    let Some(player) = q_player.iter().next() else {
        return;
    };

    let label = oxygen_label(player.oxygen);
    for mut text in &mut q_hud {
        text.0 = label.clone();
    }
}

/// `Tab` bascule le menu ; ouvrir ferme la carte (une seule surcouche à la fois).
pub(crate) fn toggle_upgrade_menu(
    keys: Res<ButtonInput<KeyCode>>,
    location: Res<PlayerLocation>,
    mut state: ResMut<UpgradeMenuState>,
    mut map: ResMut<MapState>,
    inventory: Res<Inventory>,
    theme: Res<UiTheme>,
    font: Res<UiFont>,
    q_menu: Query<Entity, With<UpgradeMenuRoot>>,
    mut commands: Commands,
) {
    if !keys.just_pressed(KeyCode::Tab) {
        return;
    }

    // Le graphe est le « tableau de bord » du vaisseau : il ne s'ouvre qu'amarré.
    // Sur la planète, `Tab` ne fait rien (conforme au GDD).
    if *location != PlayerLocation::Ship {
        return;
    }

    state.open = !state.open;

    if state.open {
        map.open = false;
        spawn_menu(&mut commands, &inventory, &theme, &font);
    } else {
        for entity in &q_menu {
            commands.entity(entity).despawn();
        }
    }
}

/// Bâtit le graphe complet : un titre, une arête par prérequis, un nœud par
/// entrée de [`SkillNode::ALL`].
fn spawn_menu(commands: &mut Commands, inventory: &Inventory, theme: &UiTheme, font: &UiFont) {
    commands
        .spawn((
            UpgradeMenuRoot,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.),
                height: Val::Percent(100.),
                ..default()
            },
            BackgroundColor(MENU_BACKGROUND),
        ))
        .with_children(|parent| {
            // Titre, plaqué en haut et centré horizontalement.
            parent.spawn((
                Text::new(MENU_TITLE),
                TextFont {
                    font: font.source.clone(),
                    font_size: FontSize::Px(TITLE_FONT_SIZE),
                    font_smoothing: font.smoothing,
                    ..default()
                },
                TextColor(TEXT_COLOR),
                TextLayout::justify(Justify::Center),
                Node {
                    position_type: PositionType::Absolute,
                    top: Val::Px(20.),
                    width: Val::Percent(100.),
                    ..default()
                },
                Pickable::IGNORE,
            ));

            // Arêtes d'abord : elles passent sous les nœuds (`GlobalZIndex(-1)`).
            for node in SkillNode::ALL {
                for &prereq in node.prereqs() {
                    spawn_edge(parent, inventory, prereq, node);
                }
            }

            // Puis les nœuds.
            for node in SkillNode::ALL {
                spawn_node(parent, inventory, theme, font, node);
            }
        });
}

/// Une arête : un rectangle fin tourné vers l'enfant, coloré selon que le
/// prérequis est acquis.
fn spawn_edge(
    parent: &mut ChildSpawnerCommands,
    inventory: &Inventory,
    from: SkillNode,
    to: SkillNode,
) {
    let (mid, length, angle) = edge_geometry(from, to);
    let mut transform = UiTransform::from_rotation(Rot2::radians(angle));
    transform.translation = Val2::px(mid.x - length * 0.5, mid.y - EDGE_THICKNESS * 0.5);

    let color = if inventory.level(from) >= 1 {
        EDGE_ACTIVE
    } else {
        EDGE_LOCKED
    };

    parent.spawn((
        SkillEdge(from),
        Node {
            position_type: PositionType::Absolute,
            left: Val::Percent(50.),
            top: Val::Percent(50.),
            width: Val::Px(length),
            height: Val::Px(EDGE_THICKNESS),
            ..default()
        },
        transform,
        BackgroundColor(color),
        GlobalZIndex(-1),
        // Le pointeur doit atteindre les nœuds, pas l'arête qui les traverse.
        Pickable::IGNORE,
    ));
}

/// Un nœud du graphe : bouton achetable, sauf la racine qui est un simple
/// panneau possédé.
fn spawn_node(
    parent: &mut ChildSpawnerCommands,
    inventory: &Inventory,
    theme: &UiTheme,
    font: &UiFont,
    node: SkillNode,
) {
    let offset = node_offset(node);
    let transform =
        UiTransform::from_translation(Val2::px(offset.x - NODE_WIDTH * 0.5, offset.y - NODE_HEIGHT * 0.5));

    let label = node_label(inventory, node);

    let node_style = Node {
        position_type: PositionType::Absolute,
        left: Val::Percent(50.),
        top: Val::Percent(50.),
        width: Val::Px(NODE_WIDTH),
        height: Val::Px(NODE_HEIGHT),
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        padding: UiRect::axes(Val::Px(8.), Val::Px(4.)),
        border: UiRect::all(Val::Px(theme.button_border)),
        ..default()
    };

    if node == SkillNode::Vaisseau {
        parent.spawn((
            node_style,
            transform,
            BackgroundColor(ROOT_BACKGROUND),
            BorderColor::all(theme.border),
            GlobalZIndex(0),
            Pickable::IGNORE,
            children![(
                Text::new(label),
                TextFont {
                    font: font.source.clone(),
                    font_size: FontSize::Px(theme.font_size),
                    font_smoothing: font.smoothing,
                    ..default()
                },
                TextColor(theme.text),
                TextLayout::justify(Justify::Center),
                Pickable::IGNORE,
            )],
        ));
        return;
    }

    let mut entity = parent.spawn((
        ui::button(theme, font, &label),
        SkillNodeButton(node),
        transform,
        GlobalZIndex(0),
    ));
    // Remplace le `Node` du widget (tailles minimales en flux) par un nœud
    // absolu du graphe.
    entity.insert(node_style);
    entity.observe(on_skill_node_click);

    // Nœud non abordable (verrouillé, maxé ou trop cher) : bouton inerte qui
    // secoue au clic.
    if !inventory.can_afford(node) {
        entity.insert(InteractionDisabled);
    }
}

/// Achète le nœud du bouton activé. Un clic sans condition remplie ne fait rien
/// (`Inventory::buy` renvoie `false`) ; le bouton est alors désactivé et secoue.
fn on_skill_node_click(
    event: On<Activate>,
    q_node: Query<&SkillNodeButton>,
    mut inventory: ResMut<Inventory>,
) {
    let Ok(button) = q_node.get(event.entity) else {
        return;
    };

    inventory.buy(button.0);
}

/// Rafraîchit le compteur, le libellé des nœuds, leur état désactivé et la
/// couleur des arêtes quand l'inventaire change (gain de minerai, achat).
///
/// Le libellé vit sur un **petit-enfant** de la racine (`root -> Label -> Text`,
/// bâti par [`crate::ui::button`]) : on descend l'arbre pour le retrouver.
#[allow(clippy::type_complexity)]
fn sync_inventory_ui(
    inventory: Res<Inventory>,
    mut commands: Commands,
    mut q_hud: Query<&mut Text, (With<MineralsHud>, Without<LingotHud>)>,
    mut q_lingots: Query<&mut Text, (With<LingotHud>, Without<MineralsHud>)>,
    q_nodes: Query<(Entity, &SkillNodeButton, &Children, Has<InteractionDisabled>)>,
    q_children: Query<&Children>,
    mut q_text: Query<&mut Text, (Without<MineralsHud>, Without<LingotHud>)>,
    mut q_edges: Query<(&SkillEdge, &mut BackgroundColor)>,
) {
    if !inventory.is_changed() {
        return;
    }

    for mut text in &mut q_hud {
        text.0 = minerals_label(inventory.minerals());
    }

    for mut text in &mut q_lingots {
        text.0 = lingot_label(inventory.lingots());
    }

    for (entity, node, children, disabled) in &q_nodes {
        let label = node_label(&inventory, node.0);
        for child in children.iter() {
            let Ok(grandchildren) = q_children.get(child) else {
                continue;
            };
            for grandchild in grandchildren.iter() {
                if let Ok(mut text) = q_text.get_mut(grandchild) {
                    text.0 = label.clone();
                }
            }
        }

        // Bascule l'état désactivé : les minerais montent (et un prérequis se
        // paie), donc un nœud peut redevenir abordable.
        match (inventory.can_afford(node.0), disabled) {
            (true, true) => {
                commands.entity(entity).remove::<InteractionDisabled>();
            }
            (false, false) => {
                commands.entity(entity).insert(InteractionDisabled);
            }
            _ => {}
        }
    }

    for (edge, mut color) in &mut q_edges {
        color.0 = if inventory.level(edge.0) >= 1 {
            EDGE_ACTIVE
        } else {
            EDGE_LOCKED
        };
    }
}

/// Vrai si `entity` est le `Text` du label d'une racine de bouton. Exposé pour
/// le test de forme de l'arbre.
#[cfg(test)]
fn label_text_is_descendant(root: Entity, world: &World) -> bool {
    let Some(children) = world.get::<Children>(root) else {
        return false;
    };
    children.iter().any(|child| {
        world
            .get::<Children>(child)
            .is_some_and(|gc| gc.iter().any(|g| world.get::<Text>(g).is_some()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tous les textes affichés doivent tenir dans le sous-ensemble ASCII de la
    /// police, sans quoi ils s'afficheraient avec des trous.
    #[test]
    fn rendered_strings_are_ascii() {
        let inventory = Inventory::default();

        assert!(MENU_TITLE.is_ascii(), "le titre doit rester ASCII");
        assert!(
            minerals_label(0).is_ascii(),
            "le compteur doit rester ASCII"
        );
        assert!(
            oxygen_label(0.).is_ascii(),
            "le compteur d'oxygène doit rester ASCII"
        );
        assert!(
            lingot_label(0).is_ascii(),
            "le compteur de lingots doit rester ASCII"
        );
        for node in SkillNode::ALL {
            assert!(
                node_label(&inventory, node).is_ascii(),
                "le libellé {node:?} doit rester ASCII"
            );
        }
    }

    /// Un nœud verrouillé annonce `verrouille` ; une fois son prérequis payé, il
    /// annonce son coût.
    #[test]
    fn locked_nodes_say_so_and_unlock_shows_the_price() {
        let mut inventory = Inventory::default();
        assert!(
            node_label(&inventory, SkillNode::GrenadeDamage).contains("verrouille"),
            "Degat grenade doit être annoncé verrouillé tant que l'arme n'est pas débloquée"
        );

        inventory.add_minerals(100);
        inventory.add_lingots(100);
        inventory.buy(SkillNode::GrenadeUnlock);
        assert!(
            node_label(&inventory, SkillNode::GrenadeDamage).contains("cout"),
            "après déblocage, Degat grenade doit annoncer son coût"
        );
    }

    /// Le widget bouton bâtit `root -> Label -> Text` : `sync_inventory_ui` en
    /// dépend pour retrouver le libellé à rafraîchir.
    #[test]
    fn button_tree_exposes_the_label_text() {
        let mut world = World::new();
        let theme = UiTheme::default();
        let font = UiFont::default();
        let root = world
            .spawn(ui::button(&theme, &font, "Test"))
            .id();

        assert!(
            label_text_is_descendant(root, &world),
            "le Text du label doit être un descendant de la racine"
        );
    }

    /// Le graphe contient un bouton par nœud achetable (la racine n'en a pas) et
    /// une arête par prérequis.
    #[test]
    fn the_menu_spawns_a_button_per_node_and_an_edge_per_prereq() {
        let mut world = World::new();
        let theme = UiTheme::default();
        let font = UiFont::default();
        let inventory = Inventory::default();

        let mut commands = world.commands();
        spawn_menu(&mut commands, &inventory, &theme, &font);
        world.flush();

        let buttons = world.query::<&SkillNodeButton>().iter(&world).count();
        assert_eq!(
            buttons,
            SkillNode::ALL.len() - 1,
            "un bouton par nœud, sauf la racine"
        );

        let edges = world.query::<&SkillEdge>().iter(&world).count();
        let expected: usize = SkillNode::ALL.iter().map(|node| node.prereqs().len()).sum();
        assert_eq!(edges, expected, "une arête par prérequis");
    }

    /// L'arête `Lance-grenades -> Degat grenade` est verticale : les deux nœuds
    /// partagent la même abscisse.
    #[test]
    fn the_grenade_damage_edge_is_vertical() {
        let (mid, length, angle) =
            edge_geometry(SkillNode::GrenadeUnlock, SkillNode::GrenadeDamage);
        assert!(length > 0.);
        assert!(
            (angle - std::f32::consts::FRAC_PI_2).abs() < 1e-5,
            "l'arête doit pointer vers le bas (angle {angle})"
        );
        assert!((mid.x - node_offset(SkillNode::GrenadeUnlock).x).abs() < 1e-3);
    }

    /// Ouvrir le menu ferme la carte, et le fermer laisse la carte fermée : une
    /// seule surcouche à la fois.
    #[test]
    fn opening_the_menu_closes_the_map() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<UpgradeMenuState>()
            .init_resource::<MapState>()
            .init_resource::<PlayerLocation>()
            .init_resource::<Inventory>()
            .init_resource::<UiTheme>()
            .init_resource::<UiFont>()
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

    /// Sur la planète, `Tab` n'ouvre rien : le graphe est réservé au vaisseau.
    #[test]
    fn the_menu_stays_closed_on_the_planet() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<UpgradeMenuState>()
            .init_resource::<MapState>()
            .insert_resource(PlayerLocation::Planet)
            .init_resource::<Inventory>()
            .init_resource::<UiTheme>()
            .init_resource::<UiFont>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_systems(Update, toggle_upgrade_menu);

        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Tab);
        app.update();

        assert!(
            !app.world().resource::<UpgradeMenuState>().open,
            "le menu ne doit pas s'ouvrir sur la planète"
        );
    }
}
