# Plan — Bac à sable « gravité à la Outer Wilds » (feature `sandbox`)

Statut : **implémenté** (M0–M7) ; **vue carte** (§13, M8–M10) **implémentée** ;
lot **v4 transport** (§12, M7) **implémenté** ; **vaisseau** (§14, M11–M13)
**implémenté**. Branche `outer-wilds-gravity`.
Version du plan : 6 — modèle de gravité **réécrit d'après le code décompilé
d'Outer Wilds** (§5bis, v3), correctif **transport / détection de sol** (§12,
v4), **vue carte zoomable `M`** (§13, v5), puis **vaisseau pilotable `F`**
(§14, v6).

## 1. Objectif

Construire, **derrière une feature Cargo `sandbox`**, un monde à **gravité
radiale multi-corps** inspiré d'Outer Wilds : un soleil, des planètes et une
lune **sur rails** (orbites analytiques, cinématiques), et un joueur **corps
dynamique Avian** soumis à la **somme des champs** de tous les corps à portée,
dont la **magnitude décroît avec la distance** (loi de puissance).

Le code du jeu livré (`GamePlugin`, oxygène, vaisseau-salle, astéroïdes, armes,
radar, upgrades) **n'est pas touché** : sans la feature, le binaire et les tests
sont inchangés.

## 2. Ce que ce lot NE fait PAS

Écarté explicitement, pour ne pas laisser croire que c'est couvert :

- **Aucune** des mécaniques existantes : pas d'oxygène, pas de salle-vaisseau,
  pas de téléport `T`, pas d'astéroïdes, pas d'armes, pas de radar/minimap, pas
  de menu d'améliorations.
- **Le vaisseau du jeu livré** (`src/game/ship.rs`, une salle statique avec son
téléport `T`) n'est **pas** touché. Le **vaisseau volant** du bac à sable est un
objet **différent**, ajouté par le lot §14 (M11–M13) : les deux n'ont rien à
voir et ne partagent aucun code.
- **Pas de système de volumes à priorité** (`PriorityVolume` d'OW) : ce lot
  remplace la sélection dominante par une **somme vectorielle** (décision §3).
  Il n'y a donc **ni priorité, ni hystérésis, ni `_alignmentRadius`**.
- **Pas de f64**, **pas de rewind/replay**, **pas de `SimTime`** : on garde
  `Time<Fixed>` f32 (voir §5.1). Aucune feature Avian ajoutée, donc aucun hash de
  build ne change et Bevy n'est pas recompilé.
- **Pas de terrain polaire, pas d'éditeur de relief, pas de fond étoilé, pas
  d'atmosphère, pas de CCD.**
- **Pas d'orbites elliptiques** dans ce lot : rails circulaires (voir §5.2).
- **Pas de forces fictives** (Coriolis / centrifuge, `FicticiousForceDetector`) :
  le référentiel reste inertiel, l'héritage de vitesse fait le travail (§5.3).

## 3. Décisions arbitrées (interview)

| Sujet | Décision (v3, après analyse du décompilé) |
|---|---|
| Isolation | Feature Cargo **`sandbox`** ; le jeu normal reste intact. |
| Courbe de gravité | **Loi de puissance OW** : `a = mu/d^p` au-delà de la surface, bande constante sous la surface, fondu linéaire vers un plancher. **Continue partout** (plus de marche). |
| Portée du monde | **Multi-corps** : soleil + planètes + lune. |
| Champ multi-corps | **Somme vectorielle de tous les corps** à portée. Ni dominant, ni hystérésis. |
| Portée d'un champ | **`field_radius` fini** (le « volume » d'OW) ; au-delà, contribution nulle. `field_radius >> surface_radius` pour que la frontière soit négligeable. |
| Direction du « haut » | **`-normalize(a_net)`**, actif seulement si `|a_net| > seuil`. Sinon l'orientation est **figée** (zéro-g). |
| Alignement | **Taux borné en deg/s** (5 → 150 selon l'angle restant), comme `AlignPlayerWithForce`. |
| Rails | **Circulaires** d'abord (pas de solveur de Kepler). |
| Contrôleur joueur | **Neuf et minimal** (marche/saut le long de la verticale locale) ; on ne réutilise pas `game::player`. |
| Validation | **Aucune validation visuelle** : tout se prouve en test headless. |
| Référentiel joueur | **Dynamique + héritage de vitesse** au contact (pas d'ancrage local, pas de forces fictives). |
| Temps | `Time<Fixed>` **f32**, pas de rewind. |
| Soleil | **Attire** (champ large et faible) : le vide interstellaire n'est pas une chute libre infinie. |

> **Pourquoi la v2 a changé.** La v2 imposait une **force constante** et un
> **attracteur unique + hystérésis**. En jeu, cela produisait un **à-coup** :
> dès que le joueur entre dans le champ de la lune, l'accélération passe
> d'un coup de « plein vers la planète » à « plein vers la lune », et le « haut »
> se retourne. C'est le contraire du ressenti d'OW, où la magnitude décroît
> continûment et où l'alignement est à vitesse bornée. La v3 corrige les deux.

## 4. Contraintes du projet respectées

- Un pas physique par `FixedUpdate` (`FIXED_DT = 1/60`, `src/physics.rs`) ;
  Avian intègre dans `FixedPostUpdate`. Le gameplay écrit ses intentions dans
  `FixedUpdate`.
- `Gravity(Vec2::ZERO)` global reste en place : la seule gravité est celle des
  corps (déjà fait par `PhysicsPlugin`).
- Rendu **pixel-perfect** via le canvas existant ; placeholders `Mesh2d` +
  `ColorMaterial` procéduraux, **aucun asset** ajouté (le projet n'a que la
  police).
- Un seul flux d'entrée (`LocalInput`) et un seul joueur.
- **Aucune validation visuelle par l'agent** : tout critère se prouve en test
  headless (`fixed_step`) ou en invariant lisible.
- La feature `sandbox` suit le modèle de `bench` : c'est une feature **de notre
  crate**, la liste de features de `bevy`/`avian2d` n'est jamais modifiée.

## 5. Modèle technique

### 5.1 Temps et rails

- Pas de ressource d'horloge maison : on lit `Res<Time>` dans `FixedUpdate`
  (c'est `Time<Fixed>`), donc `time.elapsed_secs()`.
- Un corps céleste porte :
  - `CelestialBody { surface_acceleration, upper_surface_radius, lower_surface_radius, cutoff_radius, cutoff_acceleration, field_radius, falloff_exponent }` ;
  - `RailOrbit { parent, orbit_radius, period, phase0 }` (circulaire) ;
  - `Spin { angular_velocity, angle0 }`.
- **Fonction pure testable** :
  `RailOrbit::local_offset(t) = orbit_radius * (cos(phase0 + 2π·t/period), sin(...))`
  et sa dérivée analytique (vitesse tangentielle de norme `2π·orbit_radius/period`).
- Position absolue = position du parent + offset local. La hiérarchie est
  résolue **parent d'abord** (le soleil n'a pas de `RailOrbit` ; une profondeur
  précalculée au spawn ordonne le reste — soleil `0`, planètes `1`, lune `2`).
- Chaque corps est `RigidBody::Kinematic` : `advance_orbits` écrit `Position`
  **et** `LinearVelocity` (valeur analytique) pour que les contacts voient la
  bonne vitesse relative, et `Rotation`/`AngularVelocity` pour le spin.

### 5.2 Gravité subie : **somme des champs, loi de puissance OW**

`CelestialBody::acceleration_at(point) -> Vec2`, **fonction pure** calquée sur
`GravityVolume.CalculateGravityMagnitude` :

```
d = |point - centre|
p = falloff_exponent            (2 = 1/r²)
mu = surface_acceleration * upper_surface_radius^p

d > field_radius              -> 0
upper_surface_radius < d      -> mu / d^p
lower_surface_radius < d ≤ …  -> surface_acceleration
cutoff_radius < d ≤ lower     -> lerp(surface_acceleration → cutoff_acceleration)
d ≤ cutoff_radius             -> cutoff_acceleration
direction = normalize(centre - point)
```

Deux propriétés qui **garantissent l'absence d'à-coup** :

- `a(d)` est **continue** partout : `mu / R_surf^p = surface_acceleration` par
  construction de `mu` ; le fondu part de `surface_acceleration` et arrive à
  `cutoff_acceleration` ; au-delà de `field_radius` la valeur est
  `mu / field_radius^p`, **petite** parce que `field_radius >> R_surf`.
- `a(d)` **décroît** avec la distance : on approche un corps progressivement, on
  n'est jamais « pris d'un coup ».

`apply_gravity` (FixedUpdate, **après** `advance_orbits`) :

1. remet `ConstantLinearAcceleration` à **zéro** pour tous les receveurs (elle
   **persiste** d'un tick à l'autre, comme `ConstantForce` dans
   `game::gravity` — l'oublier fait diverger la vitesse) ;
2. somme `acceleration_at` de **tous** les corps (pas de sélection, pas
   d'hystérésis) — le vecteur résultant *glisse* continûment d'un corps à
   l'autre ;
3. écrit le résultat dans `ConstantLinearAcceleration`.

`mu` par corps se lit **`surface_acceleration * upper_surface_radius^p`** :
l'accélération au sol est donc directement `surface_acceleration`, ce qui rend
les valeurs de `setup.rs` lisibles (« 700 u/s² au sol de la planète A »).

### 5.3 Référentiel du joueur (dynamique + héritage)

- Le contrôleur est **neuf et minimal** : `game::player` (oxygène, jetpack,
  armes, transport, etc.) n'est pas réutilisé. On garde seulement sa recette
  technique : capsule dynamique, verticale locale, rayoncast de sol.
- Le joueur reste `RigidBody::Dynamic` ; il porte `GravityReceiver` et un
  marqueur `SandboxPlayer`.
- **Verticale locale** : `up = -normalize(a_net)` (l'opposé de l'accélération
  nette). Deux garde-fous :
  - si `|a_net| <= FIELD_STRENGTH_THRESHOLD`, on **fige** l'orientation courante
    (zéro-g) — au point neutre entre deux corps, `|a_net| → 0` et
    `normalize(0)` est indéfini (risque de NaN) ;
  - la rotation ne **snappe** pas : elle suit la cible à une **vitesse bornée en
    deg/s**, `DEGREES_PER_SECOND` interpolée entre `5` (déjà aligné) et `150`
    (très désaligné) selon l'angle restant — même schéma que
    `AlignPlayerWithForce.StartAlignment`.
- Détection de sol : rayoncast le long de la verticale locale (même motif que
  `game::player`, `Dir2` + `SpatialQuery`), sur les colliders `SOLID`. La bande
  de détection est **étroite** (`target_distance` ~1–2 u) ; la tolérance au saut
  est un **`coyote_time` explicite**, pas une bande large (correctif v4, §12).
- Transport : quand le joueur touche un corps, on **hérite** de la vitesse du
  point de contact, `v_surface = v_corps_linéaire + ω_corps × r` (en 2D,
  `ω × r = ω · perp(r)`), en préservant la composante normale (saut). C'est ce
  qui l'empêche de glisser sur une planète qui orbite et tourne.
  **Correctif v4** : cet héritage est **mémorisé** — hors sol on **garde** la
  dernière valeur au lieu de la remettre à zéro. Sans cela, quitter la bande de
  détection retire ~220 u/s en un tick (voir §12).

### 5.4 Caméra

- Caméra radiale : `up = -normalize(a_net)` (via la `Rotation` du joueur, déjà
  bornée en deg/s), translation = joueur. Réutilise le montage canvas existant
  (rendu dans `SceneImage`), mais **son propre** système de suivi (le
  `GameCameraPlugin` du jeu observe `game::player::Player`, qui n'existe pas ici).

## 5bis. Ce que fait réellement Outer Wilds (source : `~/Games/outerwilds-decomp`)

Analyse du code décompilé, qui fonde la v3 :

- **`GravityVolume.CalculateGravityMagnitude(d)`** (`Assembly-CSharp/GravityVolume.cs`,
  ~l.100) : `mu / d^p` au-delà de `_upperSurfaceRadius`, `_surfaceAcceleration`
  dans la bande basse, `Lerp(_surfaceAcceleration, _cutoffAcceleration, t)` entre
  `_cutoffRadius` et `_lowerSurfaceRadius`, `_cutoffAcceleration` en dessous. Le
  paramètre `_falloffType` vaut `linear` (p = 1) ou `inverseSquared` (p = 2).
  **Aucune force constante** dans le champ lointain.
- **`PriorityDetector` / `PriorityVolume`** : les volumes ont `_layer` et
  `_priority` ; seul le plus haut **prioritaire** à portée contribue, les
  ex æquo **s'additionnent** (`ForceDetector.AccumulateAcceleration`). Il n'y a
  **pas d'hystérésis** : la douceur vient de la magnitude continue, pas du choix.
- **`ForceApplier`** : la somme est ajoutée telle quelle (`AddAcceleration`),
  **sans lissage temporel**. Tout le « naturel » vient donc de la courbe.
- **`AlignmentForceDetector` + `AlignWithForce`** : l'alignement est un canal
  **séparé** de l'accélération nette (`_aligmentAccel`), filtré par
  `GetAffectsAlignment` (rayon) et par priorité d'alignement.
- **`AlignPlayerWithForce`** : rotation vers la verticale à **vitesse bornée en
  deg/s** (`_degreesPerSecond`, `Mathf.Lerp(150f, 5f, t)`), plus un **ressort
  amorti** (`_airWobbleSpring2D`) pour le flottement en vol.
- **`FicticiousForceDetector`** : Coriolis + centrifuge pour un repère
  non inertiel — **écarté** ici (le joueur reste dans un repère inertiel).

Ce que la v3 **reprend** : la courbe de magnitude et l'alignement à vitesse
bornée. Ce qu'elle **écarte volontairement** : le système de priorités (remplacé
par une somme pure, plus simple et tout aussi continue) et les forces fictives.

## 6. Architecture (fichiers)

Nouveau module, compilé seulement sous la feature :

```
src/sandbox/
  mod.rs        SandboxPlugin, composants partagés, ressources
  orbit.rs      CelestialBody (+ acceleration_at), RailOrbit, Spin, advance_orbits
  gravity.rs    GravityReceiver, acceleration_at (pur), apply_gravity
  player.rs     SandboxPlayer, survol du sol, alignement borné, héritage de vitesse
  camera.rs     SandboxCamera, follow radial
  setup.rs      soleil + 2 planètes + 1 lune + spawn du joueur
```

Modifications minimales :

- `Cargo.toml` : `sandbox = []` dans `[features]`.
- `src/main.rs` : `#[cfg(feature = "sandbox")] mod sandbox;` et, dans `build`,
  brancher `SandboxPlugin` **à la place** de `GamePlugin` quand la feature est
  active (canvas/physique/input restent).

## 7. Jalons (chacun finit vert)

Chaque jalon se vérifie par
`cargo c` **et** `cargo c --features sandbox` (idem `cargo t`), 0 warning.
**Tous réalisés** :

- **M0 — Squelette.** Feature `sandbox`, `SandboxPlugin` vide, `main` branche.
- **M1 — Rails.** `CelestialBody`/`RailOrbit`/`Spin`, `advance_orbits`
  (`FixedUpdate`, set `SandboxSet::Orbits`). Tests : `local_offset` et sa
  vitesse sont une fonction pure du temps.
- **M2 — Courbe de gravité (v3).** `acceleration_at` pure : `mu/d^p`,
  continuité en `R_surf`, bande constante, fondu vers le plancher, décroissance
  avec la distance, nul au-delà de `field_radius`. Tests de **continuité** et de
  **monotonie** (pas de marche).
- **M3 — Somme multi-corps (v3).** `GravityReceiver` (`#[require(ConstantLinearAcceleration)]`)
  + `apply_gravity` qui **somme** tous les champs. Test : deux corps symétriques
  s'annulent ; déplacer un corps fait **glisser** la direction sans discontinuité.
- **M4 — Joueur.** Capsule dynamique, alignement **à vitesse bornée** avec seuil
  de champ, rayoncast de sol (`update_grounded`), héritage de vitesse
  (`surface_velocity` = `v + ω×r`). Tests : `a_net` nul ⇒ orientation figée
  (pas de NaN) ; translation pure / rotation pure de `surface_velocity` ;
  joueur transporté par un support mobile.
- **M5 — Monde.** `setup_world` : soleil + 2 planètes + lune, caméra radiale
  (`SandboxCameraPlugin`). Test : l'app se monte sans conflit de requêtes.
- **M6 — Réécriture OW (ce lot).** Modèle v3 (§5.2/§5.3), valeurs de `setup.rs`
  repensées en `surface_acceleration` / rayons / `falloff_exponent`.
- **M7 — Transport continu (v4, §12).** Mémoire de `carried` + coyote time +
  bande de détection nette. Test de **continuité de la vitesse** (aucun saut
  au-delà de `accélération_max · FIXED_DT` par tick) et conservation de l'élan
  en quittant une plateforme mobile. **Vérifié** : le test de continuité échoue
  sur le code v3 réintroduit (`|Δv| = 223,9` contre une borne de `23,4`).

Vérification :

```text
cargo c   && cargo t                        # jeu livré, inchangé
cargo c                                    # 0 warning
cargo c --features sandbox && cargo t --features sandbox   # bac à sable
```

## 8. Pièges concrets

- **`ConstantLinearAcceleration` persiste** : sans remise à zéro par tick, la
  vitesse diverge linéairement. Test dédié.
- **Point neutre (Lagrange)** : entre deux corps, `a_net → 0`, donc
  `normalize(a_net)` est indéfini. Il **faut** le seuil
  `FIELD_STRENGTH_THRESHOLD` et figer l'orientation en dessous, sous peine de
  NaN/oscillation. Test dédié.
- **Singularité en `d → 0`** : `mu/d^p` diverge au centre. La bande de fondu
  (`d ≤ lower_surface_radius → surface_acceleration`, puis plancher) borne
  l'accélération, exactement comme OW. Ne jamais évaluer la loi de puissance
  sous `upper_surface_radius`.
- **`field_radius >> surface_radius`** : c'est la condition pour que la
  frontière `mu/field_radius^p` soit négligeable. Un `field_radius` trop proche
  de la surface réintroduit une marche perceptible.
- **f32** : garder les distances sous ~`1e5` (le jeu vit déjà à `1e4`). `mu/d^p`
  avec `p = 2` et de grandes distances reste dans la plage f32.
- **Corps kinematic déplacés par téléport** : écrire `Position` **et**
  `LinearVelocity` de façon cohérente, sinon un corps posé dessus est éjecté ou
  traverse.
- **Ordre des systèmes** dans le même tick fixe : `advance_orbits` →
  `apply_gravity` → `update_grounded` → `player_control`, tous avant Avian
  (`FixedPostUpdate`). Un ordre inversé fait lire une pose périmée.
- **Feature non compilée par défaut** : `cargo c`/`cargo t` ne voient **pas** le
  sandbox. Il faut explicitement `--features sandbox` (même schéma que `bench`,
  cf. `docs/bench.md`).

## 9. Critères de fini (vérifiables)

- `cargo c` et `cargo t` verts, 0 warning (jeu livré **inchangé**).
- `cargo c --features sandbox` et `cargo t --features sandbox` verts, 0 warning.
- Tests présents et verts pour :
  - fonction pure du rail (`local_offset`, `local_velocity`) ;
  - **continuité de `a(d)`** en `R_surf` et en `R_low` (comparaison à la limite) ;
  - **décroissance** de `a(d)` avec la distance (monotonie) ;
  - `a = 0` au-delà de `field_radius` et valeur **petite** à la frontière ;
  - **somme** : deux corps opposés s'annulent, un seul contribue s'il est seul ;
  - **pas de NaN** au point neutre (orientation figée sous le seuil) ;
  - héritage de vitesse au sol (translation et rotation) et conservation à la
    perte de contact ;
  - **continuité de la vitesse** (v4) : sur un saut complet depuis une planète
    en orbite **et** en rotation, `|v(t+1) - v(t)|` reste borné par
    `accélération_max · FIXED_DT` — aucun saut de `carried` ;
  - **coyote time** (v4) : un saut reste possible juste après la perte de
    contact, mais `carried` n'est **pas** ravivé par le coyote ;
  - caméra radiale.
- Aucun fichier d'asset ajouté ; `GamePlugin` et ses systèmes non modifiés.
- Aucune validation visuelle par l'agent.

## 10. Points ouverts (laissés à trancher, pas décidés ici)

1. **Échelle et valeurs** (rayons, périodes, `surface_acceleration`,
   `falloff_exponent`, portée des champs) : propositions de départ dans
   `setup.rs`, **non validées visuellement** par l'agent — le propriétaire
   tranchera au feeling, en jeu.

   État courant : les trois corps telluriques ont été **agrandis ×2** (planète A
   `600 → 1 200`, planète B `440 → 880`, lune `180 → 360`), avec leur
   `field_radius` (`×2` aussi, le champ étant une propriété du corps) mais **sans
   toucher aux orbites ni à `surface_acceleration`** : on agrandit les planètes,
   pas le système, et la gravité **au sol** ne change pas. Deux conséquences
   assumées : le champ *à distance* est `×4` (`mu = a_surf · R²`, un corps plus
   gros est plus massif), et la vitesse de surface due au spin double
   (`v = ω·R`). Les invariants du montage (`moon_orbit_clears_planet_a`,
   `planets_do_not_cross`, `the_player_settles_on_the_planet_surface`) bornent la
   croissance : un rayon porté à `5 000` en fait tomber cinq.
2. **Frontière de `field_radius`** : la loi de puissance laisse une petite marche
   `mu/field_radius^p` au bord du volume. On la rend négligeable par construction
   (`field_radius >> surface_radius`) ; un fondu à support compact (la « fenêtre »
   écartée en interview) la supprimerait complètement si le ressenti l'exige.
3. **Ressort amorti d'oscillation** (`_airWobbleSpring2D` d'OW) non repris : le
   taux borné suffit pour ce lot ; à ajouter si le flottement manque.
4. **Rails elliptiques** (`RailOrbit` en enum + solveur de Kepler) : lot suivant
   éventuel.
5. **Système de priorités de volumes** (`PriorityVolume`) si un jour on veut des
   zones de gravité locales (cristaux, `GravityCannon`, `DreamWorldGravity`) :
   lot suivant éventuel.

## 11. Sources du rapport initial — statut

- Les affirmations « planètes sur rails » sont **retenues**.
- Les affirmations sur les versions (Avian 0.7 / Bevy 0.18-0.19) étaient fausses ;
  corrigées par lecture de `Cargo.toml`.
- La v2 affirmait que la courbe du **projet** était `1/r²` : faux
  (`src/game/gravity.rs` utilise une force constante). C'était bien la
  **modélisation sandbox** qui était constante ; la v3 la remplace par une loi de
  puissance calquée sur le décompilé.
- Les APIs citées (`GravityScale`, `ConstantForce`, `ConstantLinearAcceleration`,
  `SweptCcd`) **existent bien** en avian2d 0.8.0 (vérifié dans le registre).

## 12. Lot correctif v4 — transport et détection de sol — implémenté (M7)

### 12.1 Symptôme rapporté (propriétaire)

« Parfois je saute et décolle à peine de la surface de la planète, ou bien je
décolle vite et je ne vois plus la planète à l'écran. »

### 12.2 Diagnostic (mesuré, headless)

Trace d'un saut sur la planète A (60 Hz fixe, aucun rendu). `r = |joueur −
centre planète A|` :

```text
t= 29 r=164.1 |v|=202.5 v=(-65.0, 191.8) carried=(-70.5, 197.7) grounded=true
t= 30 r=167.5 |v|=409.7 v=(-88.7, 400.0) carried=(-70.7, 197.3) grounded=true   <- saut
t= 33 r=176.9 |v|=381.6                                          grounded=true
t= 34 r=176.3 |v|=166.7 carried=(0,0)                            grounded=false  <- perd ~215 u/s
t= 38 r=175.8 |v|=337.7                                          grounded=true   <- les reprend
t= 39 r=174.5 |v|=122.4                                          grounded=false  <- les reperd
```

Deux faits se combinent.

1. **`carried` est comparable au saut.** La planète A orbite le soleil à
   `2π·3000 / 90 ≈ 209 u/s` et tourne à `0.4 rad/s` (`≈ 66 u/s` à `r ≈ 164`) :
   `|carried| ≈ 220 u/s`, soit exactement `JUMP_SPEED`.
2. **`grounded` bascule dans une bande épaisse.** `update_grounded` passe
   `ShapeCastConfig { max_distance: 0.5, target_distance: 8.0, .. }`. Avian
   documente `target_distance` comme « la séparation à laquelle les formes sont
   considérées comme en impact »
   (`avian2d/src/spatial_query/shape_caster.rs:120`). Mesure : `grounded` reste
   vrai jusqu'à `r ≈ 175`, soit ~13 u au-dessus du contact.

`player_control` **retire** `player.carried` au début du tick et ne le
**réajoute** que si le joueur est *encore* au sol. À chaque fermeture de la
bande, le joueur subit donc une **marche de vitesse de ~220 u/s en un seul
tick** ; et comme il retombe dans la bande, `grounded` oscille — un **cycle
limite** :

- **« décolle à peine »** : un saut franc atteint `r ≈ 198` (`220² / (2·700)`
  au-dessus de `r ≈ 164`), mais la composante verticale de `carried`
  (~195 u/s) est retirée en vol → apogée mesuré `r ≈ 177` (le saut est plus que
  divisé par deux, et le joueur reste collé à la bande) ;
- **« décolle vite, je ne vois plus la planète »** : selon la phase, le joueur
  sort de la bande avec ~340 u/s (mesuré aux `t=38, 41, 43, 45`) ; une fois en
  l'air il **cesse d'hériter** des ~209 u/s orbitaux, la planète file, la caméra
  suit le joueur → la planète quitte l'écran.

Le mécanisme est pire près de la lune : `carried` y vaut la vitesse de la lune
(`209 + 262 ≈ 471 u/s`), donc des marches de ~470 u/s.

**Vérifié et NON cause** : `advance_orbits` lit `Res<Time>` — correct, car
`run_fixed_main_schedule` fait `*Time = Time<Fixed>().as_generic()` pendant
`FixedMain` (`bevy_time/src/fixed.rs:252`). La somme des champs (§5.2) est
continue. La caméra suit et tourne correctement.

### 12.3 Décisions (interview v4)

1. **Transport — mémoire de `carried`.** On n'actualise `carried` que **posé** ;
   hors sol, on **garde** la dernière valeur au lieu de la remettre à zéro. Le
   `−carried` puis `+carried` devient un **no-op** en vol : plus de marche, et
   l'élan est réellement conservé (c'était l'intention du commentaire). Un
   `carried` périmé persiste jusqu'au prochain support : c'est l'inertie voulue.
2. **Détection de sol — bande nette + coyote time explicite.** `target_distance`
   réduit (~1–2 u) pour un contact franc ; la tolérance au saut devient un
   **`coyote_time` réglable**, découplé du rayon de détection.
3. **Livrable** : ce plan d'abord, puis implémentation (même branche).

### 12.4 Implémentation (faite)

- `src/sandbox/player.rs`
  - `SandboxPlayer { grounded, carried, holding_jump, coyote }`.
  - `update_grounded` : `ShapeCastConfig { max_distance: GROUND_CAST_MAX_DISTANCE = 1., target_distance: GROUND_CAST_TARGET_DISTANCE = 1.5, .. }`
    → bande **~2,5 u** (contre ~13 u). Si contact → `grounded = Some(e)` et
    `coyote = COYOTE_TIME = 0.1 s` ; sinon → `grounded = None` et
    `coyote = (coyote − FIXED_DT).max(0.)`.
  - `player_control` :
    - saut si `grounded.is_some() || coyote > 0.` et `!holding_jump` ; le saut
      **consomme** le coyote (`player.coyote = 0.`) ;
    - `carried` n'est réécrit **que** si `grounded` (accès au support), sinon
      **conservé** — plus de `map_or(Vec2::ZERO, …)`.
- Aucun changement de `SandboxSet`, ni de l'ordre `Orbits → Gravity → Player`.
- Tests ajoutés : `jumping_does_not_step_the_velocity` (§12.7),
  `jumping_from_a_moving_support_keeps_the_tangential_velocity`,
  `coyote_time_allows_a_jump_just_after_losing_the_ground`.

### 12.5 Pièges du lot

- **Ne pas** revenir à `map_or(Vec2::ZERO, …)` : c'est précisément la marche.
- Le coyote time ne doit **pas** raviver `carried` : c'est un délai de **saut**,
  pas un contact.
- Une bande trop étroite fait scintiller `grounded` sur une surface bombée ou en
  mouvement : le coyote time absorbe le scintillement côté **saut**, et
  `carried` survit de toute façon (mémoire).
- Le support peut disparaître (lune hors du rayon de streaming, entité
  désinsérée) : `supports.get` échoue → on **garde** `carried`.

### 12.6 Jalons du lot v4 — **M7 fait**

- **M7 — Transport continu.** Mémoire de `carried` + coyote time + bande nette.
  Tests : la vitesse du joueur ne fait **aucun saut** au-delà de
  `accélération_max · FIXED_DT` (invariant de Lipschitz) sur un saut complet ;
  sauter d'une plateforme mobile **conserve** la vitesse tangentielle ; un
  contact franc donne `grounded = Some` et le coyote time autorise un saut juste
  après la perte de contact, mais **pas** un `carried` ravivé.

### 12.7 Critères de fini du lot v4 — **remplis**

- Les invariants de §9 restent verts.
- Nouveau test de **continuité de la vitesse** (`|Δv| ≤ borne · FIXED_DT` à
  chaque tick) sur un saut depuis une planète en orbite **et** en rotation ; il
  **échoue** sur le code v3.
- `cargo c` / `cargo t` (+ `--features sandbox`) verts, 0 warning.
- Aucune validation visuelle par l'agent.

## 13. Lot « vue carte » (`M`) — implémenté (M8–M10)

### 13.1 Demande et arbitrages (interview)

Demande : « une vue carte (avec `M`) où je peux voir les alentours du joueur ».

| Question | Arbitrage retenu |
|---|---|
| Étendue | **Zoomable à la molette** ; défaut = **tout le système** |
| Orientation | **Fixe dans le monde** (axes monde, aucune rotation) |
| Contenu | **Corps + pastille joueur** (pas de rails, pas de vecteur) |
| Monde ouvert | Le monde **continue**, **commandes verrouillées** |

La carte est **centrée sur le joueur** (c'est « ses alentours ») : à petit zoom on
voit la surface et la lune, à grand zoom le soleil et les deux planètes.

### 13.2 Ce que ce lot NE fait PAS

- **Pas** de minimap permanente : c'est une **surcouche plein écran** (`M`),
  rien d'autre.
- **Pas** de trajectoires (cercles d'orbite) ni de vecteur vitesse / gravité.
- **Pas** de `bevy_ui`, pas de HUD, pas de fichier d'asset ; la carte est une
  **caméra**, pas des `Node`.
- **Pas** de pause : le monde tourne, seul le **contrôle du joueur** est coupé.
- **Pas** de partage de code avec `game::map` : le bac à sable est isolé (le jeu
  livré ne compile même pas `sandbox`, et réciproquement). On reprend la
  **recette**, pas le code.

### 13.3 Modèle technique

**Rendu réel zoomé**, pas un schéma. Une **seconde `Camera2d`** vise la fenêtre
et regarde **le monde lui-même** (`RenderLayers` couche `0`) plus une **couche de
pastille** (`1`, voir plus bas) : les corps célestes sont donc leurs **vrais
disques**, à l'échelle courante.

```text
SandboxCamera (order -2, layer 0) → SceneImage 640×360
ScreenCamera  (order  0, layer 3) → fenêtre : upscale + (rien d'autre)
SandboxMapCamera (order 1, layers [0,1]) → fenêtre : carte opaque
```

- **Bascule** : `M` (`KeyM`, `just_pressed`) dans `Update` — même geste que le
  jeu — met à jour une resource `MapOpen`. Le système `sync_map_cameras` éteint
  **tout ce qui n'est pas la carte**, caméra monde **et** caméra écran (voir le
  piège « empilement » en §13.5).
- **Échelle** : `Projection.scale = 2 · R / min(largeur, hauteur)` (la même
  formule que `game::map::map_scale`), où `R` est le **rayon monde** visible.
  `R` est borné : `MAP_MIN_RADIUS = 1_000.` (serré) à `MAP_MAX_RADIUS = 25_000.`
  (tout le système, rayon orbital de la planète B ≈ `21 240 u`).
- **Zoom** : `AccumulatedMouseScroll` lu dans **`Update`** (jamais
  `FixedUpdate` : la ressource est remise à zéro à chaque frame de rendu).
  `R *= ZOOM_STEP.powf(scroll.y)`, puis `clamp(MIN, MAX)`. `ZOOM_STEP = 1.2`.
  À l'ouverture, `R` revient à `MAP_MAX_RADIUS` (vue système, déterministe).
- **Suivi** : la caméra carte se pose sur la `Position` du joueur en
  `PostUpdate` (après le pas fixe), rotation `IDENTITY` (orientation fixe).
- **Pastille joueur** : à grand zoom le joueur (rayon `12 u`) fait **< 1 px** —
  invisible. On ajoute un disque de rayon **unité** sur la couche `1`, de sorte
  que la **caméra monde ne le voie pas**, et on reregle chaque frame
  `Transform.scale = DOT_PX · Projection.scale` : une pastille de **taille écran
  constante** (`DOT_PX ≈ 5 px`), quelle que soit l'échelle.
- **Verrouillage** : `player_control` ne fait rien (early-return, **avant** de
  retirer `carried`) tant que `MapOpen` est vrai. Retirer `carried` en boucle
  ferait perdre de la vitesse à l'ouverture.
- **Le vaisseau, lui, n'est PAS gelé** : `ship_control` ne lit pas `MapOpen`.
  Le joueur à pied lit la carte sans marcher dans le vide ; le pilote continue
  de piloter — la carte est un instrument de navigation, pas une pause. Les
  deux surfaces d'input sont donc volontairement **asymétriques**, et c'est un
  invariant testé (`the_ship_answers_while_the_map_is_open`, comparé à
  `map_locks_player_controls`).
  - Le test est une **comparaison contrôlée** (même montage, carte ouverte dans
    les deux, `W` enfoncé dans un seul), pas un « ça a bougé » : la gravité fait
    tomber le vaisseau toute seule, donc un seuil de déplacement absolu serait
    satisfait même avec le gel. Avec le gel, les deux vitesses sortent
    **identiques au bit près** — c'est cette égalité qui rend le test
    significatif.

### 13.4 Architecture

- **Nouveau** `src/sandbox/map.rs` : `SandboxMapPlugin`, resources `MapOpen` /
  `MapZoom`, composants `SandboxMapCamera` / `PlayerDot`, systèmes `toggle_map`
  (`Update`), `zoom_map` (`Update`), `sync_map_cameras` / `update_map_view`
  (`PostUpdate`), plus les fonctions pures `map_scale(window, radius)` et
  `zoom_after_scroll(radius, lines)`.
- `src/sandbox/mod.rs` : `mod map;`, ajout du plugin, et constante
  `MAP_DOT_LAYER: usize = 1`.
- `src/sandbox/player.rs` : `player_control` prend `Res<MapOpen>` et
  **early-return** quand la carte est ouverte.
- `src/sandbox/ship.rs` : `ship_control` **ne prend pas** `Res<MapOpen>` — le
  vaisseau piloté garde ses commandes carte ouverte.
- Aucun changement de `SandboxSet`, de l'ordre des systèmes, ni de la feature.

### 13.5 Pièges concrets

- **Empilement de caméras (Bevy 0.20) — le piège qui a coûté une régression.**
  Deux caméras qui visent la **même cible** ne se succèdent pas en « clear puis
  dessin » : `sort_cameras` les indexe de bas en haut, et le blit final écrit en
  **remplacement** pour la **première** (`sorted_camera_index_for_target == 0`)
  mais en **`BlendState::ALPHA_BLENDING`** pour toutes les suivantes
  (`bevy_core_pipeline/src/upscaling/mod.rs`). Tant que `ScreenCamera` restait
  allumée sur `M`, la carte était donc la seconde : son opacité dépendait d'un
  **mélange** au lieu d'un remplacement, et le canvas se voyait dessous. La
  corriger tient en une ligne — l'éteindre dans `sync_map_cameras` — parce que
  l'extraction **écarte les caméras inactives** (`bevy_render/src/camera.rs`,
  `if !camera.is_active`) : la carte devient la seule caméra de la fenêtre, donc
  index `0`, donc remplacement. Corollaire général : **une surcouche plein écran
  doit être la seule caméra active de sa cible**, pas la plus haute.
- **`Msaa`** : la caméra carte vise **la fenêtre**, donc elle doit déclarer
  `Msaa::Sample4` comme `ScreenCamera` (commentaire de `canvas.rs`) : sinon Bevy
  partage une texture de profondeur par cible et la validation wgpu casse.
- **Couche de la pastille** : si elle restait sur la couche `0`, la caméra monde
  la dessinerait aussi. Elle doit être **hors** de `RenderLayers` de la caméra
  monde.
- **Molette** : `Update`, pas `FixedUpdate`. En headless (`MinimalPlugins`),
  `AccumulatedMouseScroll` n'existe pas : le harnais de test doit
  l'`init_resource` (comme `main.rs` le fait déjà pour le jeu).
- **Ordre** : `follow_map` en `PostUpdate` après `follow_player` ; en `Update`,
  la `Position` d'un corps est celle du dernier pas fixe (une frame de retard au
  plus, sans conséquence pour une carte).
- **f32** : `MAP_MAX_RADIUS = 25 000` reste très en deçà de la limite de
  précision ; aucune distance ne dépasse `~ 10⁵`.

### 13.6 Jalons du lot carte

- **M8 — Carte plein écran.** Caméra dédiée, bascule `M`, suivi centré.
  Vérifié par test headless : ouverte ⇒ caméra carte active **et** caméra monde
  **et** caméra écran inactives ; fermée ⇒ l'inverse. Le test vérifie aussi
  l'opacité (`clear_color != None`), le viewport plein (`None`) et l'ordre
  (carte au-dessus des deux autres).
- **M9 — Zoom.** Molette dans `Update`, `R` borné, valeur de retour
  déterministe à l'ouverture. Vérifié par la fonction pure
  `zoom_after_scroll` (clamp des deux côtés) et `map_scale` (le rayon tient dans
  la plus petite dimension).
- **M10 — Pastille + verrouillage.** Disque à taille écran constante ;
  commandes coupées carte ouverte. Vérifié par `dot_world_radius` (linéaire en
  échelle) et par un test headless : `D` pressée, carte ouverte, le joueur
  n'accélère pas ; carte fermée, il accélère.

### 13.7 Critères de fini du lot carte

- `cargo c` / `cargo t` (+ `--features sandbox`) verts, **0 warning** ; le jeu
  livré est **inchangé** (`game::map` n'est pas touché).
- Les tests ci-dessus passent, dont le fumage headless
  `sandbox::tests::app_starts_without_query_conflicts` (attrape les conflits
  d'accès B0001 que `cargo check` ne voit pas).
- Aucune validation visuelle par l'agent : l'échelle par défaut, le pas de zoom
  et la taille de la pastille sont des valeurs de départ, réglées par le
  propriétaire en jeu.

## 14. Lot « vaisseau » (`F`) — implémenté (M11–M13)

Un **vaisseau pilotable** dans le bac à sable : un rectangle dynamique, soumis à
la gravité, qui se pose, se décolle et se pilote (`A`/`D` latéral, `W`/`S` selon
la verticale locale). Le joueur monte à bord avec `F` à portée et en ressort avec
`F`. Aucune mécanique du jeu livré n'est touchée : le « vaisseau » de
`src/game/ship.rs` est une salle statique, sans rapport.

### 14.1 Décisions (interview v6)

| Sujet | Décision |
|---|---|
| Périmètre | **Entrée/sortie + vol**. Pas d'ignition, pas d'autopilot, pas de dégâts, pas de fuel, pas de caméra d'atterrissage. |
| Contrôles | **Poussée locale directe, aucune rotation manuelle.** `A`/`←` = poussée latérale locale, `D`/`→` = l'autre sens, `W` = poussée le long de la verticale locale, `S` = l'autre sens. Le vaisseau s'**oriente tout seul** sur la verticale locale (même recette que le joueur). |
| Physique | **Pesant + collisions solides + transport (§12)** : `GravityReceiver`, collision avec les corps célestes, et la mémoire de `carried`. |
| Joueur à bord | **Corps désactivé + caché** : `RigidBodyDisabled` + `Visibility::Hidden` ; sa pose est recopiée du vaisseau. |
| Code transport | **Module partagé** `src/sandbox/transport.rs` (une seule vérité pour la logique qui a déjà produit un bug). |
| Caméra & carte | La caméra suit **l'entité pilotée** (position **et rotation** : le sol reste en bas, comme pour le joueur — le « fixe en rotation » de l'interview signifiait « pas de rotation *supplémentaire* pilotée par le vaisseau ») ; elle **dézoome à bord** (`SHIP_ZOOM_OUT = 2.`, transition lissée sur `0.25 s`) ; sur la carte `M`, le vaisseau a sa **propre pastille** (cyan, un peu plus grosse) et le centre devient l'entité pilotée. |
| Montée | `F` **à portée seulement**, aucun indicateur visuel. |
| Sortie | Le long de la **verticale locale du vaisseau**, à `demi-largeur + rayon joueur + marge`, avec la **vitesse du vaisseau**. |
| Vitesse | `MaxLinearSpeed` (valeur ouverte), **aucun** `LinearDamping`. |
| Preuve | Tests headless par invariant (voir §14.6). |

### 14.2 Ce que ce lot NE fait PAS

- **Pas d'ignition** (`_requireIgnition` / `_ignitionDuration` d'OW), ni de
  `LandingPadManager`, ni de `_limitOrbitSpeed`.
- **Pas de dynamique angulaire** : `ConstantTorque`, `ConstantAngularAcceleration`
  et `AngularDamping` sont **inutilisés**. Le vaisseau est
  `LockedAxes::ROTATION_LOCKED` : son orientation est **écrite** par un système,
  jamais par le solveur.
- **Pas d'autopilot**, pas de « match velocity », pas de caméra d'atterrissage.
- **Pas de dégâts** (`ThrusterBank`, composants, `ShipResources`, fuel/oxygène).
- **Pas de partage** avec `src/game/ship.rs` ni avec quoi que ce soit du jeu
  livré : le bac à sable reste isolé derrière la feature `sandbox`.
- **Pas d'indicateur de portée** ni de HUD.

### 14.3 Modèle technique

**Le composant `ConstantLinearAcceleration` est écrit en absolu par
`apply_gravity` (`accel.0 = net`).** Une poussée posée dans un composant séparé
serait donc **écrasée selon l'ordre d'exécution**. D'où un set dédié, **après**
`Gravity` :

```text
FixedUpdate
  Orbits   advance_orbits
  Gravity  apply_gravity          accel.0 = net        (joueur + vaisseaux)
  Player   orient -> grounded -> control                (joueur, si à pied)
  Ship     ship_control           accel.0 += poussée    (vaisseau piloté)
FixedPostUpdate
  Avian intègre (corps cinématiques et `RigidBodyDisabled` exemptés)
```

**Le module `transport.rs`** porte les deux briques de mouvement partagées :

- `surface_velocity(centre, v, ω, point)` — `v + ω × r`, recette d'OW.
- `GroundContact { grounded, carried, coyote }` et `GroundProbe { radius, reach,
  coyote_time }` : l'état de contact et ses réglages, **paramétrés par la taille
  du corps** (le joueur fait `12 u`, le vaisseau `14 u` de demi-largeur).
- `update_ground_contact` : un **seul** système rayoncast la verticale locale de
  tous les corps à `GroundContact`, mémorise `carried` **posé seulement** (§12) et
  écoule le coyote. Il ignore les corps `RigidBodyDisabled`.
- `align_to_local_vertical` : l'alignement à **taux borné** (5 ↔ 150 °/s), figé
  sous `FIELD_STRENGTH_THRESHOLD` — partagé par le joueur et le vaisseau.

**Le vaisseau** (`ship.rs`) :

- `SHIP_LENGTH = 56.`, `SHIP_WIDTH = 28.` → `Collider::rectangle` +
  `Rectangle::new` (le probe de sol prend `SHIP_WIDTH / 2.`, exact pour la
  direction verticale locale).
- `SHIP_THRUST = 900.` (u/s², **accélération**, donc indépendante de la masse —
  comme `ForceMode.Acceleration` d'OW), `SHIP_MAX_SPEED = 3_000.`.
- `Aboard(Entity)` posé **sur le joueur** : le vaisseau piloté est cette entité.
  Aucun état dupliqué des deux côtés.
- `ShipFlame` : enfant du vaisseau ; sa `Visibility` suit la poussée.

**Portée d'entrée** : `SHIP_WIDTH / 2. + PLAYER_RADIUS + SHIP_BOARD_RANGE`.

**Sortie** : `position_vaisseau + up * (SHIP_WIDTH / 2. + PLAYER_RADIUS +
SHIP_EXIT_MARGIN)`, vitesse et `carried` pris à ce point via `surface_velocity`.

### 14.4 Pièges concrets

- **`apply_gravity` écrase, il n'ajoute pas.** Toute poussée écrite avant lui
  disparaît. Le set `Ship` doit être **après** `Gravity` — l'ordre est une
  dépendance, pas un détail.
- **`LockedAxes::ROTATION_LOCKED` est obligatoire** sur le vaisseau : un système
  écrit sa `Rotation`, et le solveur de contacts voudrait aussi l'écrire. Sans le
  verrou, les deux se battent et le vaisseau tremble.
- **Le `GroundProbe` n'est pas le collider.** C'est un cercle de rayon
  caractéristique, suffisant pour la détection ; ne pas le confondre avec la
  forme physique.
- **Le joueur désactivé doit sortir de tous les systèmes de contrôle** : le
  filtre `Without<RigidBodyDisabled>` sur `orient_player` / `update_ground_contact`
  / `player_control` évite de piloter un corps absent du monde.
- **`Visibility::Hidden` ne suffit pas** à empêcher la physique : c'est
  `RigidBodyDisabled` qui retire le corps du solveur **et** ses colliders de
  l'arbre. Il faut les deux.
- **Sortir au centre du vaisseau** ferait chevaucher les deux colliders au tick
  suivant : les deux corps se repousseraient violemment. D'où l'offset le long de
  la verticale.
- **`ChildOf::parent()`** (et non `.0`) est l'API Bevy 0.20 pour retrouver le
  parent d'une flamme.

### 14.5 Architecture (fichiers)

```text
src/sandbox/
  transport.rs   NOUVEAU  surface_velocity, GroundContact, GroundProbe,
                          update_ground_contact, align_to_local_vertical
  ship.rs        NOUVEAU  SandboxShip, Aboard, ShipFlame, entrée/sortie, poussée
  player.rs      MODIFIÉ  utilise transport.rs ; filtre Without<RigidBodyDisabled>
  mod.rs         MODIFIÉ  SandboxSet::Ship, constantes, enregistrement, tests
  setup.rs       MODIFIÉ  spawn du vaisseau, posé près du spawn du joueur
  camera.rs      MODIFIÉ  suit l'entité pilotée
  map.rs         MODIFIÉ  pastille vaisseau + centre = entité pilotée
```

### 14.6 Jalons — **M11–M13 faits**

- **M11 — Transport partagé.** Extraire `surface_velocity`, `GroundContact`,
  `GroundProbe`, `update_ground_contact` et `align_to_local_vertical` dans
  `transport.rs` ; `player.rs` les consomme. Les tests de §12 restent verts et
  **échouent toujours** sur le code v3 réintroduit.
- **M12 — Vaisseau.** `ship.rs` : corps rectangle dynamique pesant, auto-orienté,
  poussée locale après la gravité, `MaxLinearSpeed`, flamme.
- **M13 — Entrée/sortie + vues.** `F` à portée (montée/descente), caméra sur
  l'entité pilotée, pastille vaisseau sur la carte.

### 14.7 Critères de fini — **remplis**

- `cargo c` / `cargo t` (+ `--features sandbox`) verts, **0 warning** ; le jeu
  livré est **inchangé**.
- Tests présents et verts pour :
  - **dézoom à bord** : la cible est **exactement** `PIXEL_SCALE` à pied et
    `PIXEL_SCALE × SHIP_ZOOM_OUT` à bord (ratio **entier**, donc rendu net) ;
    le lissage **converge** en moins de `2 s`, sans jamais **dépasser** ni
    revenir en arrière. Les trois tests **échouent** si le dézoom est inversé
    (vérifié avec `SHIP_ZOOM_OUT = 0.5`) ;
  - **poussée indépendante de la masse** : deux vaisseaux de `ColliderDensity`
    opposées (masses `15,7` contre `78 400`, soit `×5000`) suivent la **même**
    trajectoire. Le test **échoue** si la poussée est divisée par la masse
    (vérifié en la rendant massique exprès) ;
  - **vitesse plafonnée** : une vitesse posée au-delà de `SHIP_MAX_SPEED` est
    ramenée à la borne par l'intégrateur ;
  - **transfert de contrôle** : `F` ⇒ le joueur est `RigidBodyDisabled` + caché
    et ne bouge plus quand on pousse ; le vaisseau accélère. Second `F` ⇒ le
    joueur est de nouveau dynamique, hors du vaisseau, à la vitesse du vaisseau ;
  - **portée** : `F` hors portée ne monte pas à bord ;
  - **sortie sûre** : l'offset de sortie vaut `demi-largeur + rayon joueur +
    marge` (fonction pure) ;
  - **transport** : `carried` survit à la perte de contact et le coyote expire
    après sa fenêtre (tests du module partagé) ;
  - **pas de NaN** quand le champ est nul : l'orientation est **figée** ;
  - le fumage headless `app_starts_without_query_conflicts` reste vert (conflits
    d'accès B0001 que `cargo check` ne voit pas).
- Aucune validation visuelle par l'agent : les valeurs de poussée, de vitesse
  maximale et de taille sont des propositions de départ, réglées en jeu par le
  propriétaire.
