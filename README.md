# Networked Physics Sandbox

**Course Project 14 — 35-380**. A complete Rust implementation of an authoritative, multiplayer 2D physics sandbox. The physics engine is implemented from scratch and is independent of networking and GUI code.

## Features

- Circle and axis-aligned rectangle bodies, static obstacles, gravity, forces, impulses, restitution, Coulomb contact friction, and distance joints.
- Semi-implicit Euler and velocity-Verlet integration.
- Circle–circle, circle–rectangle, and rectangle–rectangle collision detection with impulse and positional correction.
- Fixed 60 Hz authoritative simulation and 30 Hz complete-state broadcasts.
- Concurrent Tokio TCP server with a versioned, size-limited newline-delimited JSON protocol.
- Responsive eframe/egui client with delayed snapshot interpolation: drag bodies to apply impulses, right-click to spawn, Shift-click to create joints.
- Refined canvas with body shadows, selection outlines, spawn previews, velocity arrows, live tick/rate/age readouts, and CJK font fallback.
- Pause/resume, reset, force/impulse controls, live velocities, object IDs, and connection status.
- Runtime gravity presets and slider, selected-body restitution/friction editing, and body deletion with automatic joint cleanup.
- Scrollable control panel for smaller windows; Chinese quickstart in `快速开始.md`.
- Unit, regression, and real two-client loopback network tests.

## Requirements

- Rust stable with Cargo (tested with Rust 1.99).
- Windows, macOS, or Linux with a desktop environment for the GUI client.
- On Windows, prebuilt binaries are available under `release/`; no Rust installation is needed to run those binaries.

## Run

For the prebuilt Windows demo, double-click `launch_demo.bat`. It starts the server and auto-connects Alice and Bob. See `快速开始.md` for Chinese instructions and `docs/DEFENSE_SCRIPT.md` for the speaker script.

Terminal 1:

```bash
cargo run --release --bin sandbox-server
```

Terminal 2:

```bash
cargo run --release --bin sandbox-client -- --name Alice
```

Terminal 3 (optional second player):

```bash
cargo run --release --bin sandbox-client -- --name Bob
```

For another machine on the same trusted network, start the server with `--listen 0.0.0.0:7600`, allow TCP port 7600 through the host firewall, and start the client with `--server SERVER_IP:7600`. There is no authentication or TLS; do not expose this course project directly to the public Internet.

To select Verlet integration:

```bash
cargo run --release --bin sandbox-server -- --integrator verlet
```

## Controls

| Action | Effect |
|---|---|
| Click a body | Select it and inspect position, velocity, and mass |
| Drag a body and release | Apply an impulse along the drag vector |
| Right-click empty space | Spawn the selected circle/rectangle |
| Shift-click a second body | Create a distance joint from the selected body |
| Space | Pause/resume the authoritative simulation |
| R | Reset the shared demonstration world |
| Gravity presets / slider | Apply a shared gravity vector through the server |
| Material sliders | Edit the selected body's restitution and friction |
| Delete | Remove the selected body and its attached joints |

All mutations are validated and applied by the server. Snapshot interpolation changes presentation only and never becomes authoritative physics state.

## Verify

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo doc --no-deps
cargo run --release --bin physics-analysis
```

The numerical experiment writes `artifacts/integrator_comparison.csv`. Protocol and architecture details are in `docs/PROTOCOL.md` and `docs/ARCHITECTURE.md`; a presentation script is in `docs/DEMO.md`; the full English script, Q&A, and recovery plan are in `docs/DEFENSE_SCRIPT.md`.

## Source layout

```text
src/physics/          Pure Rust simulation library with Rustdoc
src/interpolate.rs    Presentation-only snapshot interpolation
src/protocol.rs       Versioned messages and frame encoding
src/bin/server.rs     Authoritative Tokio server
src/bin/client.rs     Responsive eframe GUI client
src/bin/physics_analysis.rs  Reproducible Euler/Verlet experiment
tests/                Physics regressions and two-client TCP test
```
