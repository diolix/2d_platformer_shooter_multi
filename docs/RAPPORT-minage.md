# Rapport — Minage des ressources et effet visuel (Shelldiver)

Analyse du code compilé de `Shelldiver.exe` (GameMaker **YYC**, code natif x86‑64).
Aucune source GML n'existe dans `data.win` : tout a été reconstruit par
désassemblage, cartographie des symboles et identification des ressources.

---

## 1. Les entités impliquées

### L'outil de minage (« le laser »)

| Ressource | Rôle |
|---|---|
| `par_tool` | classe de base des outils (aucun code) |
| **`o_plasma_gun`** | le pistolet laser (parent `par_tool`), sprite `s_plasma_gun` |
| `o_plasma_projectile` | le **projectile laser** tiré (parent `par_projectile`), sprite `s_plasma_projectile` (20×20) |
| `o_plasma_explosion` | explosion à l'impact |
| shader **`sh_plasma`** | teinte rouge additive appliquée au plasma |

> Le jeu possède aussi `o_bubble_gun` / `o_bubble_projectile` : c'est l'arme de
> base. Le « laser » décrit ici est bien le **plasma**.

### Les blocs de ressources

Hiérarchie réelle (relevée dans `data/objects.txt`) :

```
par_entity
└── par_ocean_entity
    └── par_resource_block          <- toute la logique de minage/destruction
        ├── par_scrap_block    -> o_scrap_block_01..03      (s_scrap_block_0x)
        ├── par_crystal_block  -> o_crystal_block_01..03    (s_crystal_block_0x)
        ├── par_mush_block     -> o_mush_block_01..03       (s_mush_block_0x)
        └── par_obsidian_block -> o_obsidian_block_01..03   (s_obsidian_block_0x)
```

⚠️ **`o_rock_01..04` ne sont PAS minables** : ils héritent de `par_prop`
(100 % décoratif, aucun événement, pas de parent `par_resource_block`). Ce sont
les rochers de décor du fond. Les « rochers » destructibles au sens du jeu sont
les blocs `par_resource_block` ci‑dessus.

### Événements utiles

| Objet | Événements |
|---|---|
| `par_resource_block` | Create, **Step_0**, **Step_1** (Begin Step) |
| `par_scrap_block` | Create seul (la logique est dans le parent) |
| `o_plasma_projectile` | Create, **Step_0** |
| `par_projectile` | Create, **Step_0**, Draw_0 |
| `o_plasma_gun` | Create, Step_2 (End Step), Draw_0 |

---

## 2. Flux de code du minage

Chaîne reconstruite par analyse du graphe d'appels (chaque appel résolu vers sa
fonction grâce à la carte `exe/symbol_map.txt`) :

```
o_plasma_projectile_Step_0            (0x1401ecd80)
   ├── get_chance                     (0x1400505b0)   RNG (critique/explosion…)
   ├── damage_entity                  (0x14003fde0)   applique les dégâts à la cible
   │      └── damage_vfx              (0x140040990)   ← EFFET VISUEL D'IMPACT
   │             ├── create_text_vfx  (0x140042610)   nombre de dégâts flottant
   │             └── create_part_system (0x140048010)  particules d'impact
   │                    └── automanage_part_system (0x140047790)  [scr_draw]
   │                           └── part_* (runtime, ex 0x14064c0b0 part_particles_burst)
   ├── screen_shake                   (0x140033e40)   [scr_camera]
   └── play_sound_at                  (0x1400a0070)   [scr_sound]

par_resource_block_Step_0             (0x14048f000)   ← DESTRUCTION
   ├── create_part_system  ×2                          particules de destruction
   ├── get_chance          ×2                         tirage du butin
   ├── collectables_create             (0x1400377b0)   [scr_collectables] spawn des ressources
   ├── screen_shake
   └── play_sound_at
```

Autrement dit :

1. **Impact (le bloc encaisse)** — le projectile détecte la collision, appelle
   `damage_entity` qui déclenche `damage_vfx` : c'est lui qui crée **l'éclat
   visuel d'impact + le nombre de dégâts**, complété par un **screen shake** et
   un **son** joués par le projectile.
2. **Destruction (points de vie à zéro)** — `par_resource_block_Step_0` crée les
   particules d'explosion, lance `collectables_create` (les ressources à
   ramasser), secoue la caméra et joue le son d'explosion.

---

## 3. L'effet visuel : les systèmes de particules

Extraits de `data.win` (chunks `PSYS`/`PSEM`) via `ProjectDumper` — voir
`data/particle_systems.txt`, `data/particle_emitters.txt`,
`data/particle_systems_map.txt`.

### `ps_resource_hit_vfx_01` — éclat à chaque coup de laser

| Paramètre | Valeur |
|---|---|
| Paramètre | Valeur (émetteur #29) |
|---|---|
| sprite | **`s_resource_hit_vfx_01`** — **9 frames animées**, 45×35, origine (22,19), **20 FPS** |
| mode | `Burst`, **EmitCount = 1** |
| durée de vie | **20–30** frames |
| couleurs | Start/Mid = `0xFFFFFFFF`, End = `0x00FFFFFF` |
| blending | **additif** (`AdditiveBlend = 1`) |
| Animation | `Animate = 1`, `FrameIndex = 0`, `Stretch = 1` |
| orientation | **aléatoire 0–360°** (`OrientationMin/Max = 0/360`) |
| taille | 1×1, `SizeIncrease = 0`, `SizeWiggle = 0` |
| vitesse | **0** (`SpeedMin/Max = 0`) |
| gravité | 0 |
| zone | rectangle 1×1, delay/interval 0 |

> Ce n'est **pas** un simple flash : c'est une **animation de 9 frames**
> (éclat/étincelle) jouée **une fois**, orientée aléatoirement, posée au point
> d'impact, en blending additif. (Série sœur non utilisée ici :
> `s_hit_vfx_01..04`, 4 frames.)

### `ps_resource_block_destroy` — explosion à la destruction

| Paramètre | Valeur (émetteur #28) |
|---|---|
| sprite | **`s_bubble_vfx`** — **1 frame**, 39×39, origine (19,19) |
| mode | `Burst`, **EmitCount = 40** |
| distribution | **Gaussian** |
| durée de vie | **35–300** frames |
| couleurs | Start `0xB0FFFFFF` → Mid `0x85FFFFFF` → End `0x00FFFFFF` |
| blending | **additif** |
| vitesse | **3–4**, `SpeedIncrease = -0.1` (freine) |
| direction | 0–360°, `DirectionWiggle = 20` |
| taille | 0.08–0.2, `SizeIncrease = 0.0001`, `SizeWiggle = 0.01` (gonfle légèrement) |
| gravité | 0 |
| orientation | fixe 0 |

### Encadrement

- **Screen shake** : `screen_shake` (`scr_camera`) — appelé à l'impact *et* à la
  destruction.
- **Shader plasma** `sh_plasma` : teinte rouge additive utilisée pour le rendu
  du laser/hit. Code :
  ```glsl
  uniform float u_red_amount;
  vec4 base_color = v_vColour * texture2D(gm_BaseTexture, v_vTexcoord);
  if (base_color.b < .7) base_color.rgb *= mix(vec3(1.), vec3(1.,0.,0.), u_red_amount);
  else                   base_color.rgb *= mix(vec3(1.), vec3(1.,0.,0.), u_red_amount * .15);
  ```
- **Nombre de dégâts** : `create_text_vfx` (`scr_damage`) — texte flottant.

## 4. Sons (un par type de bloc)

| Événement | Sons |
|---|---|
| coup reçu | `snd_scrap_hit_01..03`, `snd_crystal_hit_01..03`, `snd_mushroom_hit_01..03`, `snd_obsidian_hit_01..03` |
| destruction | `snd_resource_block_explodes` |
| outil | `snd_plasma_gun_shoots`, `snd_plasma_gun_loop`, `snd_plasma_gun_ready` |
| explosion plasma | `snd_plasma_explosion` |

Chaque famille de bloc a donc sa propre banque de sons d'impact (choisie dans
`par_resource_block` selon le type).

---

## 5. Table des adresses (fonctions clés)

| Symbole | Adresse | Taille | Fichier source |
|---|---|---|---|
| `par_resource_block_Step_0` | `0x14048f000` | 13328 | obj `par_resource_block` |
| `par_resource_block_Create_0` | `0x14048e680` | 1976 | obj |
| `par_resource_block_Step_1` | `0x140492410` | 164 | obj |
| `par_scrap_block_Create_0` | `0x1404942e0` | 406 | obj |
| `o_plasma_projectile_Step_0` | `0x1401ecd80` | 13671 | obj |
| `o_plasma_projectile_Create_0` | `0x1401ec040` | 1470 | obj |
| `o_plasma_gun_Create_0` | `0x1401de0e0` | 5793 | obj |
| `o_plasma_gun_Step_2` | `0x1401e0650` | 36317 | obj |
| `o_plasma_gun_Draw_0` | `0x1401e9430` | 11276 | obj |
| `par_projectile_Step_0` | `0x140487ef0` | 15896 | obj |
| `damage_entity` | `0x14003fde0` | 2979 | script `damage_entity` |
| `damage_info` | `0x14003fb40` | 671 | script `damage_info` |
| `damage_vfx` | `0x140040990` | 6771 | script `damage_vfx` |
| `create_text_vfx` | `0x140042610` | 7369 | local de `scr_damage` |
| `create_part_system` | `0x140048010` | 788 | script `create_part_system` |
| `automanage_part_system` | `0x140047790` | 2176 | local de `scr_draw` |
| `screen_shake` | `0x140033e40` | 1000 | local de `scr_camera` |
| `play_sound_at` | `0x1400a0070` | 3263 | local de `scr_sound` |
| `collectables_create` | `0x1400377b0` | 5597 | local de `scr_collectables` |
| `get_chance` | `0x1400505b0` | 331 | script `get_chance` |

---

## 6. Comment c'est fait (chaîne de preuves)

1. **Désassemblage** : `objdump -d` → `exe/disasm.asm` (2,67 M lignes),
   annoté par les bornes `.pdata` → `exe/disasm_annotated.asm` (32 561 fonctions).
2. **Noms de fonctions** : les chaînes `gml_*` de l'exe (4035) et le fait que
   chaque fonction YYC charge l'adresse de son propre nom → carte
   `exe/symbol_map.txt` (2431 fonctions nommées).
3. **Built-ins du runtime** : les fonctions du runner contiennent des messages
   `"<nom> :: erreur"` (ex. `part_particles_burst :: particle system asset …`)
   → `exe/builtin_map.txt` (`part_particles_burst` = `0x14064c0b0`, etc.).
4. **Graphe d'appels** : `exe/func_calls.py` résout chaque `call` vers un symbole
   GML ou un built-in (utilisé pour reconstruire le flux section 2).
5. **Particules** : extension de `ProjectDumper` pour exporter les chunks
   `PSYS`/`PSEM` de `data.win` → paramètres exacts section 3.

Méthode reproductible : `exe/build_symbolmap.py`, `exe/build_builtinmap.py`,
`exe/func_calls.py`, `exe/func_strings.py`, `exe/dumparound.py`.

---

## 7. Limites de l'analyse

- Le GML étant compilé, les **noms de variables** et les **constantes de jeu**
  (points de vie, multiplicateurs de dégâts) sont passés en *hash* au runtime :
  on ne les lit pas directement dans le binaire, contrairement aux noms de
  fonctions/ressources. Le comportement décrit ici est celui du **graphe
  d'appels + des données d'assets**, pas d'une relecture ligne-à-ligne du GML.
- Les identifiants numériques d'assets passés aux built-ins (`{10, 11}` observés
  dans `damage_vfx`) ne sont pas décodables sans la table runtime des assets.
- Pour aller au bout (pseudo‑C lisible), il faudrait **Ghidra** + l'application
  automatique de `exe/symbol_map.txt` + `exe/builtin_map.txt`.

---

## 8. Recette de recréation (spec autonome)

> Ce qui suit suffit à reproduire l'effet dans un autre moteur (type GameMaker,
> ou n'importe quel système de particules). Les valeurs sont **exactes**
> (extraites de `data/particle_emitters.txt`).

### 8.1 Fichiers à récupérer dans ce dépôt

| Fichier | Contenu |
|---|---|
| `sprites/s_resource_hit_vfx_01_0.png` … `_8.png` | **9 frames** de l'éclat d'impact (45×35, origine 22,19) |
| `sprites/s_bubble_vfx_0.png` | 1 frame de la bulle de destruction (39×39, origine 19,19) |
| `sprites/s_plasma_projectile_0..2.png` | 3 frames du projectile |
| `sprites/s_scrap_block_0x_0.png`, etc. | les blocs (si besoin du contexte) |
| `data/shaders/sh_plasma.*` | shader de teinte rouge additive |
| `audio/` (manifest : `audio/_manifest.csv`) | sons extraits |
| `data/particle_emitters.txt`, `data/particle_systems_map.txt` | spec brute de **tous** les systèmes |

### 8.2 Émetteur « impact » (à chaque coup de laser)

```
Mode            = Burst
EmitCount       = 1
Sprite          = s_resource_hit_vfx_01   ; 9 frames, 20 FPS, Animate=1, Stretch=1
FrameIndex      = 0
LifetimeMin/Max = 20 / 30                 ; frames
StartColor      = 0xFFFFFFFF
MidColor        = 0xFFFFFFFF
EndColor        = 0x00FFFFFF
AdditiveBlend   = true
ScaleX/Y        = 1 / 1
Size 1..1 (SizeIncrease=0, SizeWiggle=0)
Speed 0..0, GravityForce=0
Direction 0..0
Orientation 0..360 (aléatoire)
Shape           = Rectangle, region 1x1
Delay/Interval  = 0
SpawnOnDeath    = none
```

Position de spawn = **point d'impact** (position du projectile au moment de la
collision).

### 8.3 Émetteur « destruction » (bloc détruit)

```
Mode            = Burst
EmitCount       = 40
Distribution    = Gaussian
Sprite          = s_bubble_vfx             ; 1 frame, 39x39, origine 19,19
LifetimeMin/Max = 35 / 300
StartColor      = 0xB0FFFFFF
MidColor        = 0x85FFFFFF
EndColor        = 0x00FFFFFF
AdditiveBlend   = true
Size 0.08..0.2, SizeIncrease=0.0001, SizeWiggle=0.01
Speed 3..4, SpeedIncrease=-0.1
Direction 0..360, DirectionWiggle=20
GravityForce    = 0
Orientation 0..0
```

Position de spawn = **centre du bloc**. À coupler avec :

- `screen_shake` (les arguments exacts ne sont pas décodables sans la table
  runtime des assets, mais une valeur **`5`** apparaît juste avant l'appel —
  intensité probable) ;
- son `snd_resource_block_explodes` ;
- `collectables_create` (apparition du butin — tables de drop à extraire de
  `scr_collectables`).

### 8.4 Déroulé temporel

1. **Collision projectile ↔ bloc** — jouer l'émetteur « impact » au point
   d'impact, orienté aléatoirement ; afficher le nombre de dégâts (`create_text_vfx`) ;
   `screen_shake` ; son d'impact de la famille
   (`snd_{scrap|crystal|mushroom|obsidian}_hit_01..03`).
2. **HP ≤ 0** — jouer l'émetteur « destruction » (40 bulles Gaussiennes au
   centre), `screen_shake`, `snd_resource_block_explodes`, et
   `collectables_create` (drops), puis `instance_destroy()` du bloc.

### 8.5 Ce qui reste à extraire pour du 1:1

- Paramètres exacts de `screen_shake` (magnitude/durée décroissante).
- Tables de drop de `collectables_create` (objet → quantité/rareté).
- Points de vie de chaque bloc (hash runtime, non lisible directement).
- Volume/pitch passés à `play_sound_at`.
