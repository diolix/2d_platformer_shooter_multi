# Plan — sol de la planète : gris + cratères ombrés (shader)

> **Implémenté.** Réécrit après une tentative de **tuile image**
> (`assets/textures/moon.png`, `MirrorRepeat`) : le propriétaire a tranché pour
> un **shader**, simplifié. L'image et son code de chargement ont été retirés.
>
> Livré : `assets/shaders/planet.wesl` + `src/game/planet.rs` (matériau
> `PlanetMaterial`), `Visuals.planet_material` comme seul branchement partagé
> entre le sol et le disque de la carte. Réglages par défaut : gris
> `srgb(0.36,0.36,0.42)`, `feature_scale = 128 u`, `light_dir` haut-gauche
> `(-0.6, 0.8)`, `crater_depth = 0.35`, `crater_fill = 0.6`. `cargo c`
> 0 warning, `cargo t` `156 passed / 0 failed`. Le corps du shader (hors
> `import`/`@if`) a été validé par `naga` (parse + validation), et le placement
> des cratères par un contrôle numérique : **aucun recouvrement** sur un
> balayage de 401 × 401 cellules, couverture ~12 % du sol.
>
> La validation **visuelle** reste au propriétaire : ce document décrit la
> technique et ses points ouverts, il ne tranche pas un rendu. L'agent ne lance
> jamais le jeu (`AGENTS.md`).

## Demande

Le sol de la planète unique du jeu livré doit être **gris neutre** avec de
**simples cratères**. « Simples » = pas de mers, pas de bruit multi-échelles,
pas de phase ni de sphère : un aplat gris, des cratères, et rien d'autre.

## Arbitrages (interview)

| Question | Réponse |
|---|---|
| La tuile image | **Retirée.** Le shader la remplace ; `moon.png` et le code `MirrorRepeat` disparaissent. |
| Rendu des cratères | **Cratères ombrés à direction fixe** : liseré éclairé côté lumière, bord sombre côté opposé. |
| Teinte | **Gris neutre** ≈ `#5C5D6B` (`srgb(0.36,0.36,0.42)`), celui de l'image fournie. |
| Emplacement du shader | **`assets/shaders/planet.wesl`**, chargé par `AssetServer` (pas d'`embedded_asset!`). |

L'emplacement dans `assets/` est le choix documenté de Bevy : les exemples
officiels 0.20 font `ShaderRef` ← chemin d'asset (`examples/shader/animate_shader.rs`),
et `Material2dPlugin` fait `asset_server.load(path)` (`material.rs:1444`).

## Ce que le plan ne fait **pas**

- Pas de **mers / maria** : c'était l'option écartée.
- Pas de **relief 3D réel** ni de normales du mesh : l'ombrage vient d'un
  dégradé déduit du champ de cratères, pas d'une lumière de scène.
- Pas de **LOD**, pas d'octaves : une seule échelle de cratères.
- Pas de **hot reload** : `file_watcher` n'est pas dans les features de `bevy`,
  et le commentaire de `Cargo.toml` interdit d'y toucher (cache de build
  partagé entre les prototypes). Une retouche = relancer le jeu.
- Aucune modification au vaisseau, aux astéroïdes, à la minimap, à l'oxygène.
- La **minimap** ne dessine pas la planète (disque `MINIMAP_BACKGROUND`), donc
  rien à y faire.

## Contraintes projet respectées

- **Pixel-perfect** : le shader écrit dans l'image `640×360` (`src/canvas.rs`,
  `Bgra8UnormSrgb`) ; la carte `M` et l'UI restent en résolution native.
- **Assets** : `assets/` passe à **trois** fichiers — police, `nebula.png`,
  `planet.wesl` (la règle « deux fichiers d'asset » de `AGENTS.md` est amendée,
  comme elle l'avait été pour la tuile).
- **DoD** : `cargo c` (0 warning) / `cargo t` (tout vert).
- Le shader est **ASCII**, sans dépendance nouvelle.

## Technique (vérifiée à la source)

Tout est vérifié contre `bevy_shader` / `bevy_sprite_render` 0.20.1, pas de
mémoire :

- `Material2d::fragment_shader() -> ShaderRef`, et `ShaderRef::Path` est résolu
  par `asset_server.load(...)`. Un `&'static str` devient `ShaderRef::Path`
  (`shader.rs:379`).
- Un shader `.wesl` chargé depuis `assets/` reçoit
  `import_path = AssetPath("/shaders/planet")` et son module WESL est
  `Absolute(["shaders","planet"])` ; les `import` de **paquets** Bevy
  (`bevy_sprite_render::…`) restent résolus via `ShaderResolver`
  (`shader.rs:175-215`, `shader_cache.rs:456+`).
- Les shaders embarqués de Bevy sont enregistrés comme `Custom("bevy_sprite_render::mesh2d::…")`
  (`shader.rs:181`), donc l'import depuis notre fichier est bien
  `bevy_sprite_render::mesh2d::vertex_output::VertexOutput`.
- Le binding du matériau est `@group(2) @binding(0)` (`material.rs:144`).
- `VertexOutput` porte `@location(0) world_position: vec4<f32>` — c'est là qu'on
  lit le monde, en **unités monde** (pas d'UV, donc aucun raccord à gérer :
  c'est un des gains par rapport à la tuile image).
- Le vertex shader reste celui par défaut (`ShaderRef::Default`), qui écrit
  `world_position` sous `@if(VERTEX_POSITIONS)`.

## Le shader — `assets/shaders/planet.wesl`

Un cratère **au plus** par cellule d'une grille `feature_scale`, décalé par un
hash entier ; les **9 cellules voisines** sont balayées. Deux invariants
garantissent qu'aucun cratère n'est **tronqué** — c'est le défaut qui a fait
corriger une première version :

1. **Le disque tient dans sa cellule.** Le décalage du centre est borné par
   `0,5 - rayon`, donc deux cratères ne se chevauchent jamais (au pire tangents).
   Sans ça, deux disques qui se croisent se coupent selon une droite : un demi-
   ou un quart de cercle à l'écran.
2. **On teste l'appartenance au disque** (`d < r`), pas le centre le plus proche.
   La première version retenait le centre le plus proche parmi les 9 cellules :
   un petit cratère voisin volait la priorité à un grand, et le grand n'était
   peint que par morceaux.

`crater_fill` dit la **part des cellules qui portent un cratère** : les cellules
restantes sont vides, c'est le réglage d'espacement. L'ombrage est la projection
de la direction centre→pixel sur `light_dir`, ce qui donne le liseré clair et le
bord sombre.

Le code fait foi, il n'est pas recopié ici :

- `PlanetParams` — `color`, `light_dir`, `feature_scale`, `crater_depth`,
  `crater_fill`. Le Rust (`ShaderType`) et le WESL doivent lister **ces champs
  dans cet ordre**.
- `hash2(vec2<i32>) -> u32` — hash entier, pas de `sin()` : même entrée, même
  cratère, à chaque frame.
- `fragment(in: VertexOutput)` — lit `world_position`, balaie les 9 cellules,
  applique l'ombrage, puis le pied `tonemapping` / `linear_to_srgb`.

Points de vigilance du fragment :

- `normalize(delta)` quand `d == 0` donnerait `NaN` : on divise par
  `max(best, 1e-4)`.
- Le pied `tonemapping` / `linear_to_srgb` est **obligatoire** : sans lui le gris
  ne sort pas dans le bon espace (le défaut de Bevy le fait, voir
  `color_material.wesl`).
- `@if(...)` de WESL, pas `#ifdef`.
- `@group(2) @binding(0)` : le matériau 2D. Le fragment n'est pas bindless, donc
  c'est la seule disposition possible.

## Le matériau Rust — `src/game/planet.rs`

- `PLANET_GRAY` — le gris neutre, `srgb(0.36, 0.36, 0.42)`.
- `PlanetParams` — `#[derive(ShaderType)]`, avec un `Default` qui porte **toutes**
  les valeurs de réglage : on ajuste le rendu sans rouvrir le shader.
- `PlanetMaterial` — `#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]`, un
  seul champ `#[uniform(0)] params: PlanetParams`. Le struct WESL correspondant
  est donc `PlanetParams`, **pas** `PlanetMaterial` : Bevy écrit directement la
  valeur du champ quand `#[uniform]` n'en porte qu'un (`as_bind_group.rs`).
- `PlanetPlugin` — `Material2dPlugin::<PlanetMaterial>`, à monter **avant**
  `init_resource::<Visuals>()` (qui lit `Assets<PlanetMaterial>`).

`Material2d` / `Material2dPlugin` ne sont **pas** dans le prelude : ils
s'importent de `bevy::sprite_render`.

## Branchements

1. **`src/game/visuals.rs`**
   - `pub planet_material: Handle<PlanetMaterial>` (au lieu de `ColorMaterial`).
   - Supprimer le bloc `planet_texture` / `MirrorRepeat`, `PLANET_TILE_*`,
     `ImageAddressMode`, `ImageLoaderSettings`, `ImageSampler`,
     `ImageSamplerDescriptor`, `Affine2`.
   - Construire le matériau depuis `PlanetParams::default()` dans un
     `world.resource_mut::<Assets<PlanetMaterial>>()`.
   - `PLANET_COLOR` (bleuté) disparaît ; `PLANET_GRAY` vit dans `planet.rs`.
2. **`src/game/mod.rs`**
   - `mod planet;` + `use crate::game::planet::PlanetPlugin;`.
   - Ajouter `PlanetPlugin` **avant** `init_resource::<Visuals>()` (sinon
     `Assets<PlanetMaterial>` n'existe pas encore quand `Visuals` le lit).
   - `on_spawn_planet` garde `MeshMaterial2d(visuals.planet_material.clone())`.
3. **`src/game/map.rs`** : `spawn_map_planet` garde le **même** handle ; le test
   qui monte `Visuals` fait `.init_asset::<PlanetMaterial>()`.
4. **`src/game/asteroid.rs`, `src/game/mining_vfx.rs`** : leurs apps de test
   remplacent `.init_asset::<Image>()` par `.init_asset::<PlanetMaterial>()`
   (l'`Image` ne servait qu'à la tuile).
5. **Suppression** : `assets/textures/moon.png`.
6. **`AGENTS.md`** : « trois fichiers d'asset » = police, `nebula.png`,
   `planet.wesl` ; décrire la planète comme un sol gris à cratères ombrés.

## Étapes, chacune finit sur une vérification verte

1. **Le fragment** : écrire `assets/shaders/planet.wesl`.
   Vérif : `cargo c` (inchangé — WESL n'est pas compilé) et un test
   `planet_shader_asset_is_present` qui vérifie la présence du fichier.
2. **Le matériau** : `src/game/planet.rs` + tests `PlanetParams::default()`.
   Vérif : `cargo c` 0 warning, `cargo t` vert.
3. **Le branchement** : `visuals.rs`, `mod.rs`, `map.rs`, apps de test,
   suppression de `moon.png`. Vérif : `cargo c` 0 warning (+ `sandbox` +
   `bench`), `cargo t` vert.
4. **La doc** : `AGENTS.md` et ce fichier. Vérif : relecture, `cargo c`
   inchangé.

## Pièges concrets

- **WESL n'est pas vu par `cargo c`** : une faute d'`import`, un mauvais
  `@group`, un struct désaccordé ne se voient qu'au lancement. C'est le
  propriétaire qui le voit, pas l'agent — d'où l'étape 1 isolée et la
  commande `cargo run` notée dans le point ouvert ci-dessous.
- **Ordre des champs de l'uniform** : `PlanetParams` Rust et WESL doivent
  lister `color`, `light_dir`, `feature_scale`, `crater_depth`, `crater_fill`
  dans cet ordre,
  mêmes types. Un décalage donne un shader qui compile mais rend n'importe quoi.
- **`PlanetPlugin` avant `Visuals`** : sans ça, `Assets<PlanetMaterial>`
  n'existe pas et `Visuals::from_world` panique.
- **Tests headless** : remplacer `init_asset::<Image>()` par
  `init_asset::<PlanetMaterial>()`, sinon « Cannot allocate an Asset Handle of
  type … has not been initialized ».
- **Carte `M`** : elle partage le matériau, donc le sol de la carte montre aussi
  les cratères. À l'échelle du radar la cellule de `128 u` peut devenir petite
  et scintiller (voir point ouvert).

## Points ouverts (au propriétaire)

- **Valeurs de départ** : `PLANET_GRAY` `#5C5D6B`, `feature_scale = 128 u`
  (≈ 64 px de canvas), `light_dir` haut-gauche `(-0.6, 0.8)`,
  `crater_depth = 0.35`, `crater_fill = 0.6`. Le rayon d'un cratère est
  `0,20..0,30` cellule, soit `26..38 u` — la **borne haute à `0,5` est ce qui
  garantit qu'un cratère ne peut pas être coupé**, elle ne se règle pas dans le
  shader sans casser l'invariant. `crater_fill` (densité), `feature_scale`
  (échelle) et `crater_depth` (relief) se règlent dans `PlanetParams::default()`
  sans toucher au shader. `crater_fill` plus bas = cratères plus espacés.
- **Carte `M`** : garder le shader (cohérence, risque de scintillement) ou un
  **aplat gris** via un `ColorMaterial` distinct. Recommandation : garder le
  shader d'abord, basculer seulement si le scintillement se voit.
- **Coût** : 9 cellules évaluées par pixel, ~4 `hash2` chacune. Un profil est
  possible avec `cargo rr --features bench`, mais **seul le propriétaire** peut
  le lancer.
- **WESL** : le rendu et la compilation à chaud ne sont pas vérifiables par
  l'agent. Commande de contrôle pour le propriétaire : `cargo r`.

## Critères de fini

- `cargo c` exit 0, **0 warning** (défaut, puis `--features sandbox`,
  `--features bench`).
- `cargo t` : tout vert.
- `assets/textures/moon.png` supprimé ; `assets/shaders/planet.wesl` présent ;
  plus aucune occurrence de `MirrorRepeat`, `PLANET_TILE`, `PLANET_COLOR`,
  `moon::` dans `src/`.
- Tests neufs : `planet_shader_asset_is_present` ; `PlanetParams::default()`
  a un `light_dir` normalisé, `feature_scale > 0`, et
  `color == PLANET_GRAY.to_linear()` ; `Visuals.planet_material` résout sur un
  `PlanetMaterial` dont la couleur est `PLANET_GRAY`.
- `AGENTS.md` décrit « trois fichiers d'asset » avec les bons noms.
- Le **rendu** n'est pas dans la DoD de l'agent : il est jugé par le
  propriétaire.
