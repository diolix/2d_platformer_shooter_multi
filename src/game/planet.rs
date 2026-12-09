//! Le sol de la planète : un `Material2d` procédural.
//!
//! Le fragment vit dans `assets/shaders/planet.wesl` : il peint un gris neutre
//! et y creuse des cratères ombrés à direction fixe, à partir de la position
//! **monde** du pixel (pas des UV). Un seul uniform pilote tout ; le matériau est
//! **partagé** entre le sol du monde et le disque de la carte plein écran.
//!
//! Voir `docs/plan-texture-planete-shader.md`.

use bevy::{
    prelude::*,
    render::render_resource::{AsBindGroup, ShaderType},
    shader::ShaderRef,
    sprite_render::{Material2d, Material2dPlugin},
};

/// Teinte du sol : gris neutre, proche du `#5C5D6B` fourni par le propriétaire.
///
/// Elle **remplace** le `PLANET_COLOR` bleuté d'avant. Valeur de départ, à
/// confirmer à l'œil.
pub const PLANET_GRAY: Color = Color::srgb(0.36, 0.36, 0.42);

/// Chemin disque du fragment, pour tester la présence du fichier.
#[cfg(test)]
const PLANET_SHADER_FILE: &str = "assets/shaders/planet.wesl";

/// Chemin d'asset (relatif à `assets/`, ce que `AssetServer` attend).
const PLANET_SHADER_ASSET: &str = "shaders/planet.wesl";

/// Paramètres du sol, partagés avec `planet.wesl`.
///
/// Doit matcher le struct `PlanetParams` du fragment : mêmes champs, même ordre.
/// Toutes les valeurs de réglage vivent dans [`Default`], donc aucune retouche du
/// shader n'est nécessaire pour ajuster le rendu.
#[derive(ShaderType, Debug, Clone, Copy, PartialEq)]
pub struct PlanetParams {
    /// Couleur de base, en espace linéaire (le shader multiplie par l'ombrage).
    pub color: LinearRgba,
    /// Direction de la lumière, normalisée, dans le plan du monde.
    pub light_dir: Vec2,
    /// Côté d'une cellule de cratère, en unités monde.
    pub feature_scale: f32,
    /// Force du liseré clair / bord sombre du cratère.
    pub crater_depth: f32,
    /// Part des cellules qui portent un cratère (`0..=1`).
    ///
    /// C'est le réglage de **densité** : les cellules restantes sont vides, ce
    /// qui écarte les cratères. Les cratères eux-mêmes ne se chevauchent jamais
    /// (chacun tient dans sa cellule), donc aucun n'est tronqué.
    pub crater_fill: f32,
}

impl Default for PlanetParams {
    fn default() -> Self {
        Self {
            color: PLANET_GRAY.to_linear(),
            // Haut-gauche : `(-0.6, 0.8)` est déjà unitaire.
            light_dir: Vec2::new(-0.6, 0.8),
            // `128 u` ≈ `64 px` de canvas.
            feature_scale: 128.,
            crater_depth: 0.35,
            // Un peu moins de deux cellules sur trois : le reste est vide,
            // donc les cratères respirent au lieu de se toucher.
            crater_fill: 0.6,
        }
    }
}

/// Matériau du sol de la planète.
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct PlanetMaterial {
    #[uniform(0)]
    pub params: PlanetParams,
}

impl Material2d for PlanetMaterial {
    fn fragment_shader() -> ShaderRef {
        PLANET_SHADER_ASSET.into()
    }
}

/// Enregistre le matériau de sol (et donc le chargement du fragment).
pub struct PlanetPlugin;

impl Plugin for PlanetPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(Material2dPlugin::<PlanetMaterial>::default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Le fragment est bien un fichier du dépôt : c'est lui que `AssetServer`
    /// chargera, pas une ressource virtuelle.
    #[test]
    fn planet_shader_asset_is_present() {
        assert!(
            std::path::Path::new(PLANET_SHADER_FILE).is_file(),
            "{PLANET_SHADER_FILE} manque : le sol n'aurait plus de fragment"
        );
    }

    /// Le gris est **neutre** : rouge et vert égaux (le bleu peut tirer un peu).
    #[test]
    fn planet_gray_is_neutral() {
        let srgba = PLANET_GRAY.to_srgba();
        assert_eq!(srgba.red, srgba.green);
        assert!(srgba.blue > srgba.red);
    }

    /// Les réglages par défaut sont exploitables : direction unitaire, cellule
    /// non nulle, ombrage dans `[0, 1]`.
    #[test]
    fn planet_params_default_is_sane() {
        let params = PlanetParams::default();
        assert!((params.light_dir.length() - 1.).abs() < 1e-4);
        assert!(params.feature_scale > 0.);
        assert!(params.crater_depth > 0. && params.crater_depth <= 1.);
        assert!(params.crater_fill > 0. && params.crater_fill <= 1.);
    }
}
