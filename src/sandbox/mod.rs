//! Bac à sable « gravité à la Outer Wilds » (feature `sandbox`).
//!
//! Un monde **multi-corps** indépendant du jeu livré : un soleil, des planètes
//! sur **rails circulaires** (cinématiques) et une lune, plus un joueur corps
//! dynamique Avian soumis à la **somme des champs de gravité** (loi de puissance,
//! comme Outer Wilds). Le plan complet et les arbitrages sont dans
//! `docs/plan-sandbox-gravite.md`.
//!
//! Ce module n'est compilé **que** sous la feature `sandbox` (`main.rs`). Il ne
//! réutilise que la plomberie moteur ([`crate::canvas`], [`crate::physics`],
//! [`crate::utils`]) : aucune mécanique du jeu (oxygène, vaisseau, astéroïdes,
//! armes, radar, menu).
//!
//! ```text
//!   FixedUpdate
//!     ├── Orbits   advance_orbits        (Position/Rotation depuis t)
//!     ├── Gravity  apply_gravity         (somme -> ConstantLinearAcceleration)
//!     ├── Align    orient_player, orient_ship   (verticale locale)
//!     ├── Ground   update_ground_contact        (rayoncast + `carried`)
//!     └── Control  player_control, ship_control (poussee / marche / saut)
//!   FixedPostUpdate
//!     └── Avian intègre (cinématiques et `RigidBodyDisabled` exemptés)
//! ```

mod camera;
mod gravity;
mod map;
mod orbit;
mod player;
mod setup;
mod ship;
mod transport;

use bevy::prelude::*;

pub use gravity::GravityReceiver;
pub use orbit::{CelestialBody, RailOrbit, Spin};
pub use transport::GroundContact;

/// Groupe de collision des corps célestes (solides).
pub(crate) const SOLID_GROUP: u32 = 1 << 0;
/// Groupe de collision du joueur.
pub(crate) const PLAYER_GROUP: u32 = 1 << 1;

/// Couche de rendu de la **pastille** du joueur sur la carte (`M`).
///
/// Hors de la couche `0` du monde : la caméra de jeu ne la dessine donc pas.
/// Voir [`map`].
pub(crate) const MAP_DOT_LAYER: usize = 1;

/// Étapes du pas fixe du bac à sable, dans l'ordre.
///
/// L'ordre est une **dépendance**, pas un détail :
///
/// - `advance_orbits` doit tourner **avant** `apply_gravity` (qui lit la
///   position fraîche des corps) et **avant** le contrôle (qui hérite de la
///   vitesse du support) ;
/// - `apply_gravity` **écrit** `ConstantLinearAcceleration` (`accel.0 = net`),
///   il n'ajoute pas : toute poussée écrite avant lui est **écrasée**. D'où
///   `Control` après lui — la poussée du vaisseau s'ajoute à la gravité ;
/// - `Ground` détecte le support avec la rotation **fraîche** écrite par
///   `Align`, et le contrôle consomme ce contact.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SandboxSet {
    Orbits,
    Gravity,
    Align,
    Ground,
    Control,
}

/// Enchaîne les [`SandboxSet`] dans l'ordre du pas fixe.
///
/// Extrait pour que les montages **minimaux** des tests (qui n'ajoutent pas tout
/// [`SandboxPlugin`]) aient le même ordre que le jeu.
pub(crate) fn configure_sandbox_sets(app: &mut App) {
    app.configure_sets(
        FixedUpdate,
        (
            SandboxSet::Orbits,
            SandboxSet::Gravity,
            SandboxSet::Align,
            SandboxSet::Ground,
            SandboxSet::Control,
        )
            .chain(),
    );
}

/// Branche le bac à sable.
pub struct SandboxPlugin;

impl Plugin for SandboxPlugin {
    fn build(&self, app: &mut App) {
        configure_sandbox_sets(app);
        app.add_plugins((
            orbit::OrbitPlugin,
            gravity::SandboxGravityPlugin,
            transport::SandboxTransportPlugin,
            player::SandboxPlayerPlugin,
            ship::SandboxShipPlugin,
            camera::SandboxCameraPlugin,
            map::SandboxMapPlugin,
        ))
        // `PostStartup` : la caméra (créée dans `Startup`) et l'image du canvas
        // (`PreStartup`) existent avant que le monde ne soit monté.
        .add_systems(PostStartup, setup::setup_world);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::{FIXED_DT, PhysicsPlugin, finish_avian, fixed_step};
    use bevy::asset::AssetPlugin;

    /// Montage **réel** du bac à sable (sans rendu), headless.
    ///
    /// Il initialise tous les systèmes et attrape donc les conflits d'accès
    /// (B0001) qu'un `cargo check` ne voit pas.
    fn sandbox_app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(AssetPlugin::default())
            .init_asset::<Mesh>()
            .init_asset::<ColorMaterial>()
            // `canvas::CanvasPlugin::setup_scene_image` crée une `Image` cible
            // de rendu dès `PreStartup` : le type doit exister sans rendu.
            .init_asset::<Image>()
            // `MinimalPlugins` n'a pas `InputPlugin` : on pose les ressources
            // que lisent le contrôleur du joueur et le zoom de la carte.
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<bevy::input::mouse::AccumulatedMouseScroll>()
            .add_plugins(PhysicsPlugin {
                show_debug_gizmo: false,
            })
            .add_plugins(crate::canvas::CanvasPlugin)
            .add_plugins(SandboxPlugin);
        finish_avian(&mut app);
        app
    }

    /// Le monde se monte et tourne sans conflit de requêtes.
    #[test]
    fn app_starts_without_query_conflicts() {
        let mut app = sandbox_app();
        app.update();
        fixed_step(&mut app);
        app.update();
        fixed_step(&mut app);
    }

    /// Une caméra est-elle active ?
    fn camera_active<M: Component>(app: &mut App) -> bool {
        let mut query = app.world_mut().query_filtered::<&Camera, With<M>>();
        query
            .single(app.world())
            .map(|camera| camera.is_active)
            .unwrap_or(false)
    }

    /// Appuie sur une touche **fraîche** (`just_pressed` vrai) sans
    /// `InputPlugin` pour nettoyer l'état.
    fn tap(app: &mut App, key: KeyCode) {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.reset_all();
        keys.press(key);
    }

    /// `M` bascule bien la carte **et** éteint la caméra monde (la carte est
    /// opaque).
    #[test]
    fn map_toggles_camera_activity() {
        use super::map::SandboxMapCamera;

        let mut app = sandbox_app();
        app.update();

        assert!(!camera_active::<SandboxMapCamera>(&mut app), "carte éteinte");
        assert!(camera_active::<camera::SandboxCamera>(&mut app), "monde allumé");

        tap(&mut app, KeyCode::KeyM);
        app.update();
        assert!(camera_active::<SandboxMapCamera>(&mut app), "carte ouverte");
        assert!(
            !camera_active::<camera::SandboxCamera>(&mut app),
            "monde éteint sous la carte"
        );

        tap(&mut app, KeyCode::KeyM);
        app.update();
        assert!(!camera_active::<SandboxMapCamera>(&mut app), "carte refermée");
        assert!(camera_active::<camera::SandboxCamera>(&mut app), "monde rallumé");
    }

    /// À l'ouverture, le zoom revient à la vue **système** (déterministe).
    #[test]
    fn opening_the_map_resets_the_zoom_to_the_system_view() {
        use super::map::{MAP_MAX_RADIUS, MapZoom};

        let mut app = sandbox_app();
        app.update();

        app.world_mut().resource_mut::<MapZoom>().radius = 2_000.;
        tap(&mut app, KeyCode::KeyM);
        app.update();

        let radius = app.world().resource::<MapZoom>().radius;
        assert!((radius - MAP_MAX_RADIUS).abs() < 1e-3, "zoom = {radius}");
    }

    /// **Régression v4.** Un saut depuis la planète A (qui orbite **et** tourne)
    /// ne doit produire **aucune marche de vitesse**. C'était le bug : la perte
    /// puis le regain de `carried` quand `grounded` oscillait dans sa bande de
    /// ~13 u, soit ~`220 u/s` (= `JUMP_SPEED`) en un seul tick.
    ///
    /// Deux volets : le **mécanisme** (`carried` est gelé hors contact — ce volet
    /// *échoue* sur le code v3, qui le remettait à zéro) et l'**observable**
    /// (en vol franc, `|Δv| ≤ accélération_max · FIXED_DT`).
    #[test]
    fn jumping_does_not_step_the_velocity() {
        use avian2d::prelude::LinearVelocity;
        use player::SandboxPlayer;

        /// Borne de Lipschitz : la plus grande accélération **continue** du
        /// contrôleur (marche) × le pas fixe. Le saut est une impulsion
        /// délibérée, seule exclusion.
        const BOUND: f32 = 1400. * FIXED_DT + 0.1;

        let mut app = sandbox_app();
        app.update();

        let player = app
            .world_mut()
            .query_filtered::<Entity, With<SandboxPlayer>>()
            .single(app.world())
            .unwrap();

        // On laisse le joueur se poser sur la planète A.
        for _ in 0..120 {
            fixed_step(&mut app);
        }
        assert!(
            app.world()
                .get::<GroundContact>(player)
                .unwrap()
                .grounded
                .is_some(),
            "le joueur doit être posé avant de sauter"
        );

        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Space);

        let mut previous_velocity = app.world().get::<LinearVelocity>(player).unwrap().0;
        let mut previous_carried = app.world().get::<GroundContact>(player).unwrap().carried;
        let mut airborne = 0;

        for tick in 0..180 {
            fixed_step(&mut app);

            let (grounded, carried) = {
                let c = app.world().get::<GroundContact>(player).unwrap();
                (c.grounded, c.carried)
            };
            let velocity = app.world().get::<LinearVelocity>(player).unwrap().0;

            // Mécanisme : hors contact, `carried` ne bouge pas (v4).
            if grounded.is_none() {
                assert_eq!(
                    carried, previous_carried,
                    "tick {tick} : `carried` a bougé en vol"
                );
            }

            // Observable : en vol, seule la gravité accélère — donc
            // `|Δv| ≤ BOUND`. Le tick du saut est exclu naturellement : à ce
            // moment-là le joueur est **encore** détecté au sol (le rayoncast
            // tourne avant le contrôle), donc `grounded.is_some()`.
            if grounded.is_none() {
                let delta = (velocity - previous_velocity).length();
                assert!(delta <= BOUND, "tick {tick} : |Δv| = {delta} > {BOUND}");
                airborne += 1;
            }

            previous_velocity = velocity;
            previous_carried = carried;
        }

        assert!(
            airborne > 20,
            "le saut doit durer : {airborne} ticks en vol"
        );
    }

    /// Le montage **réel** pose le joueur **sur** la planète A : ni dessous (il
    /// serait éjecté), ni à la dérive (il tomberait).
    ///
    /// C'est le test qui attrape un rayon de planète changé sans que le point de
    /// spawn suive — les autres tests de `setup` ne comparent que des constantes
    /// entre elles et ne verraient rien.
    #[test]
    fn the_player_settles_on_the_planet_surface() {
        use avian2d::prelude::Position;

        use crate::sandbox::{player::PLAYER_RADIUS, setup::PLANET_A_RADIUS};

        let mut app = sandbox_app();
        app.update();
        // Deux secondes : le temps de tomber des quelques unités du spawn.
        for _ in 0..120 {
            fixed_step(&mut app);
        }

        let player = single::<player::SandboxPlayer>(&mut app);
        let player_position = app.world().get::<Position>(player).unwrap().0;

        // La planète A est reconnue à son rayon de surface, pas à un indice de
        // requête : elle avance sur son rail pendant les deux secondes.
        let mut bodies = app.world_mut().query::<(&Position, &CelestialBody)>();
        let planet_a = bodies
            .iter(app.world())
            .find(|(_, body)| body.upper_surface_radius == PLANET_A_RADIUS)
            .map(|(position, _)| position.0)
            .expect("la planète A est trouvée par son rayon");

        let altitude = player_position.distance(planet_a) - PLANET_A_RADIUS;
        assert!(altitude > 0., "le joueur est **enterré** de {} u", -altitude);
        // Avian arrête un corps **avant** le vrai contact (contacts
        // spéculatifs) : sur un sol qui file à ~`220 u/s`, il reste une marge de
        // quelques unités. Deux rayons suffisent largement et restent très en
        // dessous du rayon de la planète, donc un joueur éjecté ou en chute
        // libre serait attrapé.
        assert!(
            altitude < 2. * PLAYER_RADIUS,
            "le joueur flotte à {altitude} u au-dessus du sol"
        );
    }

    /// Ouvrir la carte **éteint tout le reste**, et fermer la carte le rallume.
    ///
    /// C'est l'invariant qui garantit « plein écran et masque le reste ». Dans
    /// Bevy 0.20, deux caméras qui visent la même cible ne se succèdent pas en
    /// « clear puis dessin » : la **première** écrit en **remplacement**, les
    /// suivantes sont **alpha-blendées** par-dessus
    /// (`bevy_core_pipeline/src/upscaling/mod.rs`, `sorted_camera_index_for_target
    /// > 0`). Et l'index ne compte que les caméras **actives** : l'extraction
    /// les écarte (`bevy_render/src/camera.rs`, `if !camera.is_active`).
    ///
    /// Laisser la caméra écran allumée faisait donc de la carte la seconde
    /// caméra de la fenêtre — son opacité dépendait d'un mélange, et le canvas
    /// se voyait dessous. En l'éteignant, la carte est **seule** : index `0`,
    /// remplacement.
    #[test]
    fn opening_the_map_turns_every_other_camera_off() {
        use bevy::camera::ClearColorConfig;

        use crate::canvas::ScreenCamera;

        use super::{camera::SandboxCamera, map::SandboxMapCamera};

        for map_open in [false, true] {
            let mut app = sandbox_app();
            app.update();
            app.world_mut().resource_mut::<super::map::MapOpen>().0 = map_open;
            app.update();

            let mut cameras = app.world_mut().query::<(
                &Camera,
                Has<SandboxCamera>,
                Has<SandboxMapCamera>,
                Has<ScreenCamera>,
            )>();

            let mut map_order = None;
            let mut underneath = Vec::new();

            for (camera, is_world, is_map, is_screen) in cameras.iter(app.world()) {
                assert_eq!(
                    usize::from(is_world) + usize::from(is_map) + usize::from(is_screen),
                    1,
                    "les trois caméras sont distinctes"
                );

                let what = if is_world {
                    "la caméra monde"
                } else if is_screen {
                    "la caméra écran"
                } else {
                    "la carte"
                };
                assert_eq!(
                    camera.is_active, is_map == map_open,
                    "{what} (ordre {}) suit `MapOpen = {map_open}`",
                    camera.order
                );

                if is_map {
                    map_order = Some(camera.order);
                    assert!(
                        !matches!(camera.clear_color, ClearColorConfig::None),
                        "la carte doit effacer sa cible, sinon le fond reste"
                    );
                    assert!(
                        camera.viewport.is_none(),
                        "la carte doit couvrir toute la fenêtre"
                    );
                } else {
                    underneath.push((what, camera.order));
                }
            }

            let map_order = map_order.expect("la carte existe");
            for (what, order) in underneath {
                assert!(
                    map_order > order,
                    "la carte ({map_order}) doit passer après {what} ({order})"
                );
            }
        }
    }

    /// L'entité unique portant `M` (le bac à sable n'a qu'un joueur et qu'un
    /// vaisseau).
    fn single<M: Component>(app: &mut App) -> Entity {
        app.world_mut()
            .query_filtered::<Entity, With<M>>()
            .single(app.world())
            .unwrap()
    }

    /// Monte à bord et pousse vers le haut pendant `ticks` pas, puis renvoie la
    /// vitesse du vaisseau **et sa masse**.
    fn fly(density: Option<f32>, ticks: usize) -> (Vec2, f32) {
        use avian2d::prelude::{ColliderDensity, ComputedMass, LinearVelocity};
        use ship::SandboxShip;

        let mut app = sandbox_app();
        app.update();
        let ship = single::<SandboxShip>(&mut app);
        if let Some(density) = density {
            app.world_mut().entity_mut(ship).insert(ColliderDensity(density));
        }

        // `App::update` laisse `Update` tourner : le `F` est bien traité.
        tap(&mut app, KeyCode::KeyF);
        app.update();

        // `W` = poussée le long de la verticale locale (vers le haut).
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyW);
        for _ in 0..ticks {
            fixed_step(&mut app);
        }
        let velocity = app.world().get::<LinearVelocity>(ship).unwrap().0;
        let mass = app.world().get::<ComputedMass>(ship).unwrap().value();
        (velocity, mass)
    }

    /// `F` **retire** le joueur du monde : plus intégré par Avian (`grounded`,
    /// collisions) et caché. Les deux sont nécessaires.
    #[test]
    fn boarding_takes_the_player_out_of_the_world() {
        use avian2d::prelude::RigidBodyDisabled;
        use ship::{Aboard, SandboxShip};

        let mut app = sandbox_app();
        app.update();
        for _ in 0..30 {
            fixed_step(&mut app);
        }
        let player = single::<player::SandboxPlayer>(&mut app);
        let ship = single::<SandboxShip>(&mut app);
        assert!(app.world().get::<Aboard>(player).is_none(), "à pied au départ");

        tap(&mut app, KeyCode::KeyF);
        app.update();

        assert_eq!(
            app.world().get::<Aboard>(player).copied(),
            Some(Aboard(ship)),
            "à bord du bon vaisseau"
        );
        assert!(
            app.world().get::<RigidBodyDisabled>(player).is_some(),
            "le joueur doit quitter le solveur"
        );
        assert_eq!(
            app.world().get::<Visibility>(player),
            Some(&Visibility::Hidden),
            "le joueur doit être caché"
        );
    }

    /// À bord : `W` pousse le **vaisseau**, et le joueur (désactivé) ne bouge
    /// plus d'un pouce. C'est le test qui prouve le transfert de contrôle.
    #[test]
    fn pushing_aboard_moves_the_ship_and_not_the_player() {
        use avian2d::prelude::{LinearVelocity, Position};
        use ship::SandboxShip;

        let mut app = sandbox_app();
        app.update();
        for _ in 0..30 {
            fixed_step(&mut app);
        }
        let player = single::<player::SandboxPlayer>(&mut app);
        let ship = single::<SandboxShip>(&mut app);

        tap(&mut app, KeyCode::KeyF);
        app.update();

        let player_before = app.world().get::<Position>(player).unwrap().0;
        let ship_before = app.world().get::<Position>(ship).unwrap().0;

        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyW);
        for _ in 0..60 {
            fixed_step(&mut app);
        }

        let player_after = app.world().get::<Position>(player).unwrap().0;
        let ship_after = app.world().get::<Position>(ship).unwrap().0;
        assert!(
            player_after.distance(player_before) < 1e-3,
            "le joueur à bord ne bouge plus : {player_before:?} -> {player_after:?}"
        );
        assert!(
            ship_after.distance(ship_before) > 20.,
            "le vaisseau a décollé : {ship_before:?} -> {ship_after:?}"
        );
        assert!(
            app.world().get::<LinearVelocity>(ship).unwrap().0.length() > 50.,
            "le vaisseau a de la vitesse"
        );
    }

    /// **La carte `M` ouverte ne gèle pas le vaisseau piloté.** C'est la seule
    /// surface d'input qui survit à la carte : le joueur à pied, lui, reste figé
    /// (`map::map_locks_player_controls`).
    ///
    /// Comparaison **contrôlée** : deux montages identiques, carte ouverte dans
    /// les deux, `W` enfoncé dans un seul. Un simple « le vaisseau a bougé » ne
    /// prouverait rien — la gravité le fait tomber toute seule, et c'est
    /// exactement ce qui rendait la première version de ce test complice du
    /// bug. Seul l'**écart** entre les deux isole la poussée.
    #[test]
    fn the_ship_answers_while_the_map_is_open() {
        use avian2d::prelude::LinearVelocity;
        use map::MapOpen;
        use ship::SandboxShip;

        /// Vitesse du vaisseau après 1 s **carte ouverte**, `W` enfoncé ou non.
        fn speed_after_a_second(push: bool) -> f32 {
            let mut app = sandbox_app();
            app.update();
            for _ in 0..30 {
                fixed_step(&mut app);
            }
            let ship = single::<SandboxShip>(&mut app);

            tap(&mut app, KeyCode::KeyF);
            app.update();
            tap(&mut app, KeyCode::KeyM);
            app.update();
            assert!(
                app.world().resource::<MapOpen>().0,
                "`M` doit avoir ouvert la carte"
            );

            // `W` est maintenu : `fixed_step` ne fait tourner que le pas fixe,
            // donc `ButtonInput` n'est pas remis à zéro entre deux ticks.
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.reset_all();
            if push {
                keys.press(KeyCode::KeyW);
            }
            drop(keys);

            for _ in 0..60 {
                fixed_step(&mut app);
            }
            app.world().get::<LinearVelocity>(ship).unwrap().0.length()
        }

        let pushed = speed_after_a_second(true);
        let idle = speed_after_a_second(false);
        assert!(
            pushed > idle + 100.,
            "`W` doit pousser malgré la carte ouverte : {pushed} u/s contre {idle} u/s à vide"
        );
    }

    /// `F` **hors portée** ne fait rien : pas de montée accidentelle.
    #[test]
    fn boarding_requires_proximity() {
        use avian2d::prelude::Position;
        use ship::{Aboard, SandboxShip};

        let mut app = sandbox_app();
        app.update();
        let player = single::<player::SandboxPlayer>(&mut app);
        let ship = single::<SandboxShip>(&mut app);

        // On éloigne le vaisseau bien au-delà de la portée.
        let reach = ship::board_reach();
        app.world_mut().get_mut::<Position>(ship).unwrap().0 = Vec2::new(50_000., 0.);

        tap(&mut app, KeyCode::KeyF);
        app.update();
        assert!(
            app.world().get::<Aboard>(player).is_none(),
            "pas de montée à distance (portée {reach})"
        );
    }

    /// Sortir repose le joueur **hors** du vaisseau, le long de sa verticale
    /// locale, et lui rend son corps physique.
    #[test]
    fn leaving_the_ship_puts_the_player_back_outside() {
        use avian2d::prelude::{Position, RigidBodyDisabled, Rotation};
        use ship::{Aboard, SandboxShip, exit_offset};

        let mut app = sandbox_app();
        app.update();
        for _ in 0..30 {
            fixed_step(&mut app);
        }
        let player = single::<player::SandboxPlayer>(&mut app);
        let ship = single::<SandboxShip>(&mut app);

        tap(&mut app, KeyCode::KeyF);
        app.update();
        assert!(app.world().get::<Aboard>(player).is_some(), "monté");

        tap(&mut app, KeyCode::KeyF);
        app.update();

        assert!(app.world().get::<Aboard>(player).is_none(), "descendu");
        assert!(
            app.world().get::<RigidBodyDisabled>(player).is_none(),
            "le joueur réintègre le monde"
        );
        assert_eq!(
            app.world().get::<Visibility>(player),
            Some(&Visibility::Inherited),
            "le joueur redevient visible"
        );

        let player_position = app.world().get::<Position>(player).unwrap().0;
        let ship_position = app.world().get::<Position>(ship).unwrap().0;
        let up = *app.world().get::<Rotation>(ship).unwrap() * Vec2::Y;
        let expected = ship_position + up * exit_offset();
        assert!(
            player_position.distance(expected) < 1e-3,
            "sortie attendue {expected:?}, obtenue {player_position:?}"
        );
    }

    /// **Fidélité OW** : la poussée est une **accélération**, pas une force.
    /// Deux vaisseaux de masses très différentes (densités opposées) doivent
    /// donc avoir exactement la même trajectoire.
    #[test]
    fn thrust_is_independent_of_mass() {
        let (light, light_mass) = fly(Some(0.01), 60);
        let (heavy, heavy_mass) = fly(Some(50.), 60);

        // Sans ce contrôle, le test passerait même si le réglage de densité
        // n'avait rien changé — donc sans rien prouver.
        assert!(
            heavy_mass > light_mass * 100.,
            "les masses doivent vraiment différer : {light_mass} contre {heavy_mass}"
        );
        assert!(light.length() > 10., "le vaisseau a bien poussé : {light:?}");
        assert!(
            (light - heavy).length() < 1e-3,
            "la poussée dépend de la masse : {light:?} ({light_mass}) contre {heavy:?} ({heavy_mass})"
        );
    }

    /// Le plafond `MaxLinearSpeed` est bien appliqué par l'intégrateur : relâcher
    /// la poussée conserve la vitesse, mais celle-ci ne peut pas diverger.
    #[test]
    fn speed_is_capped() {
        use avian2d::prelude::{LinearVelocity, Position};
        use ship::{SHIP_MAX_SPEED, SandboxShip};

        let mut app = sandbox_app();
        app.update();
        let ship = single::<SandboxShip>(&mut app);

        // Vitesse absurde, très au-delà du plafond.
        app.world_mut()
            .get_mut::<LinearVelocity>(ship)
            .unwrap()
            .0 = Vec2::new(1e6, 0.);
        fixed_step(&mut app);

        let speed = app.world().get::<LinearVelocity>(ship).unwrap().0.length();
        assert!(
            speed <= SHIP_MAX_SPEED + 1.,
            "vitesse {speed} au-delà du plafond {SHIP_MAX_SPEED}"
        );
        // Et la position n'a pas bondi d'un million d'unités.
        let position = app.world().get::<Position>(ship).unwrap().0;
        assert!(position.length() < 100_000., "position {position:?}");
    }

    /// La flamme est le **seul** retour visuel de la poussée (le règlement du
    /// projet interdit à l'agent de juger un rendu) : on vérifie donc
    /// l'invariant — allumée en poussée, éteinte sinon.
    #[test]
    fn the_flame_lights_up_only_while_pushing() {
        use ship::{SandboxShip, ShipFlame};

        let mut app = sandbox_app();
        app.update();
        for _ in 0..30 {
            fixed_step(&mut app);
        }
        let flame = single::<ShipFlame>(&mut app);
        let _ = single::<SandboxShip>(&mut app);
        assert_eq!(
            app.world().get::<Visibility>(flame),
            Some(&Visibility::Hidden),
            "éteinte au repos"
        );

        tap(&mut app, KeyCode::KeyF);
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyW);
        fixed_step(&mut app);
        assert_eq!(
            app.world().get::<Visibility>(flame),
            Some(&Visibility::Inherited),
            "allumée en poussée"
        );

        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .release(KeyCode::KeyW);
        fixed_step(&mut app);
        assert_eq!(
            app.world().get::<Visibility>(flame),
            Some(&Visibility::Hidden),
            "éteinte au relâchement"
        );
    }
}
