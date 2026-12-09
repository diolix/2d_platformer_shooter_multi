# Plan — Fond nébuleuse (image) derrière la scène de jeu

Statut : **implémenté** (M0–M4).
Image source : `~/Downloads/h4FZ1_.png` (`512×512`, PNG, ~315 Ko, **seamless**).

## 1. Objectif

Afficher cette image comme **fond de la scène de jeu**, derrière la planète,
les rochers et le joueur, **dans la vue pixelisée `640×360`** (donc pixelisée
comme le reste de la scène, pas en résolution native).

## 2. Décisions arbitrées (interview)

| Question | Décision |
|---|---|
| Règle « un seul asset » | **On ajoute l'asset** et on **amende `AGENTS.md`** : le projet a désormais **deux** fichiers d'asset (la police + le fond nébuleuse). |
| Référentiel | **Parallaxe 5 %** : la caméra de fond reprend la transformation de la caméra monde × `BACKGROUND_PARALLAX = 0,05` (position **et** rotation). Rotation **déroulée** (`shortest_angle_delta`) pour ne pas sauter de `18°` au repli `±π`. |
| Déplacements | **Suivi en position** (`0,05 · position`, borné à `300 u`) : défilement **continu et lisse**. La version « vitesse » a été rejetée : fond figé à vitesse constante, à-coups sur les pics. |
| Échelle | **Tuilage** (`SpriteImageMode::Tiled`, `BACKGROUND_TILE_STRETCH = 1,25`) : l'image **seamless** se répète, la couverture ne contraint plus la taille → zoom du fond **libre** (tuile `640×640 u`, ~`2×1,1` par écran). Caméra de fond à l'échelle de la scène. |
| Portée | **Scène de jeu uniquement.** Pas de fond sur la carte `M`, la minimap, ni le bac à sable `sandbox`. |
| Filtrage | **Sampler `Linear` pour cette image seulement**, pour absorber le downscale `1,6×` de la tuile (`512→320`). |
| Luminosité | **Assombri** : le sprite porte `BACKGROUND_DIM = srgb(0.6, 0.6, 0.6)` (facteur multiplicatif, aucun voile séparé). Révision de la décision initiale « pleine luminosité ». |
| Échec | **Fallback** sur la couleur unie actuelle `srgb(0.05, 0.06, 0.09)` si le fichier manque ou ne charge pas. |

## 3. Ce que ce lot NE fait PAS

- **Pas** de fond sur la carte `M`, la minimap, les bandes noires du letterbox
  (la caméra écran reste en `ClearColorConfig::Custom(Color::BLACK)`), ni le bac
  à sable `sandbox` (sa propre caméra et son propre clear ne bougent pas).
- **Pas** de parallaxe en **vitesse** (offset ∝ `LinearVelocity`) : à vitesse
  constante le fond reste figé, et chaque pic de vitesse le fait sauter. La
  position (`0,05 · P`, `|P| ≤ 13 000 u` → offset `≤ 650 u`) donne un
  défilement continu et borné.
- **Pas** de fond hors de la vue pixelisée : l'image passe par le canvas
  `640×360`, elle est donc pixelisée comme la scène.
- **Pas** de nouvelle feature Cargo : c'est du jeu livré, compilé par `cargo c` /
  `cargo t` par défaut.
- **Pas** de validation visuelle par l'agent (règle dure d'`AGENTS.md`) : le
  rendu réel est constaté par le propriétaire ; l'agent ne prouve que des
  invariants lisibles (voir §6).

## 4. Point dur technique (vérifié dans la source Bevy 0.20.1)

`src/game/map.rs:270` et `src/sandbox/mod.rs:342` documentent déjà le
comportement :

> En Bevy 0.20, deux caméras qui visent la même cible ne se succèdent pas en
> « clear puis dessin » : la **première** (ordre le plus bas) écrit en
> **remplacement**, les suivantes sont **alpha-blendées** par-dessus
> (`bevy_core_pipeline/src/upscaling/mod.rs`, `sorted_camera_index_for_target`).
> L'index ne compte que les caméras **actives**.

Conséquence directe et piège principal : la caméra monde actuelle
(`src/camera.rs:36`) **efface** sa cible en couleur unie. Si on ajoute une
caméra de fond dessous sans y toucher, le fond est **effacé à chaque frame**.

**Fix obligatoire** : la caméra monde passe en `ClearColorConfig::None` ; c'est
la **caméra de fond** (ordre `-3`, la plus basse) qui efface en couleur unie et
écrit l'image.

Autres API confirmées dans la source (pas de mémoire) :

- `AssetServer::load_builder().with_settings(|s: &mut ImageLoaderSettings| ...)`
  — `bevy_asset-0.20.1/src/server/mod.rs:1737`.
- `ImageSampler::linear()` — `bevy_image-0.20.1/src/image.rs:708`.
- `ImageLoaderSettings { sampler: ImageSampler, .. }` — `bevy_image-0.20.1/src/image_loader.rs:134`.
- `Sprite::custom_size` / `Sprite::from_image` — `bevy_sprite-0.20.1/src/sprite.rs`.
- `bevy::camera::ClearColorConfig` — `bevy_camera-0.20.1/src/clear_color.rs:13`.
- La feature Cargo `jpeg` est **déjà** activée (`Cargo.toml`) ; l'image étant
  désormais un PNG (`png` impliqué par `2d`), aucune feature n'est requise — et
  la liste reste **inchangée** (cache de build partagé avec `merchant-rpg`),
  donc **aucun hash de build qui change**.

## 5. Étapes

### M0 — Poser l'asset

1. Copier le fichier dans le dépôt :
   `assets/textures/nebula.png` (renommage explicite ; `h4FZ1_.png` n'est pas
   exploitable). Image `512×512`, **seamless** (bords gauche/droit et haut/bas
   raccord : écart moyen < 5/255), donc faite pour le tuilage.
2. Rien d'autre : `assets/` est déjà suivi par git et `AssetPlugin` pointe
   dessus par défaut.

**Vérification** : `ls -l assets/textures/nebula.png` non vide ; `git status`
montre le nouveau fichier.

### M1 — Module `src/background.rs`

Nouveau module, gated côté jeu (`#[cfg(not(feature = "sandbox"))]` dans
`main.rs`, comme `camera` / `game`), contenant `BackgroundPlugin` :

- Constantes :
  - `BACKGROUND_LAYER: RenderLayers = RenderLayers::layer(4);` (la `3` est prise
    par la caméra écran, voir `canvas.rs`).
  - `BACKGROUND_FILE = "assets/textures/nebula.png"` (test de présence disque,
    même idiome que `ui::load_font`, `src/ui/mod.rs:205`).
  - `BACKGROUND_ASSET = "textures/nebula.png"` (chemin d'asset).
  - `VIEW_SIZE: Vec2 = Vec2::new(CANVAS_SIZE.x as f32, CANVAS_SIZE.y as f32) * PIXEL_SCALE`
    = `(1280, 720)` u — la vue exacte de la caméra monde à `PIXEL_SCALE`.
  - `SCENE_CLEAR_COLOR = Color::srgb(0.05, 0.06, 0.09)` — la couleur
    actuelle, extraite pour servir à la fois de clear et de fallback.
- `Startup` :
  - Caméra de fond : `order: -3`, `clear_color: ClearColorConfig::Custom(SCENE_CLEAR_COLOR)`,
    `Projection::Orthographic` à `scale = PIXEL_SCALE`, `Msaa::Off`,
    `RenderTarget::Image(scene.0.clone())`, `BACKGROUND_LAYER`, `Transform::IDENTITY`
    (jamais déplacée → fond immobile par construction).
  - Si `Path::new(BACKGROUND_FILE).is_file()` : charge l'image avec
    `ImageLoaderSettings.sampler = ImageSampler::linear()` et pose un
    `Sprite { image, custom_size: Some(VIEW_SIZE), .. }` sur `BACKGROUND_LAYER`.
    Sinon : `info!` et **pas de sprite** → la couleur de clear reste visible
    (fallback gratuit, sans gestion d'erreur d'asset).

**Vérification** : `cargo c` exit 0, 0 warning.

### M2 — Caméra monde sans clear

`src/camera.rs:36` : remplacer
`clear_color: Color::srgb(0.05, 0.06, 0.09).into()` par
`clear_color: ClearColorConfig::None`. Commenter pourquoi (le fond est écrit par
la caméra `order -3`, cf. §4).

**Vérification** : `cargo t` ; le test `canvas_is_a_low_resolution_render_target`
est étendu en M3.

### M3 — Tests (preuve lisible, pas d'œil)

1. **Mettre à jour** `canvas_is_a_low_resolution_render_target`
   (`src/main.rs:~246`) : il assert aujourd'hui
   `assert_eq!(sprites.len(), 1, "le canvas doit être le seul sprite")`. Avec le
   fond il y aura **deux** sprites (canvas couche `3`, fond couche `4`). Nouvel
   invariant : **aucun** sprite sur la couche monde (`0`) — la scène reste
   purement mesh — et les deux sprites sont sur `{3, 4}`.
2. **Nouveau test** `background_is_a_static_camera_under_the_world_camera` :
   - la caméra de fond existe, est unique, `order == -3 < ` ordre caméra monde
     (`-2`), couche `4`, `RenderTarget::Image`, `Msaa::Off` ;
   - la caméra monde a `clear_color == ClearColorConfig::None` ;
   - le sprite de fond est sur la couche `4`, `custom_size == Some(view_size)`
     avec `view_size = CANVAS_SIZE * PIXEL_SCALE` (16:9, pas de déformation) ;
   - toutes les caméras qui visent `SceneImage` partagent le même `Msaa`
     (invariant anti-crash déjà documenté pour la fenêtre).
3. **Test d'arithmétique** : `view_size.x / view_size.y == CANVAS_SIZE.x / CANVAS_SIZE.y`
   — garde-fou contre une déformation si `PIXEL_SCALE` ou `CANVAS_SIZE`
   changeaient séparément.

**Vérification** : `cargo t` tous verts.

### M4 — Documentation

- `AGENTS.md` : la ligne « Un seul fichier d'asset » devient « Deux fichiers
  d'asset : la police et le fond nébuleuse `assets/textures/nebula.png` » ; la
  section rendu pixel-perfect mentionne la caméra de fond `order -3` et le
  `ClearColorConfig::None` de la caméra monde.
- `Cargo.toml` : le commentaire « Le jeu ne charge plus aucune image » doit être
  corrigé (sinon il contredit le code).

**Vérification** : `rg "aucune image|seul fichier d'asset"` ne renvoie plus de
formulation fausse.

## 6. Critères de fini

Vérifiables par commande, sans fenêtre :

```bash
cargo c   # exit 0, 0 warning
cargo t   # tous verts, y compris les 2 tests fond
```

Plus, lisible dans le code :

- `src/camera.rs` : caméra monde en `ClearColorConfig::None`.
- `src/background.rs` : caméra de fond `order -3 < -2`, sprite `1280×720` u,
  sampler `Linear`, fallback couleur unie si l'asset manque.
- `assets/textures/nebula.png` présent et suivi par git.

## 7. Points ouverts (à trancher par le propriétaire, pas par l'agent)

- **Lisibilité réelle** : décision initiale « pleine luminosité », **révisée** en
  « assombri à `srgb(0.6)` » (`background::BACKGROUND_DIM`). Si ce n'est pas
  encore assez sombre (ou trop), c'est **une seule constante** à changer ;
  l'agent ne juge pas le rendu.
- **Téléport `T`** : fait sauter le fond de `0,05 × 13 000 = 650 u` d'un coup.
  Assumé (on change de lieu) ; un lissage temporel le corrigerait au prix d'un
  retard de suivi.
- **Zoom** : le fond est **tuilé** (`SpriteImageMode::Tiled`) : la couverture
  ne contraint plus la taille apparente, le dézoom est **libre** via
  `BACKGROUND_TILE_STRETCH` (`1,25` actuellement, tuile `640×640 u`, ~`2×1,1`
  par écran). L'image est **seamless** : les raccords ne se
  voient pas, la répétition est gratuite. Plus petit = plus de répétitions ;
  plus grand = nébuleuse plus grosse (upscale au-delà de `1`).
- **Nom du fichier** : `nebula.png` ; renommer est trivial et sans
  effet sur le code (une constante).
- **Poids dans git** : ~315 Ko pour un fond qui n'est affiché que dans le
  canvas `640×360`. On pourrait livrer une version pré-réduite à `256×256`
  (~4× plus légère) ; le lot garde l'original parce que le sampler `Linear`
  rend le downscale propre et qu'aucune étape de build externe n'est souhaitée.
  À trancher si le poids du dépôt gêne.
