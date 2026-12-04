# 2D Physics Platformer Shooter (solo)

A single-player 2D physics‑based platformer shooter written in Rust with Bevy.

## Main Functionality

### Gameplay
- Physics‑based player movement:
  - Move on the ground and in the air
  - Double jump
  - Affected by external forces
  - Aim and shoot with a weapon
- Weapon pickups give a random weapon on contact (with cooldowns)
- Two weapons are available:
  - **Grenade launcher (yellow)**: physical projectile that explodes on impact, damaging and pushing nearby objects
  - **Laser gun (green)**: straight projectile that damages the player on hit
- Gravity, the player, and projectiles orbit around planets and can move between different planets
- Dying respawns the player at the level start after a short delay

## Project Structure
- `client/` — the whole game: rendering, input, physics simulation and gameplay logic.

The game used to be a lockstep multiplayer project (`client` / `server` / `shared`).
Those two extra crates and all networking code have been removed: the simulation
now runs locally at a fixed 60 Hz.

## How to Run
- Ensure you have Rust installed (edition 2024 toolchain).
- The game requires the `assets/` directory inside `client/` for visuals and
  audio. Without it, the game runs but you won't see sprites or hear sounds.
- Run it with:

```
cargo run -p client
```

## Technologies Used
- **Rust (edition 2024)**
- **Bevy 0.20** for game logic, rendering, sound, input
- **Avian2D 0.8** for physics simulation
- **Hanabi** for particle effects
