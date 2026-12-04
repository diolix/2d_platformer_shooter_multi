//! Arme laser : un faisceau continu qui **use** l'astéroïde qu'il touche.
//!
//! Le faisceau s'arrête au premier obstacle rencontré — la planète comme un
//! rocher le bloquent, donc on ne mine pas à travers. Chaque rocher touché verse
//! des points de brisage (`LASER_BREAK_PER_SECOND` par seconde de contact) et
//! subit un dégât par tranche de `ASTEROID_BREAK_GAUGE` accumulée. La jauge
//! **appartient au rocher** : elle persiste quand le faisceau le quitte (voir
//! `Asteroid::add_laser_break`).

use avian2d::prelude::*;
use bevy::prelude::*;

use crate::{
    game::{
        TERRAIN_COLLISION_GROUP,
        asteroid::{Asteroid, AsteroidTakeDamage},
        player::Player,
        upgrade::Inventory,
        visuals::Visuals,
    },
    input::LocalInput,
    physics::FIXED_DT,
};

use super::{MUZZLE_OFFSET, Weapon, WeaponKind};

/// Portée maximale du faisceau, en unités.
///
/// « Courte » à l'échelle de la planète (rayon `5120`, rochers entre `+120` et
/// `+900` d'altitude) : il faut franchement s'approcher pour miner, un rocher ne
/// s'attrape pas depuis le sol. Point ouvert : c'est un cran de réglage de
/// *feeling*.
pub(crate) const LASER_RANGE: f32 = 300.;

/// Épaisseur du rectangle qui dessine le faisceau, en unités monde.
const LASER_BEAM_WIDTH: f32 = 4.;

/// Points de brisage versés par seconde de contact.
///
/// À `50/s`, une tranche de `ASTEROID_BREAK_GAUGE` (`100`) tombe toutes les deux
/// secondes : c'est exactement la cadence « 1 dégât toutes les 2 s ».
pub(crate) const LASER_BREAK_PER_SECOND: f32 = 50.;

/// Dégâts infligés par tranche de jauge franchie.
const LASER_DAMAGE: f32 = 1.;

/// Profondeur `z` du faisceau : au-dessus du joueur (`z = 0`), sous le décor
/// lointain. La carte et la minimap vivent sur leurs propres couches de rendu,
/// donc ce `z` ne les concerne pas.
const LASER_Z: f32 = 3.;

/// Entité du faisceau laser : une seule, créée au spawn du joueur.
///
/// Elle est **persistante** et repositionnée chaque pas fixe quand le laser
/// tire ; sinon elle est masquée (`Visibility::Hidden`). La garder vivante évite
/// de recréer une entité à chaque tir.
#[derive(Debug, Component)]
pub(crate) struct LaserBeam;

/// Ajoute l'entité du faisceau, masquée, au moment où le joueur naît.
pub(super) fn spawn_laser_beam(commands: &mut Commands, visuals: &Visuals) {
    commands.spawn((
        LaserBeam,
        Mesh2d(visuals.laser_mesh.clone()),
        MeshMaterial2d(visuals.laser_material.clone()),
        Transform::default(),
        Visibility::Hidden,
    ));
}

/// Tire le faisceau, applique le brisage et positionne le visuel.
///
/// Tourne dans `FixedUpdate` **après** la visée (`handle_weapon_aim`) : elle lit
/// l'angle et la position du canon que celle-ci vient d'écrire.
pub(super) fn handle_laser(
    local_input: Res<LocalInput>,
    inventory: Res<Inventory>,
    q_player: Query<(Entity, &Weapon), With<Player>>,
    mut q_beam: Query<(&mut Transform, &mut Visibility), With<LaserBeam>>,
    mut q_asteroids: Query<&mut Asteroid>,
    spatial_query: SpatialQuery,
    mut commands: Commands,
) {
    let input = &local_input.0;

    for (player_entity, weapon) in &q_player {
        // Faisceau éteint : pas le laser, ou gâchette relâchée. On masque et on
        // ne touche à aucune jauge du monde.
        if weapon.kind != WeaponKind::Laser || !input.shoot {
            for (_, mut visibility) in &mut q_beam {
                *visibility = Visibility::Hidden;
            }
            continue;
        }

        let direction = Vec2::new(weapon.angle.cos(), weapon.angle.sin());
        let origin = weapon.translation + direction * MUZZLE_OFFSET;

        // Masque terrain : la planète et les rochers partagent cette couche, donc
        // le rayon s'arrête au premier des deux. On n'infligera des dégâts que si
        // l'entité touchée est un astéroïde.
        let filter = SpatialQueryFilter::from_mask(TERRAIN_COLLISION_GROUP)
            .with_excluded_entities([player_entity]);
        let hit = Dir2::new(direction).ok().and_then(|dir| {
            spatial_query.cast_ray(origin, dir, LASER_RANGE, true, &filter)
        });

        let length = hit.map_or(LASER_RANGE, |hit| hit.distance);

        if let Some(hit) = hit {
            if let Ok(mut asteroid) = q_asteroids.get_mut(hit.entity) {
                // L'amélioration accélère le **brisage** (la jauge se remplit
                // plus vite) plutôt que le dégât par tranche : un dégât
                // fractionnaire ne réduirait pas le nombre de tranches avant
                // +100 %, et aucun niveau ne serait perceptible.
                let gauge = LASER_BREAK_PER_SECOND * inventory.laser_break_multiplier() * FIXED_DT;
                let damage = asteroid.add_laser_break(gauge);
                if damage > 0 {
                    commands.trigger(AsteroidTakeDamage {
                        entity: hit.entity,
                        amount: LASER_DAMAGE * damage as f32,
                    });
                }
            }
        }

        let midpoint = origin + direction * (length * 0.5);
        for (mut transform, mut visibility) in &mut q_beam {
            transform.translation = vec3(midpoint.x, midpoint.y, LASER_Z);
            transform.rotation = Quat::from_rotation_z(weapon.angle);
            // Le rectangle unitaire est étiré : `x` = longueur du rayon, `y` =
            // épaisseur. Le maximum évite une échelle nulle quand le museau
            // touche déjà un obstacle.
            transform.scale = vec3(length.max(0.01), LASER_BEAM_WIDTH, 1.);
            *visibility = Visibility::Inherited;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        game::{
            asteroid::{ASTEROID_RADIUS, AsteroidPlugin},
            terrain_layers,
        },
        physics::{PhysicsPlugin, finish_avian, fixed_step},
    };

    /// App headless réduit au seul système laser : pas de visée, pas de carte.
    fn laser_app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(PhysicsPlugin {
                show_debug_gizmo: false,
            })
            // Pour l'observateur de dégâts (`on_asteroid_take_damage`) : les
            // rochers de test n'ont ni accélération ni vitesse, donc les systèmes
            // d'orbite ne les touchent pas.
            .add_plugins(AsteroidPlugin);
        finish_avian(&mut app);
        app.init_resource::<LocalInput>()
            .init_resource::<Inventory>()
            .add_systems(FixedUpdate, handle_laser);
        app
    }

    fn spawn_player(app: &mut App, angle: f32) -> Entity {
        let mut weapon = Weapon::default();
        weapon.kind = WeaponKind::Laser;
        weapon.angle = angle;
        weapon.translation = Vec2::ZERO;
        app.world_mut().spawn((Player::default(), weapon)).id()
    }

    /// Une cible solide immobile sur la couche terrain, sans orbite.
    fn spawn_rock(app: &mut App, position: Vec2) -> Entity {
        app.world_mut()
            .spawn((
                Asteroid::for_test(),
                Collider::circle(ASTEROID_RADIUS),
                terrain_layers(),
                Position(position),
                Rotation::default(),
            ))
            .id()
    }

    fn spawn_wall(app: &mut App, position: Vec2, radius: f32) {
        app.world_mut().spawn((
            Collider::circle(radius),
            terrain_layers(),
            Position(position),
            Rotation::default(),
        ));
    }

    fn hold_trigger(app: &mut App) {
        app.world_mut().resource_mut::<LocalInput>().0.shoot = true;
    }

    fn gauge_of(app: &App, rock: Entity) -> f32 {
        app.world().get::<Asteroid>(rock).unwrap().break_gauge()
    }

    /// Deux pas : le premier construit l'arbre de collision, le second fait
    /// tirer le laser dedans.
    fn settle_and_fire(app: &mut App) {
        fixed_step(app);
        fixed_step(app);
    }

    /// Le faisceau s'arrête au **premier** rocher : celui derrière est épargné.
    #[test]
    fn laser_stops_at_the_first_asteroid() {
        let mut app = laser_app();
        spawn_player(&mut app, 0.);
        let near = spawn_rock(&mut app, Vec2::new(100., 0.));
        let far = spawn_rock(&mut app, Vec2::new(300., 0.));
        hold_trigger(&mut app);

        settle_and_fire(&mut app);

        assert!(gauge_of(&app, near) > 0., "le premier rocher n'a pas été touché");
        assert_eq!(gauge_of(&app, far), 0., "le faisceau a traversé le premier rocher");
    }

    /// La planète bloque le faisceau : le rocher aligné derrière est épargné.
    #[test]
    fn planet_blocks_the_laser() {
        let mut app = laser_app();
        spawn_player(&mut app, 0.);
        spawn_wall(&mut app, Vec2::new(100., 0.), 50.);
        let rock = spawn_rock(&mut app, Vec2::new(300., 0.));
        hold_trigger(&mut app);

        settle_and_fire(&mut app);

        assert_eq!(gauge_of(&app, rock), 0., "le faisceau a traversé la planète");
    }

    /// Gâchette relâchée, ou arme non-laser : la jauge ne bouge pas.
    #[test]
    fn laser_only_burns_when_selected_and_firing() {
        let mut app = laser_app();
        let player = spawn_player(&mut app, 0.);
        let rock = spawn_rock(&mut app, Vec2::new(100., 0.));

        // Gâchette relâchée.
        settle_and_fire(&mut app);
        assert_eq!(gauge_of(&app, rock), 0., "le laser a tiré sans la gâchette");

        // Gâchette tenue, mais l'arme active est le lance-grenades.
        hold_trigger(&mut app);
        app.world_mut().get_mut::<Weapon>(player).unwrap().kind = WeaponKind::Grenade;
        fixed_step(&mut app);
        assert_eq!(gauge_of(&app, rock), 0., "le laser a tiré avec la mauvaise arme");
    }

    /// L'amélioration de brisage remplit la jauge plus vite : à niveau 1, elle
    /// verse `+20 %` de points par seconde de contact, sans toucher aux dégâts
    /// par tranche (`LASER_DAMAGE` reste `1`).
    #[test]
    fn laser_upgrade_fills_the_gauge_faster() {
        use crate::game::upgrade::{Inventory, UpgradeKind};

        let mut base = laser_app();
        spawn_player(&mut base, 0.);
        let base_rock = spawn_rock(&mut base, Vec2::new(100., 0.));
        hold_trigger(&mut base);
        settle_and_fire(&mut base);

        let mut upgraded = laser_app();
        {
            let mut inventory = upgraded.world_mut().resource_mut::<Inventory>();
            inventory.add_minerals(10);
            assert!(inventory.buy(UpgradeKind::Laser));
        }
        spawn_player(&mut upgraded, 0.);
        let upgraded_rock = spawn_rock(&mut upgraded, Vec2::new(100., 0.));
        hold_trigger(&mut upgraded);
        settle_and_fire(&mut upgraded);

        let base_gauge = gauge_of(&base, base_rock);
        let upgraded_gauge = gauge_of(&upgraded, upgraded_rock);
        assert!(
            base_gauge > 0.,
            "le laser de base n'a rien versé : {base_gauge}"
        );
        // Mêmes pas simulés des deux côtés : le rapport doit valoir le
        // multiplicateur.
        let ratio = upgraded_gauge / base_gauge;
        assert!(
            (ratio - 1.2).abs() < 0.05,
            "le brisage amélioré vaut ×{ratio} au lieu de ×1,2"
        );
    }

    /// Un rocher à `ASTEROID_MAX_HP` PV meurt après `ASTEROID_MAX_HP` dégâts de
    /// laser, soit ≈ 4 s de contact continu à `50 points/s`.
    #[test]
    fn laser_kills_a_rock_in_about_four_seconds() {
        let mut app = laser_app();
        spawn_player(&mut app, 0.);
        let rock = spawn_rock(&mut app, Vec2::new(100., 0.));
        hold_trigger(&mut app);

        let mut tick = 0;
        while app.world().get_entity(rock).is_ok() && tick < 500 {
            fixed_step(&mut app);
            tick += 1;

            // Vers 2 s : le premier dégât est tombé, le rocher est entamé.
            if tick == 130 {
                let hp = app.world().get::<Asteroid>(rock).map(Asteroid::hit_points);
                assert_eq!(hp, Some(1.), "un dégât laser attendu après ≈ 2 s (hp {hp:?})");
            }
        }

        assert!(
            app.world().get_entity(rock).is_err(),
            "le rocher a survécu au laser (tick {tick})"
        );
        // 4 s = 240 pas ; on tolère la latence de l'arbre de collision et la
        // granularité de la jauge.
        assert!(
            (220..=290).contains(&tick),
            "le laser a cassé le rocher en {tick} pas (≈ 240 attendu)"
        );
    }
}
