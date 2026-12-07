# Plan — agrandir les rochers et épaissir la ceinture

> Suite de `docs/plan-asteroides.md` (champ uniforme ×20). Ici on **révise deux
> constantes** de cette recette : la taille des rochers et la hauteur de la
> bande. Rien d'autre ne bouge.

## Demande

« Agrandit les astéroïdes et fais en sorte que la chaîne d'astéroïdes soit plus
haute. »

## Décisions (tranchées en interview)

| Question | Réponse |
|---|---|
| Taille des rochers | **Rayon 16** (diamètre 32, ×2 la taille actuelle) |
| « Plus haute » | **Bande de 3000 u**, imposée — plus haute que la taille ne l'exige |
| Nombre de rochers | **25 600 inchangé** |

## Ce que ce lot ne fait pas (et pourquoi)

- **Ne touche pas au nombre de rochers.** Il reste `25 600`, donc la densité
  locale **baisse** (`densité = compte ÷ aire`, ici `×0,22`). C'est assumé : la
  demande porte sur la taille et la hauteur, pas sur le remplissage.
- **Ne touche pas aux PV, à la masse, au bruit, au laser, à la grenade.** Un
  rocher plus gros encaisse les mêmes deux explosions.
- **Ne touche pas au streaming** (`ASTEROID_STREAM_RADIUS = 1500 u`). Une bande
  plus épaisse laisse simplement des rochers hors du voisinage immédiat : c'est
  le comportement voulu, on les découvre en montant.
- **Ne migrationne pas la masse vers `∝ r²`** : `ASTEROID_MASS` reste `1e5`.
  Incohérence de placeholder déjà signalée, hors de ce lot.
- **Pas de validation visuelle** (règle dure d'`AGENTS.md`). Le rendu de la
  ceinture épaissie reste à trancher par le propriétaire.

## Contraintes du projet respectées

- Un seul pas physique (`FIXED_DT`), un seul joueur, un seul flux d'entrée.
- Aucun RNG : la répartition reste la grille stratifiée jitterée (`rand01`).
- Radars : `MAP_RADIUS` et l'anneau de ceinture **dérivent** de
  `ASTEROID_CEILING_ALTITUDE` (`src/game/map.rs`), donc monter la ceinture les
  suit automatiquement — aucun réglage manuel de carte.
- Champ de gravité `10000 u` : le plafond visé (`3420` d'altitude, soit
  `8540 u` du centre) y reste largement.
- Textes UI en ASCII, aucun nouvel asset.

## Vérification de la contrainte de distinctness (le point dur)

La grille garantit deux rochers distincts tant que
`cellule × (1 − 2·jitter) > 2·rayon`, avec `jitter = 0.18` et
`cellule = √(TAU · r_moyen · bande ÷ n)`.

À `n = 25 600`, `r_moyen = 5120 + (120 + 3120)/2 = 6740 u`, `bande = 3000 u` :

```
cellule      = √(TAU · 6740 · 3000 / 25600) ≈ 70,4 u
distance min = 0,64 × 70,4                 ≈ 45,1 u
diamètre                                    = 32 u      ✅ marge ×1,41
```

Sans la bande de 3000 u, un rayon de 16 exigerait **au moins ≈ 1980 u**
d'épaisseur pour rester distinct. On prend 3000 u : plus haut, et confortable.

`ASTEROID_MIN_ALTITUDE (120) > ASTEROID_RADIUS (16)` ✅ — le bord bas ne mord
jamais la surface.

## Changements (deux constantes, plus leurs docs)

`src/game/asteroid.rs` :

| Constante | Avant | Après |
|---|---|---|
| `ASTEROID_RADIUS` | `8.` | `16.` |
| `ASTEROID_MAX_ALTITUDE` | `900.` | `3120.` |
| `ASTEROID_CEILING_ALTITUDE` | `1200.` | `3420.` (`+300` au-dessus du max, même convention) |

`ASTEROID_MIN_ALTITUDE` reste `120.` (la demande est d'**épaissir**, pas de
décaler vers le haut).

Docs à recaler dans le même fichier : commentaires de `ASTEROID_RADIUS`,
`ASTEROID_COUNT`, `ASTEROID_GRID_JITTER`, `ASTEROID_MIN/MAX_ALTITUDE`,
`ASTEROID_CEILING_ALTITUDE`, `ASTEROID_ORBIT_PERIOD` (vitesse tangentielle
`≈ 70 u/s` au lieu de `56`), `ASTEROID_ORBIT_PERIOD_VARIATION` (plage
`≈ 48–111 u/s` au lieu de `40–93`).

Docs externes : `AGENTS.md`, `README.md`, `docs/gdd.md`,
`docs/plan-asteroides.md` (note de révision).

## Étapes (chacune finit `cargo c` 0 warning + `cargo t` verts)

1. **Rayon.** `ASTEROID_RADIUS 8 → 16`, doc de la constante. Vérifier que
   `no_two_rocks_overlap` et la doc de `ASTEROID_GRID_JITTER` restent justes.
2. **Hauteur.** `ASTEROID_MAX_ALTITUDE 900 → 3120`, puis
   `ASTEROID_CEILING_ALTITUDE 1200 → 3420`. Vérifier que
   `map_radius_covers_the_asteroid_belt`, `belt_ring_covers_the_rock_band`,
   `altitudes_vary_across_the_band` et `asteroid_never_exceeds_the_ceiling`
   passent sans retouche (ils dérivent des constantes).
3. **Mesure.** Relancer le banc headless :
   `cargo t --release -- --ignored --nocapture asteroid_fixed_step_cost`.
   Attendu : ~850 rochers résidents (au lieu de ~3 840), pas fixe **sous
   0,5 ms**. Consigner le chiffre.
4. **Docs.** `AGENTS.md`, `README.md`, `docs/gdd.md`, `docs/plan-asteroides.md`.

## Pièges concrets

- **Ne pas oublier le plafond.** `ASTEROID_CEILING_ALTITUDE` doit rester
  **au-dessus** de `ASTEROID_MAX_ALTITUDE` : des rochers naissent au max et
  seraient rappelés par `clamp_asteroids_under_the_ceiling` au premier tick.
- **Ne pas toucher `MAP_RADIUS`** : il est dérivé ; le forcer introduirait un
  décalage anneau/cadre que les tests de carte rattraperaient.
- **Ne pas « densifier » pour compenser** : `ASTEROID_COUNT` reste `25 600`,
  décision explicite.
- **Vérifier `ASTEROID_ORBIT_PERIOD`** : à `r_moyen = 6740`, la vitesse
  tangentielle monte à `≈ 70 u/s`. Toujours très en dessous des `450 u/s` du
  joueur, donc rien à retoucher — mais la doc doit dire le bon chiffre.

## Critères de fini

- `cargo c` : exit 0, **0 warning**. `cargo c --features bench` : idem.
- `cargo t` : **tous verts** (dont `no_two_rocks_overlap`,
  `map_radius_covers_the_asteroid_belt`, `belt_ring_covers_the_rock_band`).
- Banc headless : pas fixe < `FIXED_DT` avec une large marge à `25 600`.
- Aucun `cargo r` / fenêtre / capture (règle dure).

## Points ouverts (propriétaire)

- **Rendu exact** : rayon `16` et bande `3000 u` sont des choix de chiffres ; la
  « bonne » taille visuelle se juge à l'œil, ce qu'un agent ne fait pas.
- **Coût GPU** : la ceinture épaisse se voit loin ; le banc est headless, le coût
  de rendu reste à mesurer en fenêtré (`cargo rr --features bench`).
- **Densité ressentie** : à `×0,22`, la ceinture peut paraître clairsemée en vol.
  Si c'est le cas, la compensation est un `ASTEROID_COUNT` plus haut (mécanisme
  déjà en place, aucun code à écrire).
