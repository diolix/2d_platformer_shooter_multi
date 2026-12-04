//! Visuels procéduraux (Mesh2D).
//!
//! Plus aucun fichier d'asset : chaque entité visible reçoit un [`Mesh2d`] et un
//! [`MeshMaterial2d<ColorMaterial>`] construits en mémoire. Ce module centralise
//! les meshes partagés et les matériaux réutilisés, pour ne pas en allouer un
//! par entité.

use bevy::{platform::collections::HashMap, prelude::*};
use strum::IntoEnumIterator;

use crate::{
    game::{
        asteroid::ASTEROID_RADIUS,
        player::{PLAYER_HEIGHT, PLAYER_RADIUS},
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

/// Largeur et hauteur du rectangle représentant une arme tenue.
const GUN_VISUAL_SIZE: Vec2 = Vec2::new(40., 16.);

/// Teinte du projectile du lance-grenades.
pub const PROJECTILE_COLOR: Color = Color::srgb(0.15, 0.15, 0.18);

/// Teinte du visuel de l'arme « grenade launcher ».
pub const GRENADE_LAUNCHER_COLOR: Color = Color::srgb(0.75, 0.55, 0.20);

/// Teinte des astéroïdes en orbite (`game::asteroid`).
pub const ASTEROID_COLOR: Color = Color::srgb(0.55, 0.50, 0.45);

/// Nombre de côtés du polygone régulier qui dessine un astéroïde.
///
/// Le polygone est construit avec `ASTEROID_RADIUS` comme **circumradius**, donc
/// ses sommets touchent le cercle du collider mais ses arêtes passent à
/// l'intérieur (apothème `≈ 0.90 × rayon`) : visuellement, entre deux sommets, le
/// contact se fait ~10 % à l'intérieur du dessin. Détail de rendu à trancher à
/// l'œil (côtés plus nombreux = écart plus faible).
const ASTEROID_SIDES: u32 = 7;

/// Teinte de la planète unique du niveau (`game::setup_level`).
pub const PLANET_COLOR: Color = Color::srgb(0.35, 0.45, 0.65);

/// Meshes et matériaux partagés par les visuels procéduraux.
#[derive(Debug, Resource)]
pub struct Visuals {
    pub player_mesh: Handle<Mesh>,
    pub player_materials: HashMap<PlayerColor, Handle<ColorMaterial>>,
    pub planet_mesh: Handle<Mesh>,
    pub projectile_mesh: Handle<Mesh>,
    pub projectile_material: Handle<ColorMaterial>,
    pub gun_mesh: Handle<Mesh>,
    pub asteroid_mesh: Handle<Mesh>,
    pub asteroid_material: Handle<ColorMaterial>,
}

impl FromWorld for Visuals {
    fn from_world(world: &mut World) -> Self {
        let (player_mesh, planet_mesh, projectile_mesh, gun_mesh, asteroid_mesh) = {
            let mut meshes = world.resource_mut::<Assets<Mesh>>();
            (
                meshes.add(Capsule2d::new(PLAYER_RADIUS, PLAYER_HEIGHT)),
                meshes.add(Circle::new(PLANET_BASE_RADIUS)),
                meshes.add(Circle::new(PROJECTILE_RADIUS)),
                meshes.add(Rectangle::from_size(GUN_VISUAL_SIZE)),
                meshes.add(RegularPolygon::new(ASTEROID_RADIUS, ASTEROID_SIDES)),
            )
        };

        let (player_materials, projectile_material, asteroid_material) = {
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
            )
        };

        Self {
            player_mesh,
            player_materials,
            planet_mesh,
            projectile_mesh,
            projectile_material,
            gun_mesh,
            asteroid_mesh,
            asteroid_material,
        }
    }
}
