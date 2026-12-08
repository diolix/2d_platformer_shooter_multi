# 2D Physics Platformer Shooter (solo)

A single-player 2D physics‑based platformer shooter written in Rust with Bevy.

## Main Functionality

### Gameplay
- Physics‑based player movement:
  - Move on the ground and in the air
  - Ground jump, then a **fuel jetpack** while airborne: hold Space to thrust upwards along the local vertical, capped at `JETPACK_MAX_SPEED`. Fuel is burnt while thrusting and **recharges continuously while standing on any terrain** — the planet **or** an asteroid (both are in `TERRAIN_COLLISION_GROUP`, so `is_grounded` covers both). The jetpack **cuts out** on bare ground but **stays on** while resting on a rock, and while thrusting it **shoves nearby asteroids aside** (`JETPACK_PUSH_SPEED`, a mass-independent velocity change), so the player carves a path through the belt instead of getting stuck on the first rock. Empty tank: no thrust, but the ground jump stays. The jetpack's only feedback is a **flame under the player whose size/opacity tracks the remaining fuel** — no gauge (the map and minimap remain the only UI surfaces)
  - Affected by external forces
  - Aim and shoot with a weapon
- The player is **immortal**: no health, no damage, no death and no respawn — and therefore **no health/damage HUD**. The UI surfaces are the map, the minimap **and** the text counters (mineral, oxygen and lingot) described below. An explosion still shakes them (`EXPLOSION_EJECTION_INTENSITY`): immortal is not inert
- The player lives in **two places of a single world** (`src/game/ship.rs`): the planet and their **spaceship**, a closed room placed at `SHIP_CENTER = (0, 13000)` — **outside** the planet's gravity field (`10000`) and **outside** the map (`MAP_RADIUS ≈ 10120`, so the ship shows up on no radar). There is **no scene state machine**: the asteroid belt keeps running, a teleport only moves the player's `Position`. `T` (read in `Update`, like the wheel) toggles ship ⇄ planet, on a `2 s` cooldown and ignored while an overlay is open; the game **starts docked at the ship**. The room has its own **local gravity** (`LocalGravity`, `src/game/gravity.rs`): a rectangle where falling is **uniform**, along a world direction, unlike the centred `1/r²` of `Orbit`
- An **oxygen** timer (`src/game/oxygen.rs`) bounds a stay on the planet: base capacity `60 s`, `1/s` drained **on the planet only**, recharged (fast) at the ship; at `0` the player is **forced back** to the ship (the player is immortal, so the penalty is a forced return, never death). The gauge **freezes while the full-screen map `M` is open**. It is shown as a text counter `Oxygene : NN.N s`
- The player has **two weapons**, switched with the **mouse wheel** (`src/game/weapon/`), both with unlimited ammo: the **laser**, the **only weapon at spawn**, and the **Grenade launcher** (a physical projectile that explodes on impact, with Hanabi particles), **locked** at first — you must buy the “Lance-grenades” node in the upgrade graph to get it (paid in **lingots**, the currency from gold rocks). No weapon pickups, and **no on-screen weapon indicator**: you recognise the active weapon by what it fires. Weapons have **no visual**: only the grenade leaves or the beam lights up, no drawn barrel. A wheel notch is read in `Update` (not on the fixed step) because `AccumulatedMouseScroll` resets every rendered frame
- The **laser** (`src/game/weapon/laser.rs`) is a **continuous short-range beam** (`LASER_RANGE`) that stops at the **first obstacle** — both the planet and a rock block it, so you cannot mine through. While it touches an asteroid it pours `LASER_BREAK_PER_SECOND` (50/s) into its **breaking gauge**; every `ASTEROID_BREAK_GAUGE` (100) it deals `1` damage (i.e. **1 damage every 2 s**). The gauge **belongs to the rock and persists** after the beam leaves, and it is **invisible**: the laser's only feedback is the beam itself and the rock breaking
- Two **radar views** (`src/game/map.rs`): a **full-screen map** toggled with `M`, and a permanent **circular minimap** in the top-right corner. Both show the whole planet, the **asteroid belt as a solid ring** (an `Annulus` — a dot per rock would cost `25 600` entities and overlap into an unreadable blob) and the player as a dot (clamped to the edge when out of frame). Orientation is **fixed** (the planet stays still) and the world keeps running; only `M` locks the controls. Each view has its own second render camera (`RenderLayers`) and its own player dot — a dot's on-screen size depends on its camera's scale, and the minimap's scale is much larger. The full-screen map draws over an opaque background (scenery hidden); the minimap does not clear, so its opaque disc draws the circle in the corner while the viewport corners show the game. `M` **hides the minimap** while the map is open
- Small solid **asteroids** orbit the single (large) planet of the level: a **uniform field** of **25 600** rocks (`×20` the previous count), laid out on a **jittered stratified grid** (angular sectors × altitude rows) — no clusters. The old cluster recipe (`96 × 10` + `320` lone) cannot survive `×20`: it would need `1920` clusters of ~`281 u` on a `≈ 35 000 u` ring, i.e. `15 ×` a full turn. The count **stayed** at `25 600` when the belt was **thickened** (`120 → 3120 u`, a `3000 u` band) and the rocks were **enlarged** (radius `8 → 16 u`): at constant count and a larger area, *density = count ÷ area* — the belt is an airy **volume**, not a dense disc. The grid guarantees **distinct** rocks (a `≈ 70 u` cell and a `≈ 45 u` minimum neighbour distance for a `32 u` diameter) and the jitter breaks the regularity. Two grenade explosions destroy one (`2 HP`, `1` damage per explosion, no respawn) — the first merely knocks it back (`ASTEROID_KNOCK_SPEED`) and chips it, which is what makes the knock-back readable. The laser breaks one in **≈ 4 s** of continuous contact (two gauge thresholds at `1` damage each). They are real **dynamic** rigid bodies (heavy explicit mass) but **feel no planetary gravity** — only `Orbiter` entities do; their circular orbit is driven by a `ConstantLinearAcceleration` control law (centripetal term plus two damped springs) acting on a **mobile target** that *follows* the rock (τ = 1 s) and is only pulled back towards its birth radius very slowly (τ = 120 s). A rock is therefore **pushable** — by the player bumping into it, by another rock, or by an explosion — and the displacement holds for a minute or two before fading. Three guard rails keep that in check: the target never drifts more than `ASTEROID_MAX_ORBIT_DRIFT` (200 u) from its birth radius, a hard **ceiling** (`ASTEROID_CEILING_ALTITUDE`) stops rocks escaping upwards, and rocks collide **with each other and with the planet** (`terrain_layers`, restitution 0.5). Every rock draws its own orbital speed (±40% of the nominal period) in a single **counter-clockwise** direction; it is that speed spread, and it alone, that lets one rock catch up with another. The player standing on one is carried along with it; their weight is a *persistent* force, which makes the rock oscillate slowly within the drift bound rather than sink without end. Their layout is deterministic (index hash, no RNG). Rocks **do not all exist physically**: a **streaming** layer (`AsteroidField`) only materialises those within `ASTEROID_STREAM_RADIUS` (`1500 u`) of the player and removes those beyond `ASTEROID_STREAM_DESPAWN_RADIUS` (`1800 u`), every `ASTEROID_STREAM_PERIOD` (`0.25 s`). An absent rock's position is a **pure function of time** (`OrbitalSlot::position_at`), so nothing has to be stored; because the player is the reference, a rock under their feet can never vanish (the support is safe), but a push beyond the radius is lost — an accepted trade-off. Reason: at `25 600` rocks the fixed step cost `≈ 11.5 ms` on average and `≈ 17.1 ms` at peak (measured in release, headless bench), beyond one frame's budget; with streaming it drops to `≈ 0.16 ms` on average (`≈ 0.44 ms` peak). A **second rock type**, the **gold rock** (`AsteroidKind::Gold`), is bigger (radius `30`), heavier (mass `∝ r²`) and tougher (`6 HP`) with a **grey-gold** colour; it lives in its **own altitude band** (`3400–4400 u`, ceiling `4700`) as **256** distinct rocks. It is **the** source of the second currency, the **lingot** — counted as `Lingot : N` in the HUD.

## Project Structure
- `src/` — the whole game: rendering, input, physics simulation and gameplay logic.
  The crate is a single package (`space_incremental`) at the repository root, not
a Cargo workspace.

The game used to be a lockstep multiplayer project (`client` / `server` / `shared`).
Those two extra crates and all networking code have been removed: the simulation
now runs locally at a fixed 60 Hz.

Avian runs in its **default** schedule: it advances itself in `FixedPostUpdate`
and owns `Transform` (written from `Position` / `Rotation`, then interpolated for
the display). Gameplay systems run *before* the step when they inject (forces,
velocity, spawns) and *after* it when they read results (collisions, lifetimes).

### Timing scale

The original lockstep build advanced the simulation with a `1/4 s` step at
60 ticks/s, i.e. **15 simulated seconds per real second**. The current build uses
a `1/60 s` step at the same 60 ticks/s (1 simulated second per real second). To
keep the same on-screen motion, everything that produces a displacement per tick
is scaled **×15** (max speeds, per-tick accelerations, jump and explosion
impulses, projectile speeds) and forces are scaled **×225** (a force is
integrated as `F/m × dt`, so both factors compound). Timers count ticks and are
unchanged.

## How to Run
- Ensure you have Rust installed (edition 2024 toolchain).
- No asset files are required: every visual is a procedural placeholder
  (a Bevy `Mesh2d` + `ColorMaterial`) generated in code, and there is no audio.
- Run it with:

```
cargo run
```

## Technologies Used
- **Rust (edition 2024)**
- **Bevy 0.20** for game logic, rendering and input
- **Avian2D 0.8** for physics simulation
- **Hanabi** for particle effects
