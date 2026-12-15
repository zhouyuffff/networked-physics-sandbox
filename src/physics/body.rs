use super::Vec2;
use serde::{Deserialize, Serialize};

/// Stable identifier of a body within one simulation session.
pub type BodyId = u64;

/// The collision shape of a non-rotating body.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Shape {
    /// A circle with the given radius in world units.
    Circle {
        /// Circle radius; must be positive and finite.
        radius: f64,
    },
    /// An axis-aligned rectangle described by half its width and height.
    Rect {
        /// Half of the rectangle's width and height.
        half_extents: Vec2,
    },
}

impl Shape {
    /// Returns conservative extents used for world-boundary collision tests.
    pub fn bounding_radius(self) -> Vec2 {
        match self {
            Self::Circle { radius } => Vec2::new(radius, radius),
            Self::Rect { half_extents } => half_extents,
        }
    }

    /// Validates shape dimensions.
    pub fn is_valid(self) -> bool {
        match self {
            Self::Circle { radius } => radius.is_finite() && radius > 0.0,
            Self::Rect { half_extents } => {
                half_extents.is_finite() && half_extents.x > 0.0 && half_extents.y > 0.0
            }
        }
    }
}

/// Numerical method used to advance the simulation.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Integrator {
    /// Semi-implicit Euler: update velocity, then update position.
    #[default]
    Euler,
    /// Velocity Verlet using acceleration that is constant during each fixed step.
    Verlet,
}

/// Rectangular world limits used to keep bodies inside the visible arena.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Bounds {
    /// Minimum x and y coordinates.
    pub min: Vec2,
    /// Maximum x and y coordinates.
    pub max: Vec2,
}

impl Bounds {
    /// Creates valid bounds, swapping coordinates when necessary.
    pub fn new(a: Vec2, b: Vec2) -> Self {
        Self {
            min: a.min(b),
            max: a.max(b),
        }
    }

    /// Returns the world-space centre.
    pub fn centre(self) -> Vec2 {
        (self.min + self.max) * 0.5
    }

    /// Returns the width and height.
    pub fn size(self) -> Vec2 {
        self.max - self.min
    }
}

fn default_friction() -> f64 {
    0.55
}

/// A physical object in the simulation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Body {
    /// Stable body identifier.
    pub id: BodyId,
    /// Collision shape.
    pub shape: Shape,
    /// Centre of mass in world coordinates.
    pub position: Vec2,
    /// Linear velocity in world units per second.
    pub velocity: Vec2,
    /// Mass in arbitrary consistent units; infinite mass is represented by zero inverse mass.
    pub mass: f64,
    /// Coefficient of restitution in the range 0..=1.
    pub restitution: f64,
    /// Coulomb friction coefficient used for tangential contact impulses.
    /// Older snapshots without this field default to 0.55.
    #[serde(default = "default_friction")]
    pub friction: f64,
    /// Whether the body is immovable and has infinite mass.
    pub is_static: bool,
    /// Force accumulated for the next simulation step.
    pub(crate) accumulated_force: Vec2,
}

impl Body {
    /// Creates a dynamic body with unit restitution defaulting to 0.65.
    pub fn new(id: BodyId, shape: Shape, position: Vec2, mass: f64) -> Self {
        Self {
            id,
            shape,
            position,
            velocity: Vec2::ZERO,
            mass: mass.max(1e-6),
            restitution: 0.65,
            friction: default_friction(),
            is_static: false,
            accumulated_force: Vec2::ZERO,
        }
    }

    /// Creates an immovable body.
    pub fn new_static(id: BodyId, shape: Shape, position: Vec2) -> Self {
        let mut body = Self::new(id, shape, position, 1.0);
        body.is_static = true;
        body.restitution = 0.4;
        body.friction = 0.7;
        body
    }

    /// Returns zero for static bodies and the reciprocal of mass otherwise.
    pub fn inverse_mass(&self) -> f64 {
        if self.is_static {
            0.0
        } else {
            1.0 / self.mass
        }
    }

    /// Adds a force that affects the next simulation step.
    pub fn apply_force(&mut self, force: Vec2) {
        if !self.is_static && force.is_finite() {
            self.accumulated_force += force;
        }
    }

    /// Immediately changes linear velocity by `impulse / mass`.
    pub fn apply_impulse(&mut self, impulse: Vec2) {
        if !self.is_static && impulse.is_finite() {
            self.velocity += impulse * self.inverse_mass();
        }
    }
}
