# Plan — ×20 astéroïdes (densité locale, rochers rétrécis)

> Issu d'un grillage en trois tours. Les décisions ci-dessous sont **arbitrées
> par le propriétaire** et ne se rouvrent pas ; les points encore ouverts sont
> listés en fin de document.

## Objectif

Donner une **densité visuelle locale** environ **×20** autour du joueur, sans
casser les invariants du projet. Le total passe de `1280` à `25 600` rochers.

## Ce que ce lot **ne** fait pas

- **Pas de streaming dans le lot nominal.** Le spawn/despawn autour du joueur
  est un **remède conditionnel** : il n'est conçu que si la mesure (étape 0)
  montre que le pas fixe dépasse `FIXED_DT`. Tant qu'il n'est pas nécessaire,
  on garde des rochers **poussables et persistants**, ce que le streaming
  détruirait par construction.
- **Pas de nouvelle ceinture épaisse.** La bande d'altitude reste `120 → 900` ;
  c'est la **taille des rochers** qui baisse (voir étape 1).
- **Pas de validation visuelle** par l'agent (`AGENTS.md`) : tout se vérifie
  par lectures et tests, plus le banc **headless** de l'étape 0.
- **Pas de persistance disque** : rien n'est sauvegardé.
- **Pas d'amas.** La structure « grappe » disparaît au profit d'un champ
  uniforme (voir étape 2 et la justification).

## Contraintes du projet respectées

- Un pas physique par `FixedUpdate`, `FIXED_DT = 1/60` (`src/physics.rs`).
- **Aucun RNG** (`bevy_rand` retiré) : la répartition est un **hachage**
  déterministe, reproductible d'une exécution à l'autre.
- Les astéroïdes restent des `RigidBody::Dynamic` à masse explicite
  (`Mass` + `NoAutoMass`), `LockedAxes::ROTATION_LOCKED`, `terrain_layers()`,
  pilotés par `ConstantLinearAcceleration` (`handle_asteroid_orbit`).
- Un seul asset (la police) ; visuels procéduraux partagés (`Visuals`).
- UI en **ASCII** uniquement.
- **Definition of Done** après **chaque** étape : `cargo c` (exit 0, 0 warning)
  **et** `cargo t` (tous verts).

## Pourquoi la recette actuelle ne tient pas à ×20

`asteroid_slots_with` (`src/game/asteroid.rs`) place les amas à `TAU/clusters`
d'écart angulaire et étale chaque amas sur
`ASTEROID_CLUSTER_ANGLE_SPREAD = 0.05 rad` (≈ 281 u à r ≈ 5630).

- À **96 amas** : pas angulaire `0.065 rad` > `0.05` → les grappes se touchent
  sans se confondre. Le niveau actuel est calibré là.
- À **1920 amas** (nécessaires pour 25 600 avec la recette) : pas de
  `0.0033 rad`, **20× plus petit que l'étalement d'une grappe**. Il faudrait
  1920 × 281 u ≈ **540 000 u** de grappes sur une circonférence de **35 000 u**,
  soit ~15× le tour complet. Les amas se chevaucheraient intégralement.

La structure d'amas est donc **incompatible** avec ×20 à rochers distincts sur
une ceinture mince.

## Pourquoi rétrécir plutôt qu'épaissir

Densité locale = *compte ÷ aire*. Annulus actuel :
`r ∈ [5240, 6020]`, aire `π(6020² − 5240²) ≈ 27,59 M u²`.

| Scénario | Écart moyen | Distincts ? | Densité locale |
|---|---|---|---|
| Référence : 1280, diam. 36 | 147 u | oui | ×1 |
| ×20, diam. 36 (bande actuelle) | 33 u | **non** | — |
| **×20, diam. 16 (rayon 8)** | **33 u** | **oui (~2× le diam.)** | **×20** |
| ×20, diam. 36, bande → ~3750 u | 72 u | oui | ×4,2 |
| ×20, diam. 36, bande → ~15 600 u | 147 u | oui | ×1 |

Épaissir **baisse** la densité locale. Pour la monter à ×20, seule la réduction
des rochers fonctionne.

---

## Étapes

Chaque étape se termine sur `cargo c` **et** `cargo t` verts.

### Étape 0 — Banc headless (aucune fenêtre)

Mesurer le coût du **pas fixe** en fonction de N, sans lancer le jeu.

- Ajouter un test `#[ignore]` (`src/game/asteroid.rs` ou un
  `src/bench_headless.rs` dédié) qui monte `MinimalPlugins` + `AssetPlugin`
  (assets `Mesh`, `ColorMaterial` initialisés) + `PhysicsPlugin` + le montage
  réel du niveau, insère un `AsteroidSpawnPlan` à `N`, laisse les observateurs
  s'exécuter, puis chronomètre `K` appels à `fixed_step`.
- Sortie : `N`, temps moyen et **pic** du pas fixe, nombre d'entités.
- Lancer en **release** (le debug est ~10× plus lent et ne dit rien) :
  `cargo t --release --bins -- --ignored --nocapture <nom_du_test>`
  pour `N ∈ {1280, 5120, 12800, 25600}`.
- **Porte de décision** : si le pic à `25 600` tient dans `FIXED_DT`
  (16,67 ms) avec marge, le streaming est **abandonné** et l'étape 5 saute.

**Pièges**
- Le montage doit initialiser `Visuals` et ses dépendances d'assets, sinon
  `on_spawn_asteroid` panique (`Res<Visuals>`).
- Flusher les observateurs (`app.update()`) **avant** de chronométrer, sinon on
  mesure le spawn, pas la simulation.
- `#[ignore]` est ce qui garde `cargo t` rapide et vert.
- Le rendu n'est **pas** mesuré : c'est un point ouvert (voir plus bas).

### Étape 1 — Rétrécir les rochers

- `ASTEROID_RADIUS: 18. → 8.` (`src/game/asteroid.rs`).
- Vérifier `ASTEROID_MIN_ALTITUDE (120) > ASTEROID_RADIUS` (acquis).
- Décider du sort de `ASTEROID_MASS` (point ouvert) ; le laisser tel quel est
  acceptable pour un placeholder, mais un rocher 5× plus petit de même masse
  est incohérent — à trancher.
- Tests : les tests existants (orbite, masse, transport du joueur) restent
  verts ; ajouter un test qui borne le rayon.

### Étape 2 — Répartition uniforme 2D (fin des amas)

- Remplacer l'intérieur de `asteroid_slots_with` par une **grille stratifiée
  jitterée** sur l'annulus : `RINGS × SECTORS ≥ N` cellules, un rocher par
  cellule (les `N` premières), jitter ≤ `0.35 ×` la cellule, le tout haché
  depuis l'indice de cellule. C'est ce qui **garantit** que deux rochers ne
  sont jamais confondus (la grille d'amas le garantissait avant).
- Simplifier `AsteroidSpawnPlan` : il ne porte plus qu'un **total** (`n`).
  Mettre à jour `Default`, `total()`, `from_total()` et la feature `bench`
  (`--asteroids N`), qui reste fonctionnelle.
- Retirer `ASTEROID_CLUSTER_*`, `ASTEROID_LONE_COUNT`, et les tests/constantes
  qui s'y rattachent.
- Tests : déterminisme (même `n` → mêmes positions), compte exact, rayons dans
  la bande, angles dans `[0, TAU)`, **distance minimale entre deux rochers >
  diamètre**.
- **Piège** : la borne de `bench.rs` (`BENCH_MAX_ASTEROIDS = 50_000`) vient de
  la troncature des graines `u32` ; la nouvelle formule de hachage doit être
  vérifiée sous 50 000 (et le plafond éventuellement ajusté).

### Étape 3 — Compte ×20 par défaut

- `AsteroidSpawnPlan::default()` → `25 600` rochers.
- Mettre à jour les chiffres dans `AGENTS.md`, `README.md`, `docs/gdd.md`.
- **Piège** : le test fumée `app_starts_without_query_conflicts` (`src/main.rs`)
  monte le montage réel ; à 25 600 rochers il deviendra lent. Il doit insérer
  un `AsteroidSpawnPlan` **réduit** et laisser le défaut au jeu.

### Étape 4 — Radar en anneau plein

- Supprimer `on_spawn_asteroid_map_dot` (`src/game/map.rs`) : plus de point par
  rocher. Le point du joueur reste.
- Dessiner la ceinture comme un **anneau plein** dans les deux vues (carte et
  minimap), à partir des bornes d'altitude, pas des entités.
- Tests : plus aucun `MapDot` d'astéroïde ; l'anneau existe ; `MAP_RADIUS`
  couvre toujours la bande.

### Étape 5 — Streaming (conditionnelle)

À ne concevoir **que** si l'étape 0 montre que `25 600` ne tiennent pas.

Contraintes qu'un design devra résoudre (relevées à la lecture) :
- **Position nominale = fonction pure du temps** (`angle0 + ω·t`, `r = r0`),
  pour qu'un respawn soit cohérent avec ce qu'on aurait vu.
- **Persistance de la poussée** : les rochers sont poussables (`target_radius`,
  dérive ±200 u). Un despawn perd cet état → prévoir un offset par slot
  (ressource dense) ou assumer le « snap ».
- **Support du joueur** : si le rocher sous ses pieds despawn, `ground_entity`
  et la vitesse transportée deviennent fantômes (`Player::reset_carried`).
- **Radar** : déjà découplé des entités (étape 4), donc stable.
- **Hystérésis** spawn/despawn (rayon mort) pour éviter le clignotement au bord.

---

## Points ouverts (à trancher par le propriétaire)

1. **Rayon exact** : `8` est le maximum pour rester distinct à ×20 ; la plage
   utile est `6–10`. À l'œil.
2. **Masse** : garder `ASTEROID_MASS` ou la faire varier en `r²` ?
3. **Rendu de l'anneau** : couleur et épaisseur (carte plein écran et minimap).
4. **`docs/bench.md`** : référencé par `src/bench.rs`, **absent du dépôt** — à
   restaurer ou à retirer du commentaire.
5. **Le rendu** n'est pas mesuré par l'étape 0 (headless). Si le GPU sature à
   25 600 meshes, c'est une mesure **fenêtrée**, donc réservée au propriétaire.

## Critères de fini vérifiables

- `cargo c` : exit 0, **0 warning**. `cargo t` : tous verts.
- Étape 0 : un tableau de temps de pas fixe pour
  `N ∈ {1280, 5120, 12800, 25600}` est produit.
- Tests de répartition : déterminisme, compte exact, bande d'altitude
  respectée, distance minimale > diamètre.
- Le radar ne contient **aucun** point d'astéroïde ; l'anneau est présent.
- Aucun `cargo r` / `cargo rr`, aucune fenêtre, aucune capture.

---

## Résultat (implémenté)

| Étape | État |
|---|---|
| 0 — banc headless | ✅ test `#[ignore]` `asteroid_fixed_step_cost` (`src/main.rs`) |
| 1 — rayon `18 → 8` | ✅ |
| 2 — champ uniforme 2D | ✅ `asteroid_slots_with` + `grid_shape`, `AsteroidSpawnPlan { count }` |
| 3 — défaut ×20 (`25 600`) | ✅ |
| 4 — radar en anneau | ✅ `spawn_belt_rings` (`Annulus`), plus de point par rocher |
| 5 — streaming | ✅ **déclenché** par la mesure : `AsteroidField` + `stream_asteroids` |

### Mesure (release, headless, 240 pas par palier)

| N | pas fixe moyen | pic | (avant streaming, pic) |
|---|---|---|---|
| 1 280 | 0,16 ms | 0,24 ms | 2,31 ms |
| 5 120 | 0,16 ms | 0,32 ms | 3,87 ms |
| 12 800 | 0,14 ms | 0,29 ms | 9,64 ms |
| 25 600 | 0,16 ms | 0,44 ms | 17,15 ms |

Sans streaming, `25 600` coûtait `11,5 ms` en moyenne et `17,1 ms` au pic (dépasse
`FIXED_DT = 16,67 ms`). Le streaming ne matérialise que `≈ 15 %` du champ autour
du joueur et ramène le coût à `≈ 0,16 ms`.

### Definition of Done

`cargo c` : exit 0, **0 warning**. `cargo t` : **118 passed, 0 failed**, 1 ignoré
(le banc). Aucune fenêtre, aucune capture.

---

## Révision — rochers agrandis, ceinture épaissie

Voir `docs/plan-agrandir-asteroides.md`. Deux constantes de cette recette ont
bougé depuis :

| Constante | ×20 initial | Révision |
|---|---|---|
| `ASTEROID_RADIUS` | `8.` | `16.` |
| `ASTEROID_MAX_ALTITUDE` | `900.` | `3120.` |
| `ASTEROID_CEILING_ALTITUDE` | `1200.` | `3420.` |
| `ASTEROID_COUNT` | `25 600` | inchangé |

La bande passe de `780` à `3000 u`, donc la densité locale tombe à `×0,22` du
×20 : la ceinture est désormais un **volume aéré**. Mesure headless après
révision : `≈ 1 790` rochers résidents, pas fixe `0,17 ms` moyen / `0,46 ms` au
pic à `25 600`.
