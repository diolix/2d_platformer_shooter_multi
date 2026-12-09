# Plan — rendre la planète plus ronde

> Suite de `docs/plan-pixel-art.md` (canvas `320×180`). Ici on **révise une
> seule chose** : la tessellation du maillage du disque de la planète. Aucun
> autre mesh, aucune constante de gameplay, aucun collider.

## Demande

« J'aimerais que la planète soit plus ronde, est-ce possible d'augmenter le
nombre de côtés du polygone de la planète ? »

## Diagnostic (vérifié dans la source)

Contrairement à l'hypothèse de la demande, la planète **n'est pas** un
`RegularPolygon` : c'est un `Circle` (`src/game/visuals.rs:104`,
`meshes.add(Circle::new(PLANET_BASE_RADIUS))`).

Mais dans Bevy 0.20, `Circle` est une **primitive mathématique sans sommets**
(`bevy_shape-0.20.1/src/dim2.rs:35`, seul `radius`). Le maillage est produit par
`CircleMeshBuilder`, dont la résolution par défaut vaut **32**
(`bevy_mesh-0.20.1/src/primitives/dim2.rs:33`). La planète est donc bien un
**32-gone**.

Écart au cercle entre deux sommets (sagitta `r·(1−cos(π/N))`), à l'échelle de la
vue jeu (rayon `PLANET_BASE_RADIUS × PLANET_SCALE = 5120 u` = `1280 px` canvas) :

| `N` | sagitta (px canvas) |
|---|---|
| 32 (actuel) | **≈ 6,2** |
| 128 | ≈ 0,39 |
| **256** | **≈ 0,10** |

Le mesh est **partagé** : planète du monde (`src/game/mod.rs:185`), planète de la
carte `M` et de la minimap (`src/game/map.rs:224,287`). Une seule constante les
corrige tous.

## Décisions (tranchées en interview)

| Question | Réponse |
|---|---|
| Silhouettes concernées | **La planète seule** (le mesh `planet_mesh`) |
| Résolution | **256 côtés** |
| Preuve | **Pas de test** — simple changement de constante |

## Ce que ce lot ne fait pas (et pourquoi)

- **Ne touche pas au collider.** `Collider::circle(PLANET_BASE_RADIUS)`
  (`src/game/mod.rs:198`) est déjà un vrai cercle ; augmenter la tessellation du
  *visuel* le fait seulement converger vers lui. Aucun impact physique, aucun
  réglage de gravité ou de spawn.
- **Ne touche pas aux astéroïdes.** `ASTEROID_SIDES = 7`
  (`src/game/visuals.rs:52`) est un `RegularPolygon` **voulu** : ce n'est pas un
  défaut de tessellation, on n'y touche pas.
- **Ne touche pas au disque de fond de la minimap** (`map_dot_mesh`, un `Circle`
  rayon `1.` mis à l'échelle `MAP_RADIUS`, `src/game/map.rs:276`) **ni aux deux
  `Annulus`** de ceinture et de contour (`src/game/map.rs:299,332`), qui restent
  des 32-gones. Ce sont pourtant des silhouettes à grand rayon : **point ouvert**
  ci-dessous.
- **N'ajoute pas d'antialiasing.** Le rendu est `Msaa::Off` et pixel-perfect
  (`src/canvas.rs`) ; c'est une règle dure du projet. Ce lot supprime les
  **coins de facettes**, pas l'**escalier de pixels** (`1 px` canvas = `4 px`
  écran). Si la gêne résiduelle est l'aliasing du bord et non les coins, le
  remède serait l'antialiasing — hors périmètre, et contraire à la règle.
- **Pas de validation visuelle par l'agent** (règle dure d'`AGENTS.md`). La
  valeur `256` est un calcul, pas un rendu constaté ; le propriétaire tranche à
  l'œil.

## Contraintes du projet respectées

- Aucun nouvel asset, aucune dépendance : un paramètre de constructeur de mesh.
- Textes UI en ASCII, inchangés.
- `cargo c` doit rester à **0 warning** (constante utilisée, pas de code mort).
- Le mesh est construit **une fois** dans `Visuals::from_world` : pas de coût
  par frame, pas d'allocation par entité.

## Réalisation

1. Dans `src/game/visuals.rs`, ajouter une constante à côté de `ASTEROID_SIDES` :

   ```rust
   /// Nombre de sommets du maillage du disque de la planète.
   ///
   /// `Circle` n'a pas de sommets : `CircleMeshBuilder` le tesselle, à `32` par
   /// défaut. À `32`, un rayon de `PLANET_BASE_RADIUS` (×`PLANET_SCALE`) laisse
   /// des coins visibles à l'écran ; `256` rend l'écart au cercle sous le pixel
   /// du canvas (`≈ 0,1 px`).
   const PLANET_SIDES: u32 = 256;
   ```

2. Remplacer la construction du mesh de la planète :

   ```rust
   // avant
   meshes.add(Circle::new(PLANET_BASE_RADIUS)),
   // après
   meshes.add(Circle::new(PLANET_BASE_RADIUS).mesh().resolution(PLANET_SIDES).build()),
   ```

   `Meshable` et `MeshBuilder` sont déjà dans `bevy::prelude::*` (import
   existant `use bevy::{platform::collections::HashMap, prelude::*};`), donc
   aucun import à ajouter.

3. Vérifier par lecture qu'aucun autre code ne construit `planet_mesh` — c'est
   bien `Visuals` qui en est l'unique source.

## Pièges concrets

- **Ne pas écrire `Circle::with_vertices`** : cette API n'existe pas dans cette
  version de Bevy (elle a existé avant la scission `bevy_shape`). Le réglage
  passe par le **builder de mesh**, pas par la primitive.
- **`.build()` est obligatoire** : `Circle::new(r).mesh().resolution(n)` renvoie
  un `CircleMeshBuilder`, et il n'existe pas de `From<CircleMeshBuilder> for
  Mesh` ; `Assets::add` a besoin d'un `Mesh`.
- **`PLANET_SIDES` reste `u32`** et strictement `> 0` (le builder ne le valide
  pas ; `0` diviserait par zéro à la construction).
- Le mesh construit porte `resolution + 1` sommets (centre + `N` périmètre) :
  ne pas s'étonner d'un `count_vertices() == 257`.

## Critères de fini (vérifiables)

- `cargo c` : exit 0, **0 warning**.
- `cargo t` : tous verts (aucun test ajouté, mais rien ne doit régresser).
- Par lecture : `visuals.rs` construit `planet_mesh` avec
  `Circle::new(PLANET_BASE_RADIUS).mesh().resolution(PLANET_SIDES).build()`, et
  `PLANET_SIDES == 256`.
- Par lecture : aucun autre mesh ni collider n'a changé.

## Point ouvert (à trancher par le propriétaire)

`256` est déduit du calcul, pas d'un rendu. Si l'œil juge encore voir des coins
ou, au contraire, que la valeur est inutilement haute, c'est **une seule
constante** (`PLANET_SIDES`) à ajuster. De même, le **disque de fond de la
minimap** et les **anneaux** restent des 32-gones : si la gêne persiste sur les
vues de radar, c'est le lot suivant (`map_dot_mesh` + `Annulus`).
