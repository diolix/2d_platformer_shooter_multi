# Plan — canvas `640×360` (détail ×2, même champ)

> Révise **deux constantes** de `docs/plan-pixel-art.md` : la résolution du
> canvas et l'échelle monde-par-pixel. Le champ de jeu, le gameplay et la
> physique ne bougent pas.

## Demande

« Augmente la résolution du canvas. »

## Décision (tranchée en interview)

| Question | Réponse |
|---|---|
| Sens de « résolution » | **Détail ×2, même champ** (pas un dézoom) |
| `CANVAS_SIZE` | `320×180` → **`640×360`** |
| `PIXEL_SCALE` | `4` → **`2`** |

Champ monde inchangé : `CANVAS_SIZE.x × PIXEL_SCALE = 640 × 2 = 1280 u`, comme
avant (`320 × 4`). Le joueur (`40×80 u`) passe de `10×20` à `20×40` pixels de
canvas. À la fenêtre par défaut `1280×720`, l'agrandissement écran passe de ×4 à
×2 (toujours **entier**, donc pixel-perfect préservé).

## Ce que ce lot ne fait pas (et pourquoi)

- **Ne touche ni au champ de jeu, ni au gameplay.** `PIXEL_SCALE` est réduit
  dans la même proportion que le canvas : la caméra monde voit toujours
  `1280×720 u`, le joueur a la même taille physique, la visée souris est
  recalculée par `input::canvas_local_to_image` (qui lit `CANVAS_SIZE`).
- **Ne touche pas à la forme de la planète.** La rondeur vient de la
  tessellation du mesh (`docs/plan-planete-ronde.md`, `PLANET_SIDES = 256`), pas
  de la résolution du canvas. Ce lot ne fait que **changer la densité de
  pixels** du monde.
- **Ne touche ni à l'UI, ni à la carte `M`, ni à la minimap.** Elles rendent en
  résolution **native** sur des caméras distinctes (`camera::ScreenCamera`,
  `game::map::MapCamera` / `MinimapCamera`), pas dans `SceneImage`.
- **Pas d'antialiasing.** La caméra monde reste `Msaa::Off` : `640×360` est plus
  fin que `320×180`, mais reste un rendu pixel-perfect (upscale entier ×2).
- **Pas de validation visuelle par l'agent** (`AGENTS.md`) : les valeurs sont
  déduites, le rendu reste à trancher par le propriétaire.

## Contraintes du projet respectées

- Agrandissement **entier** obligatoire (`canvas::integer_scale`) : ×2 à
  `1280×720`, ×3 à `1920×1080`.
- Aucun nouvel asset, aucune dépendance, aucun shader.
- Une seule caméra monde, un seul flux d'entrée : inchangés.

## Réalisation

1. `src/canvas.rs` : `CANVAS_SIZE = UVec2::new(640, 360)`,
   `PIXEL_SCALE = 2.`, docs alignées.
2. `src/canvas.rs` tests : `integer_scale_is_whole_and_at_least_one` mis à jour
   (×2 / ×3 / ×2 / ×1).
3. `src/input.rs` test : `canvas_local_to_image_maps_the_corners` **dérive**
   désormais ses valeurs de `CANVAS_SIZE` (plus de `160`/`90`/`320`/`180` en
   dur, donc plus de casse au prochain changement).
4. `AGENTS.md` : paragraphe pixel-perfect mis à jour (`640×360`, `PIXEL_SCALE = 2`,
   joueur `20×40`, letterbox `640×360`).

## Pièges concrets

- **Ne pas garder `PIXEL_SCALE = 4` par réflexe** : ce serait un dézoom ×2 du
  champ (`2560×1440 u`), pas une augmentation de détail.
- **Le letterbox dépend du canvas** : à `960×540` l'upscale serait ×1 à
  `1280×720` (bandes) ; `640×360` garde ×2 plein cadre partout où la fenêtre est
  multiple.
- **`docs/plan-planete-ronde.md`** exprime ses sagittas en **pixels canvas** à
  l'ancienne échelle (`PIXEL_SCALE = 4`) ; ces nombres valent désormais pour
  l'échelle précédente, la conclusion (256 côtés ⇒ sous le pixel) tient à plus
  forte raison.

## Critères de fini (vérifiables)

- `cargo c` : exit 0, **0 warning**.
- `cargo t` : tous verts (142 passés au moment du lot).
- Par lecture : `CANVAS_SIZE == 640×360` et `PIXEL_SCALE == 2.`.
- Par lecture : `CANVAS_SIZE.x × PIXEL_SCALE == 1280 u` (champ inchangé).

## Point ouvert (à trancher par le propriétaire)

Le choix `640×360` / ×2 est un compromis entre finesse et « grain » pixel-art.
C'est **deux constantes** à ajuster (`CANVAS_SIZE`, `PIXEL_SCALE`) si l'œil en
veut plus ou moins ; garder `CANVAS_SIZE.x × PIXEL_SCALE = 1280` préserve le
cadre. La carte et la minimap restant natives, elles ne suivent pas ce réglage.
