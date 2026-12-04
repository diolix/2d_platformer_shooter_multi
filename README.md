# 2D Physics Platformer Shooter (solo)

A single-player 2D physics‑based platformer shooter written in Rust with Bevy.

## Main Functionality

### Gameplay
- Physics‑based player movement:
  - Move on the ground and in the air
  - Double jump
  - Affected by external forces
  - Aim and shoot with a weapon
- The player always spawns with a single weapon, the **Grenade launcher (yellow)**, and has unlimited ammo (no more weapon pickups): physical projectile that explodes on impact, damaging and pushing nearby objects
- Small solid **asteroids** orbit the single (large) planet of the level, as dense clusters and as lone rocks at varying altitudes; a single grenade explosion destroys one (no respawn). They are real **dynamic** rigid bodies (heavy explicit mass) but **feel no planetary gravity** — only `Orbiter` entities do; their circular orbit is driven by a `ConstantLinearAcceleration` control law (nominal centripetal term plus two damped springs), so a grenade knock sends a rock off its orbit and it then re-orbits itself. Each cluster and each lone rock draws its own orbital speed (±40% of the nominal period) and its own rotation direction; a cluster's members share their cluster's speed to within ±2%, so a cluster drifts slowly instead of dissolving. The player standing on one is carried along with it and cannot push it. Their layout is deterministic (index hash, no RNG)
- Dying respawns the player at the level start after a short delay

## Project Structure
- `client/` — the whole game: rendering, input, physics simulation and gameplay logic.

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
cargo run -p client
```

## Technologies Used
- **Rust (edition 2024)**
- **Bevy 0.20** for game logic, rendering and input
- **Avian2D 0.8** for physics simulation
- **Hanabi** for particle effects
