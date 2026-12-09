use avian2d::prelude::*;
use bevy::{camera::visibility::RenderLayers, prelude::*};

use crate::{
    game::{
        PLAYER_COLLISION_GROUP, PROJECTILE_COLLISION_GROUP, TERRAIN_COLLISION_GROUP,
        gravity::Orbiter,
        asteroid::Asteroid,
        oxygen::OXYGEN_BASE_CAPACITY,
        upgrade::Inventory,
        visuals::Visuals,
    },
    input::LocalInput,
    physics::FIXED_DT,
};

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            // Avant le pas : ces systèmes écrivent la vitesse du joueur.
            FixedUpdate,
            (
                update_players_grounded,
                recharge_player_fuel,
                handle_player_jump,
                handle_player_jetpack,
                jetpack_pushes_rocks,
                update_jetpack_flame,
                handle_player_movement,
            )
                // Ordre explicite : le sol est détecté avant que la recharge,
                // le saut, la poussée et le déplacement ne lisent `is_grounded`
                // / `ground_entity`.
                .chain(),
        )
            .add_systems(
                // Après le pas : `y_flip` lit la `Rotation` fraîche du tick.
                FixedPostUpdate,
                y_flip.after(PhysicsSystems::StepSimulation),
            )
            // `PreStartup` : l'`AssetServer` et `Assets<TextureAtlasLayout>`
            // existent déjà, et le spawn du joueur (`PostStartup`,
            // `game::setup_level`) lira la ressource.
            .add_systems(PreStartup, load_player_avatar)
            // `Update` : l'animation est un visuel, elle suit la cadence de
            // rendu, pas le pas fixe (sinon elle saccade à 60 Hz pile quand la
            // physique tourne plus vite que l'affichage).
            .add_systems(Update, animate_player_sprite)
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

// --- Jetpack -----------------------------------------------------------------
//
// Le jetpack remplace le double saut : en l'air, maintenir Espace pousse le
// joueur le long de sa verticale locale (son +Y, opposé à la planète) tant
// qu'il reste du fuel. Le saut au sol, lui, reste une impulsion (voir
// `handle_player_jump`).
//
// La poussée s'écrit directement dans `LinearVelocity` (comme l'accélération du
// déplacement, pas comme l'impulsion de saut) : `JETPACK_ACCELERATION` est donc
// une variation de vitesse **par tick**, à l'échelle des `GROUND_ACCELERATION` /
// `AIR_ACCELERATION` ×15, pas une force.

/// Capacité du réservoir, en unités de fuel.
const JETPACK_FUEL_CAPACITY: f32 = 100.;
/// Fuel brûlé par seconde de poussée (≈ 2,2 s de vol continu au plein).
const JETPACK_FUEL_PER_SECOND: f32 = 45.;
/// Fuel rechargé par seconde tant que le joueur touche un sol (planète **ou**
/// astéroïde : les deux sont dans `TERRAIN_COLLISION_GROUP`, donc `is_grounded`
/// suffit à les couvrir).
const JETPACK_RECHARGE_PER_SECOND: f32 = 50.;
/// Vitesse ajoutée par tick de poussée.
const JETPACK_ACCELERATION: f32 = 60.;
/// Plafond de la composante **verticale locale** de la vitesse pendant la
/// poussée : on ne clampe pas la vitesse totale, sinon un élan horizontal serait
/// rogné par le vol.
const JETPACK_MAX_SPEED: f32 = 450.;

// --- Poussée du jetpack sur les rochers --------------------------------------
//
// Sans elle, un joueur qui monte dans la ceinture reste coincé : le contact le
// pose sur le rocher (`is_grounded`), ce qui **éteint** le jetpack, et le
// solveur de collision — rocher `≈ 12 ×` plus lourd — ne lui laisse pas la place
// de passer. Tant que le joueur pousse, chaque rocher à portée est donc repoussé
// le long de l'axe joueur → rocher, jusqu'à `JETPACK_PUSH_SPEED` : la ceinture
// s'ouvre devant lui.

/// Épaisseur, au-delà de la surface du rocher, dans laquelle la poussée agit.
const JETPACK_PUSH_MARGIN: f32 = 8.;
/// Vitesse d'écartement visée, en u/s. Au-dessus de `JETPACK_MAX_SPEED` : le
/// rocher file devant le joueur au lieu d'être simplement poussé sans fin.
const JETPACK_PUSH_SPEED: f32 = 520.;
/// Vitesse ajoutée par seconde de contact : un rocher neuf rejoint sa vitesse
/// d'écartement en `≈ 0,1 s`.
const JETPACK_PUSH_ACCELERATION: f32 = 5000.;
/// Orifice de la tuyère, sous le centre physique du joueur. La capsule du visuel
/// a pour demi-hauteur `radius + length / 2`.
const JETPACK_NOZZLE_OFFSET: f32 = -(PLAYER_RADIUS + PLAYER_HEIGHT * 0.5);

/// Couleur de la flamme. Son alpha est réécrit d'après le fuel restant.
fn jetpack_flame_color(alpha: f32) -> Color {
    Color::srgba(1.0, 0.55, 0.15, alpha)
}

// --- Avatar sprite -----------------------------------------------------------
//
// Le placeholder capsule a été remplacé par deux PNG (voir
// `docs/plan-sprite-joueur.md`) : un idle d'une frame, une planche de marche de
// 4 frames. Les deux images dessinent l'astronaute **tourné vers la gauche** ;
// `Sprite::flip_x` donne la face droite.

/// Avatar du joueur : les deux images et le layout de la planche de marche.
///
/// Créé en `PreStartup` (l'`AssetServer` charge en asynchrone : les handles sont
/// valides tout de suite, l'image arrive quand elle arrive).
#[derive(Debug, Resource)]
struct PlayerAvatar {
    idle: Handle<Image>,
    walk: Handle<Image>,
    walk_layout: Handle<TextureAtlasLayout>,
}

/// Idle : une seule frame, `64×64`, contenu `24×60` centré.
const PLAYER_IDLE_ASSET: &str = "textures/player_idle.png";
/// Marche : `256×64`, soit **4 frames** de `64×64`.
const PLAYER_WALK_ASSET: &str = "textures/player_walk.png";
/// Côté d'une frame, en pixels source (les deux fichiers le partagent).
const PLAYER_SPRITE_FRAME_PX: f32 = 64.;
/// Nombre de frames de la planche de marche.
const PLAYER_WALK_FRAMES: usize = 4;
/// Hauteur du **contenu** dessiné, en pixels source : l'astronaute occupe
/// `2..62` dans la frame, soit `60 px` — pas `64` (le cadre est transparent).
const PLAYER_SPRITE_CONTENT_HEIGHT_PX: f32 = 60.;
/// Hauteur totale de la capsule du joueur (segment + deux demi-disques).
const PLAYER_TOTAL_HEIGHT: f32 = PLAYER_HEIGHT + 2. * PLAYER_RADIUS;
/// Échelle monde du sprite : le contenu (`60 px`) doit couvrir la capsule
/// (`80 u`). `80 / 60 = 4/3`, donc le sprite est agrandi de 33 %.
///
/// Ce n'est **pas** un entier, et c'est assumé (`docs/plan-sprite-joueur.md`) :
/// aucune échelle entière ne tombe sur `80 u`, et le collider reste la vérité.
const PLAYER_SPRITE_SCALE: f32 = PLAYER_TOTAL_HEIGHT / PLAYER_SPRITE_CONTENT_HEIGHT_PX;
/// Taille monde du sprite complet (frame `64 px` × échelle).
const PLAYER_SPRITE_SIZE: Vec2 =
    Vec2::splat(PLAYER_SPRITE_FRAME_PX * PLAYER_SPRITE_SCALE);
/// Distance parcourue (u) pour **un cycle complet** de 4 frames.
///
/// C'est la seule constante de cadence : `450 u/s` (`GROUND_MAX_SPEED`) donne
/// `≈ 0,44 s` par cycle, soit `≈ 9 img/s` ; `225 u/s` un cycle de `0,89 s`.
/// La valeur est calée sur une foulée lisible (~2,5 × la largeur de la capsule)
/// pour que les pieds ne patinent pas trop — augmentée `100 → 200` après
/// réglage, à la demande du propriétaire (« ralenti l'animation »).
const PLAYER_WALK_STRIDE: f32 = 200.;
/// Sous cette vitesse horizontale **propre**, le joueur est à l'arrêt : idle.
const PLAYER_WALK_MIN_SPEED: f32 = 30.;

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
    pub face_right: bool,
    /// Fuel restant du jetpack, dans `0..=JETPACK_FUEL_CAPACITY`.
    pub fuel: f32,
    /// Oxygène restant, en secondes, dans `0..=capacité` (voir `game::oxygen`).
    /// Il **baisse sur la planète** et ne se recharge **que dans le vaisseau**.
    pub oxygen: f32,
    /// Vrai quand la poussée du jetpack brûle effectivement du fuel : la flamme
    /// s'allume (`update_jetpack_flame`).
    pub is_thrusting: bool,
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
    /// Avancement du cycle de marche, en **frames** (`0..PLAYER_WALK_FRAMES`),
    /// remis à zéro à l'arrêt (voir `animate_player_sprite`).
    walk_phase: f32,
    /// Vrai si la frame affichée est celle de la planche de marche : évite de
    /// réécrire `Sprite::image` / `texture_atlas` à chaque frame.
    is_walking: bool,
}

/// Flamme du jetpack, enfant du joueur.
///
/// Elle porte son propre matériau (couleur unique, non partagée) pour que
/// `update_jetpack_flame` puisse y écrire l'alpha au fil du fuel.
#[derive(Debug, Component)]
pub struct PlayerJetpackFlame {
    player_entity: Entity,
    material: Handle<ColorMaterial>,
}

impl Player {
    pub fn new() -> Self {
        Self {
            is_grounded: false,
            jump_step_timer: 0,
            is_holding_jump_input: false,
            face_right: true,
            fuel: JETPACK_FUEL_CAPACITY,
            // Le jeu démarre dans le vaisseau : le réservoir est plein.
            oxygen: OXYGEN_BASE_CAPACITY,
            is_thrusting: false,
            ground_entity: None,
            carried_velocity: Vec2::ZERO,
        }
    }

    /// Remet à zéro la vitesse héritée du support et l'entité de sol.
    ///
    /// À appeler après un **téléport** (`game::ship`) : la `Position` saute,
    /// mais `carried_velocity` survivrait sinon et `handle_player_movement`
    /// retrancherait une vitesse fantôme au tick suivant.
    pub fn reset_carried(&mut self) {
        self.ground_entity = None;
        self.carried_velocity = Vec2::ZERO;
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
    avatar: Res<PlayerAvatar>,
    visuals: Res<Visuals>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    mut commands: Commands,
) {
    let player_entity = commands
        .spawn((
            Player::new(),
            // `Visibility` sur le parent : le visuel enfant porte un `Sprite`,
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
        // L'art est **centré** dans sa frame (contenu `2..62` en Y, `20..44` en
        // X pour l'idle) : aucun décalage à appliquer par rapport au centre
        // physique du joueur, contrairement à l'ancien mesh capsule.
        Transform::default(),
        ChildOf(player_entity),
        // Le sprite porte explicitement la couche monde (`0`) : c'est
        // l'invariant vérifié par `src/main.rs` (le joueur est le **seul**
        // sprite de la couche monde ; le canvas est en `3`, le fond en `4`).
        RenderLayers::layer(0),
        Sprite {
            image: avatar.idle.clone(),
            // `custom_size` **fixe** la taille monde : les deux images n'ont pas
            // la même taille brute (`64×64` vs `256×64`), seule la rect d'atlas
            // (`64×64`) les réconcilie.
            custom_size: Some(PLAYER_SPRITE_SIZE),
            // L'art regarde à gauche : `face_right` (vrai au spawn) tourne donc
            // le sprite. `y_flip` réécrit ce champ à chaque tick.
            flip_x: true,
            ..default()
        },
        PlayerVisual {
            player_entity,
            walk_phase: 0.,
            is_walking: false,
        },
    ));

    // Flamme du jetpack : enfant du joueur, sous lui, son propre matériau pour
    // que son alpha suive le fuel. `Transform.scale` / couleur sont réécrits
    // par `update_jetpack_flame`.
    let flame_material = materials.add(jetpack_flame_color(0.));
    commands.spawn((
        Transform::from_xyz(0., JETPACK_NOZZLE_OFFSET, -1.),
        ChildOf(player_entity),
        Mesh2d(visuals.jetpack_flame_mesh.clone()),
        MeshMaterial2d(flame_material.clone()),
        PlayerJetpackFlame {
            player_entity,
            material: flame_material,
        },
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

/// Recharge le fuel tant que le joueur est au sol.
///
/// Le sol est la planète **et** les astéroïdes : `update_players_grounded`
/// shape-caste contre `TERRAIN_COLLISION_GROUP`, qui couvre les deux. Aucune
/// distinction à faire ici.
fn recharge_player_fuel(mut q: Query<&mut Player>, inventory: Option<Res<Inventory>>) {
    // La capacité suit l'amélioration de fuel : le réservoir remonte donc plus
    // haut une fois la piste achetée. `Option` : les tests qui montent
    // `PlayerPlugin` sans inventaire n'en ont pas besoin.
    let capacity = JETPACK_FUEL_CAPACITY + inventory.map_or(0., |inventory| inventory.extra_fuel());

    for mut player in &mut q {
        if player.is_grounded {
            player.fuel =
                (player.fuel + JETPACK_RECHARGE_PER_SECOND * FIXED_DT).min(capacity);
        }
    }
}

/// Saut au sol : la seule impulsion de saut qui reste.
///
/// Le double saut est remplacé par le jetpack (`handle_player_jetpack`) : en
/// l'air, maintenir Espace n'applique plus d'impulsion mais une poussée
/// continue. `is_holding_jump_input` ne sert donc plus qu'à ne pas répéter
/// l'impulsion tant que la touche est tenue.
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

        // En l'air, le jetpack prend le relais : pas d'impulsion ici.
        if !player.is_grounded {
            continue;
        }

        player.is_holding_jump_input = true;
        // Impulsion -> variation de vitesse : `impulsion * (1/masse)`, ce que
        // rapier faisait en interne. Avian n'a pas d'`apply_impulse`, on écrit
        // donc directement `LinearVelocity`.
        let jump_direction = *rotation * Vec2::new(0., PLAYER_JUMP_IMPULSE);
        linvel.0 += jump_direction * mass.inverse();
    }
}

/// Poussée du jetpack : en l'air, Espace maintenu pousse vers la verticale
/// locale et brûle du fuel.
///
/// La vitesse verticale est plafonnée à `JETPACK_MAX_SPEED` : on clampe la
/// composante le long de l'axe local, pas la vitesse totale, pour ne pas rogner
/// un élan horizontal. Le fuel est consommé à chaque tick de poussée, même une
/// fois le plafond atteint (sinon on flotterait gratuitement).
///
/// Le jetpack ne s'éteint **que** sur la planète. Se poser sur un **rocher**
/// (`ground_entity` porte `Asteroid`) ne coupe pas la poussée : sinon un joueur
/// qui monte dans la ceinture s'y retrouverait bloqué, sans poussée pour en
/// sortir — voir `jetpack_pushes_rocks`, qui ouvre le passage.
fn handle_player_jetpack(
    mut q: Query<(&mut Player, &Rotation, &mut LinearVelocity)>,
    q_asteroids: Query<(), With<Asteroid>>,
    local_input: Res<LocalInput>,
) {
    let input = &local_input.0;

    for (mut player, rotation, mut linvel) in &mut q {
        let grounded_on_rock = player
            .ground_entity
            .is_some_and(|entity| q_asteroids.contains(entity));
        let thrusting = input.jump && player.fuel > 0. && (!player.is_grounded || grounded_on_rock);
        player.is_thrusting = thrusting;

        if !thrusting {
            continue;
        }

        let up = *rotation * Vec2::Y;
        let along = linvel.0.dot(up);
        if along < JETPACK_MAX_SPEED {
            linvel.0 += up * JETPACK_ACCELERATION;
            // Le pas peut dépasser le plafond : on rabote l'excédent.
            let along = linvel.0.dot(up);
            if along > JETPACK_MAX_SPEED {
                linvel.0 -= up * (along - JETPACK_MAX_SPEED);
            }
        }

        player.fuel = (player.fuel - JETPACK_FUEL_PER_SECOND * FIXED_DT).max(0.);
    }
}

/// Le jetpack écarte les rochers qu'il rencontre pour se frayer un chemin dans
/// la ceinture.
///
/// Un joueur qui monte au jetpack finit par buter sur un rocher ; le laisser
/// tel quel revient à un mur, puisque le rocher est `≈ 12 ×` plus lourd et qu'un
/// contact le pose dessus (`is_grounded`). Tant que le joueur pousse
/// (`is_thrusting`), chaque rocher à portée est donc repoussé le long de l'axe
/// **joueur → rocher**, sa vitesse d'écartement tendant vers
/// `JETPACK_PUSH_SPEED`. La poussée est une variation de vitesse (comme
/// l'explosion), donc indépendante de la masse : le doré s'écarte comme le
/// normal.
///
/// La portée est `PLAYER_RADIUS + rayon du rocher + JETPACK_PUSH_MARGIN`. **Pas**
/// de requête spatiale : le streaming ne laisse résidents que les rochers proches
/// (`≈ 2000` au plus), un simple parcours suffit.
fn jetpack_pushes_rocks(
    q_players: Query<(&Position, &Player), Without<Asteroid>>,
    mut q_rocks: Query<(&Position, &Asteroid, &mut LinearVelocity), Without<Player>>,
) {
    for (player_position, player) in &q_players {
        if !player.is_thrusting {
            continue;
        }

        for (rock_position, rock, mut linvel) in &mut q_rocks {
            let offset = rock_position.0 - player_position.0;
            let reach = PLAYER_RADIUS + rock.radius() + JETPACK_PUSH_MARGIN;
            if offset.length() > reach {
                continue;
            }

            // `normalize_or_zero` : deux centres confondus n'ont pas de
            // direction, on ne pousse alors pas.
            let direction = offset.normalize_or_zero();
            if direction == Vec2::ZERO {
                continue;
            }
            let along = linvel.0.dot(direction);
            if along >= JETPACK_PUSH_SPEED {
                continue;
            }

            // On ne remplace pas la vitesse (l'orbite serait effacée) : on
            // ajoute la seule part manquante pour atteindre la vitesse
            // d'écartement, bornée par le pas.
            let delta = (JETPACK_PUSH_SPEED - along).min(JETPACK_PUSH_ACCELERATION * FIXED_DT);
            linvel.0 += direction * delta;
        }
    }
}

/// Allume la flamme et règle sa taille / son opacité d'après le fuel restant.
///
/// Seul retour du jetpack : il n'y a **pas** de jauge (la carte et la minimap
/// restent les seules surfaces d'UI). La flamme s'éteint d'elle-même une fois
/// le fuel vide, ce qui laisse voir venir la panne sèche.
///
/// `Option<ResMut<...>>` : les tests headless qui n'installent pas `AssetPlugin`
/// (par exemple `player_is_carried_by_moving_ground`) n'ont pas de
/// `Assets<ColorMaterial>` ; on sort alors sans rien casser.
fn update_jetpack_flame(
    q_player: Query<&Player>,
    inventory: Option<Res<Inventory>>,
    mut q_flame: Query<(&mut Transform, &PlayerJetpackFlame)>,
    materials: Option<ResMut<Assets<ColorMaterial>>>,
) {
    let Some(mut materials) = materials else {
        return;
    };

    // La flamme est proportionnelle au **remplissage** du réservoir : le ratio
    // se lit donc contre la capacité effective, pas la constante de base.
    let capacity = JETPACK_FUEL_CAPACITY + inventory.map_or(0., |inventory| inventory.extra_fuel());

    for (mut transform, flame) in &mut q_flame {
        let Ok(player) = q_player.get(flame.player_entity) else {
            continue;
        };

        let ratio = (player.fuel / capacity).clamp(0., 1.);
        let alpha = if player.is_thrusting {
            0.25 + 0.75 * ratio
        } else {
            0.
        };

        if player.is_thrusting {
            // Taille ∝ fuel : la flamme rétrécit à mesure que le réservoir se
            // vide.
            transform.scale = vec3(0.5 + 0.5 * ratio, 0.4 + 0.8 * ratio, 1.);
        } else {
            transform.scale = Vec3::ZERO;
        }

        // `Assets::get_mut` rend un `AssetMut`, pas un `&mut` : la liaison doit
        // être `mut` pour passer par son `DerefMut`.
        if let Some(mut material) = materials.get_mut(&flame.material) {
            material.color = jetpack_flame_color(alpha);
        }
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
    mut q_player_visuals: Query<(&mut Sprite, &PlayerVisual)>,
    local_input: Res<LocalInput>,
) {
    let mouse_pos = local_input.0.mouse_pos;

    for (mut sprite, player_visual) in &mut q_player_visuals {
        let Ok((mut player, position, rotation)) = q_player.get_mut(player_visual.player_entity)
        else {
            continue;
        };

        let up_direction = *rotation * Vec2::X;
        let mouse_diretion = mouse_pos - position.0;
        let face_right = up_direction.dot(mouse_diretion) > 0.;

        // L'art du joueur regarde à **gauche** : la face droite est le miroir.
        // On écrit `flip_x` au lieu de tourner l'enfant de π autour de `Y`
        // (l'ancien tour servait un mesh symétrique ; un quad de sprite tourné
        // de π passe dos à la caméra).
        if face_right != player.face_right {
            player.face_right = face_right;
        }
        sprite.flip_x = face_right;
    }
}

/// Charge l'avatar du joueur et le layout de la planche de marche.
///
/// Prérequis : `Assets<TextureAtlasLayout>` (enregistré par `ImagePlugin`) et
/// `AssetServer`. Le harnais headless de `src/main.rs` doit donc initialiser ce
/// type d'asset à la main.
fn load_player_avatar(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut layouts: ResMut<Assets<TextureAtlasLayout>>,
) {
    let walk_layout = layouts.add(TextureAtlasLayout::from_grid(
        UVec2::splat(PLAYER_SPRITE_FRAME_PX as u32),
        PLAYER_WALK_FRAMES as u32,
        1,
        None,
        None,
    ));

    commands.insert_resource(PlayerAvatar {
        idle: asset_server.load(PLAYER_IDLE_ASSET),
        walk: asset_server.load(PLAYER_WALK_ASSET),
        walk_layout,
    });
}

/// Avancement d'un cycle de marche pour un déplacement de `speed × dt`.
///
/// Renvoie la phase en **frames**, repliée dans `0..PLAYER_WALK_FRAMES`
/// (`rem_euclid` : sur un cycle de `100 u`, `450 u` ne doit pas dériver en
/// précision `f32` sur plusieurs minutes).
fn advance_walk_phase(phase: f32, speed: f32, dt: f32) -> f32 {
    let frames = PLAYER_WALK_FRAMES as f32;
    (phase + speed * dt / PLAYER_WALK_STRIDE * frames).rem_euclid(frames)
}

/// Frame de la planche de marche pour une phase donnée.
fn walk_frame(phase: f32) -> usize {
    (phase.floor() as usize) % PLAYER_WALK_FRAMES
}

/// Bascule idle ⇄ marche et choisit la frame.
///
/// Le critère de marche est **au sol** et une vitesse horizontale **propre**
/// au-dessus de `PLAYER_WALK_MIN_SPEED` : en l'air (jetpack, chute) c'est
/// l'idle, et un joueur transporté par un astéroïde sans se déplacer ne marche
/// pas (`carried_velocity` est retranchée, comme dans
/// `handle_player_movement`).
fn animate_player_sprite(
    time: Res<Time>,
    avatar: Option<Res<PlayerAvatar>>,
    mut q_visuals: Query<(&mut Sprite, &mut PlayerVisual)>,
    q_players: Query<(&Player, &Rotation, &LinearVelocity)>,
) {
    // Les tests qui montent `PlayerPlugin` sans assets visuels n'ont pas besoin
    // de l'avatar : on ne casse pas leur montage.
    let Some(avatar) = avatar else {
        return;
    };

    for (mut sprite, mut visual) in &mut q_visuals {
        let Ok((player, rotation, linvel)) = q_players.get(visual.player_entity) else {
            continue;
        };

        // Vitesse **propre** du joueur (sans le transport du support), projetée
        // sur l'axe horizontal local : c'est le déplacement qui doit faire
        // avancer les jambes.
        let own_velocity = linvel.0 - player.carried_velocity;
        let speed = own_velocity.dot(*rotation * Vec2::X).abs();

        let is_walking = player.is_grounded && speed >= PLAYER_WALK_MIN_SPEED;

        if is_walking {
            visual.walk_phase = advance_walk_phase(
                visual.walk_phase,
                speed,
                time.delta_secs(),
            );
        } else {
            // Repartir de la première frame : un arrêt puis un redémarrage
            // repart sur le même pied, ce qui reste lisible.
            visual.walk_phase = 0.;
        }

        let frame = walk_frame(visual.walk_phase);
        if is_walking {
            // On n'échange l'image qu'à la bascule idle → marche : l'index
            // d'atlas, lui, change à chaque frame.
            if !visual.is_walking || sprite.texture_atlas.is_none() {
                sprite.image = avatar.walk.clone();
                sprite.texture_atlas = Some(TextureAtlas {
                    layout: avatar.walk_layout.clone(),
                    index: frame,
                });
            } else if let Some(atlas) = sprite.texture_atlas.as_mut() {
                atlas.index = frame;
            }
        } else if visual.is_walking {
            sprite.image = avatar.idle.clone();
            sprite.texture_atlas = None;
        }
        visual.is_walking = is_walking;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::{finish_avian, fixed_step};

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
            // Le joueur est immortel : la valeur de dégâts n'a pas d'effet ici.
            damage: 1.,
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

    /// App minimale : physique + joueur, sans rendu ni assets.
    fn jetpack_app() -> App {
        use crate::physics::PhysicsPlugin;

        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(PhysicsPlugin {
                show_debug_gizmo: false,
            })
            .add_plugins(PlayerPlugin)
            .init_resource::<LocalInput>()
            .init_resource::<Inventory>();
        finish_avian(&mut app);
        app
    }

    /// Le jetpack pousse vers le haut tant qu'Espace est maintenu en l'air.
    ///
    /// Il consomme du fuel et la vitesse verticale finit **plafonnée** à
    /// `JETPACK_MAX_SPEED` : sans plafond, l'accélération s'accumulerait jusqu'à
    /// des vitesses extrêmes.
    #[test]
    fn jetpack_thrusts_upwards_then_holds_at_the_cap() {
        let mut app = jetpack_app();
        app.world_mut().resource_mut::<LocalInput>().0.jump = true;

        let player = app
            .world_mut()
            .spawn((
                Player::new(),
                RigidBody::Dynamic,
                Collider::capsule(PLAYER_RADIUS, PLAYER_HEIGHT),
                // Loin de tout terrain : `is_grounded` est faux, le jetpack est
                // donc seul à agir (le saut au sol, lui, ne fait rien en l'air).
                Position(Vec2::new(0., 2000.)),
                Rotation::default(),
                LinearVelocity::ZERO,
            ))
            .id();

        for _ in 0..60 {
            fixed_step(&mut app);
        }

        let velocity = app.world().get::<LinearVelocity>(player).unwrap().0;
        assert!(velocity.y > 0., "le jetpack doit pousser vers le haut : {velocity:?}");
        assert!(
            velocity.y <= JETPACK_MAX_SPEED + 1e-3,
            "le plafond vertical est dépassé : {velocity:?}"
        );

        let player = app.world().get::<Player>(player).unwrap();
        assert!(
            player.fuel < JETPACK_FUEL_CAPACITY,
            "le jetpack doit consommer du fuel : {}",
            player.fuel
        );
        assert!(player.fuel > 0., "il devait rester du fuel après 1 s : {}", player.fuel);
    }

    /// Le jetpack **écarte** un rocher qu'il touche : c'est ce qui permet de se
    /// frayer un chemin dans la ceinture.
    #[test]
    fn jetpack_pushes_a_touched_rock_away() {
        let mut app = jetpack_app();
        app.world_mut().resource_mut::<LocalInput>().0.jump = true;

        let player_position = Vec2::new(0., 2000.);
        app.world_mut().spawn((
            Player::new(),
            RigidBody::Dynamic,
            Collider::capsule(PLAYER_RADIUS, PLAYER_HEIGHT),
            Position(player_position),
            Rotation::default(),
            LinearVelocity::ZERO,
        ));

        // Rocher juste au-dessus, dans la portée de poussée, **sans** `RigidBody` :
        // on teste le système de poussée seul, pas le solveur de contact (sa
        // `Position` reste donc fixe).
        let rock = app
            .world_mut()
            .spawn((
                Asteroid::for_test(),
                Position(player_position + Vec2::new(0., 25.)),
                LinearVelocity::ZERO,
            ))
            .id();

        for _ in 0..6 {
            fixed_step(&mut app);
        }

        let velocity = app.world().get::<LinearVelocity>(rock).unwrap().0;
        assert!(
            velocity.y > 200.,
            "le jetpack n'écarte pas le rocher : {velocity:?}"
        );
    }

    /// Posé sur un **rocher**, le jetpack reste allumé ; posé sur le sol
    /// (planète, vaisseau, plateforme), il s'éteint et le saut au sol prend le
    /// relais.
    ///
    /// Sans cette distinction, un joueur qui monte dans la ceinture resterait
    /// bloqué sur le premier rocher venu, sans poussée pour en sortir.
    #[test]
    fn jetpack_stays_on_only_when_grounded_on_a_rock() {
        use crate::game::asteroid::ASTEROID_RADIUS;

        let mut app = jetpack_app();
        app.world_mut().resource_mut::<LocalInput>().0.jump = true;

        // Rocher sous le joueur, dans les `20 u` de détection du sol.
        app.world_mut().spawn((
            Asteroid::for_test(),
            RigidBody::Static,
            Collider::circle(ASTEROID_RADIUS),
            CollisionLayers::from_bits(TERRAIN_COLLISION_GROUP, PLAYER_COLLISION_GROUP),
            Position(Vec2::ZERO),
        ));
        let on_rock = app
            .world_mut()
            .spawn((
                Player::new(),
                RigidBody::Dynamic,
                Collider::capsule(PLAYER_RADIUS, PLAYER_HEIGHT),
                Position(Vec2::new(0., ASTEROID_RADIUS + 40.)),
                Rotation::default(),
                LinearVelocity::ZERO,
            ))
            .id();

        // Sol **sans** `Asteroid` : plateforme statique, loin, sur laquelle le
        // jetpack doit s'éteindre.
        app.world_mut().spawn((
            RigidBody::Static,
            Collider::rectangle(400., 40.),
            CollisionLayers::from_bits(TERRAIN_COLLISION_GROUP, PLAYER_COLLISION_GROUP),
            Position(Vec2::new(0., -100_000.)),
        ));
        let on_platform = app
            .world_mut()
            .spawn((
                Player::new(),
                RigidBody::Dynamic,
                Collider::capsule(PLAYER_RADIUS, PLAYER_HEIGHT),
                Position(Vec2::new(0., -100_000. + 40.)),
                Rotation::default(),
                LinearVelocity::ZERO,
            ))
            .id();

        // Laisse les contacts se poser avant d'allumer la poussée.
        app.world_mut().resource_mut::<LocalInput>().0.jump = false;
        for _ in 0..5 {
            fixed_step(&mut app);
        }
        app.world_mut().resource_mut::<LocalInput>().0.jump = true;
        fixed_step(&mut app);

        let rock_state = app.world().get::<Player>(on_rock).unwrap();
        assert!(rock_state.is_grounded, "le rocher doit être un sol");
        assert!(
            rock_state.is_thrusting,
            "posé sur un rocher, le jetpack ne doit pas s'éteindre"
        );

        let platform_state = app.world().get::<Player>(on_platform).unwrap();
        assert!(platform_state.is_grounded, "la plateforme doit être un sol");
        assert!(
            !platform_state.is_thrusting,
            "sur un sol nu, le jetpack doit rester éteint"
        );
    }

    /// Réservoir vide : plus de poussée, et plus de double saut non plus.
    ///
    /// En l'air, un appui sur Espace sans fuel ne doit produire **aucun** delta
    /// de vitesse — c'est ce qui distingue le jetpack de l'ancien double saut.
    #[test]
    fn jetpack_and_air_jump_do_nothing_without_fuel() {
        let mut app = jetpack_app();
        app.world_mut().resource_mut::<LocalInput>().0.jump = true;

        let mut player_state = Player::new();
        player_state.fuel = 0.;
        let player = app
            .world_mut()
            .spawn((
                player_state,
                RigidBody::Dynamic,
                Collider::capsule(PLAYER_RADIUS, PLAYER_HEIGHT),
                Position(Vec2::new(0., 2000.)),
                Rotation::default(),
                LinearVelocity::ZERO,
            ))
            .id();

        for _ in 0..30 {
            fixed_step(&mut app);
        }

        let velocity = app.world().get::<LinearVelocity>(player).unwrap().0;
        assert!(
            velocity.y.abs() < 1.,
            "sans fuel, un appui en l'air ne doit rien faire : {velocity:?}"
        );
        assert!(!app.world().get::<Player>(player).unwrap().is_thrusting);
    }

    /// Le fuel se recharge tant que le joueur est posé sur un solide du terrain
    /// (planète **ou** astéroïde : les deux portent `TERRAIN_COLLISION_GROUP`).
    #[test]
    fn fuel_recharges_while_grounded() {
        let mut app = jetpack_app();

        app.world_mut().spawn((
            RigidBody::Static,
            Collider::rectangle(4000., 40.),
            CollisionLayers::from_bits(TERRAIN_COLLISION_GROUP, PLAYER_COLLISION_GROUP),
            Position::default(),
        ));

        let mut player_state = Player::new();
        player_state.fuel = 0.;
        let player = app
            .world_mut()
            .spawn((
                player_state,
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

        let fuel = app.world().get::<Player>(player).unwrap().fuel;
        assert!(fuel > 0., "le fuel doit remonter au sol : {fuel}");
        assert!(fuel <= JETPACK_FUEL_CAPACITY);
    }

    /// L'amélioration de fuel relève la **capacité** du réservoir : posé sur un
    /// sol, le joueur recharge au-delà de la capacité de base.
    #[test]
    fn fuel_upgrade_raises_the_tank_capacity() {
        use crate::game::upgrade::{Inventory, SkillNode};

        let mut app = jetpack_app();
        {
            let mut inventory = app.world_mut().resource_mut::<Inventory>();
            inventory.add_minerals(1);
            assert!(inventory.buy(SkillNode::JetpackFuel));
        }

        app.world_mut().spawn((
            RigidBody::Static,
            Collider::rectangle(4000., 40.),
            CollisionLayers::from_bits(TERRAIN_COLLISION_GROUP, PLAYER_COLLISION_GROUP),
            Position::default(),
        ));

        let mut player_state = Player::new();
        player_state.fuel = JETPACK_FUEL_CAPACITY;
        let player = app
            .world_mut()
            .spawn((
                player_state,
                RigidBody::Dynamic,
                Collider::circle(PLAYER_RADIUS),
                Position(Vec2::new(0., 40.)),
                Rotation::default(),
                LinearVelocity::ZERO,
            ))
            .id();

        // 1 s de recharge (50 u) suffit à dépasser la base et à buter sur la
        // capacité améliorée (100 + 25).
        for _ in 0..60 {
            fixed_step(&mut app);
        }

        let fuel = app.world().get::<Player>(player).unwrap().fuel;
        let capacity = JETPACK_FUEL_CAPACITY + crate::game::upgrade::JETPACK_FUEL_PER_LEVEL;
        assert!(
            fuel > JETPACK_FUEL_CAPACITY,
            "le réservoir n'a pas dépassé la capacité de base : {fuel}"
        );
        assert!(
            fuel <= capacity + 1e-3,
            "le réservoir a dépassé la capacité améliorée ({capacity}) : {fuel}"
        );
    }

    /// Le saut au sol reste une impulsion : le jetpack ne l'a pas mangé.
    #[test]
    fn ground_jump_still_launches_the_player() {
        let mut app = jetpack_app();

        app.world_mut().spawn((
            RigidBody::Static,
            Collider::rectangle(4000., 40.),
            CollisionLayers::from_bits(TERRAIN_COLLISION_GROUP, PLAYER_COLLISION_GROUP),
            Position::default(),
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

        // Laisse le pipeline des requêtes spatiales voir le sol.
        for _ in 0..5 {
            fixed_step(&mut app);
        }

        app.world_mut().resource_mut::<LocalInput>().0.jump = true;
        for _ in 0..2 {
            fixed_step(&mut app);
        }

        let velocity = app.world().get::<LinearVelocity>(player).unwrap().0;
        assert!(
            velocity.y > 0.,
            "le saut au sol doit encore propulser vers le haut : {velocity:?}"
        );
    }

    /// Les deux PNG de l'avatar existent et ont les dimensions attendues.
    ///
    /// Un agent ne valide pas un rendu, mais il peut prouver qu'un lien d'asset
    /// n'est pas rompu : c'est exactement ce que `AGENTS.md` demande (lire les
    /// chemins, pas lancer le jeu). Les dimensions sont lues dans l'en-tête PNG
    /// (`IHDR`), sans dépendance : largeur/hauteur en big-endian aux offsets
    /// `16..24` du fichier.
    #[test]
    fn player_sprites_are_present() {
        fn png_size(path: &str) -> (u32, u32) {
            let bytes = std::fs::read(path).unwrap_or_else(|err| {
                panic!("{path} doit exister dans le dépôt : {err}")
            });
            assert_eq!(
                &bytes[..8],
                b"\x89PNG\r\n\x1a\n",
                "{path} doit être un PNG"
            );
            let read = |at: usize| {
                u32::from_be_bytes([
                    bytes[at],
                    bytes[at + 1],
                    bytes[at + 2],
                    bytes[at + 3],
                ])
            };
            (read(16), read(20))
        }

        let root = env!("CARGO_MANIFEST_DIR");
        let idle = format!("{root}/assets/{PLAYER_IDLE_ASSET}");
        let walk = format!("{root}/assets/{PLAYER_WALK_ASSET}");

        assert_eq!(
            png_size(&idle),
            (PLAYER_SPRITE_FRAME_PX as u32, PLAYER_SPRITE_FRAME_PX as u32),
            "l'idle est une frame unique 64x64"
        );
        assert_eq!(
            png_size(&walk),
            (
                PLAYER_SPRITE_FRAME_PX as u32 * PLAYER_WALK_FRAMES as u32,
                PLAYER_SPRITE_FRAME_PX as u32
            ),
            "la marche est une planche de 4 frames 64x64"
        );
    }

    /// L'échelle du sprite fait couvrir la capsule par le **contenu** dessiné.
    ///
    /// Le contenu de l'art est haut de `60 px` dans une frame de `64` : c'est
    /// cette fraction qui compte, pas la taille du fichier. Si quelqu'un change
    /// le collider sans le sprite, l'avatar flotte ou dépasse.
    #[test]
    fn the_sprite_content_fills_the_capsule() {
        let content_world = PLAYER_SPRITE_CONTENT_HEIGHT_PX * PLAYER_SPRITE_SCALE;
        assert!(
            (content_world - PLAYER_TOTAL_HEIGHT).abs() < 0.001,
            "le contenu du sprite ({content_world} u) doit couvrir la capsule \
             ({PLAYER_TOTAL_HEIGHT} u)"
        );
    }

    /// Un cycle de marche correspond à **une foulée** de `PLAYER_WALK_STRIDE`.
    ///
    /// La cadence est proportionnelle à la vitesse : parcourir la foulée doit
    /// ramener la phase au début (4 frames), une demi-foulée avancer de 2 frames,
    /// et doubler la vitesse doit doubler la phase. Le repli `rem_euclid` évite
    /// toute dérive `f32` sur un cycle long.
    #[test]
    fn walk_phase_advances_with_distance() {
        // Une foulée complète, en petits pas : la phase revient à 0.
        let steps = 100;
        let mut phase = 0.;
        for _ in 0..steps {
            phase = advance_walk_phase(phase, PLAYER_WALK_STRIDE, 1. / steps as f32);
        }
        assert!(
            phase < 0.01 || phase > PLAYER_WALK_FRAMES as f32 - 0.01,
            "une foulée ({PLAYER_WALK_STRIDE} u) doit boucler un cycle, phase = {phase}"
        );

        // Une demi-foulée = 2 frames sur 4, un quart = 1.
        let half = advance_walk_phase(0., PLAYER_WALK_STRIDE, 0.5);
        assert_eq!(walk_frame(half), 2, "demi-foulée = 2 frames, phase = {half}");
        let quarter = advance_walk_phase(0., PLAYER_WALK_STRIDE, 0.25);
        assert_eq!(walk_frame(quarter), 1, "quart de foulée = 1 frame, phase = {quarter}");

        // Proportionnalité : deux fois la vitesse, deux fois la phase (durée
        // courte, pour rester sous le repli d'un cycle).
        let slow = advance_walk_phase(0., 100., 0.1);
        let fast = advance_walk_phase(0., 200., 0.1);
        assert!(
            (fast - 2. * slow).abs() < 1e-4,
            "la cadence doit être proportionnelle à la vitesse : {slow} vs {fast}"
        );

        // Repli : la phase ne sort jamais de `0..PLAYER_WALK_FRAMES`.
        let mut phase = 0.;
        for _ in 0..10_000 {
            phase = advance_walk_phase(phase, GROUND_MAX_SPEED, FIXED_DT);
            assert!((0. ..PLAYER_WALK_FRAMES as f32).contains(&phase), "phase = {phase}");
        }
    }

    /// Au sol et en mouvement : planche de marche ; sinon : idle.
    ///
    /// C'est le contrat demandé (idle à l'arrêt **et** en l'air), vérifié sur
    /// le sprite réellement écrit par le système, pas sur une fonction interne.
    #[test]
    fn a_grounded_moving_player_uses_the_walk_sheet() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .init_resource::<Assets<TextureAtlasLayout>>()
            .add_systems(Update, animate_player_sprite);

        let (idle, walk) = {
            let mut images = app.world_mut().resource_mut::<Assets<Image>>();
            (images.add(Image::default()), images.add(Image::default()))
        };
        let walk_layout = app
            .world_mut()
            .resource_mut::<Assets<TextureAtlasLayout>>()
            .add(TextureAtlasLayout::from_grid(
                UVec2::splat(PLAYER_SPRITE_FRAME_PX as u32),
                PLAYER_WALK_FRAMES as u32,
                1,
                None,
                None,
            ));
        app.insert_resource(PlayerAvatar {
            idle: idle.clone(),
            walk: walk.clone(),
            walk_layout: walk_layout.clone(),
        });

        let mut player = Player::new();
        player.is_grounded = true;
        let player_entity = app
            .world_mut()
            .spawn((
                player,
                Rotation::default(),
                LinearVelocity(Vec2::new(GROUND_MAX_SPEED, 0.)),
            ))
            .id();
        let visual = app
            .world_mut()
            .spawn((
                Sprite {
                    image: idle.clone(),
                    custom_size: Some(PLAYER_SPRITE_SIZE),
                    ..default()
                },
                PlayerVisual {
                    player_entity,
                    // Milieu du cycle : la frame attendue est sans ambiguïté.
                    walk_phase: 2.5,
                    is_walking: false,
                },
            ))
            .id();

        app.update();

        let sprite = app.world().get::<Sprite>(visual).unwrap();
        assert_eq!(sprite.image, walk, "en marche, c'est la planche");
        assert_eq!(
            sprite.texture_atlas.as_ref().map(|atlas| atlas.layout.clone()),
            Some(walk_layout),
            "la planche doit être lue via son atlas"
        );
        assert_eq!(
            sprite.texture_atlas.as_ref().map(|atlas| atlas.index),
            Some(walk_frame(
                app.world().get::<PlayerVisual>(visual).unwrap().walk_phase
            )),
            "l'index d'atlas doit suivre la phase"
        );
        assert_eq!(
            sprite.custom_size,
            Some(PLAYER_SPRITE_SIZE),
            "la taille monde du sprite ne doit pas dépendre de l'image"
        );

        // En l'air : idle, même à pleine vitesse horizontale (jetpack).
        app.world_mut().get_mut::<Player>(player_entity).unwrap().is_grounded = false;
        app.update();
        let sprite = app.world().get::<Sprite>(visual).unwrap();
        assert_eq!(sprite.image, idle, "en l'air, c'est l'idle");
        assert!(sprite.texture_atlas.is_none(), "l'idle n'a pas d'atlas");
        assert_eq!(
            app.world().get::<PlayerVisual>(visual).unwrap().walk_phase,
            0.,
            "la phase est remise à zéro hors marche"
        );
    }
}
