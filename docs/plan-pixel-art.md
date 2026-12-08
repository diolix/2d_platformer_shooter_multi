# Plan — canvas pixel-perfect (`320×180`)

> Lot terminé. La validation **visuelle** reste au propriétaire : ce document
> décrit la technique et ses points ouverts, il ne tranche pas un rendu.

## Ce que ce lot fait

Le monde est rendu à **basse résolution** puis agrandi d'un facteur **entier**.
C'est le **cœur** du socle de `../texture-shader` (`src/canvas.rs`), sans l'étage
de composition A/C ni son shader : le jeu n'en a pas besoin pour pixeliser, et
« un seul fichier d'asset » (la police) tient.

```text
caméra monde (ordre −2, couche 0) → Image A (320×180, sRGB)
caméra écran (ordre  0, couche 3) → fenêtre : upscale entier de A + UI
```

- `canvas::CANVAS_SIZE = 320×180`.
- `canvas::PIXEL_SCALE = 4` : unités monde par pixel du canvas. La caméra monde
  voit `320 × 4 = 1280 u` de large, soit le champ d'avant ; le joueur (`40×80 u`)
  fait `10×20` pixels.
- `canvas::SCREEN_LAYER = layer(3)` : `0` est le monde, `1` la carte, `2` la
  minimap (voir `game::map`).
- `ImagePlugin::default_nearest()` sur les deux branches du binaire (normal et
  `bench`) : sans lui, l'upscale interpole.
- `Msaa::Off` sur la caméra monde : l'antialiasing lisserait les bords de pixel.
- `fit_canvas` recalcule `Projection.scale = 1 / integer_scale` à chaque frame
  (couvre le premier rendu et les redimensionnements sans lecteur d'événement).

## Ce que ce lot ne fait **pas**

- **Pas de sprites pixel art** : aucune image importée, on garde `Mesh2d` +
  `ColorMaterial`. Contrainte AGENTS.md respectée.
- **Pas de palette ni de dither** : pas de post-process, pas de WESL.
- **HUD, minimap et carte `M` restent en résolution native** : seule la scène
  est pixelisée. `IsDefaultUiCamera` est sur `canvas::ScreenCamera`.
- **Pas de changement de gameplay, de physique ni de la rotation caméra.**

## Pièges rencontrés (coûteux à redécouvrir)

- **Collision de couches.** Le socle `texture-shader` utilise `0/1/2` ; le jeu
  aussi (`monde`/`carte`/`minimap`). La caméra écran prend la couche `3`.
- **`IsDefaultUiCamera` doit migrer** sur la caméra écran, sinon `bevy_ui` cible
  la caméra de jeu (qui rend dans l'image) et tout le HUD rendrait à 320×180,
  illisible.
- **`RenderTarget` est un composant séparé** de `Camera` en Bevy 0.20 :
  `RenderTarget::Image(scene.0.clone().into())`.
- **Ordre des caméras** : monde `−2`, écran `0`, minimap `1`, carte `2`. La
  caméra monde écrit dans une image, pas la fenêtre, mais l'ordre lève toute
  ambiguïté.
- **Viser à la souris traverse deux caméras.** `update_local_input` lit les
  pixels de **fenêtre** ; la caméra **monde** vise l'image `320×180` et
  interprétait donc ces pixels comme des pixels de canvas (visée partant du coin
  de l'écran). Le chemin juste : `ScreenCamera.viewport_to_world_2d` (fenêtre →
  plan du canvas) puis `canvas_local_to_image` (plan canon → pixels image,
  `y` inversé) puis `GameCamera.viewport_to_world_2d` (pixels image → monde,
  rotation caméra comprise).
- **Test headless** : `CanvasPlugin::setup_scene_image` tourne en `PreStartup` et
  crée une `Image` ; le montage de test doit faire `init_asset::<Image>()` et
  enregistrer `CanvasPlugin`, sinon panique.
- **`area = scale × taille de la cible`** (`ScalingMode::WindowSize`) : c'est ce
  qui relie `PIXEL_SCALE` au champ visible. `scale = 4` sur une cible 320×180
  ⇒ 1280×720 unités.
- **MSAA par `camera.target`, pas par caméra.** `bevy_core_pipeline::core_2d::prepare_core_2d_depth_textures`
  met en cache la texture de profondeur **par la cible** (`camera.target`) et
  non par caméra. Toutes les caméras qui visent la **fenêtre** doivent donc
  porter le **même** `Msaa`. La caméra écran est en `Msaa::Sample4` comme la
  minimap et la carte ; la caméra monde, qui vise une **image** distincte, est
  en `Msaa::Off`. Un écart fait tomber la passe (validation wgpu : « depth … 4,
  color … 1 »).
- **`RenderLayers` n'est pas dans le prelude** : importer
  `bevy::camera::visibility::RenderLayers`.

## Preuve vérifiable (sans fenêtre)

- `cargo c` : exit 0, 0 warning.
- `cargo t` : vert.
- `tests::canvas_is_a_low_resolution_render_target` : après `Startup`, la
  caméra `GameCamera` porte `RenderTarget::Image`, `Msaa::Off`,
  `scale == PIXEL_SCALE` ; une seule `ScreenCamera` porte `IsDefaultUiCamera` et
  la couche écran ; le sprite canvas est le seul `Sprite` et vit sur la couche
  écran (donc la caméra monde ne le rend pas — pas de double rendu).

## Points ouverts (à trancher à l'œil par le propriétaire)

- **Scintillement de la rotation.** La caméra recopie la rotation du joueur : le
  monde tourne en continu. Une grille de pixels qui tourne n'est plus alignée sur
  la grille écran. Non mesurable sans fenêtre ; à valider ou rejeter
  visuellement.
- **`default_nearest` est global.** Il s'applique à toutes les `Image`, y compris
  l'atlas de la police (UI native). Effet possible sur le rendu du texte, à
  surveiller.
