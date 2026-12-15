//! Shared physics and networking types for the networked physics sandbox.
//!
//! The crate deliberately keeps the simulation independent from Tokio and the
//! GUI. The server owns a [`physics::World`], while clients only render the
//! snapshots described by [`protocol`].

#![warn(missing_docs)]
#![forbid(unsafe_code)]

pub mod interpolate;
pub mod physics;
pub mod protocol;
