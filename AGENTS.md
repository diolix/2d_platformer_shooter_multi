# AGENTS.md

> Ce fichier s'appelle `AGENTS.md` et pas `agent.md` : c'est le nom que les
> agents chargent automatiquement (le choix est celui des voisins sous `../`).

## But du projet

`2d_platformer_shooter_multi` est un **platformer shooter 2D à physique**,
**solo**, en Rust + Bevy 0.20.1.

- Physique **Avian 2D 0.8** : pas fixe `FIXED_DT = 1/60`, un pas physique par
  `FixedUpdate` (`src/physics.rs`).
- Le joueur **orbite une planète** (champ de gravité géométrique,
  `src/game/gravity.rs`), se déplace au sol et en l'air, **saute au sol**,
  **vole au jetpack** et tire.
- Le joueur vit dans **deux lieux d'un même monde** (`src/game/ship.rs`) : la
  planète et son **vaisseau**, une salle fermée posée à `SHIP_CENTER = (0, 13000)`
  — **hors** du champ de gravité de la planète (`10000`) et **hors** de toute
  fenêtre locale du radar (`RADAR_RADIUS = 1500 u`), donc montré seulement par
  l'**indicateur** de repère de la minimap. Le projet
  n'a **aucune** machine à états de scènes : la ceinture d'astéroïdes continue de
  tourner, un téléport ne fait que déplacer la `Position` du joueur. `T` (lu dans
  `Update`, comme la molette) bascule vaisseau ⇄ planète, sur une recharge de
  `2 s` et ignoré sur une surcouche ouverte ; le jeu **démarre amarré au
  vaisseau**, l'atterrissage sur la planète est le point fixe `PLAYER_SPAWN`. La
  salle a sa **gravité locale** (`LocalGravity`, `src/game/gravity.rs`) : un
  rectangle où la chute est **uniforme**, dans une direction du monde —
  contrairement au `1/r²` centré de `Orbit`. Au téléport, l'orbiteur quitte son
  orbite (`Orbiter::leave_orbit`) pour ne plus pivoter vers la planète lointaine,
  et la vitesse héritée du support est remise à zéro (`Player::reset_carried`).
- Un **oxygène** (`src/game/oxygen.rs`) borne le séjour sur la planète : capacité
  de base `60 s`, `1/s` consommé **sur la planète seulement**, recharge (rapide)
  au vaisseau ; à `0`, le joueur est **ramené d'office** au vaisseau (le joueur
  étant immortel, la sanction est un **retour forcé**, jamais une mort). La jauge
  **gèle tant que la carte `M` est ouverte** (les commandes sont déjà
  verrouillées, on ne punit pas la lecture). Le seul retour est un compteur texte
  `Oxygene : NN.N s`, sous le compteur de minerai ; la piste « Oxygene »
  (`+15 s` par niveau) l'allonge.
- Le **double saut a été remplacé par un jetpack à fuel** (`src/game/player.rs`).
  Au sol, Espace reste une **impulsion de saut** ; en l'air, **maintenir** Espace
  pousse le long de la verticale locale et **brûle du fuel**. La vitesse
  verticale est **plafonnée** (`JETPACK_MAX_SPEED`) : on clampe la composante
  locale, pas la vitesse totale. Le fuel se **recharge en continu** tant que le
  joueur touche un sol — la planète **ou** un astéroïde, car les deux portent
  `TERRAIN_COLLISION_GROUP`, donc `is_grounded` suffit. Réservoir vide : la
  poussée s'arrête, le saut au sol reste disponible. Le jetpack s'**éteint** sur
  un sol **nu** (planète, vaisseau) mais **reste allumé** posé sur un **rocher** :
  sinon, un joueur qui monte dans la ceinture resterait bloqué dessus, sans
  poussée pour en sortir. Tant qu'il pousse, `jetpack_pushes_rocks` **écarte**
  chaque rocher à portée (`PLAYER_RADIUS + rayon du rocher + marge`) le long de
  l'axe joueur → rocher, jusqu'à `JETPACK_PUSH_SPEED` (`520 u/s` — une variation
  de vitesse, donc indépendante de la masse) : le joueur se fraye un chemin. La
  capacité du réservoir
  peut être **relevée** par la piste « fuel jetpack » (voir plus bas). Le seul
  retour du jetpack est une **flamme** enfant du joueur, **taille/opacité ∝
  remplissage** : **aucune jauge de fuel**.
- Le joueur est **immortel** : pas de vie, pas de dégâts, pas de mort ni de
  réapparition — et donc **aucun HUD de vie/dégâts** (le pseudo a disparu avec
  l'ancien HUD). Les surfaces d'UI sont la carte, la minimap **et** le couple
  compteur de minerai / menu d'améliorations (voir plus bas). Une explosion le
  **secoue** quand même
  (`EXPLOSION_EJECTION_INTENSITY`) : immortel n'est pas inerte.
- Le joueur a **deux armes**, à munitions illimitées, changées à la **molette**
  (`src/game/weapon/`) : le **laser**, **seule arme au spawn**, et le
  **lance-grenades** (projectile explosif, particules Hanabi), **verrouillé** au
  départ : il faut acheter le nœud « lance-grenades » du graphe d'améliorations
  pour l'obtenir (voir plus bas). Tant qu'il est verrouillé, un cran de molette
  ne change rien. Aucun pickup d'arme, et **aucun repère d'arme à l'écran** : on
  reconnaît l'arme active à ce qu'elle tire. Le tir n'a **pas de visuel
  d'arme** : seule la grenade part ou le faisceau s'allume, sans canon dessiné.
  La **grenade** est rouge (`PROJECTILE_COLOR`) — le laser l'est aussi, mais le
  disque et le faisceau se distinguent à la forme et au mouvement — et sa
  **cadence de tir** est améliorable (piste « Cadence grenade », en lingots).
  Un cran de molette est lu dans `Update` (et non dans le pas fixe) :
  `AccumulatedMouseScroll` est remis à zéro à chaque frame de rendu, un cran lu
  depuis `FixedUpdate` pourrait tomber dans le vide.
- Le **laser** (`src/game/weapon/laser.rs`) est un faisceau **continu**, une
  **forme balayée rectangulaire** (`cast_shape`) : la **largeur** du faisceau
  élargit donc réellement la zone de dégâts, pas seulement le dessin. La planète
  l'arrête toujours ; les rochers ne l'arrêtent que jusqu'à la **percée** — à
  niveau 0 le premier rocher absorbe le faisceau (comportement d'origine), la
  piste « Percee laser » en traverse un de plus par niveau, et au niveau maximal
  il ne s'arrête plus sur les rochers. Tant qu'il touche un astéroïde, il verse
  `LASER_BREAK_PER_SECOND` (`100/s`) dans sa **jauge de brisage** ; à chaque
  tranche de `ASTEROID_BREAK_GAUGE` (`100`), le rocher prend `LASER_DAMAGE`
  (`1`) dégât *à la base*, plus le bonus de la piste « dégât laser » (`+1` par
  tranche et par niveau) : soit **1 dégât par seconde** au niveau 0. La jauge
  **appartient au rocher et
  persiste** quand le faisceau le quitte, et elle est **invisible** : le retour
  du laser est le faisceau lui-même, un **crépitement d'étincelles** tant qu'il
  mord un rocher et un **éclat accentué** à chaque tranche franchie
  (`src/game/mining_vfx.rs`) — **aucune jauge à l'écran**.
- Le **minage a ses effets de particules** (`src/game/mining_vfx.rs`), portés de
  `docs/RAPPORT-minage.md` mais **approximés** : le minage n'utilise aucun
  sprite, donc ni animation 9 frames ni texture de bulle — ce sont des
  quads Hanabi **non texturés en blending additif** (`bevy_hanabi::AlphaMode::Add`,
  pas celui de Bevy). Deux moments : l'**impact** (crépitement continu + burst par
  tranche, émis par `weapon/laser.rs` au point de touche) et la **destruction**
  (jet positionné, émis par `asteroid.rs` sur la transition PV→0, pour *toutes*
  les armes). L'explosion du lance-grenades garde son propre effet et se
  superpose sur un kill à la grenade. En plus des particules, un rocher touché
  **blanchit brièvement** (`DAMAGE_FLASH_SECONDS = 0.12 s`) pour tout coup **non
  létal** : un calque enfant au mesh du rocher, adossé à un **seul** matériau
  blanc partagé dont l'alpha est le maximum des flashs en cours (pas de shader,
  pas d'allocation par impact). Un coup létal émet le jet, pas le flash. Le lot
  est **purement visuel** : pas de
  secousse caméra, pas de son de minage, pas de nombre de dégâts flottant, pas de
  butin physique.
- Deux **vues de radar locales** (`src/game/map.rs`) : une **carte plein écran**
  ouverte et fermée par `M`, et une **minimap circulaire** permanente en haut à
  droite. Les deux **suivent le joueur** sur une fenêtre de `RADAR_RADIUS`
  (`1500 u`, aligné sur le rayon de streaming) de demi-étendue, soit `≈ 3000 u`
  de large. La vue est **orientée joueur** : la verticale locale est l'axe
  « haut », le joueur apparaît au **tiers bas**, la planète solide en dessous, et
  la vue **tourne** quand le joueur orbite — le monde, lui, continue de tourner.
  La **ceinture est un point par rocher visible**, plus un anneau plein : leur
  position nominale étant une fonction pure du temps (`OrbitalSlot::position_at`),
  la vue les lit sur le champ sans dépendre des entités physiques, et distingue
  les **gris** des **dorés**. Comme la fenêtre est étroite (quelques centaines de
  rochers), un **pool de points par vue** est réutilisé d'une frame à l'autre
  (pas de spawn/despawn en régime établi). Le **vaisseau**, à `13 000 u`, est hors
  de toute fenêtre : un **indicateur** permanent sur la minimap pointe vers lui
  (et vers la planète quand on est au vaisseau). Commandes **verrouillées** sur
  `M` (carte) comme sur `Tab` (menu, qui ne s'ouvre que dans le vaisseau).
  Chaque vue a sa **seconde caméra** (`RenderLayers`) et son propre point de
  joueur — la taille écran d'un point dépend de l'échelle de sa caméra, et la
  minimap a une échelle bien plus grande. La carte plein écran s'affiche sur un
  fond opaque (décor masqué) ; la minimap, elle, ne clear pas : son disque opaque
  dessine le cercle dans le coin et les coins du viewport laissent voir le jeu.
  `M` **masque** la minimap tant que la carte est ouverte.
- Des **astéroïdes** solides orbitent la planète
  (`src/game/asteroid.rs`) : un **champ uniforme** de rochers **gris**, posés sur
  une **grille stratifiée jitterée** (secteurs d'angle × tranches d'altitude) —
  pas d'amas. La recette d'amas (`96 × 10` + `320` solitaires) ne survit pas au
  ×20 : il faudrait `1920` amas de ~`281 u` sur un anneau de `≈ 35 000 u`, soit
  `15 ×` le tour complet. Le **total** est passé d'une ceinture pleine à une
  piste : au niveau 0 il y a `ASTEROID_BASE_COUNT` (`6 400`) rochers gris, et
  chaque niveau de la piste « Densite » en ajoute `ASTEROID_COUNT_PER_LEVEL`
  (`2 400`), jusqu'au plafond `ASTEROID_COUNT` (`25 600`, `×20` le niveau
  d'avant) qu'elle atteint à son niveau maximal. Le plafond est **resté** à
  `25 600` quand la ceinture a été **épaissie** (`120 → 3120 u`,
  `3000 u` d'épaisseur) et les rochers **agrandis** (rayon `8 → 16 u`) : à
  compte constant et surface plus grande, *densité = compte ÷ aire* — la
  ceinture est un **volume** aéré, pas un disque dense. La grille garantit des
  rochers **distincts** (cellule `≈ 70 u` au plafond, distance mini entre voisins
  `≈ 45 u`, pour un diamètre de `32 u`) et le jeu casse la régularité. Un achat
  de densité **reconstruit** le champ : les gris sont désinsérés puis ré-apparus
  à leur nouvelle grille, les dorés (dont la bande ne dépend pas du plan) sont
  conservés. Il faut **deux** explosions pour les détruire (`2 PV` et
  `1` dégât par explosion *à la base*, pas de respawn ; la piste « dégât
  grenade » peut les rendre one-shot) — une seule les projette
  (`ASTEROID_KNOCK_SPEED`) et les entaille, ce qui rend le recul lisible. Le
  laser, lui, casse un rocher en **≈ 2 s** de contact continu (deux tranches de
  jauge à `1` dégât par tranche, en base). Ce sont des corps **dynamiques** (`RigidBody::Dynamic`,
  masse explicite lourde), mais
  **soumis à aucune gravité planétaire** : seul un `Orbiter` subit le champ, et ils
  n'en portent pas. Leur orbite est **pilotée** : `handle_asteroid_orbit` écrit une
  `ConstantLinearAcceleration` (centripète + deux ressorts amortis) sur une cible
  **mobile**, qui *suit* le rocher (τ = 1 s) et n'est ramenée vers son rayon de
  naissance que très lentement (τ = 120 s) : un rocher est donc **poussable** — par
  le joueur qui le percute, par un autre rocher, par une explosion — et le
  déplacement tient une à deux minutes avant de s'estomper. Trois garde-fous : la
  cible reste à moins de `ASTEROID_MAX_ORBIT_DRIFT` (`200 u`) de sa naissance, un
  **plafond** dur (`ASTEROID_CEILING_ALTITUDE`) l'empêche de fuir vers le haut, et
  les rochers se percutent **entre eux et avec la planète** (`terrain_layers`,
  restitution `0.5`). Le **sens** de rotation est unique pour tout le niveau
  (**anti-horaire**) ; seule la **vitesse** varie (chaque rocher tire sa période
  dans `±40 %` de la période nominale — c'est cet écart, et lui seul, qui fait
  qu'un rocher en rattrape un autre). Le joueur posé dessus est **transporté** (sa
  vitesse propre + celle du support, voir `src/game/player.rs`) ; son poids
  est une force *persistante*, qui fait lentement osciller le rocher dans les
  limites du bornage de dérive au lieu de l'enfoncer sans fin. Le « hasard » de la
  répartition est un **hash** déterministe, pas un RNG (`bevy_rand` est retiré).
  Les rochers **n'existent pas tous physiquement** : un **streaming** (`AsteroidField`)
  ne matérialise que ceux à moins de `ASTEROID_STREAM_RADIUS` (`1500 u`) du joueur
  et retire ceux au-delà de `ASTEROID_STREAM_DESPAWN_RADIUS` (`1800 u`), toutes
  les `ASTEROID_STREAM_PERIOD` (`0.25 s`). La position d'un rocher absent est une
  **fonction pure du temps** (`OrbitalSlot::position_at`), donc rien à mémoriser ;
  le joueur étant la référence, un rocher sous ses pieds ne disparaît jamais (le
  support est sûr), mais une poussée hors du rayon est perdue — assumé. Motif :
  à `25 600` rochers, le pas fixe coûtait `≈ 11,5 ms` en moyenne et `≈ 17,1 ms`
  au pic (mesuré en release, banc headless), au-delà du budget d'une frame ; avec
  le streaming il tombe à `≈ 0,16 ms` en moyenne (`≈ 0,44 ms` au pic).
- Un **second type de rocher**, le **doré** (`AsteroidKind::Gold`, même
  module) : rayon `30` (`≈ 2 ×` un rocher normal), masse `∝ r²` (`≈ 3,5e5`),
  **18 PV** (`3 ×` l'ancien, `≈ 18 s` de laser, ou `18` explosions à la base) et
  une teinte **gris doré** (`GOLD_ASTEROID_COLOR`). Il vit dans sa **propre bande
  d'altitude** (`3400–4400 u`, plafond `4700`), **distincte** de la ceinture
  normale, avec **1 024** rochers (`×4`, pour compenser le farm) sur une grille
  qui lui est propre (graines décalées). Le champ
  (`AsteroidField`) porte les deux ceintures et le streaming les traite pareil ;
  la carte, elle, distingue désormais les deux types par leur **couleur** (gris /
  doré) sur la vue locale. C'est **la** source de la monnaie `Lingot`.
- Une **économie à deux monnaies** (`src/game/upgrade.rs`) : le **minerai** (1
  par rocher **normal** détruit) et le **lingot** (1 par rocher **doré**
  détruit), chacun crédité une seule fois sur la **transition** des PV vers zéro
  (deux explosions dans la même frame ne comptent pas double). Chaque nœud se
  paie dans **une** monnaie (`SkillNode::currency`). Le menu d'améliorations
  (`Tab`) dépense ces monnaies sur
  un **graphe de nœuds** (`SkillNode`) : la racine `Vaisseau` est possédée
  d'office et **neuf** pistes en pendent — **dégât laser** (`+1` dégât par
  tranche et par niveau), **longueur laser** (`+100` par niveau), **largeur
  laser** (`+4` par niveau), **percée laser** (`5` niveaux : niveau 1 en
  traverse `1`, …, niveau 5 les traverse tous), **fuel jetpack** (capacité `+25`
  par niveau), **oxygène** (capacité `+15 s` par niveau), **lance-grenades**
  (déblocage de l'arme, `1` niveau, coût fixe `GRENADE_UNLOCK_COST = 3`
  **lingots**, et `+1` dégât d'explosion fixe, `GRENADE_UNLOCK_DAMAGE_BONUS`),
  **dégât grenade** (`EXPLOSION_DAMAGE`, `+1` par niveau), **cadence grenade**
  (recharge `−6` pas / `−0,1 s` par niveau, plancher `0,2 s`, en **lingots**) et
  **densité** (rochers gris, `+2 400` par niveau, en minerai). Le nœud **dégât
  grenade** est **verrouillé** tant que le lance-grenades n'est pas débloqué :
  **tous** les prérequis d'un nœud doivent avoir au moins `1` niveau
  (`prereqs_met`), et un achat refusé ne touche à rien. Le `n`-ième niveau d'une
  piste coûte `n` unités de **sa** monnaie — minerai partout, lingot pour le
  déblocage et la cadence. La progression vit **en mémoire** : pas de
  sauvegarde, un lancement neuf repart à zéro.
- L'**UI** (`src/game/ui.rs`) est la surface `bevy_ui` du projet : **trois**
  compteurs texte en haut à gauche — « `Minerai : N` », « `Oxygene : NN.N s` »
  et « `Lingot : N` » — et un **graphe de nœuds** plein écran. Les nœuds achetablent sont des **boutons** de la librairie maison
  `src/ui/` (portée de `../texture-shader`, voir `docs/plan-boutons.md`) :
  survol lissé, squash à l'appui, pop à ressort, flash d'activation et
  **secousse de refus** quand le nœud est verrouillé, maxé ou trop cher
  (`InteractionDisabled`) ; l'achat part sur `Activate`, pas sur un relâchement
  annulé. Les nœuds sont reliés par des **arêtes** — de fins rectangles
  `bevy_ui` positionnés en absolu autour du centre de l'écran et tournés par
  `UiTransform.rotation`, `GlobalZIndex(-1)` pour passer sous les nœuds,
  `Pickable::IGNORE` pour laisser le clic atteindre les nœuds — dont la couleur
  dit si le prérequis est acquis. La librairie joue des **bips synthétisés en
  mémoire** (aucun fichier audio). La seule ressource du projet
  est la **police** `assets/fonts/NotoSansMono-Regular.ttf` (monospace lissée,
  pas une police pixel) ; si elle manque, `UiFont` retombe sur la police par
  défaut embarquée dans Bevy. Les textes restent **ASCII** (`U+0020..=U+007E`,
  `Degat laser`, `Ameliorations`, `verrouille`), sous peine de glyphes
  manquants. Le menu est **mutuellement exclusif** avec la carte (l'un ferme
  l'autre), **ne s'ouvre que dans le vaisseau** (`Tab` ne fait rien sur la
  planète) et, comme la carte, **verrouille les commandes** tant qu'il est ouvert
  (le monde continue de tourner). Il **n'existe que ouvert** (créé à `Tab`,
  désinséré à la fermeture), donc ses nœuds ne captent jamais un clic de tir ;
  les compteurs, eux, sont `Pickable::IGNORE`. C'est la **caméra écran**
  (`canvas::ScreenCamera`) qui porte `IsDefaultUiCamera` : l'UI rend en
  résolution native, au-dessus du canvas. Sans ce marqueur, `bevy_ui` cible la
  caméra d'ordre le plus haut — la minimap — et le HUD s'afficherait dans son
  viewport.
- Le monde est rendu **pixel-perfect** (`src/canvas.rs`, cœur du socle de
  `../texture-shader`) : la caméra de jeu est la caméra **monde**, elle rend
  dans une image `640×360` (`RenderTarget::Image`, `Msaa::Off`) à
  `PIXEL_SCALE = 2` unités monde par pixel du canvas — le champ reste
  `≈1280×720 u`, le joueur fait `20×40` pixels. La caméra écran affiche cette
  image agrandie d'un **facteur entier** (`integer_scale`,
  `Projection.scale = 1/scale`) et porte l'UI ; `ImagePlugin::default_nearest()`
  est posé pour que l'upscale ne soit pas flou. Aucun étage de composition ni
  shader : le cœur seul suffit à pixeliser. Le HUD, la minimap et la carte `M`
  restent en **résolution native** ; seule la scène est pixelisée. La carte
  masque toujours le HUD (la caméra écran est éteinte avec la caméra monde sur
  `M`, voir `map::sync_overlay_cameras`). Les bandes noires du letterbox sur
  une fenêtre non multiple de `640×360` sont assumées. Un **fond nébuleuse**
  (`src/background.rs`) est écrit **dans** cette image par une caméra dédiée
  (`order -3`, couche `4`) : elle reprend la **transformation** de la caméra
  monde multipliée par `BACKGROUND_PARALLAX = 0,05` — **position et rotation**.
  Le fond suit le joueur à `5 %`, donc défile **plus lentement** que le monde
  (déplacement comme orbite), avec un défilement **continu et lisse** (c'est la
  position qui compte, pas la vitesse : aucun à-coup sur un pic de vitesse, un
  saut ou une montée). Le décalage de translation est borné à
  `BACKGROUND_MOVE_MAX = 300 u` ; le sprite de fond est **tuilé**
  (`SpriteImageMode::Tiled`, `BACKGROUND_TILE_STRETCH = 1,25`) : l'image
  **seamless** se répète, ce qui supprime la contrainte de couverture et
  **débloque le zoom du fond** (tuile `640×640 u`, ~`2×1,1` par écran).
  Le quad reste dimensionné pour couvrir
  la vue à tout angle et tout décalage (`≈3580×2014 u`, rapport `16:9`
  conservé), mais la taille apparente du motif ne dépend plus de lui.
  L'angle est **accumulé en continu** (`shortest_angle_delta`, déroulage du
  repli `±π` de `to_euler`) : sans cela `0,05 · angle` saute de `18°`
  (`0,05 · 2π`) au passage du repli — bug observé en jeu. La
  caméra monde
  passe pour cela en `ClearColorConfig::None`, sinon elle efface
  le fond (Bevy 0.20 écrit la **première** caméra d'une cible en remplacement,
  les suivantes en alpha-blend — cf. `game::map`). C'est du **jeu livré**, pas
  du bac à sable.
- Le joueur est le **seul sprite de la scène** (et le seul de la couche monde
  `0`) : son corps est l'**avatar PNG**, pas un mesh. Deux images dans
  `assets/textures/` : `player_idle.png` (`64×64`, une frame, art **tourné vers
  la gauche**) et `player_walk.png` (`256×64`, **4 frames** de `64×64`) — les deux
  en pixel art à **4 couleurs + transparent**. Le
  contenu dessiné fait `60 px` de haut pour une capsule de `80 u`, donc le sprite
  est agrandi de `4/3` (`PLAYER_SPRITE_SCALE`) : l'avatar remplit exactement son
  collider — échelle volontairement **non entière**, assumée, l'art n'étant pas
  dessiné à la taille cible. En l'air et à l'arrêt, c'est l'idle ; au sol et
  au-dessus de `PLAYER_WALK_MIN_SPEED`, c'est la planche de marche, à une
  cadence **proportionnelle à la vitesse** (une foulée de `PLAYER_WALK_STRIDE`
  `= 200 u` par cycle de 4 frames, phase remise à zéro hors marche ; `≈ 9 img/s`
  à `450 u/s`). La vitesse
  lue est la vitesse **propre** (`LinearVelocity - carried_velocity`) : transporté
  par un astéroïde sans se déplacer, le joueur ne marche pas. Le retournement
  suit **la souris** (`Sprite::flip_x`) et non le déplacement : en reculant, on
  voit l'astronaute marcher à l'envers. Aucun repli runtime si un PNG manque :
  un test lit les deux fichiers et leurs dimensions. Voir
  `docs/plan-sprite-joueur.md`.
- Un seul flux d'entrée (`LocalInput`) et un seul joueur
  (`LocalPlayerProfile`) : c'est un jeu solo. `PlayerColor` ne teinte plus le
  corps, seulement le **point du joueur sur les radars**.
- **Cinq fichiers d'asset** : la police
  `assets/fonts/NotoSansMono-Regular.ttf` de l'UI, le **fond nébuleuse**
  `assets/textures/nebula.png` (`512×512`, **seamless**, chargé en
  `ImageSampler::linear()` pour ce seul
  fond, le reste du jeu restant en `nearest`), les **deux PNG de l'avatar du
  joueur** (`assets/textures/player_idle.png`, `player_walk.png`, en `nearest`)
  et le **fragment du sol**
  `assets/shaders/planet.wesl` (gris neutre à cratères ombrés — voir
  `docs/plan-texture-planete-shader.md`). Tous les autres visuels sont des
  placeholders procéduraux (`Mesh2d` + `MeshMaterial2d<ColorMaterial>`,
  `src/game/visuals.rs`) ; il n'y a **aucun fichier audio** (les SFX de bouton
  sont synthétisés en mémoire par `src/ui/sfx.rs`).

Le projet a d'abord été un prototype **lockstep multijoueur** (`client` /
`server` / `shared`) : les deux crates serveur et tout le code réseau ont été
retirés, la simulation tourne en local.

## Bac à sable « gravité à la Outer Wilds » (feature `sandbox`)

`src/sandbox/` monte un monde **multi-corps à part** (soleil, planètes et lune
sur **rails circulaires** cinématiques) et un joueur dynamique soumis à la
**somme des champs de gravité** de tous les corps, en **loi de puissance**
(`mu/d^p`, décroissante — calquée sur `GravityVolume` d'Outer Wilds), avec un
alignement de la verticale **à vitesse bornée en deg/s**. Ce n'est **pas** le
jeu : il ne réutilise que la plomberie moteur (`canvas`, `physics`, `utils`) et
**aucune** mécanique (oxygène, vaisseau, astéroïdes, armes, radar, menu). Le plan
et les arbitrages sont dans `docs/plan-sandbox-gravite.md`.

Il est **désactivé par défaut** (comme `bench`) : `cargo c` / `cargo t` de la
Definition of Done compilent le jeu livré **inchangé**. On le lance et le
vérifie à part :

```bash
cargo run --features sandbox
cargo c --features sandbox && cargo t --features sandbox
```

Deux points qui comptent pour un futur agent : les corps célestes portent
`CustomPositionIntegration` (Avian n'intègre pas leur position, `advance_orbits`
l'écrit depuis `Time<Fixed>` — une position **pure fonction du temps**), et
l'accélération passe par `ConstantLinearAcceleration`, **réécrite chaque tick**
(comme `ConstantForce` dans `game::gravity`). La gravité est une **somme** (pas
de corps « dominant », pas d'hystérésis) ; c'est la courbe continue qui évite les
à-coups, pas un lissage du choix.

Il s'inspire de ses voisins sous `../` :

| Projet | Ce qu'on y reprend |
|---|---|
| `auto-battler` | version de Bevy, Avian 2D, features partagées |
| `merchant-rpg` | profils de build, alias cargo, discipline documentaire |
| `texture-shader` | règle dure de non-vérification visuelle |

## Definition of Done

```bash
cargo c   # cargo check --workspace. Exit 0, 0 warning.
cargo t   # cargo test --bins. Tous verts.
```

Ces deux commandes sont la **seule** porte vérifiable par un agent. Un
changement est fini quand elles passent toutes les deux.

## Règle dure : aucune validation visuelle par l'agent

**Un agent ne lance jamais le jeu, n'ouvre jamais de fenêtre, et ne prend jamais
de capture d'écran pour valider un rendu.** Pas de `cargo r` / `cargo rr`, pas
de binaire lancé en arrière-plan, pas de `grim` / `import` / `scrot` /
`hyprshot`, pas de test « je regarde si ça s'affiche ».

La validation visuelle est **réservée au propriétaire du projet**. Un agent ne
peut pas juger un rendu (couleurs, cadrage, lisibilité, absence de bandes,
fluidité), et une fenêtre lancée prend le focus, peut survivre à la commande et
perturbe la session. Ce n'est pas une préférence de style : c'est une règle,
partagée avec `../texture-shader` et `../merchant-rpg`.

Conséquences sur la façon de travailler :

- On vérifie par la **lecture du code** et par les **tests**, jamais à l'œil.
- Un critère « vérifiable » se formule en test (`cargo t`) ou en invariant
  lisible, jamais en « le propriétaire constate que… ».
- Quand un rendu reste incertain après lecture (taille d'un placeholder,
  lisibilité d'une couleur, cadrage de la caméra), on l'écrit comme **point
  ouvert** et on laisse le propriétaire trancher — on ne lance rien.
- Qu'un lien d'asset ait disparu ne se prouve pas par une capture non plus :
  cela se prouve en **lisant le code** (`rg` sur les chemins d'asset, les types
  `Handle<Image>` / `Handle<AudioSource>`, `AssetServer`), pas en lançant le jeu.
