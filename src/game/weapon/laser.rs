//! Arme laser : un faisceau continu qui **use** l'astéroïde qu'il touche.
//!
//! Le faisceau est une **forme balayée** (`cast_shape`) : un rectangle de la
//! largeur du faisceau, projeté le long de la visée sur `LASER_RANGE`. Tout
//! rocher que le rectangle couvre est miné — la **largeur** compte donc
//! vraiment, et pas seulement à l'écran.
//!
//! Le faisceau s'arrête au premier obstacle **non-astéroïde** rencontré : la
//! planète bloque toujours. Les rochers, eux, ne l'arrêtent que jusqu'à la
//! **percée** : à niveau 0 le premier rocher absorbe le faisceau (comportement
//! d'origine), à chaque niveau de percée il transperce un rocher de plus, et au
//! niveau maximal il ne s'arrête plus du tout sur les rochers.
//!
//! Chaque rocher touché verse des points de brisage (`LASER_BREAK_PER_SECOND`
//! par seconde de contact) et subit un dégât par tranche de
//! `ASTEROID_BREAK_GAUGE` accumulée. La jauge **appartient au rocher** : elle
//! persiste quand le faisceau le quitte (voir `Asteroid::add_laser_break`).

use avian2d::prelude::*;
use bevy::prelude::*;

use crate::{
    game::{
        TERRAIN_COLLISION_GROUP,
        asteroid::{Asteroid, AsteroidTakeDamage},
        mining_vfx::{HIT_STREAM_INTERVAL, MiningHit},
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

/// Largeur du faisceau, en unités monde (elle épaissit aussi la zone de minage).
const LASER_BEAM_WIDTH: f32 = 4.;

/// Épaisseur (le long de la visée) de la forme balayée : mince, car c'est la
/// largeur du faisceau qui dessine la zone de dégâts.
const LASER_CAST_THICKNESS: f32 = 2.;

/// Points de brisage versés par seconde de contact.
///
/// À `100/s`, une tranche de `ASTEROID_BREAK_GAUGE` (`100`) tombe chaque
/// seconde : c'est exactement la cadence « 1 dégât par seconde ».
pub(crate) const LASER_BREAK_PER_SECOND: f32 = 100.;

/// Dégâts infligés par tranche de jauge franchie (base, avant la piste « Dégat
/// laser »).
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
    // Accumulateur du crépitement continu : un éclat d'impact n'est pas semé à
    // chaque pas (`60/s`), mais à `HIT_STREAM_INTERVAL`.
    mut hit_stream_timer: Local<f32>,
    mut commands: Commands,
) {
    let input = &local_input.0;

    for (player_entity, weapon) in &q_player {
        // Faisceau éteint : pas le laser, ou gâchette relâchée. On masque et on
        // ne touche à aucune jauge du monde.
        if weapon.kind != WeaponKind::Laser || !input.shoot {
            *hit_stream_timer = 0.;
            for (_, mut visibility) in &mut q_beam {
                *visibility = Visibility::Hidden;
            }
            continue;
        }

        let direction = Vec2::new(weapon.angle.cos(), weapon.angle.sin());
        let origin = weapon.translation + direction * MUZZLE_OFFSET;
        let range = LASER_RANGE + inventory.laser_range_bonus();
        let width = LASER_BEAM_WIDTH + inventory.laser_width_bonus();
        let damage_per_tranche = LASER_DAMAGE + inventory.laser_damage_bonus();
        let max_targets = inventory.laser_pierce_targets();

        let Ok(dir) = Dir2::new(direction) else {
            continue;
        };
        // La forme balayée est le faisceau lui-même : un rectangle mince le long
        // de la visée (`x` local, la direction) et large de `width` en travers
        // (`y` local). Tourné sur l'angle de tir, son grand côté est donc
        // perpendiculaire à la direction.
        let shape = Collider::rectangle(LASER_CAST_THICKNESS, width);
        let shape_rotation = Rot2::radians(weapon.angle);
        let config = ShapeCastConfig::from_max_distance(range);

        // Masque terrain : la planète et les rochers partagent cette couche. On
        // exclut le joueur, puis à chaque rocher transpercé on l'ajoute aux
        // exclusions pour que le cast suivant trouve l'obstacle d'après.
        let mut excluded = vec![player_entity];
        let mut filter = SpatialQueryFilter::from_mask(TERRAIN_COLLISION_GROUP)
            .with_excluded_entities(excluded.clone());

        // Distance d'arrêt du faisceau (pour le visuel) et nombre de rochers
        // entamés (pour savoir si le crépitement a lieu ce pas).
        let mut length = range;
        let mut mordu = false;
        let mut perces: usize = 0;

        loop {
            let hit = spatial_query.cast_shape(
                &shape,
                origin,
                shape_rotation,
                dir,
                &config,
                &filter,
            );
            let Some(hit) = hit else {
                break;
            };

            if let Ok(mut asteroid) = q_asteroids.get_mut(hit.entity) {
                // Percée épuisée : ce rocher est l'obstacle qui arrête le
                // faisceau, il n'est pas miné.
                if perces >= max_targets {
                    length = hit.distance;
                    break;
                }

                perces += 1;
                mordu = true;

                // Crépitement continu : tant que le faisceau mord **un rocher**
                // (la planète ne fait pas d'étincelles), on sème un petit éclat à
                // intervalle régulier, au point de touche.
                let hit_point = hit.point1;
                *hit_stream_timer += FIXED_DT;
                while *hit_stream_timer >= HIT_STREAM_INTERVAL {
                    *hit_stream_timer -= HIT_STREAM_INTERVAL;
                    commands.trigger(MiningHit {
                        position: hit_point,
                        burst: false,
                    });
                }

                // Le dégât par tranche monte avec la piste « Dégat laser » ; la
                // vitesse de brisage reste constante.
                let gauge = LASER_BREAK_PER_SECOND * FIXED_DT;
                let damage = asteroid.add_laser_break(gauge);
                if damage > 0 {
                    // Chaque tranche franchie est un temps fort : éclat accentué.
                    commands.trigger(MiningHit {
                        position: hit_point,
                        burst: true,
                    });
                    commands.trigger(AsteroidTakeDamage {
                        entity: hit.entity,
                        amount: damage_per_tranche * damage as f32,
                    });
                }

                // On transperce ce rocher et on cherche l'obstacle suivant.
                excluded.push(hit.entity);
                filter = SpatialQueryFilter::from_mask(TERRAIN_COLLISION_GROUP)
                    .with_excluded_entities(excluded.clone());
                continue;
            }

            // Obstacle non-astéroïde : la planète (ou un mur). Elle arrête net.
            length = hit.distance;
            break;
        }

        if !mordu {
            *hit_stream_timer = 0.;
        }

        let midpoint = origin + direction * (length * 0.5);
        for (mut transform, mut visibility) in &mut q_beam {
            transform.translation = vec3(midpoint.x, midpoint.y, LASER_Z);
            transform.rotation = Quat::from_rotation_z(weapon.angle);
            // Le rectangle unitaire est étiré : `x` = longueur du rayon, `y` =
            // largeur du faisceau. Le maximum évite une échelle nulle quand le
            // museau touche déjà un obstacle.
            transform.scale = vec3(length.max(0.01), width, 1.);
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
            mining_vfx::{MiningVfxAssets, MiningVfxPlugin},
            terrain_layers,
        },
        physics::{PhysicsPlugin, finish_avian, fixed_step},
    };
    use bevy::asset::AssetPlugin;
    use bevy_hanabi::{EffectAsset, ParticleEffect};

    /// App headless réduit au seul système laser : pas de visée, pas de carte.
    fn laser_app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(AssetPlugin::default())
            .init_asset::<EffectAsset>()
            .add_plugins(PhysicsPlugin {
                show_debug_gizmo: false,
            })
            // Pour l'observateur de dégâts (`on_asteroid_take_damage`) : les
            // rochers de test n'ont ni accélération ni vitesse, donc les systèmes
            // d'orbite ne les touchent pas.
            .add_plugins(AsteroidPlugin)
            // Les effets de minage : `handle_laser` émet `MiningHit`, observé ici.
            .add_plugins(MiningVfxPlugin);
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

    /// L'amélioration « Dégat laser » frappe **plus fort par tranche** : à
    /// niveau 1, une tranche inflige `2` dégâts au lieu de `1`, donc un rocher de
    /// `2` PV tombe à la première tranche (`≈ 1 s`) au lieu de la seconde.
    #[test]
    fn laser_damage_upgrade_hits_harder_per_tranche() {
        use crate::game::upgrade::{Inventory, SkillNode};

        let mut base = laser_app();
        spawn_player(&mut base, 0.);
        let base_rock = spawn_rock(&mut base, Vec2::new(100., 0.));
        hold_trigger(&mut base);
        for _ in 0..66 {
            fixed_step(&mut base);
        }

        let mut upgraded = laser_app();
        {
            let mut inventory = upgraded.world_mut().resource_mut::<Inventory>();
            inventory.add_minerals(10);
            assert!(inventory.buy(SkillNode::LaserDamage));
        }
        spawn_player(&mut upgraded, 0.);
        let upgraded_rock = spawn_rock(&mut upgraded, Vec2::new(100., 0.));
        hold_trigger(&mut upgraded);
        for _ in 0..66 {
            fixed_step(&mut upgraded);
        }

        assert_eq!(
            base.world().get::<Asteroid>(base_rock).map(Asteroid::hit_points),
            Some(1.),
            "à la base, une tranche ne retire qu'un PV"
        );
        assert!(
            upgraded.world().get_entity(upgraded_rock).is_err(),
            "avec +1 dégât par tranche, le rocher de 2 PV tombe à la première"
        );
    }

    /// La percée laisse le faisceau traverser un rocher : à niveau 1, le second
    /// rocher aligné est miné lui aussi.
    #[test]
    fn laser_pierce_lets_the_beam_through_one_rock() {
        use crate::game::upgrade::{Inventory, SkillNode};

        let mut app = laser_app();
        {
            let mut inventory = app.world_mut().resource_mut::<Inventory>();
            inventory.add_minerals(10);
            assert!(inventory.buy(SkillNode::LaserPierce));
        }
        spawn_player(&mut app, 0.);
        let near = spawn_rock(&mut app, Vec2::new(100., 0.));
        let far = spawn_rock(&mut app, Vec2::new(200., 0.));
        hold_trigger(&mut app);

        settle_and_fire(&mut app);

        assert!(gauge_of(&app, near) > 0., "le premier rocher n'a pas été touché");
        assert!(
            gauge_of(&app, far) > 0.,
            "la percée niveau 1 n'a pas traversé le premier rocher"
        );
    }

    /// La largeur élargit la **zone de dégâts** : un rocher hors de l'axe est
    /// atteint quand le faisceau s'épaissit, pas avant.
    #[test]
    fn laser_width_upgrade_reaches_an_off_axis_rock() {
        use crate::game::upgrade::{Inventory, SkillNode};

        let off_axis = Vec2::new(100., 20.);

        let mut base = laser_app();
        spawn_player(&mut base, 0.);
        let base_rock = spawn_rock(&mut base, off_axis);
        hold_trigger(&mut base);
        settle_and_fire(&mut base);
        assert_eq!(
            gauge_of(&base, base_rock),
            0.,
            "le faisceau de base ne doit pas mordre le rocher hors axe"
        );

        let mut wide = laser_app();
        {
            let mut inventory = wide.world_mut().resource_mut::<Inventory>();
            inventory.add_minerals(10);
            assert!(inventory.buy(SkillNode::LaserWidth));
            assert!(inventory.buy(SkillNode::LaserWidth));
        }
        spawn_player(&mut wide, 0.);
        let wide_rock = spawn_rock(&mut wide, off_axis);
        hold_trigger(&mut wide);
        settle_and_fire(&mut wide);
        assert!(
            gauge_of(&wide, wide_rock) > 0.,
            "la largeur élargie n'a pas atteint le rocher hors axe"
        );
    }

    /// La longueur allonge la portée : un rocher au-delà de la portée de base
    /// est atteint après un niveau.
    #[test]
    fn laser_range_upgrade_reaches_a_farther_rock() {
        use crate::game::upgrade::{Inventory, SkillNode};

        let far = Vec2::new(380., 0.);

        let mut base = laser_app();
        spawn_player(&mut base, 0.);
        let base_rock = spawn_rock(&mut base, far);
        hold_trigger(&mut base);
        settle_and_fire(&mut base);
        assert_eq!(
            gauge_of(&base, base_rock),
            0.,
            "le rocher est déjà à portée de base"
        );

        let mut long = laser_app();
        {
            let mut inventory = long.world_mut().resource_mut::<Inventory>();
            inventory.add_minerals(10);
            assert!(inventory.buy(SkillNode::LaserRange));
        }
        spawn_player(&mut long, 0.);
        let long_rock = spawn_rock(&mut long, far);
        hold_trigger(&mut long);
        settle_and_fire(&mut long);
        assert!(
            gauge_of(&long, long_rock) > 0.,
            "la portée allongée n'atteint pas le rocher"
        );
    }

    /// Nombre d'effets de particules vivants, toutes origines confondues.
    fn particle_effect_count(app: &mut App) -> usize {
        let world = app.world_mut();
        world.query::<&ParticleEffect>().iter(world).count()
    }

    /// Tant que le faisceau mord un rocher, il sème un crépitement d'étincelles à
    /// `HIT_STREAM_INTERVAL` (`0.08 s`) : au-delà de quelques pas, des effets sont
    /// nés.
    #[test]
    fn laser_streams_impact_sparks_while_burning() {
        let mut app = laser_app();
        spawn_player(&mut app, 0.);
        spawn_rock(&mut app, Vec2::new(100., 0.));
        hold_trigger(&mut app);

        for _ in 0..12 {
            fixed_step(&mut app);
        }

        assert!(
            particle_effect_count(&mut app) > 0,
            "le faisceau n'a semé aucune étincelle"
        );
    }

    /// Gâchette relâchée : pas de faisceau, donc pas d'étincelle. Si le rocher
    /// existe mais qu'on ne tire pas, la jauge reste à zéro et aucun effet ne naît.
    #[test]
    fn laser_is_silent_without_trigger() {
        let mut app = laser_app();
        spawn_player(&mut app, 0.);
        spawn_rock(&mut app, Vec2::new(100., 0.));

        for _ in 0..12 {
            fixed_step(&mut app);
        }

        assert_eq!(
            particle_effect_count(&mut app),
            0,
            "le laser a semé sans tirer"
        );
    }

    /// Le décor bloque le faisceau : un mur sur la couche terrain n'est pas un
    /// astéroïde, donc il ne produit **aucune** étincelle de minage.
    #[test]
    fn laser_spawns_no_particles_on_the_planet() {
        let mut app = laser_app();
        spawn_player(&mut app, 0.);
        spawn_wall(&mut app, Vec2::new(200., 0.), 50.);
        hold_trigger(&mut app);

        for _ in 0..12 {
            fixed_step(&mut app);
        }

        assert_eq!(
            particle_effect_count(&mut app),
            0,
            "le faisceau a fait des étincelles sur le décor"
        );
    }

    /// Chaque tranche de jauge franchie (≈ 1 s de contact) ajoute un **éclat
    /// accentué** distinct du crépitement continu.
    #[test]
    fn laser_emphasizes_the_hit_when_a_gauge_tranche_falls() {
        let mut app = laser_app();
        spawn_player(&mut app, 0.);
        spawn_rock(&mut app, Vec2::new(100., 0.));
        hold_trigger(&mut app);
        let burst = app.world().resource::<MiningVfxAssets>().hit_burst.clone();

        // ≈ 1,1 s : la première tranche (100 points à 100/s) est tombée vers 1 s.
        for _ in 0..66 {
            fixed_step(&mut app);
        }

        let emphasised = app
            .world_mut()
            .query::<&ParticleEffect>()
            .iter(app.world())
            .filter(|effect| effect.handle == burst)
            .count();
        assert!(emphasised > 0, "aucun burst de dégât après ≈ 1 s de contact");
    }

    /// Un rocher à `ASTEROID_MAX_HP` PV meurt après `ASTEROID_MAX_HP` dégâts de
    /// laser, soit ≈ 2 s de contact continu à `100 points/s`.
    #[test]
    fn laser_kills_a_rock_in_about_two_seconds() {
        let mut app = laser_app();
        spawn_player(&mut app, 0.);
        let rock = spawn_rock(&mut app, Vec2::new(100., 0.));
        hold_trigger(&mut app);

        let mut tick = 0;
        while app.world().get_entity(rock).is_ok() && tick < 500 {
            fixed_step(&mut app);
            tick += 1;

            // Vers 1 s : le premier dégât est tombé, le rocher est entamé.
            if tick == 70 {
                let hp = app.world().get::<Asteroid>(rock).map(Asteroid::hit_points);
                assert_eq!(hp, Some(1.), "un dégât laser attendu après ≈ 1 s (hp {hp:?})");
            }
        }

        assert!(
            app.world().get_entity(rock).is_err(),
            "le rocher a survécu au laser (tick {tick})"
        );
        // 2 s = 120 pas ; on tolère la latence de l'arbre de collision et la
        // granularité de la jauge.
        assert!(
            (110..=160).contains(&tick),
            "le laser a cassé le rocher en {tick} pas (≈ 120 attendu)"
        );
    }
}
