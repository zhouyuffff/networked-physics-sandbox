//! A small, deterministic, non-rotating rigid-body physics engine.
//!
//! Bodies can be circles or axis-aligned rectangles. The world supports
//! gravity, accumulated forces, impulses, restitution, positional correction,
//! distance joints, and fixed-timestep integration.

mod body;
mod math;
mod world;

pub use body::{Body, BodyId, Bounds, Integrator, Shape};
pub use math::Vec2;
pub use world::{Contact, DistanceJoint, JointId, World, WorldSnapshot};
