//! Visuels procéduraux (Mesh2D).
//!
//! Plus aucun fichier d'asset : chaque entité visible reçoit un [`Mesh2d`] et un
//! [`MeshMaterial2d<ColorMaterial>`] construits en mémoire. Ce module centralise
//! les meshes partagés et les matériaux réutilisés, pour ne pas en allouer un
//! par entité.

use bevy::{platform::collections::HashMap, prelude::*};
use strum::IntoEnumIterator;

use crate::{
    game::{player::{PLAYER_HEIGHT, PLAYER_RADIUS}, projectile::grenade::PROJECTILE_RADIUS},
    profile::PlayerColor,
};

/// Rayon du disque d'une planète au facteur `1.`.
///
/// Doit rester égal à la constante du collider : `game::on_spawn_planet` crée
/// `Collider::circle(PLANET_BASE_RADIUS * planet_radius)` et applique le même
/// `planet_radius` en échelle sur ce mesh, si bien que le visuel et le collider
/// coïncident exactement.
pub const PLANET_BASE_RADIUS: f32 = 512.;

/// Rayon visuel d'un pickup d'arme.
///
/// Purement visuel : le collider du pickup reste `Collider::circle(1.)`. Cet
/// écart (visuel large, capteur minuscule) est préexistant et n'est pas corrigé
/// ici, car le corriger changerait le gameplay.
const WEAPON_PICKUP_VISUAL_RADIUS: f32 = 32.;

/// Rayon visuel d'un laser.
///
/// Le collider fait `0.5` : on dessine volontairement plus gros pour que le tir
/// reste lisible à l'écran. Ce n'est pas un bug.
const LASER_VISUAL_RADIUS: f32 = 2.;

/// Largeur et hauteur du rectangle représentant une arme tenue.
const GUN_VISUAL_SIZE: Vec2 = Vec2::new(40., 16.);

/// Teinte d'un projectile de lance-grenades.
pub const PROJECTILE_COLOR: Color = Color::srgb(0.15, 0.15, 0.18);

/// Teinte d'un projectile de laser.
pub const LASER_COLOR: Color = Color::srgb(0.30, 1.00, 0.45);

/// Teinte du visuel de l'arme « laser gun ».
pub const LASER_GUN_COLOR: Color = Color::srgb(0.25, 0.70, 0.55);

/// Teinte du visuel de l'arme « grenade launcher ».
pub const GRENADE_LAUNCHER_COLOR: Color = Color::srgb(0.75, 0.55, 0.20);

/// Teinte d'un pickup disponible.
const WEAPON_PICKUP_AVAILABLE_COLOR: Color = Color::srgb(0.20, 0.70, 0.90);

/// Teinte d'un pickup en cours de rechargement.
const WEAPON_PICKUP_LOADING_COLOR: Color = Color::srgb(0.32, 0.32, 0.36);

/// Teintes des trois planètes du niveau, dans l'ordre de `setup_level`.
pub const PLANET_COLORS: [Color; 3] = [
    Color::srgb(0.35, 0.45, 0.65),
    Color::srgb(0.55, 0.40, 0.30),
    Color::srgb(0.30, 0.50, 0.45),
];

/// Meshes et matériaux partagés par les visuels procéduraux.
#[derive(Debug, Resource)]
pub struct Visuals {
    pub player_mesh: Handle<Mesh>,
    pub player_materials: HashMap<PlayerColor, Handle<ColorMaterial>>,
    pub planet_mesh: Handle<Mesh>,
    pub pickup_mesh: Handle<Mesh>,
    pub pickup_available: Handle<ColorMaterial>,
    pub pickup_loading: Handle<ColorMaterial>,
    pub projectile_mesh: Handle<Mesh>,
    pub projectile_material: Handle<ColorMaterial>,
    pub laser_mesh: Handle<Mesh>,
    pub laser_material: Handle<ColorMaterial>,
    pub gun_mesh: Handle<Mesh>,
}

impl FromWorld for Visuals {
    fn from_world(world: &mut World) -> Self {
        let (player_mesh, planet_mesh, pickup_mesh, projectile_mesh, laser_mesh, gun_mesh) = {
            let mut meshes = world.resource_mut::<Assets<Mesh>>();
            (
                meshes.add(Capsule2d::new(PLAYER_RADIUS, PLAYER_HEIGHT)),
                meshes.add(Circle::new(PLANET_BASE_RADIUS)),
                meshes.add(Circle::new(WEAPON_PICKUP_VISUAL_RADIUS)),
                meshes.add(Circle::new(PROJECTILE_RADIUS)),
                meshes.add(Circle::new(LASER_VISUAL_RADIUS)),
                meshes.add(Rectangle::from_size(GUN_VISUAL_SIZE)),
            )
        };

        let (player_materials, pickup_available, pickup_loading, projectile_material, laser_material) = {
            let mut materials = world.resource_mut::<Assets<ColorMaterial>>();
            let mut player_materials = HashMap::new();
            for color in PlayerColor::iter() {
                player_materials
                    .insert(color, materials.add(ColorMaterial::from(color.to_color())));
            }
            (
                player_materials,
                materials.add(ColorMaterial::from(WEAPON_PICKUP_AVAILABLE_COLOR)),
                materials.add(ColorMaterial::from(WEAPON_PICKUP_LOADING_COLOR)),
                materials.add(ColorMaterial::from(PROJECTILE_COLOR)),
                materials.add(ColorMaterial::from(LASER_COLOR)),
            )
        };

        Self {
            player_mesh,
            player_materials,
            planet_mesh,
            pickup_mesh,
            pickup_available,
            pickup_loading,
            projectile_mesh,
            projectile_material,
            laser_mesh,
            laser_material,
            gun_mesh,
        }
    }
}
