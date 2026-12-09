// Sol de la planète : gris neutre + cratères ombrés à direction fixe.
//
// Le shader lit la position **monde** du fragment (`VertexOutput.world_position`),
// pas les UV : les cratères vivent donc dans une grille d'unités monde, sans
// raccord à gérer. Au plus un cratère par cellule, et **une cellule sur deux**
// environ en est dépourvue : c'est ce qui les espace. L'ombrage est la projection
// de la direction centre -> pixel sur `light_dir`, ce qui donne le liseré éclairé
// d'un côté et le bord sombre de l'autre.
//
// Deux invariants, pour qu'aucun cratère ne soit jamais **tronqué** :
// - le disque reste **entièrement dans sa cellule** (le décalage du centre est
//   borné par `0.5 - rayon`), donc deux cratères ne se chevauchent jamais ;
// - on teste l'**appartenance au disque** (`d < r`), pas le centre le plus proche
//   — sinon un petit cratère voisin volait la priorité à un grand et n'en
//   peignait qu'un fragment de disque (un demi ou un quart de cercle).
//
// Voir `docs/plan-texture-planete-shader.md`.

import bevy_sprite_render::mesh2d::vertex_output::VertexOutput;
import bevy_sprite_render::mesh2d::view_bindings::view;

@if(TONEMAP_IN_SHADER)
import bevy_core_pipeline::tonemapping;
@if(SRGB_OUTPUT)
import bevy_render::color_operations::linear_to_srgb;

// Doit matcher `PlanetParams` de `src/game/planet.rs` (mêmes champs, même ordre).
struct PlanetParams {
    color: vec4<f32>,
    light_dir: vec2<f32>,
    feature_scale: f32,
    crater_depth: f32,
    crater_fill: f32,
};

@group(2) @binding(0) var<uniform> material: PlanetParams;

// Hash entier : même cellule -> même cratère, à chaque frame et à chaque image.
fn hash2(c: vec2<i32>) -> u32 {
    var h = u32(c.x) * 374761393u + u32(c.y) * 668265263u;
    h = (h ^ (h >> 13u)) * 1274126177u;
    return h ^ (h >> 16u);
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let p = in.world_position.xy / material.feature_scale;
    let cell = floor(p);

    // On regarde les 9 cellules voisines : un cratère de rayon maximal ne peut
    // pas déborder de plus d'une cellule, et ce balayage reste suffisant même
    // pour un pixel posé sur une frontière.
    var hit = false;
    var best = 1e9;
    var delta = vec2<f32>(0.0);
    var radius = 0.0;
    for (var y = -1; y <= 1; y = y + 1) {
        for (var x = -1; x <= 1; x = x + 1) {
            let ci = cell + vec2<f32>(f32(x), f32(y));
            let h = hash2(vec2<i32>(ci));
            // `crater_fill` : part des cellules qui portent un cratère. Le reste
            // est vide, ce qui écarte les cratères les uns des autres.
            let roll = f32(h & 255u) / 255.0;
            let r = select(
                0.0,
                0.20 + 0.10 * f32((h >> 8u) & 255u) / 255.0,
                roll < material.crater_fill,
            );
            if (r == 0.0) {
                continue;
            }
            // Le décalage maximal vaut `0.5 - r` : le disque tient donc dans sa
            // cellule et ne peut pas être chevauché, ni rogné, par un voisin.
            let spread = 0.5 - r;
            let j = vec2<f32>(
                f32((h >> 16u) & 255u) / 255.0 - 0.5,
                f32((h >> 24u) & 255u) / 255.0 - 0.5,
            );
            let v = p - (ci + 0.5 + j * 2.0 * spread);
            let d = length(v);
            // Appartenance au disque, et non distance au centre : on ne retient
            // que les cratères qui couvrent réellement le pixel.
            if (d < r && d < best) {
                hit = true;
                best = d;
                delta = v;
                radius = r;
            }
        }
    }

    var col = material.color.rgb;
    if (hit) {
        let t = best / radius;                              // 0 centre, 1 bord
        // `max` : au centre exact, `delta` est nul et `normalize(0)` est NaN.
        let s = dot(delta / max(best, 1e-4), material.light_dir);
        let rim = smoothstep(0.55, 1.0, t);
        let shade = 0.72 + rim * material.crater_depth * s;
        col = col * clamp(shade, 0.0, 1.6);
    }

    var out = vec4<f32>(col, 1.0);
    @if(TONEMAP_IN_SHADER)
    out = tonemapping::tone_mapping(out, view.color_grading);
    @if(SRGB_OUTPUT)
    out = vec4(linear_to_srgb(out.rgb), out.a);
    return out;
}
