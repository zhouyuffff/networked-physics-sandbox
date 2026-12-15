# Architecture

```text
GUI client A ─┐                         ┌─ complete snapshots @ 30 Hz
GUI client B ─┼─ JSON/TCP commands ───▶ │ authoritative World @ 60 Hz
GUI client C ─┘                         └─ physics library (no network/GUI)
```

## Physics core

`physics::World` owns bodies and joints. A fixed step performs integration, iterative contact and joint solving, then arena-boundary handling. `WorldSnapshot` is a complete serializable copy. The core has no Tokio or eframe dependency.

## Server

One Tokio task owns and advances the world, avoiding data races. Each connection has a concurrent reader/writer task. Commands enter the simulation through a bounded MPSC queue; snapshots leave through a bounded broadcast channel. The server is authoritative for every mutation.

## Client

Each connection runs on a dedicated current-thread Tokio runtime outside the GUI thread. Standard MPSC transfers messages into `eframe::App::ui`; rendering therefore never waits on socket I/O. The client retains the previous and current complete snapshots and interpolates positions and velocities with a 1.25-interval presentation delay (about 41.7 ms at 30 Hz). It never extrapolates beyond the latest snapshot. New bodies appear immediately, and reset clears interpolation history. Interpolation is presentation-only and never modifies the authoritative simulation.

## Coordinate systems

Physics uses metres-like units with +Y upwards. GUI coordinates use +Y downwards. `ViewTransform` is the only conversion layer and uniformly scales the arena without distorting shapes.
