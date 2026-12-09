//! Visuels (Mesh2D) et avatar du joueur.
//!
//! Presque tout est procédural : chaque entité visible reçoit un [`Mesh2d`] et un
//! [`MeshMaterial2d<ColorMaterial>`] construits en mémoire. Ce module centralise
//! les meshes partagés et les matériaux réutilisés, pour ne pas en allouer un
//! par entité. Deux exceptions : le sol de la planète, un [`PlanetMaterial`]
//! (fragment `assets/shaders/planet.wesl`, voir `game::planet`), et le **joueur**,
//! un `Sprite` (deux PNG de `assets/textures`, voir `game::player`).

use bevy::{platform::collections::HashMap, prelude::*};

use strum::IntoEnumIterator;

use crate::{
    game::{
        asteroid::{ASTEROID_RADIUS, GOLD_ASTEROID_RADIUS},
        planet::{PlanetMaterial, PlanetParams},
        projectile::PROJECTILE_RADIUS,
    },
    profile::PlayerColor,
};

/// Rayon du disque d'une planète au facteur `1.`.
///
/// Doit rester égal à la constante du collider : `game::on_spawn_planet` crée
/// `Collider::circle(PLANET_BASE_RADIUS)` et ce mesh tel quel, puis applique
/// `planet_radius` en échelle sur les deux. Avian reporte ce `Transform.scale`
/// sur le collider (`ColliderTransform.scale`), donc visuel et collider
/// coïncident quel que soit le facteur d'échelle.
pub const PLANET_BASE_RADIUS: f32 = 512.;

/// Teinte du projectile du lance-grenades : rouge, pour le distinguer du décor.
///
/// Le laser est **déjà** rouge (`LASER_COLOR`) : les deux projectiles partagent
/// la teinte, mais le faisceau est un rectangle fin et la grenade un disque, donc
/// ils restent distinguables à la forme et au mouvement (compromis assumé).
pub const PROJECTILE_COLOR: Color = Color::srgb(0.95, 0.10, 0.10);

/// Teinte des astéroïdes en orbite (`game::asteroid`).
pub const ASTEROID_COLOR: Color = Color::srgb(0.55, 0.50, 0.45);

/// Teinte du rocher **doré** (`game::asteroid::AsteroidKind::Gold`) : un gris
/// doré, plus chaud et plus clair que la ceinture normale.
///
/// Valeur de départ, à confirmer à l'œil (le rendu n'est pas validé par un
/// agent) — voir le plan `docs/plan-asteroide-dore.md`.
pub const GOLD_ASTEROID_COLOR: Color = Color::srgb(0.72, 0.62, 0.32);

/// Teinte du faisceau laser (`game::weapon::laser`).
pub const LASER_COLOR: Color = Color::srgb(0.95, 0.25, 0.25);

/// Nombre de côtés du polygone régulier qui dessine un astéroïde.
///
/// Le polygone est construit avec `ASTEROID_RADIUS` comme **circumradius**, donc
/// ses sommets touchent le cercle du collider mais ses arêtes passent à
/// l'intérieur (apothème `≈ 0.90 × rayon`) : visuellement, entre deux sommets, le
/// contact se fait ~10 % à l'intérieur du dessin. Détail de rendu à trancher à
/// l'œil (côtés plus nombreux = écart plus faible).
const ASTEROID_SIDES: u32 = 7;

/// Nombre de sommets du maillage du disque de la planète.
///
/// `Circle` n'a pas de sommets : `CircleMeshBuilder` le tesselle, à `32` par
/// défaut. À `32`, un rayon de `PLANET_BASE_RADIUS` (×`PLANET_SCALE`) laisse
/// des coins visibles à l'écran ; `256` rend l'écart au cercle sous le pixel du
/// canvas (`≈ 0,1 px`). Voir `docs/plan-planete-ronde.md`.
const PLANET_SIDES: u32 = 256;

/// Meshes et matériaux partagés par les visuels procéduraux.
#[derive(Debug, Resource)]
pub struct Visuals {
    /// Matériau du joueur, indexé par `PlayerColor`. Il ne sert plus au corps
    /// (un sprite, voir `game::player`) mais au **point du joueur sur les
    /// radars** (`game::map::on_spawn_player_map_dot`).
    pub player_materials: HashMap<PlayerColor, Handle<ColorMaterial>>,
    pub planet_mesh: Handle<Mesh>,
    /// Matériau du sol de la planète (fragment `game::planet`, partagé par le
    /// sol du monde et le disque de la carte plein écran).
    pub planet_material: Handle<PlanetMaterial>,
    pub projectile_mesh: Handle<Mesh>,
    pub projectile_material: Handle<ColorMaterial>,
    pub asteroid_mesh: Handle<Mesh>,
    pub asteroid_material: Handle<ColorMaterial>,
    /// Mesh et matériau du rocher **doré**, par type (voir
    /// `game::asteroid::AsteroidKind`). Le rayon diffère, donc le mesh aussi.
    pub gold_asteroid_mesh: Handle<Mesh>,
    pub gold_asteroid_material: Handle<ColorMaterial>,
    /// Rectangle unitaire (`1 × 1`) du faisceau laser : le système de tir le met
    /// à l'échelle en `(longueur, épaisseur)` et le tourne le long de la visée
    /// (voir `game::weapon::laser`).
    pub laser_mesh: Handle<Mesh>,
    pub laser_material: Handle<ColorMaterial>,
    /// Disque unitaire (rayon `1.`) utilisé par les points de la carte : leur
    /// taille à l'écran est réglée par le `Transform.scale` (voir
    /// `game::map::sync_map_dots`).
    pub map_dot_mesh: Handle<Mesh>,
    /// Triangle de la flamme du jetpack, pointe vers le bas local. Taille et
    /// alpha sont réécrits d'après le fuel (voir `game::player`).
    pub jetpack_flame_mesh: Handle<Mesh>,
}

impl FromWorld for Visuals {
    fn from_world(world: &mut World) -> Self {
        let (
            planet_mesh,
            projectile_mesh,
            asteroid_mesh,
            gold_asteroid_mesh,
            laser_mesh,
            map_dot_mesh,
            jetpack_flame_mesh,
        ) = {
            let mut meshes = world.resource_mut::<Assets<Mesh>>();
            (
                meshes.add(
                    Circle::new(PLANET_BASE_RADIUS)
                        .mesh()
                        .resolution(PLANET_SIDES)
                        .build(),
                ),
                meshes.add(Circle::new(PROJECTILE_RADIUS)),
                meshes.add(RegularPolygon::new(ASTEROID_RADIUS, ASTEROID_SIDES)),
                meshes.add(RegularPolygon::new(GOLD_ASTEROID_RADIUS, ASTEROID_SIDES)),
                meshes.add(Rectangle::new(1., 1.)),
                meshes.add(Circle::new(1.)),
                // Triangle pointe en bas (local -Y), base en haut : la flamme
                // sort de la tuyère opposée à la poussée.
                meshes.add(Triangle2d::new(
                    Vec2::new(-12., 0.),
                    Vec2::new(12., 0.),
                    Vec2::new(0., -50.),
                )),
            )
        };

        let (
            player_materials,
            projectile_material,
            asteroid_material,
            gold_asteroid_material,
            laser_material,
        ) = {
            let mut materials = world.resource_mut::<Assets<ColorMaterial>>();
            let mut player_materials = HashMap::new();
            for color in PlayerColor::iter() {
                player_materials
                    .insert(color, materials.add(ColorMaterial::from(color.to_color())));
            }
            (
                player_materials,
                materials.add(ColorMaterial::from(PROJECTILE_COLOR)),
                materials.add(ColorMaterial::from(ASTEROID_COLOR)),
                materials.add(ColorMaterial::from(GOLD_ASTEROID_COLOR)),
                materials.add(ColorMaterial::from(LASER_COLOR)),
            )
        };

        // Sol : le fragment procédural de `game::planet`, pas une texture.
        let planet_material = world
            .resource_mut::<Assets<PlanetMaterial>>()
            .add(PlanetMaterial {
                params: PlanetParams::default(),
            });

        Self {
            player_materials,
            planet_mesh,
            planet_material,
            projectile_mesh,
            projectile_material,
            asteroid_mesh,
            asteroid_material,
            gold_asteroid_mesh,
            gold_asteroid_material,
            laser_mesh,
            laser_material,
            map_dot_mesh,
            jetpack_flame_mesh,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Le sol est bien le matériau procédural, réglé sur le gris neutre : c'est
    /// le handle que le monde et la carte partagent.
    #[test]
    fn planet_material_is_the_gray_procedural_one() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(Assets::<Mesh>::default())
            .insert_resource(Assets::<ColorMaterial>::default())
            .insert_resource(Assets::<PlanetMaterial>::default())
            .init_resource::<Visuals>();

        let visuals = app.world().resource::<Visuals>();
        let materials = app.world().resource::<Assets<PlanetMaterial>>();
        let material = materials
            .get(&visuals.planet_material)
            .expect("le handle de matériau doit exister");
        assert_eq!(material.params.color, crate::game::planet::PLANET_GRAY.to_linear());
        assert_eq!(material.params, PlanetParams::default());
    }
}
