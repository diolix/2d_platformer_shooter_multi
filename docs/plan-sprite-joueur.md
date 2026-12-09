# Plan — avatar sprite du joueur (idle / marche)

## Demande

Remplacer le placeholder capsule `Mesh2d` du joueur par deux PNG fournis :

| Fichier source | Destination | Contenu mesuré |
|---|---|---|
| `~/Downloads/astronaute_64x64_5c.png` | `assets/textures/player_idle.png` | `64×64`, contenu **`24×60`** px centré, **4 couleurs + transparent**, alpha binaire |
| `~/Downloads/astronaute_walk_256x64_4c.png` | `assets/textures/player_walk.png` | **`256×64`** = **4 frames `64×64`**, contenu `32×60`, **4 couleurs + transparent** |

Les deux dessins **regardent à gauche** (sac à dos à droite du torse) : c'est la
frame par défaut, `flip_x` donne la face droite.

## Décisions (arbitrées dans l'interview)

1. **Échelle `4/3`** : le contenu fait `60` px source pour une capsule de
   `PLAYER_HEIGHT + 2 × PLAYER_RADIUS = 80 u`. `80 / 60 = 1,333` → contenu
   `80 u` = `40 px` de canvas, l'avatar remplit exactement son collider.
   *Compromis assumé* : `1 px` source = `1,33 px` canvas, donc des colonnes
   inégales après l'upscale entier du canvas, et un downscale de 33 % qui
   supprime des lignes de l'art.
2. **Cadence de marche ∝ vitesse** : `phase += |v_horizontale propre| × dt /
   PLAYER_WALK_STRIDE × 4 frames`, `frame = floor(phase) % 4`, remise à zéro sous
   `PLAYER_WALK_MIN_SPEED`. Les pieds ne patinent pas. `STRIDE = 200 u` par cycle
   complet, soit `≈ 9 img/s` (`0,44 s` par cycle) à `GROUND_MAX_SPEED`
   (`450 u/s`) — ralenti `×2` après réglage, à la demande du propriétaire.
3. **Les deux PNG sont utilisés tels quels**, sans retouche. L'idle est la
   version **même famille de palette** que la marche (`4` couleurs + transparent,
   alpha binaire) : les deux fichiers partagent le style pixel art plat, les
   valeurs nuancent de `≤ 8/255` d'un fichier à l'autre. La décision initiale
   (« saut de style assumé ») portait sur un premier idle anti-aliasé à 131
   couleurs, remplacé par le propriétaire.
4. **Aucune teinte** : le sprite garde ses couleurs, `PlayerColor` ne sert plus
   qu'au **point du radar** (`map.rs`, `Visuals::player_materials`).
5. **Retournement sur la souris**, règle existante conservée : `flip_x =
   player.face_right`. Conséquence visible, assumée : en reculant, on voit
   l'astronaute marcher « à l'envers ».
6. **Aucun repli runtime** si un PNG manque : un test unitaire garde les deux
   fichiers présents et à la bonne taille.

## Ce que ce lot ne fait pas

- Pas de frames d'air/jetpack/saut : en l'air, c'est l'idle figé (demande).
- Pas d'animation d'idle (l'idle PNG est une frame unique).
- Pas de nouveau sprite pour le point du radar, la flamme du jetpack, les
  armes, les rochers, le vaisseau : seuls les visuels du **joueur** changent.
- Pas de refonte du collider : la capsule `40×80 u` reste la vérité physique.
- Pas de réécriture des plans historiques `docs/plan-pixel-art.md` et
  `docs/plan-fond-nebuleuse.md` : ils décrivent l'état d'alors. L'invariant
  « aucun sprite sur la couche monde » est **remplacé** ici et dans
  `AGENTS.md` (le joueur est désormais un sprite sur la couche `0`, et le seul).

## Contraintes du projet respectées

- `Sprite` existe déjà dans les features (`bevy/2d` → `bevy_sprite` + `png`),
  et `ImagePlugin::default_nearest()` est global : le joueur hérite du
  `Nearest` sans réglage par asset (seul le fond force `Linear`).
- Le HUD, la carte et la minimap restent en résolution native : le sprite joueur
  vit dans la `SceneImage` (`640×360`), sur les couches `0` (monde), pas `1`/`2`/`3`.
- La flamme du jetpack reste un enfant du joueur ; son orifice
  (`-(PLAYER_RADIUS + PLAYER_HEIGHT/2) = -40 u`) tombe exactement sur le bas du
  contenu du sprite (`80 u` centré sur le centre physique).
- Aucune validation visuelle par un agent : tout est vérifié par `cargo c`,
  `cargo t` et des invariants lisibles.

## Étapes (chacune finit verte)

1. **Assets** — copier les deux PNG sous `assets/textures/` aux noms ci-dessus
   (ASCII, minuscules). Vérif verte : test qui lit l'en-tête PNG et asserte
   `64×64` et `256×64`.
2. **Ressource** — `PlayerAvatar { idle, walk, walk_layout }`, créée en
   `PreStartup` (`AssetServer` + `Assets<TextureAtlasLayout>`), layout
   `TextureAtlasLayout::from_grid(UVec2::splat(64), 4, 1, None, None)`.
3. **Spawn** — `on_player_spawn` crée un `Sprite` (image idle, `custom_size =
   Some(splat(64 × 4/3))`, `flip_x`, `RenderLayers::layer(0)`) au lieu du
   `Mesh2d` + `MeshMaterial2d`. `Transform` de l'enfant à l'identité :
   l'art est centré dans sa frame, donc `PLAYER_VISUAL_OFFSET` et
   `PLAYER_VISUAL_FLIP_X` disparaissent.
4. **Retournement** — `y_flip` n'écrit plus de rotation π autour de `Y` (elle
   rendrait le quad dos à la caméra) ni de translation : il écrit
   `Sprite::flip_x`. Même système, même phase (`FixedPostUpdate`).
5. **Animation** — `animate_player_sprite` en `Update` : bascule
   idle ⇄ marche (`Sprite.image` + `TextureAtlas { layout, index }`), phase
   avancée par la vitesse **propre** (`LinearVelocity - Player::carried_velocity`)
   projetée sur l'axe horizontal local, gelée si `!is_grounded` ou sous le seuil.
6. **Ménage** — `Visuals::player_mesh` supprimé (`player_materials` **conservé**
   pour le point du radar), commentaires de `profile.rs` / `visuals.rs` mis à
   jour, `TextureAtlasLayout` initialisé dans le harnais headless
   (`src/main.rs::headless_app`), test d'invariant des sprites réécrit
   (`3` sprites : canvas `3`, fond `4`, joueur `0` — et **un seul** sur `3`).
7. **Docs** — `AGENTS.md` : cinq fichiers d'asset, avatar sprite, invariant de
   couche révisé.

## Pièges concrets

- **`assert_eq!(sprites.len(), 2)` dans `src/main.rs`** : un sprite sans
  `RenderLayers` n'est **pas** vu par ce test (`query_filtered<&RenderLayers,
  With<Sprite>>`). Le joueur porte donc explicitement `RenderLayers::layer(0)`,
  sinon l'invariant est faux mais vert.
- **Harnais headless** : `Assets<TextureAtlasLayout>` n'est enregistré que par
  `ImagePlugin`, absent des tests → `.init_asset::<TextureAtlasLayout>()`.
- **`Sprite::flip_x` vs rotation π** : l'ancien `y_flip` tournait l'enfant autour
  de `Y`. Inoffensif sur une capsule, invisible-faux sur un quad.
- **`custom_size` doit rester posé** quand on échange `Sprite.image` et
  `texture_atlas` : les deux images n'ont pas la même taille brute (`64×64` vs
  `256×64`), seule la rect d'atlas (`64×64`) les réconcilie.
- **Vitesse transportée** : sur un astéroïde, le joueur va vite sans marcher.
  La phase lit `v - carried_velocity`, sinon l'animation tourne à l'arrêt.
- **Frame 0 / 2 de la marche** : contenu `14..45` (jambe tendue), frames 1 / 3
  `20..45`. L'ancre reste le **centre de frame** : le torse ne saute pas, seules
  les jambes sortent.

## Critères de fini

- `cargo c` : exit 0, **0 warning**.
- `cargo t` : tous verts, dont :
  - `player_sprites_are_present` (les deux PNG, dimensions exactes) ;
  - `walk_phase_advances_with_distance` (une foulée de `PLAYER_WALK_STRIDE` = un
    cycle,
    `rem_euclid` sur 4 frames) ;
  - l'invariant de sprites de `src/main.rs` (3 sprites, 1 seul sur la couche 0).
- `rg "player_mesh|PLAYER_VISUAL_OFFSET|PLAYER_VISUAL_FLIP_X" src/` ne renvoie
  rien.

## Point ouvert (à trancher à l'œil, par le propriétaire)

- L'**échelle `4/3`** rend certaines colonnes du sprite larges de 1 px et
  d'autres de 2 px dans le canvas. Si c'est gênant, la sortie est de fournir une
  planche déjà dessinée en `20×40 px` (voir l'option écartée dans l'interview).
- Les deux palettes sont **très proches mais pas identiques** (`(66,59,61)` vs
  `(63,53,57)`, `(249,249,248)` vs `(246,246,247)`, `(162,158,175)` vs
  `(170,164,185)`, `(9,9,9)` vs `(9,9,10)`) : le personnage peut changer de
  teinte de quelques crans à chaque arrêt/démarrage. Corriger demanderait de
  réécrire une palette — non fait, c'est un jugement visuel.
- L'**échelle `4/3`** rend certaines colonnes du sprite larges de 1 px et
  d'autres de 2 px dans le canvas. Si c'est gênant, la sortie est de fournir une
  planche déjà dessinée en `20×40 px` (voir l'option écartée dans l'interview).