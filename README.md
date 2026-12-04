# 2D Physics Platformer Shooter (solo)

A single-player 2D physics‑based platformer shooter written in Rust with Bevy.

## Main Functionality

### Gameplay
- Physics‑based player movement:
  - Move on the ground and in the air
  - Ground jump, then a **fuel jetpack** while airborne: hold Space to thrust upwards along the local vertical, capped at `JETPACK_MAX_SPEED`. Fuel is burnt while thrusting and **recharges continuously while standing on any terrain** — the planet **or** an asteroid (both are in `TERRAIN_COLLISION_GROUP`, so `is_grounded` covers both). Empty tank: no thrust, but the ground jump stays. The jetpack's only feedback is a **flame under the player whose size/opacity tracks the remaining fuel** — no gauge (the map and minimap remain the only UI surfaces)
  - Affected by external forces
  - Aim and shoot with a weapon
- The player is **immortal**: no health, no damage, no death and no respawn — and therefore **no health/damage HUD** (the `ui/` module is gone; the map and the minimap are the only UI surfaces). An explosion still shakes them (`EXPLOSION_EJECTION_INTENSITY`): immortal is not inert
- The player has **two weapons**, switched with the **mouse wheel** (`src/game/weapon/`), both with unlimited ammo: the **Grenade launcher** (active at spawn), a physical projectile that explodes on impact, damaging and pushing nearby objects; and the **laser**. No weapon pickups, and **no on-screen weapon indicator**: you recognise the active weapon by what it fires. Weapons have **no visual**: only the grenade leaves or the beam lights up, no drawn barrel. A wheel notch is read in `Update` (not on the fixed step) because `AccumulatedMouseScroll` resets every rendered frame
- The **laser** (`src/game/weapon/laser.rs`) is a **continuous short-range beam** (`LASER_RANGE`) that stops at the **first obstacle** — both the planet and a rock block it, so you cannot mine through. While it touches an asteroid it pours `LASER_BREAK_PER_SECOND` (50/s) into its **breaking gauge**; every `ASTEROID_BREAK_GAUGE` (100) it deals `1` damage (i.e. **1 damage every 2 s**). The gauge **belongs to the rock and persists** after the beam leaves, and it is **invisible**: the laser's only feedback is the beam itself and the rock breaking
- Two **radar views** (`src/game/map.rs`): a **full-screen map** toggled with `M`, and a permanent **circular minimap** in the top-right corner. Both show the whole planet, the asteroids as dots and the player as a dot (larger, clamped to the edge when out of frame). Orientation is **fixed** (the planet stays still) and the world keeps running; only `M` locks the controls. Each view has its own second render camera (`RenderLayers`) and its own set of dots — a dot's on-screen size depends on its camera's scale, and the minimap's scale is much larger. The full-screen map draws over an opaque background (scenery hidden); the minimap does not clear, so its opaque disc draws the circle in the corner while the viewport corners show the game. `M` **hides the minimap** while the map is open
- Small solid **asteroids** orbit the single (large) planet of the level, as dense clusters and as lone rocks at varying altitudes; two grenade explosions destroy one (`2 HP`, `1` damage per explosion, no respawn) — the first merely knocks it back (`ASTEROID_KNOCK_SPEED`) and chips it, which is what makes the knock-back readable. The laser breaks one in **≈ 4 s** of continuous contact (two gauge thresholds at `1` damage each). They are real **dynamic** rigid bodies (heavy explicit mass) but **feel no planetary gravity** — only `Orbiter` entities do; their circular orbit is driven by a `ConstantLinearAcceleration` control law (centripetal term plus two damped springs) acting on a **mobile target** that *follows* the rock (τ = 1 s) and is only pulled back towards its birth radius very slowly (τ = 120 s). A rock is therefore **pushable** — by the player bumping into it, by another rock, or by an explosion — and the displacement holds for a minute or two before fading. Three guard rails keep that in check: the target never drifts more than `ASTEROID_MAX_ORBIT_DRIFT` (200 u) from its birth radius, a hard **ceiling** (`ASTEROID_CEILING_ALTITUDE`) stops rocks escaping upwards, and rocks collide **with each other and with the planet** (`terrain_layers`, restitution 0.5). Each cluster and each lone rock draws its own orbital speed (±40% of the nominal period) and its own rotation direction; a cluster's members share their cluster's speed to within ±2%, so a cluster drifts slowly instead of dissolving. The player standing on one is carried along with it; their weight is a *persistent* force, which makes the rock oscillate slowly within the drift bound rather than sink without end. Their layout is deterministic (index hash, no RNG)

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
