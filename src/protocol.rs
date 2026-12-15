//! Versioned newline-delimited JSON protocol used over TCP.
//!
//! Every frame is one UTF-8 JSON object terminated by `\n`. Clients send
//! [`ClientMessage`] values and the server sends [`ServerMessage`] values.
//! Snapshots contain the complete world rather than fragile deltas.

use crate::physics::{BodyId, Integrator, JointId, Shape, Vec2, WorldSnapshot};
use serde::{de::DeserializeOwned, Deserialize, Serialize};

/// Current wire-protocol version.
pub const PROTOCOL_VERSION: u16 = 1;
/// Maximum accepted size of one JSON frame, including its newline.
pub const MAX_FRAME_BYTES: usize = 1024 * 1024;
/// Number of authoritative physics steps per second.
pub const PHYSICS_TICK_RATE: u32 = 60;
/// Number of complete world broadcasts per second.
pub const SNAPSHOT_RATE: u32 = 30;

/// Commands sent from a client to the authoritative server.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMessage {
    /// Initial handshake; it must be the first message on a connection.
    Hello {
        /// Protocol version expected by the client.
        version: u16,
        /// Human-readable display name used in logs.
        name: String,
    },
    /// Apply an instantaneous linear impulse to an existing body.
    ApplyImpulse {
        /// Target body.
        body_id: BodyId,
        /// Impulse vector, clamped by the server.
        impulse: Vec2,
    },
    /// Apply a force during the next fixed simulation step.
    ApplyForce {
        /// Target body.
        body_id: BodyId,
        /// Force vector, clamped by the server.
        force: Vec2,
    },
    /// Add a dynamic body to the shared world.
    SpawnBody {
        /// Circle or axis-aligned rectangle.
        shape: Shape,
        /// Initial centre position.
        position: Vec2,
        /// Initial linear velocity.
        velocity: Vec2,
        /// Positive finite mass.
        mass: f64,
    },
    /// Create a distance joint between two existing bodies.
    CreateJoint {
        /// First body.
        body_a: BodyId,
        /// Second body.
        body_b: BodyId,
        /// Desired distance between centres.
        rest_length: f64,
        /// Constraint strength in 0..=1.
        stiffness: f64,
    },
    /// Change the world's gravity vector.
    SetGravity {
        /// Requested gravitational acceleration in world units per second squared.
        gravity: Vec2,
    },
    /// Change contact material parameters of an existing body.
    SetMaterial {
        /// Target body.
        body_id: BodyId,
        /// Coefficient of restitution in 0..=1.
        restitution: f64,
        /// Coulomb friction coefficient in 0..=2.
        friction: f64,
    },
    /// Remove a body and all joints attached to it.
    RemoveBody {
        /// Body to remove.
        body_id: BodyId,
    },
    /// Pause or resume the authoritative simulation.
    SetPaused {
        /// Requested pause state.
        paused: bool,
    },
    /// Restore the initial demonstration scene.
    Reset,
    // Control variants above are additive; existing message layouts stay compatible.
}

/// Messages sent from the server to a connected client.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
    /// Successful handshake and connection metadata.
    Welcome {
        /// Server protocol version.
        version: u16,
        /// Server-assigned connection identifier.
        client_id: u64,
        /// Authoritative simulation frequency.
        physics_tick_rate: u32,
        /// State broadcast frequency.
        snapshot_rate: u32,
    },
    /// Complete authoritative world state.
    Snapshot {
        /// Monotonically increasing broadcast sequence.
        sequence: u64,
        /// Fixed simulation tick number.
        tick: u64,
        /// Simulated seconds elapsed, excluding paused time.
        simulation_time: f64,
        /// Whether physics is currently paused.
        paused: bool,
        /// Numerical method selected on the server.
        integrator: Integrator,
        /// Complete world state.
        world: WorldSnapshot,
    },
    /// A rejected command or protocol error.
    Error {
        /// Human-readable explanation.
        message: String,
    },
}

/// Serializes one protocol frame as JSON followed by a newline.
pub fn encode_frame<T: Serialize>(message: &T) -> Result<String, serde_json::Error> {
    let mut encoded = serde_json::to_string(message)?;
    encoded.push('\n');
    Ok(encoded)
}

/// Decodes and validates the size of one protocol frame.
pub fn decode_frame<T: DeserializeOwned>(line: &str) -> Result<T, String> {
    if line.len() > MAX_FRAME_BYTES {
        return Err("protocol frame exceeds 1 MiB".into());
    }
    serde_json::from_str(line).map_err(|error| format!("invalid JSON frame: {error}"))
}

/// Returns a default snapshot for the current world and server metadata.
pub fn snapshot_message(
    sequence: u64,
    tick: u64,
    simulation_time: f64,
    paused: bool,
    world: &crate::physics::World,
) -> ServerMessage {
    ServerMessage::Snapshot {
        sequence,
        tick,
        simulation_time,
        paused,
        integrator: world.integrator(),
        world: world.snapshot(),
    }
}

/// Optional result information returned after creating a joint.
#[derive(Debug, Clone, Copy)]
pub struct JointCreated {
    /// Identifier allocated by the server.
    pub joint_id: JointId,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::World;

    #[test]
    fn client_command_round_trip() {
        let message = ClientMessage::ApplyImpulse {
            body_id: 7,
            impulse: Vec2::new(2.0, 3.0),
        };
        let encoded = encode_frame(&message).unwrap();
        let decoded: ClientMessage = decode_frame(encoded.trim_end()).unwrap();
        assert_eq!(decoded, message);
    }

    #[test]
    fn malformed_frame_is_rejected() {
        let result: Result<ClientMessage, _> = decode_frame("not-json");
        assert!(result.is_err());
    }

    #[test]
    fn snapshot_has_protocol_metadata() {
        let world = World::demo(Integrator::Euler);
        let message = snapshot_message(3, 4, 5.0, false, &world);
        let encoded = encode_frame(&message).unwrap();
        let decoded: ServerMessage = decode_frame(encoded.trim_end()).unwrap();
        match decoded {
            ServerMessage::Snapshot {
                sequence,
                tick,
                world: state,
                ..
            } => {
                assert_eq!(sequence, 3);
                assert_eq!(tick, 4);
                assert_eq!(state.bodies.len(), world.bodies().len());
            }
            _ => panic!("expected snapshot"),
        }
    }
}
