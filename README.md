# Multiplayer Physics Game

A Rust workspace for a multiplayer 2D physics‑based platformer shooter. It includes a real‑time client, a dedicated server, and shared protocol/types used by both sides.

## Main Functionality

### Gameplay
- Physics‑based player movement:
  - Move on the ground and in the air
  - Double jump
  - Affected by external forces
  - Aim and shoot with a weapon
- Weapon pickups give a random weapon on contact (with cooldowns)
- Two weapons are available:
  - **Grenade launcher (yellow)**: physical projectile that explodes on impact, damaging and pushing nearby players
  - **Laser gun (green)**: straight projectile that damages targets on hit
- Gravity, players, and projectiles can orbit around planets and move between different planets

### Networking
- Gameplay and physics logic advance when the client has all other clients’ inputs for the step, making it easier to add game/physics logic
- Lobby system: players can create/join lobbies (handled by the server)
- Encrypted communication
- Server acts as a relay; clients don’t know each other’s IP addresses

## Project Structure
- `client/` — game client:
  - Rendering
  - Input
  - Physics simulation
  - Gameplay logic
  - Networking to synchronize the game world
- `shared/` — communication protocol between client and server
- `server/` — lobbies and relay server for peer‑to‑peer (clients don’t know other clients’ IP addresses)

## How to Run
- Ensure you have Rust installed (edition 2024 toolchain).
- The client requires the `assets/` directory inside `client/` for visuals and audio. Without it, the game will run but you won't see sprites or hear sounds.
- In one terminal, run the server:
  - Self‑signed cert (default): `cargo run -p server`
  - With your cert/key: `cargo run -p server -- --cert --cert-path /path/to/fullchain.pem --key-path /path/to/privkey.pem`
- In another terminal, run the client:
  - `cargo run -p client`

## Technologies Used
- **Rust (edition 2024)** workspace with `client`, `server`, and `shared` crates
- **Bevy** for game logic, rendering, sound, input
- **Rapier2D + nalgebra** for physics simulation
- **Hanabi** for particle effects
- **Tokio** for async runtime
- **WebTransport** (`wtransport` / `xwt-*`) for networking
- **bincode** for compact message serialization