# Plan — astéroïde doré et monnaie « lingot »

> Nouveau type de rocher, plus gros, gris doré, plus résistant, vivant dans sa
> **propre bande d'altitude**, et une **seconde monnaie** (« lingot ») gagnée en
> le détruisant, dépensée sur un nœud du graphe qui **remplace** l'ancien
> déblocage minerai du lance-grenades.

## Demande

« Ajoute un nouveau type d'astéroïde, plus grand et avec une couleur doré (gris
doré) avec plus d'hp. Ajoute une nouvelle monnaie que l'on récupère en
détruisant ce nouvel astéroïde. »

## Décisions (tranchées en interview)

| Question | Réponse |
|---|---|
| Puits de la monnaie | Nœud du graphe d'améliorations |
| Répartition des dorés | **Bande d'altitude propre**, au-dessus de la ceinture |
| Bande / taille / densité | **3400–4400 u**, plafond **4700**, rayon **30**, **256** dorés |
| PV | **6** (laser long mais viable : 12 s de contact à la base) |
| Gain | **Lingot uniquement** (pas de minerai) |
| Nœud grenade | **Remplace** le déblocage minerai ; `Degat grenade` devient son enfant |
| Effet du nœud | Débloque l'arme **+1 dégât d'explosion** (bonus fixe) |
| Coût du nœud | **Fixe, 1 niveau**, payé en lingots |
| Masse du doré | `∝ r²` → `≈ 3,5e5` |
| Radar | **Anneau unique**, aucun changement de carte |
| Libellé monnaie | `Lingot : N` (ASCII) |

## Ce que ce lot ne fait pas (et pourquoi)

- **Ne touche pas au déblocage par le minerai des autres pistes** (`Degat laser`,
  `Fuel jetpack`, `Oxygene`) : elles restent payées en minerai. Seul le nœud
  grenade change de monnaie.
- **Ne distingue pas les dorés au radar.** L'anneau de ceinture reste unique
  (`map.rs`, `Annulus`) ; la bande dorée est découverte en volant. Décision
  explicite.
- **Ne change pas le nombre de rochers normaux** (`ASTEROID_COUNT = 25 600`) ni
  leur bande (`120–3120`) ni leur taille (`16`) ni leur masse (`1e5`).
- **N'ajoute aucun asset.** Couleur et mesh du doré sont procéduraux
  (`Mesh2d` + `ColorMaterial`), comme le reste (`visuals.rs`).
- **Ne modifie pas la vitesse de projection d'explosion** (`ASTEROID_KNOCK_SPEED`
  reste `400 u/s`, écrite indépendamment de la masse, donc identique pour les
  deux types). Point ouvert plus bas.
- **Pas de sauvegarde** : les lingots vivent en mémoire comme le minerai.
- **Pas de validation visuelle** (règle dure d'`AGENTS.md`) : la teinte exacte du
  « gris doré » reste un point ouvert.

## Contraintes du projet respectées

- **Pas de RNG** : la distribution des dorés est une grille stratifiée jitterée
  (`rand01`), pas un tirage aléatoire.
- **Un seul fichier d'asset** (la police) : aucune texture ajoutée.
- **Textes UI en ASCII pur** (`Lingot : N`, `Lance-grenades`) : la police
  embarquée ne couvre que `U+0020..=U+007E`.
- **Un seul pas physique** (`FIXED_DT = 1/60`), un seul joueur.
- **Streaming conservé** : les dorés passent par le même `AsteroidField` et le
  même rayon de matérialisation (`ASTEROID_STREAM_RADIUS = 1500`).
- `MAP_RADIUS` **dérive** de `ASTEROID_CEILING_ALTITUDE` : monter le plafond
  agrandit la carte automatiquement, aucun réglage manuel.
- Champ de gravité `field_radius = 10000` : la bande dorée culmine à
  `5120 + 4400 = 9520 u` du centre, donc **dans** le champ.

## Le point dur : distinctness du plus grand rayon

La grille garantit deux rochers distincts tant que
`cellule × (1 − 2·jitter) > 2·rayon`, avec `jitter = 0.18` et
`cellule = √(TAU · r_moyen · bande ÷ n)`.

Pour la **bande dorée** (`n = 256`, `bande = 1000 u`,
`r_moyen = 5120 + 3900 = 9020 u`) :

```
cellule      = √(TAU · 9020 · 1000 / 256) ≈ 470 u
distance min = 0,64 × 470                 ≈ 301 u
diamètre                                  = 60 u      ✅ marge ×5
```

La grille dorée est **très aérée** : c'est voulu (cible rare). `GOLD_MIN_ALTITUDE
(3400) > GOLD_RADIUS (30)` ✅ — le bord bas ne mord jamais la surface.

**Recouvrement résiduel** : la butée dure des rochers normaux est à `3420`
(`ASTEROID_CEILING_ALTITUDE`), la bande dorée commence à `3400` : sur `20 u`, un
rocher normal poussé vers le haut peut croiser un doré. Les deux sont solides
(même `TERRAIN_COLLISION_GROUP`), donc c'est sans conséquence — signalé en point
ouvert si l'on veut une séparation stricte (`GOLD_MIN = 3500`).

## Changements

### 1. Monnaie et nœud (`src/game/upgrade.rs`)

- `Inventory` : ajouter `lingots: u32`, `add_lingots(amount)`, `lingots()`.
- Nouveau `enum Currency { Minerals, Lingots }` et
  `SkillNode::currency() -> Currency`. Seul `GrenadeUnlock` renvoie `Lingots` ;
  tous les autres restent `Minerals`.
- `SkillNode::GrenadeUnlock` **change de rôle** (même variante, même position dans
  le graphe) : coût **fixe** payé en **lingots** (`GRENADE_UNLOCK_COST = 3`,
  valeur à trancher, voir points ouverts), `max_level = Some(1)`, et son achat
  débloque l'arme (`grenade_unlocked()` inchangé) **et** ajoute un bonus fixe.
- Nouvelle constante `GRENADE_UNLOCK_DAMAGE_BONUS: f32 = 1.` ; `Bonus` intégré à
  `bonus_grenade_damage()` :
  `GRENADE_DAMAGE_PER_LEVEL · niveau(DegatGrenade) + bonus · niveau(GrenadeUnlock)`.
- `can_afford` / `buy` comparent et débitent le **solde correspondant à la
  devise du nœud** (`balance(Currency)` interne). Un achat refusé ne touche à rien
  (comportement actuel conservé).
- `Degat grenade` garde `GrenadeUnlock` pour prérequis : **aucun changement de
  graphe**, donc `node_offset`/`SkillEdge`/layout UI **inchangés**.

> Interprétation : « remplace le déblocage minerai » = la variante existante
> garde son emplacement, mais sa **devise et son effet** changent. Si tu veux une
> variante d'énumération distincte (ex. `GrenadeLingot`), c'est un renommage — à
> dire avant de commencer.

### 2. HUD (`src/game/ui.rs`)

- `LingotHud` + `lingot_label(n) -> format!("Lingot : {n}")`.
- `spawn_lingot_hud`, troisième compteur sous l'oxygène (nouvel offset
  `LINGOT_HUD_TOP`, au-dessus de `OXYGEN_HUD_TOP`), dans la pile haut-gauche.
- Mise à jour dans `sync_inventory_ui` (le garde `inventory.is_changed()` couvre
  déjà `add_lingots`).
- Test : `lingot_label(0).is_ascii()`.

### 3. Types de rocher (`src/game/asteroid.rs`)

- `enum AsteroidKind { Normal, Gold }` avec méthodes `radius()`, `max_hp()`,
  `mass()`, `ceiling_altitude()`, `orbital_band()`.
- `OrbitalSlot` porte `kind: AsteroidKind` ; `Asteroid` porte aussi `kind`.
- Constantes :
  - `GOLD_ASTEROID_RADIUS = 30.`
  - `GOLD_ASTEROID_MAX_HP = 6.`
  - `GOLD_ASTEROID_MASS = ASTEROID_MASS * (GOLD_ASTEROID_RADIUS / ASTEROID_RADIUS).powi(2)`
    (`≈ 1,16e5`, car `ASTEROID_MASS = 3,3e4`)
  - `GOLD_ASTEROID_COUNT = 256`
  - `GOLD_ASTEROID_MIN_ALTITUDE = 3400.`, `GOLD_ASTEROID_MAX_ALTITUDE = 4400.`,
    `GOLD_ASTEROID_CEILING_ALTITUDE = 4700.`
- `asteroid_slots_with` reste la grille **normale** ; nouvelle
  `gold_slots()` produit la grille de la bande dorée (même algorithme, graines
  **décalées** d'un offset pour ne pas corréler les deux motifs de jeu).
- `AsteroidField::new` concatène les deux listes.
- `MAP_RADIUS` (`map.rs`) dérive déjà de `ASTEROID_CEILING_ALTITUDE` : le mettre
  à jour vers le **maximum** des plafonds (`GOLD_ASTEROID_CEILING_ALTITUDE`).

### 4. Spawn, visuels et flash (`src/game/asteroid.rs`, `src/game/visuals.rs`, `src/game/mining_vfx.rs`)

- `Visuals` : `gold_asteroid_mesh` (polygone de `GOLD_ASTEROID_RADIUS`) et
  `gold_asteroid_material` (gris doré, teinte à trancher).
- `spawn_asteroid` lit `kind` pour le mesh, le matériau, le rayon du collider, la
  masse et les PV initiaux.
- **Correction du piège flash** : `on_asteroid_damaged` (`mining_vfx.rs`) recopie
  aujourd'hui `visuals.asteroid_mesh` — il afficherait un calque à la **mauvaise
  taille** sur un doré. Le corriger pour réutiliser le `Mesh2d` **de l'entité
  touchée** (query `&Mesh2d` dans l'observateur).

### 5. Récompense et plafond par type (`src/game/asteroid.rs`)

- Sur la transition PV → 0 : `Normal` → `add_minerals(1)` ; `Gold` →
  `add_lingots(1)`. Le garde « deux explosions dans la même frame ne comptent pas
  double » est conservé.
- `clamp_asteroids_under_the_ceiling` lit `kind.ceiling_altitude()` au lieu du
  plafond global.
- `Asteroid::for_test()` et `spawn_test_asteroid` reçoivent un `kind`
  (par défaut `Normal`).

### 6. Docs

`AGENTS.md`, `README.md`, `docs/gdd.md` : décrire le type doré, la monnaie, le
nœud. **Corriger au passage le chiffre faux `MAP_RADIUS ≈ 6620`** d'`AGENTS.md`
(il date de l'ancien plafond `1200` ; la vraie valeur actuelle est
`5120 + 3420 + 300 = 8840`, et deviendra `10120` avec le plafond doré).

## Étapes (chacune finit `cargo c` 0 warning + `cargo t` verts)

1. **Monnaie + nœud** (`upgrade.rs` uniquement) : `lingots`, `Currency`,
   `can_afford`/`buy` par devise, bonus du nœud grenade. Tests : achat en
   lingots ; refus sans lingots et solde minerai intact ; `bonus_grenade_damage`
   gagne `+1` à l'achat du nœud ; libellés ASCII.
2. **HUD** : troisième compteur `Lingot : N`. Test ASCII + test de mise à jour.
3. **Type + bande** : `AsteroidKind`, `OrbitalSlot.kind`, grille dorée,
   `AsteroidField` fusionné. Tests : `no_two_rocks_overlap` étendu aux deux
   grilles ; altitudes dorées dans `3400–4400` ; bord bas `> GOLD_RADIUS` ;
   déterminisme ; sens anti-horaire unique ; `MAP_RADIUS` couvre le nouveau
   plafond ; total résident = `25 600 + 256`.
4. **Visuels + flash** : meshes/matériaux dorés, `spawn_asteroid` par type,
   correction du flash. Test : le flash d'un doré prend le mesh du doré (via
   l'entité, pas `visuals.asteroid_mesh`).
5. **Récompense + plafond** : lingot sur kill doré, minerai sur kill normal,
   plafond par type. Tests : kill doré ⇒ `+1` lingot et `0` minerai ; kill normal
   ⇒ `+1` minerai et `0` lingot ; un doré ne dépasse pas `4700` d'altitude.
6. **Mesure + docs** : banc headless (`cargo t --release -- --ignored --nocapture
   asteroid_fixed_step_cost`) pour vérifier que les `256` dorés n'ajoutent pas un
   coût de pas notable ; puis `AGENTS.md`, `README.md`, `docs/gdd.md`.

## Pièges concrets

- **Flash à la mauvaise taille** : `on_asteroid_damaged` codait en dur
  `visuals.asteroid_mesh`. Le corriger **avant** d'ajouter le mesh doré, sinon le
  bug est invisible aux tests actuels.
- **Deux plafonds** : `ASTEROID_CEILING_ALTITUDE` (`3420`) et
  `GOLD_ASTEROID_CEILING_ALTITUDE` (`4700`) sont distincts. La butée dure doit
  lire le plafond **du type**, jamais la constante globale.
- **`MAP_RADIUS`** : ne pas le forcer à la main — il dérive du plafond maximal,
  donc le test `map_radius_covers_the_asteroid_belt` le rattrape si on l'oublie.
- **`GRENADE_UNLOCK_COST` change de sens** (minerai → lingot) : les tests
  `upgrade.rs` qui l'utilisent avec `add_minerals` doivent basculer sur
  `add_lingots`, sinon échec silencieux de sens (le test passerait sur le mauvais
  solde).
- **`Asteroid::for_test()`** et `spawn_test_asteroid` : leur donner un `kind`
  explicite, sinon les tests de physique héritent d'un type par défaut non testé.
- **Streaming** : `resident` reste un `Option<Entity>` par slot, mais chaque slot
  porte désormais son `kind` — ne pas oublier de le propager au respawn.
- **`two_explosions_are_needed_to_destroy`** ne concerne que le type normal : ne
  pas le réutiliser pour le doré (6 PV).
- **Textes ASCII** : `Lingot`, `Lance-grenades` — pas d'accent.

## Critères de fini

- `cargo c` : exit 0, **0 warning**. `cargo c --features bench` : idem.
- `cargo t` : **tous verts**, dont :
  - les tests existants de la ceinture normale **inchangés** dans leurs valeurs
    (`ASTEROID_COUNT`, bande `120–3120`, rayon `16`, `2 PV`) ;
  - un type doré de rayon `30`, `6 PV`, bande `3400–4400`, masse `≈ 3,5e5` ;
  - détruire un doré crédite **1 lingot** et **0 minerai** ;
  - détruire un normal crédite **1 minerai** et **0 lingot** ;
  - le nœud grenade se paie en lingots (coût fixe, 1 niveau), débloque l'arme et
    ajoute `+1` dégât d'explosion ;
  - le HUD affiche `Lingot : N` et reste ASCII.
- Banc headless : pas fixe < `FIXED_DT` avec marge.
- Aucun `cargo r` / fenêtre / capture (règle dure).

## Points ouverts (propriétaire)

- **Teinte exacte du gris doré** : proposition de départ
  `Color::srgb(0.72, 0.62, 0.32)` ; la « bonne » couleur se juge à l'œil, ce
  qu'un agent ne fait pas.
- **Coût en lingots du nœud** : `3` proposé (miroir de l'ancien coût minerai).
  À `1` lingot par doré et `256` dorés, c'est très bon marché — à relever si l'on
  veut un palier.
- **Recouvrement `3400` / `3420`** : garder la bande choisie, ou passer
  `GOLD_MIN_ALTITUDE` à `3500` pour une séparation stricte de la ceinture
  normale.
- **Projection d'explosion du doré** : `ASTEROID_KNOCK_SPEED` est une vitesse
  écrite (indépendante de la masse), donc le doré vole comme un normal malgré sa
  masse `∝ r²`. À trancher si l'on veut un doré plus inerte.
- **Accessibilité** : la bande dorée commence à `3400`, soit `≈ 1280 u` au-dessus
  du sommet de la ceinture normale (`3120`). Le trajet consomme du fuel de
  jetpack (rechargeable sur les rochers normaux) et de l'oxygène (consommé sur la
  planète). À vérifier en jeu, hors du périmètre de l'agent.
