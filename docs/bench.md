# Banc : combien d'astéroïdes le jeu encaisse

Scène de test pour trouver **le nombre maximal d'astéroïdes qui tient 60 fps**
(`frame_time ≤ 16.6 ms`) sur le jeu complet, dans sa répartition actuelle.

La mesure est faite **par toi**, jamais par un agent : `AGENTS.md` interdit à
l'agent de lancer le jeu, d'ouvrir une fenêtre ou de prendre une capture. Le banc
fournit le montage et les chiffres ; tu lances et tu lis.

## Lancer

```bash
# Le niveau livré (1280 rochers), sans rien changer :
cargo rr --features bench

# Un total arbitraire :
cargo rr --features bench -- --asteroids 1280
```

- `--asteroids N` fixe le **total** de rochers. Le ratio livré (`75 %` en amas,
  `25 %` en solitaires) et la taille d'amas (`10`) sont conservés : seul le
  nombre d'amas grandit. `N = 1280` redonne exactement le niveau actuel.
- La feature `bench` est **désactivée par défaut** : `cargo c` / `cargo t` (la
  Definition of Done) ne compilent pas une ligne du banc.
- Toujours lancer en **release** (`rr`). En dev, notre crate est à `opt-level = 0`
  et le chiffre ne reflète pas le jeu livré.
- Au-delà de `50 000` rochers, la demande est ramenée au plafond avec un
  avertissement (les graines `u32` de la distribution se tronqueraient).

## Balayer plusieurs totaux

Le total est **fixé au lancement** : on relance pour chaque point de la courbe.
Le build release n'est refait qu'une fois.

```bash
for n in 1280 2560 5120 10240; do
  echo "=== $n rochers ==="
  cargo rr --features bench -- --asteroids "$n"
done
```

## Lire la sortie

Une ligne par seconde :

```
bench : 1280 rochers demandés -> 1280 réels (96 amas × 10 + 320 solitaires), vsync coupé
fps 92.4 | frame 10.8ms | max 17.2ms | entities 4236 | fixed-step 1.7ms
```

- **`max`** : le plus long frame time de la seconde écoulée, remis à zéro à
  chaque rapport. **C'est le chiffre qui décide** : `frame` est lissé et cache
  les pics, or une seule frame à `25 ms` fait rater les 60 fps. Le seuil est
  `max ≤ 16.6 ms`.
- **`fps` / `frame`** : la tendance. `frame` lissé sert surtout à situer la
  courbe ; c'est `max` qu'on lit pour trancher.
- **`entities`** : compte environ **3 entités par rocher** — le rocher plus ses
  deux points de carte (carte plein écran et minimap, `src/game/map.rs`). À
  `N = 1280`, attends ~`4200` entités (le reste est le joueur, la planète, les
  projectiles, les particules Hanabi).
- **`fixed-step`** : le temps CPU du pas fixe (orbite + Avian + butée de
  plafond). C'est le chiffre qui **attribue la limite** : s'il reste petit quand
  `frame` explose, le mur est le **rendu** ; s'il monte vers `16.6 ms`, c'est la
  **physique**.

## Mesurer le pire cas

Le `max` global d'un vol calme ne dit rien : le coût dépend de ce qui est à
l'écran. Pour trouver le plafond réel :

1. voler **au-dessus d'un amas dense** (les rochers serrés coûtent plus que les
   solitaires) ;
2. **tirer en continu** — grenades, donc explosions Hanabi, le vrai pic ;
3. tenir ~`15 s` et lire les `max` sur plusieurs lignes, pas la première ;
4. retenir le pire `max` de la série.

## Pièges de lecture

1. **Vsync coupé.** Le banc force `PresentMode::AutoNoVsync` (le mode normal du
   jeu garde `AutoVsync`). Avec le vsync, le frame time est plafonné au
   rafraîchissement de l'écran et la courbe se lit en marches illisibles.
2. **Falaise du pas fixe.** Si une frame dépasse `FIXED_DT`, Bevy exécute
   **plusieurs** pas fixes dans cette frame : le coût grossit d'autant. La chute
   est une falaise, pas une pente — le `N` maximal se lit **juste avant** la
   falaise.
3. **Ce qui est dans le champ.** La caméra suit le joueur ; le nombre de rochers
   réellement rendus dépend de ce qui est à l'écran. Un même `N` peut tenir ou
   lâcher selon la position du joueur. Bouge pour balayer les zones peuplées.

## Revenir en arrière

Le banc est isolé dans `src/bench.rs` (feature `bench`) et le plan de spawn dans
`src/game/asteroid.rs`. Aucun fichier de jeu n'est modifié autrement que par le
passage d'un `AsteroidSpawnPlan` à `spawn_asteroids`. Retirer la feature et le
module suffit à revenir au jeu livré.
