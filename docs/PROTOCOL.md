# Network protocol

Transport: TCP, `TCP_NODELAY` enabled. Each frame is one UTF-8 JSON object followed by a newline. Maximum accepted frame size: 1 MiB. Protocol version: 1.

## Handshake

The client must send `hello` first:

```json
{"type":"hello","version":1,"name":"Alice"}
```

The server replies with `welcome`, or closes the connection after an `error` frame. The server assigns a `client_id`; all subsequent commands are associated with the connection that sent them.

## Client commands

- `apply_impulse`: `{body_id, impulse:{x,y}}`; impulse magnitude is clamped to 100.
- `apply_force`: `{body_id, force:{x,y}}`; force magnitude is clamped to 1000 and cleared after one step.
- `spawn_body`: `{shape, position, velocity, mass}`; circles and axis-aligned rectangles are supported. Mass must be 0.1–1000. A server-wide 512-body limit prevents unbounded growth.
- `create_joint`: `{body_a, body_b, rest_length, stiffness}`.
- `set_gravity`: `{gravity:{x,y}}`; finite vector, magnitude clamped to 100.
- `set_material`: `{body_id, restitution, friction}`; restitution 0–1, friction 0–2.
- `remove_body`: `{body_id}`; also removes all joints attached to that body.
- `set_paused`: `{paused}`.
- `reset`: no fields; restores the demonstration world.

## Server snapshots

At 30 Hz by default, the server broadcasts the complete world: all body IDs, shapes, positions, velocities, masses, restitution, friction, static flags, distance joints, bounds, gravity, integrator, tick, simulation time, sequence, and pause state. Clients render only snapshots; they never integrate or resolve collisions locally.

TCP preserves frame order. A slow client's Tokio broadcast receiver may skip queued snapshots instead of increasing memory without bound. The next complete snapshot repairs all missed intermediate state.

## Example

```json
{"type":"apply_impulse","body_id":3,"impulse":{"x":8.0,"y":4.0}}
```

```json
{"type":"snapshot","sequence":42,"tick":84,"simulation_time":1.4,"paused":false,"integrator":"euler","world":{"bodies":[],"joints":[],"bounds":{"min":{"x":-16.0,"y":0.0},"max":{"x":16.0,"y":18.0}},"gravity":{"x":0.0,"y":-9.81}}}
```
