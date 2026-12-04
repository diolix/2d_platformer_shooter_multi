use std::f32;

use avian2d::prelude::*;
use bevy::prelude::*;

use crate::{
    game::{
        PLAYER_COLLISION_GROUP, PROJECTILE_COLLISION_GROUP, TERRAIN_COLLISION_GROUP,
        gravity::Orbiter,
        visuals::Visuals,
    },
    input::LocalInput,
    profile::LocalPlayerProfile,
};

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            // Avant le pas : ces systèmes écrivent la vitesse du joueur.
            FixedUpdate,
            (
                update_players_grounded,
                handle_player_jump,
                handle_player_movement,
            )
                // Ordre explicite : le sol est détecté avant que le saut et
                // le déplacement ne lisent `is_grounded` / `ground_entity`.
                .chain(),
        )
            .add_systems(
                // Après le pas : `y_flip` lit la `Rotation` fraîche du tick.
                FixedPostUpdate,
                y_flip.after(PhysicsSystems::StepSimulation),
            )
            .add_observer(on_player_spawn);
    }
}

// Constantes réglées pour un pas de `1/60 s`.
//
// L'intégration d'origine (avant le passage en solo) tournait à 60 ticks/s avec
// un pas de `dt = 1/4 s` : le jeu simulait donc 15 s de physique par seconde
// réelle (avance rapide ×15). Aujourd'hui le pas est `1/60 s` à la même cadence
// (60 ticks/s), soit 1 s simulée par seconde réelle.
//
// Pour retrouver le mouvement observé à l'écran (distance parcourue par seconde
// réelle), il faut multiplier par 15 tout ce qui produit un déplacement par
// tick — vitesse maximale, accélération par tick, impulsions — et par 225 les
// forces, proportionnelles à `1/dt` (voir `game::gravity` et
// `game::projectile::grenade`). Les minuteries en ticks (tir, respawn) restent
// inchangées : elles comptent des ticks, pas des secondes simulées.
const GROUND_ACCELERATION: f32 = 45.;
const GROUND_MAX_SPEED: f32 = 450.;
const GROUND_DECELERATION: f32 = 45.;
const AIR_ACCELERATION: f32 = 45.;
const AIR_MAX_SPEED: f32 = 450.;
const AIR_DECELERATION: f32 = 1.5;
pub(crate) const PLAYER_RADIUS: f32 = 20.;
pub(crate) const PLAYER_HEIGHT: f32 = 40.;
// Impulsion de saut (« unités » de vitesse ajoutées au corps), ×15 : voir le
// commentaire ci-dessus.
const PLAYER_JUMP_IMPULSE: f32 = 900000.;

/// Décalage du visuel enfant par rapport au centre physique du joueur.
///
/// Autrefois `PhysicPosition.offset` appliqué au parent ; désormais porté par
/// l'enfant, puisque Avian possède le `Transform` du parent.
const PLAYER_VISUAL_OFFSET: Vec2 = Vec2::new(-1., 2.);
/// Miroir : quand le visuel est retourné, il faut ajouter toute sa largeur.
const PLAYER_VISUAL_FLIP_X: f32 = 4.;

/// État du joueur unique (solo).
///
/// Il n'y a **pas** de points de vie : le joueur est immortel. Une explosion le
/// secoue (`EXPLOSION_EJECTION_INTENSITY`, voir `game::explosion`) mais rien ne
/// peut le blesser, donc rien ne peut le désinsérer — pas d'observateur de
/// dégâts, pas de mort, pas de réapparition, pas de HUD.
#[derive(Debug, Component, Clone)]
pub struct Player {
    pub is_grounded: bool,
    pub jump_step_timer: u8,
    pub is_holding_jump_input: bool,
    pub can_double_jump: bool,
    pub face_right: bool,
    /// Entité du support sous le joueur (planète, astéroïde), si au sol.
    ground_entity: Option<Entity>,
    /// Vitesse du support actuellement transmise au joueur. Retirée avant le
    /// calcul de déplacement, pour que celui-ci ne porte que sur la vitesse
    /// *propre* du joueur.
    carried_velocity: Vec2,
}

#[derive(Debug, Component)]
pub struct PlayerVisual {
    pub player_entity: Entity,
}

impl Player {
    pub fn new() -> Self {
        Self {
            is_grounded: false,
            jump_step_timer: 0,
            is_holding_jump_input: false,
            can_double_jump: false,
            face_right: true,
            ground_entity: None,
            carried_velocity: Vec2::ZERO,
        }
    }
}

impl Default for Player {
    fn default() -> Self {
        Player::new()
    }
}

/// Consomme `SpawnPlayer` et crée le joueur (corps physique + visuel).
#[derive(Debug, Event)]
pub struct SpawnPlayer {
    pub translation: Vec2,
}

fn on_player_spawn(
    event: On<SpawnPlayer>,
    profile: Res<LocalPlayerProfile>,
    visuals: Res<Visuals>,
    mut commands: Commands,
) {
    let player_entity = commands
        .spawn((
            Player::new(),
            // `Visibility` sur le parent : le visuel enfant porte un `Mesh2d`,
            // dont les composants de visibilité sont propagés par la hiérarchie.
            Visibility::default(),
            Transform {
                translation: vec3(event.translation.x, event.translation.y, 0.),
                ..default()
            },
            Orbiter::new(0.06),
            RigidBody::Dynamic,
            Collider::capsule(PLAYER_RADIUS, PLAYER_HEIGHT),
            CollisionLayers::from_bits(
                PLAYER_COLLISION_GROUP,
                TERRAIN_COLLISION_GROUP
                    | PLAYER_COLLISION_GROUP
                    | PROJECTILE_COLLISION_GROUP,
            ),
            LockedAxes::ROTATION_LOCKED,
            Position(event.translation),
        ))
        .id();

    commands.spawn((
        // Décalage visuel du joueur, autrefois porté par `PhysicPosition.offset`
        // (appliqué au parent). Avian possède désormais le `Transform` du parent
        // (`Transform = Position`), donc le décalage vit sur l'enfant — la
        // composition `parent_rot * offset` reste identique. `y_flip` réécrit
        // cette translation (voir plus bas) : les deux valeurs doivent rester
        // cohérentes.
        Transform::from_xyz(PLAYER_VISUAL_OFFSET.x, PLAYER_VISUAL_OFFSET.y, 0.),
        ChildOf(player_entity),
        Mesh2d(visuals.player_mesh.clone()),
        MeshMaterial2d(visuals.player_materials[&profile.color].clone()),
        PlayerVisual { player_entity },
    ));
}

fn update_players_grounded(
    q: Query<(Entity, &Position, &Rotation, &mut Player)>,
    spatial_query: SpatialQuery,
) {
    for (entity, position, rotation, mut player_state) in q {
        let ball = Collider::circle(PLAYER_RADIUS);
        let direction = *rotation * Vec2::NEG_Y;
        let filter = SpatialQueryFilter::from_mask(TERRAIN_COLLISION_GROUP)
            .with_excluded_entities([entity]);

        let hit = Dir2::new(direction).ok().and_then(|dir| {
            spatial_query.cast_shape(
                &ball,
                position.0,
                *rotation,
                dir,
                // `target_distance: 20.` = « au sol si le terrain est à moins
                // de 20 unités », la sémantique de l'ancien appel rapier.
                &ShapeCastConfig {
                    max_distance: 0.5,
                    target_distance: 20.,
                    ..default()
                },
                &filter,
            )
        });

        player_state.is_grounded = hit.is_some();
        // L'entité de sol permet de transporter le joueur quand elle bouge
        // (astéroïde en orbite) ; voir `handle_player_movement`.
        player_state.ground_entity = hit.map(|hit| hit.entity);
    }
}

fn handle_player_jump(
    mut q: Query<(&mut Player, &Rotation, &ComputedMass, &mut LinearVelocity)>,
    local_input: Res<LocalInput>,
) {
    let input = &local_input.0;

    for (mut player, rotation, mass, mut linvel) in &mut q {
        if !input.jump && player.is_holding_jump_input {
            player.is_holding_jump_input = false;
            continue;
        }

        if !input.jump || player.is_holding_jump_input {
            continue;
        }

        if !player.is_grounded && !player.can_double_jump {
            continue;
        }

        if player.is_grounded {
            player.can_double_jump = true;
        }

        if !player.is_grounded && player.can_double_jump {
            player.can_double_jump = false;
        }

        player.is_holding_jump_input = true;
        // Impulsion -> variation de vitesse : `impulsion * (1/masse)`, ce que
        // rapier faisait en interne. Avian n'a pas d'`apply_impulse`, on écrit
        // donc directement `LinearVelocity`.
        let jump_direction = *rotation * Vec2::new(0., PLAYER_JUMP_IMPULSE);
        linvel.0 += jump_direction * mass.inverse();
    }
}

fn handle_player_movement(
    mut q: Query<(&mut Player, &Rotation, &mut LinearVelocity)>,
    // `Without<Player>` : disjoint du `&mut LinearVelocity` des joueurs, sinon
    // Bevy refuse les deux requêtes comme conflictuelles.
    q_ground_velocity: Query<&LinearVelocity, Without<Player>>,
    local_input: Res<LocalInput>,
) {
    let input = &local_input.0;

    for (mut player, rotation, mut linvel) in &mut q {
        // Retire la vitesse transmise au tick précédent : tout le calcul qui
        // suit ne porte que sur la vitesse propre du joueur.
        linvel.0 -= player.carried_velocity;

        let right = *rotation * Vec2::X;
        let dot_product = linvel.0.dot(right);
        let rb_direction = if dot_product > 0. { right } else { -right };
        let input_dir = if input.left {
            -right
        } else if input.right {
            right
        } else {
            Vec2::ZERO
        };

        let (max_speed, deceleration, acceleration) = if player.is_grounded {
            (GROUND_MAX_SPEED, GROUND_DECELERATION, GROUND_ACCELERATION)
        } else {
            (AIR_MAX_SPEED, AIR_DECELERATION, AIR_ACCELERATION)
        };

        // Ancien `(rb.rotation().inverse() * rb.linvel()).x` : la composante
        // longitudinale de la vitesse dans le repère local du corps.
        let relative_velocity_x = right.dot(linvel.0);

        if input_dir == Vec2::ZERO && relative_velocity_x.abs() > 2. * deceleration {
            linvel.0 -= rb_direction * deceleration;
        } else if input_dir != Vec2::ZERO
            && !(rb_direction == input_dir && relative_velocity_x.abs() > max_speed)
        {
            linvel.0 += input_dir * acceleration;
        }

        // Transport : posé sur un support mobile, le joueur hérite de sa
        // vitesse (`RigidBody::Kinematic` en orbite). On ne ré-applique qu'au
        // sol : en quittant le support, la vitesse transmise reste acquise
        // (l'élan est conservé au saut).
        if player.ground_entity.is_some() {
            let carry = player
                .ground_entity
                .and_then(|entity| q_ground_velocity.get(entity).ok())
                .map_or(Vec2::ZERO, |velocity| velocity.0);
            linvel.0 += carry;
            player.carried_velocity = carry;
        } else {
            player.carried_velocity = Vec2::ZERO;
        }
    }
}

fn y_flip(
    mut q_player: Query<(&mut Player, &Position, &Rotation)>,
    q_player_visuals: Query<(&mut Transform, &PlayerVisual)>,
    local_input: Res<LocalInput>,
) {
    let mouse_pos = local_input.0.mouse_pos;

    for (mut transform, player_visual) in q_player_visuals {
        let Ok((mut player, position, rotation)) = q_player.get_mut(player_visual.player_entity)
        else {
            continue;
        };

        let up_direction = *rotation * Vec2::X;
        let mouse_diretion = mouse_pos - position.0;
        let face_right = up_direction.dot(mouse_diretion) > 0.;

        if face_right && !player.face_right {
            transform.rotate_axis(Dir3::Y, -f32::consts::PI);
            transform.translation = vec3(PLAYER_VISUAL_OFFSET.x, PLAYER_VISUAL_OFFSET.y, 0.);
            player.face_right = true;
        } else if !face_right && player.face_right {
            transform.rotate_axis(Dir3::Y, f32::consts::PI);
            transform.translation = vec3(
                PLAYER_VISUAL_OFFSET.x + PLAYER_VISUAL_FLIP_X,
                PLAYER_VISUAL_OFFSET.y,
                0.,
            );
            player.face_right = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Le joueur posé sur un support mobile atteint la vitesse de ce support.
    ///
    /// C'est le contrat « transporté » : le frottement d'Avian ne suffit pas
    /// (le corps plafonne à une fraction de la vitesse du support), donc
    /// `handle_player_movement` ajoute explicitement la vitesse du sol.
    #[test]
    fn player_is_carried_by_moving_ground() {
        use crate::physics::{PhysicsPlugin, finish_avian, fixed_step};

        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(PhysicsPlugin {
                show_debug_gizmo: false,
            })
            .add_plugins(PlayerPlugin)
            .init_resource::<LocalInput>();
        finish_avian(&mut app);

        let speed = 60.;
        app.world_mut().spawn((
            RigidBody::Kinematic,
            Collider::rectangle(4000., 40.),
            CollisionLayers::from_bits(TERRAIN_COLLISION_GROUP, PLAYER_COLLISION_GROUP),
            Position(Vec2::new(0., 0.)),
            LinearVelocity(Vec2::new(speed, 0.)),
        ));

        let player = app
            .world_mut()
            .spawn((
                Player::new(),
                RigidBody::Dynamic,
                Collider::circle(PLAYER_RADIUS),
                Position(Vec2::new(0., 40.)),
                Rotation::default(),
                LinearVelocity::ZERO,
            ))
            .id();

        for _ in 0..30 {
            fixed_step(&mut app);
        }

        let velocity = app.world().get::<LinearVelocity>(player).unwrap().0;
        assert!(
            (velocity.x - speed).abs() < 1.,
            "le joueur doit atteindre la vitesse du sol : {velocity:?}"
        );
    }

    /// Le joueur est **immortel** : une explosion le secoue, ne le tue pas.
    ///
    /// Il n'a ni `hp`, ni observateur de dégâts, ni réapparition — l'explosion
    /// est la seule chose du jeu qui le blessait. Ce test fige le contrat par un
    /// comportement observable : l'entité survit, et elle encaisse quand même le
    /// souffle (immortel ne veut pas dire inerte).
    #[test]
    fn explosion_shakes_the_player_without_killing_him() {
        use crate::game::{
            explosion::{ExplosionPlugin, SpawnExplosion},
            projectile::{EXPLOSION_EJECTION_INTENSITY, EXPLOSION_RADIUS},
        };
        use crate::physics::{PhysicsPlugin, finish_avian, fixed_step};
        use bevy::asset::AssetPlugin;
        use bevy_hanabi::EffectAsset;

        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(AssetPlugin::default())
            .init_asset::<EffectAsset>()
            .add_plugins(PhysicsPlugin {
                show_debug_gizmo: false,
            })
            .add_plugins(ExplosionPlugin);
        finish_avian(&mut app);

        let player = app
            .world_mut()
            .spawn((
                Player::new(),
                RigidBody::Dynamic,
                Collider::capsule(PLAYER_RADIUS, PLAYER_HEIGHT),
                Position(Vec2::ZERO),
                LinearVelocity::ZERO,
            ))
            .id();

        // Laisse le pipeline de requêtes spatiales voir le joueur.
        for _ in 0..3 {
            fixed_step(&mut app);
        }

        // Explosion décalée vers le bas : le centre exact donnerait une
        // direction dégénérée.
        app.world_mut().trigger(SpawnExplosion {
            ejection_intensity: EXPLOSION_EJECTION_INTENSITY,
            radius: EXPLOSION_RADIUS,
            position: Vec2::new(0., -50.),
        });
        app.update();

        assert!(
            app.world().get_entity(player).is_ok(),
            "le joueur est immortel : l'explosion ne doit pas le désinsérer"
        );

        let velocity = app.world().get::<LinearVelocity>(player).unwrap().0;
        assert!(
            velocity.y > 0. && velocity.length() > 100.,
            "l'explosion ne secoue pas le joueur : {velocity:?}"
        );
    }

    /// Le joueur atteint sa vitesse maximale au sol en 10 ticks.
    ///
    /// C'est le ratio `vitesse max / accélération` de la référence : il doit
    /// rester à 10 quand on rééquilibre le rythme (sinon l'accélération ou la
    /// vitesse max a été oubliée dans l'échelle ×15).
    #[test]
    fn ground_max_speed_is_ten_ticks_of_acceleration() {
        assert_eq!(GROUND_MAX_SPEED / GROUND_ACCELERATION, 10.);
        assert_eq!(AIR_MAX_SPEED / AIR_ACCELERATION, 10.);
    }
}
