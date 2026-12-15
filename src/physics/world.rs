use super::{Body, BodyId, Bounds, Integrator, Shape, Vec2};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Stable identifier of a distance joint.
pub type JointId = u64;

/// A constraint that keeps two bodies at a target distance.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DistanceJoint {
    /// Stable joint identifier.
    pub id: JointId,
    /// First attached body.
    pub body_a: BodyId,
    /// Second attached body.
    pub body_b: BodyId,
    /// Target rest length.
    pub rest_length: f64,
    /// Positional correction strength in the range 0..=1.
    pub stiffness: f64,
}

/// A serializable, complete copy of the authoritative simulation state.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldSnapshot {
    /// All bodies, including static obstacles.
    pub bodies: Vec<Body>,
    /// All active distance joints.
    pub joints: Vec<DistanceJoint>,
    /// World limits.
    pub bounds: Bounds,
    /// Gravity applied to dynamic bodies.
    pub gravity: Vec2,
}

/// Contact information produced by narrow-phase collision detection.
#[derive(Debug, Clone, Copy)]
pub struct Contact {
    /// First body index in the world's body vector.
    pub a: usize,
    /// Second body index in the world's body vector.
    pub b: usize,
    /// Unit normal pointing from A towards B.
    pub normal: Vec2,
    /// Positive overlap depth.
    pub penetration: f64,
}

/// Authoritative physics world with no networking or GUI dependencies.
#[derive(Debug, Clone)]
pub struct World {
    bodies: Vec<Body>,
    joints: Vec<DistanceJoint>,
    bounds: Bounds,
    gravity: Vec2,
    integrator: Integrator,
    next_body_id: BodyId,
    next_joint_id: JointId,
    collision_iterations: usize,
}

impl World {
    /// Creates an empty world.
    pub fn new(bounds: Bounds, gravity: Vec2, integrator: Integrator) -> Self {
        Self {
            bodies: Vec::new(),
            joints: Vec::new(),
            bounds,
            gravity,
            integrator,
            next_body_id: 1,
            next_joint_id: 1,
            collision_iterations: 6,
        }
    }

    /// Builds the default demonstration scene.
    pub fn demo(integrator: Integrator) -> Self {
        let mut world = Self::new(
            Bounds::new(Vec2::new(-16.0, 0.0), Vec2::new(16.0, 18.0)),
            Vec2::new(0.0, -9.81),
            integrator,
        );
        world.add_static(
            Shape::Rect {
                half_extents: Vec2::new(3.0, 0.4),
            },
            Vec2::new(-6.0, 4.0),
        );
        world.add_static(
            Shape::Rect {
                half_extents: Vec2::new(2.5, 0.4),
            },
            Vec2::new(7.0, 8.0),
        );

        let ball = world.add_body(Shape::Circle { radius: 0.65 }, Vec2::new(-7.0, 15.0), 2.0);
        world.body_mut(ball).expect("new ball").velocity = Vec2::new(4.0, 0.0);
        world.add_body(Shape::Circle { radius: 0.9 }, Vec2::new(1.0, 14.0), 4.0);
        world.add_body(
            Shape::Rect {
                half_extents: Vec2::new(0.8, 0.8),
            },
            Vec2::new(6.0, 15.0),
            3.0,
        );
        world.add_body(Shape::Circle { radius: 0.5 }, Vec2::new(-1.5, 10.0), 1.0);
        let anchor = world.add_static(Shape::Circle { radius: 0.25 }, Vec2::new(-1.0, 16.0));
        let bob = world.add_body(Shape::Circle { radius: 0.6 }, Vec2::new(2.0, 13.5), 1.5);
        world.add_joint(anchor, bob, 4.1, 0.85).expect("demo joint");
        world
    }

    /// Returns the active numerical integrator.
    pub fn integrator(&self) -> Integrator {
        self.integrator
    }

    /// Returns all bodies.
    pub fn bodies(&self) -> &[Body] {
        &self.bodies
    }

    /// Returns all distance joints.
    pub fn joints(&self) -> &[DistanceJoint] {
        &self.joints
    }

    /// Returns world limits.
    pub fn bounds(&self) -> Bounds {
        self.bounds
    }

    /// Returns gravity.
    pub fn gravity(&self) -> Vec2 {
        self.gravity
    }

    /// Sets gravity; non-finite vectors are ignored.
    pub fn set_gravity(&mut self, gravity: Vec2) {
        if gravity.is_finite() {
            self.gravity = gravity;
        }
    }

    /// Adds a dynamic body and returns its stable identifier.
    pub fn add_body(&mut self, shape: Shape, position: Vec2, mass: f64) -> BodyId {
        assert!(shape.is_valid(), "invalid shape");
        assert!(position.is_finite(), "invalid position");
        let id = self.next_body_id;
        self.next_body_id += 1;
        self.bodies.push(Body::new(id, shape, position, mass));
        id
    }

    /// Adds a static body and returns its stable identifier.
    pub fn add_static(&mut self, shape: Shape, position: Vec2) -> BodyId {
        assert!(shape.is_valid(), "invalid shape");
        let id = self.next_body_id;
        self.next_body_id += 1;
        self.bodies.push(Body::new_static(id, shape, position));
        id
    }

    /// Finds a body by stable identifier.
    pub fn body(&self, id: BodyId) -> Option<&Body> {
        self.bodies.iter().find(|body| body.id == id)
    }

    /// Finds a mutable body by stable identifier.
    pub fn body_mut(&mut self, id: BodyId) -> Option<&mut Body> {
        self.bodies.iter_mut().find(|body| body.id == id)
    }

    /// Adds a distance joint between two distinct existing bodies.
    pub fn add_joint(
        &mut self,
        body_a: BodyId,
        body_b: BodyId,
        rest_length: f64,
        stiffness: f64,
    ) -> Result<JointId, String> {
        if body_a == body_b {
            return Err("a joint needs two distinct bodies".into());
        }
        if self.body(body_a).is_none() || self.body(body_b).is_none() {
            return Err("joint body does not exist".into());
        }
        if !rest_length.is_finite() || rest_length <= 0.0 {
            return Err("joint rest length must be positive".into());
        }
        let id = self.next_joint_id;
        self.next_joint_id += 1;
        self.joints.push(DistanceJoint {
            id,
            body_a,
            body_b,
            rest_length,
            stiffness: stiffness.clamp(0.0, 1.0),
        });
        Ok(id)
    }

    /// Removes a body and every joint attached to it.
    ///
    /// IDs of remaining bodies are unchanged, and removed IDs are never reused
    /// during the current session.
    pub fn remove_body(&mut self, id: BodyId) -> Result<Body, String> {
        let index = self
            .bodies
            .iter()
            .position(|body| body.id == id)
            .ok_or_else(|| format!("body {id} does not exist"))?;
        self.joints
            .retain(|joint| joint.body_a != id && joint.body_b != id);
        Ok(self.bodies.remove(index))
    }

    /// Applies a force to a body for the next step.
    pub fn apply_force(&mut self, id: BodyId, force: Vec2) -> Result<(), String> {
        self.body_mut(id)
            .ok_or_else(|| format!("body {id} does not exist"))?
            .apply_force(force);
        Ok(())
    }

    /// Applies an instantaneous impulse to a body.
    pub fn apply_impulse(&mut self, id: BodyId, impulse: Vec2) -> Result<(), String> {
        self.body_mut(id)
            .ok_or_else(|| format!("body {id} does not exist"))?
            .apply_impulse(impulse);
        Ok(())
    }

    /// Creates a complete state snapshot for network transmission.
    pub fn snapshot(&self) -> WorldSnapshot {
        WorldSnapshot {
            bodies: self.bodies.clone(),
            joints: self.joints.clone(),
            bounds: self.bounds,
            gravity: self.gravity,
        }
    }

    /// Advances the world by one fixed step.
    ///
    /// The caller is responsible for using a constant `dt`. The method performs
    /// integration, iterative contact solving, joint projection, and boundary
    /// handling in that order.
    pub fn step(&mut self, dt: f64) {
        assert!(dt.is_finite() && dt > 0.0, "dt must be positive and finite");
        self.integrate(dt);
        for _ in 0..self.collision_iterations {
            self.solve_joints(dt);
            self.solve_collisions();
        }
        self.solve_boundaries();
        for body in &mut self.bodies {
            body.accumulated_force = Vec2::ZERO;
        }
    }

    fn integrate(&mut self, dt: f64) {
        for body in &mut self.bodies {
            if body.is_static {
                body.velocity = Vec2::ZERO;
                continue;
            }
            let acceleration = self.gravity + body.accumulated_force * body.inverse_mass();
            match self.integrator {
                Integrator::Euler => {
                    body.velocity += acceleration * dt;
                    body.position += body.velocity * dt;
                }
                Integrator::Verlet => {
                    body.position += body.velocity * dt + acceleration * (0.5 * dt * dt);
                    body.velocity += acceleration * dt;
                }
            }
        }
    }

    fn solve_collisions(&mut self) {
        let contacts = self.contacts();
        for contact in contacts {
            self.solve_contact(contact);
        }
    }

    fn solve_contact(&mut self, contact: Contact) {
        let inverse_mass_a = self.bodies[contact.a].inverse_mass();
        let inverse_mass_b = self.bodies[contact.b].inverse_mass();
        let inverse_mass_sum = inverse_mass_a + inverse_mass_b;
        if inverse_mass_sum <= 0.0 {
            return;
        }

        let correction_magnitude = (contact.penetration - 0.001).max(0.0) * 0.8 / inverse_mass_sum;
        let correction = contact.normal * correction_magnitude;
        self.bodies[contact.a].position -= correction * inverse_mass_a;
        self.bodies[contact.b].position += correction * inverse_mass_b;

        let velocity_a = self.bodies[contact.a].velocity;
        let velocity_b = self.bodies[contact.b].velocity;
        let relative_velocity = velocity_b - velocity_a;
        let normal_speed = relative_velocity.dot(contact.normal);
        if normal_speed > 0.0 {
            return;
        }
        let restitution = self.bodies[contact.a]
            .restitution
            .min(self.bodies[contact.b].restitution);
        let impulse_magnitude = -(1.0 + restitution) * normal_speed / inverse_mass_sum;
        let impulse = contact.normal * impulse_magnitude;
        self.bodies[contact.a].velocity -= impulse * inverse_mass_a;
        self.bodies[contact.b].velocity += impulse * inverse_mass_b;

        // Coulomb friction is limited by the normal impulse magnitude.
        let post_normal_velocity =
            self.bodies[contact.b].velocity - self.bodies[contact.a].velocity;
        let tangent_velocity =
            post_normal_velocity - contact.normal * post_normal_velocity.dot(contact.normal);
        if tangent_velocity.length_squared() <= 1e-12 {
            return;
        }
        let tangent = tangent_velocity.normalized();
        let raw_friction_impulse = -post_normal_velocity.dot(tangent) / inverse_mass_sum;
        let friction = (self.bodies[contact.a].friction * self.bodies[contact.b].friction).sqrt();
        let friction_limit = impulse_magnitude.abs() * friction;
        let friction_impulse =
            tangent * raw_friction_impulse.clamp(-friction_limit, friction_limit);
        self.bodies[contact.a].velocity -= friction_impulse * inverse_mass_a;
        self.bodies[contact.b].velocity += friction_impulse * inverse_mass_b;
    }

    fn solve_joints(&mut self, dt: f64) {
        let indices: BTreeMap<BodyId, usize> = self
            .bodies
            .iter()
            .enumerate()
            .map(|(index, body)| (body.id, index))
            .collect();
        for joint in &self.joints {
            let (Some(&a), Some(&b)) = (indices.get(&joint.body_a), indices.get(&joint.body_b))
            else {
                continue;
            };
            let delta = self.bodies[b].position - self.bodies[a].position;
            let distance = delta.length();
            if distance <= 1e-9 {
                continue;
            }
            let normal = delta / distance;
            let inverse_mass_a = self.bodies[a].inverse_mass();
            let inverse_mass_b = self.bodies[b].inverse_mass();
            let inverse_mass_sum = inverse_mass_a + inverse_mass_b;
            if inverse_mass_sum <= 0.0 {
                continue;
            }
            let correction =
                normal * ((distance - joint.rest_length) * joint.stiffness / inverse_mass_sum);
            self.bodies[a].position += correction * inverse_mass_a;
            self.bodies[b].position -= correction * inverse_mass_b;

            let radial_speed = (self.bodies[b].velocity - self.bodies[a].velocity).dot(normal);
            let velocity_impulse = normal * (radial_speed * 0.08 / inverse_mass_sum);
            self.bodies[a].velocity += velocity_impulse * inverse_mass_a * dt * 60.0;
            self.bodies[b].velocity -= velocity_impulse * inverse_mass_b * dt * 60.0;
        }
    }

    fn solve_boundaries(&mut self) {
        for body in &mut self.bodies {
            if body.is_static {
                continue;
            }
            let extents = body.shape.bounding_radius();
            let restitution = body.restitution;
            if body.position.x - extents.x < self.bounds.min.x {
                body.position.x = self.bounds.min.x + extents.x;
                body.velocity.x = body.velocity.x.abs() * restitution;
            }
            if body.position.x + extents.x > self.bounds.max.x {
                body.position.x = self.bounds.max.x - extents.x;
                body.velocity.x = -body.velocity.x.abs() * restitution;
            }
            if body.position.y - extents.y < self.bounds.min.y {
                body.position.y = self.bounds.min.y + extents.y;
                body.velocity.y = body.velocity.y.abs() * restitution;
                body.velocity.x *= 0.985;
            }
            if body.position.y + extents.y > self.bounds.max.y {
                body.position.y = self.bounds.max.y - extents.y;
                body.velocity.y = -body.velocity.y.abs() * restitution;
            }
        }
    }

    /// Detects all current contacts without modifying the world.
    pub fn contacts(&self) -> Vec<Contact> {
        let mut contacts = Vec::new();
        for a in 0..self.bodies.len() {
            for b in (a + 1)..self.bodies.len() {
                if self.bodies[a].is_static && self.bodies[b].is_static {
                    continue;
                }
                if let Some((normal, penetration)) = collide(
                    self.bodies[a].shape,
                    self.bodies[a].position,
                    self.bodies[b].shape,
                    self.bodies[b].position,
                ) {
                    contacts.push(Contact {
                        a,
                        b,
                        normal,
                        penetration,
                    });
                }
            }
        }
        contacts
    }

    /// Computes total kinetic plus gravitational potential energy.
    pub fn total_energy(&self) -> f64 {
        self.bodies
            .iter()
            .filter(|body| !body.is_static)
            .map(|body| {
                0.5 * body.mass * body.velocity.length_squared()
                    + body.mass * -self.gravity.y * body.position.y
            })
            .sum()
    }
}

fn collide(a_shape: Shape, a_pos: Vec2, b_shape: Shape, b_pos: Vec2) -> Option<(Vec2, f64)> {
    match (a_shape, b_shape) {
        (Shape::Circle { radius: ra }, Shape::Circle { radius: rb }) => {
            circle_circle(a_pos, ra, b_pos, rb)
        }
        (Shape::Circle { radius }, Shape::Rect { half_extents }) => {
            circle_rect(a_pos, radius, b_pos, half_extents)
        }
        (Shape::Rect { half_extents }, Shape::Circle { radius }) => {
            circle_rect(b_pos, radius, a_pos, half_extents).map(|(normal, depth)| (-normal, depth))
        }
        (Shape::Rect { half_extents: a }, Shape::Rect { half_extents: b }) => {
            rect_rect(a_pos, a, b_pos, b)
        }
    }
}

fn circle_circle(a: Vec2, ra: f64, b: Vec2, rb: f64) -> Option<(Vec2, f64)> {
    let delta = b - a;
    let distance = delta.length();
    let penetration = ra + rb - distance;
    if penetration <= 0.0 {
        return None;
    }
    let normal = if distance > 1e-9 {
        delta / distance
    } else {
        Vec2::new(1.0, 0.0)
    };
    Some((normal, penetration))
}

fn circle_rect(circle: Vec2, radius: f64, rect: Vec2, half: Vec2) -> Option<(Vec2, f64)> {
    let local = circle - rect;
    let closest = Vec2::new(
        local.x.clamp(-half.x, half.x),
        local.y.clamp(-half.y, half.y),
    );
    let from_circle_to_rect = closest - local;
    let distance = from_circle_to_rect.length();
    if distance > 1e-9 {
        let penetration = radius - distance;
        if penetration > 0.0 {
            return Some((from_circle_to_rect / distance, penetration));
        }
        return None;
    }

    let inside = local.x.abs() < half.x && local.y.abs() < half.y;
    if !inside {
        return None;
    }
    let face_x = half.x - local.x.abs();
    let face_y = half.y - local.y.abs();
    let outward = if face_x < face_y {
        Vec2::new(if local.x >= 0.0 { 1.0 } else { -1.0 }, 0.0)
    } else {
        Vec2::new(0.0, if local.y >= 0.0 { 1.0 } else { -1.0 })
    };
    Some((-outward, radius + face_x.min(face_y)))
}

fn rect_rect(a: Vec2, ah: Vec2, b: Vec2, bh: Vec2) -> Option<(Vec2, f64)> {
    let delta = b - a;
    let overlap_x = ah.x + bh.x - delta.x.abs();
    let overlap_y = ah.y + bh.y - delta.y.abs();
    if overlap_x <= 0.0 || overlap_y <= 0.0 {
        return None;
    }
    if overlap_x < overlap_y {
        Some((
            Vec2::new(if delta.x >= 0.0 { 1.0 } else { -1.0 }, 0.0),
            overlap_x,
        ))
    } else {
        Some((
            Vec2::new(0.0, if delta.y >= 0.0 { 1.0 } else { -1.0 }),
            overlap_y,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty_world() -> World {
        World::new(
            Bounds::new(Vec2::new(-100.0, -100.0), Vec2::new(100.0, 100.0)),
            Vec2::ZERO,
            Integrator::Euler,
        )
    }

    #[test]
    fn euler_integrates_force_before_position() {
        let mut world = empty_world();
        let id = world.add_body(Shape::Circle { radius: 1.0 }, Vec2::ZERO, 2.0);
        world.apply_force(id, Vec2::new(4.0, 0.0)).unwrap();
        world.step(0.5);
        let body = world.body(id).unwrap();
        assert_eq!(body.velocity, Vec2::new(1.0, 0.0));
        assert_eq!(body.position, Vec2::new(0.5, 0.0));
    }

    #[test]
    fn impulse_respects_mass() {
        let mut world = empty_world();
        let id = world.add_body(Shape::Circle { radius: 1.0 }, Vec2::ZERO, 2.0);
        world.apply_impulse(id, Vec2::new(4.0, -2.0)).unwrap();
        assert_eq!(world.body(id).unwrap().velocity, Vec2::new(2.0, -1.0));
    }

    #[test]
    fn circles_collide_and_separate() {
        let mut world = empty_world();
        let a = world.add_body(Shape::Circle { radius: 1.0 }, Vec2::new(-0.8, 0.0), 1.0);
        let b = world.add_body(Shape::Circle { radius: 1.0 }, Vec2::new(0.8, 0.0), 1.0);
        world.body_mut(a).unwrap().velocity = Vec2::new(1.0, 0.0);
        world.body_mut(b).unwrap().velocity = Vec2::new(-1.0, 0.0);
        world.body_mut(a).unwrap().restitution = 1.0;
        world.body_mut(b).unwrap().restitution = 1.0;
        world.step(1.0 / 60.0);
        assert!(world.body(a).unwrap().velocity.x < 0.0);
        assert!(world.body(b).unwrap().velocity.x > 0.0);
    }

    #[test]
    fn rectangle_collision_uses_minimum_translation_axis() {
        let mut world = empty_world();
        let a = world.add_body(
            Shape::Rect {
                half_extents: Vec2::new(1.0, 1.0),
            },
            Vec2::ZERO,
            1.0,
        );
        world.add_static(
            Shape::Rect {
                half_extents: Vec2::new(1.0, 1.0),
            },
            Vec2::new(1.5, 0.0),
        );
        world.step(1.0 / 60.0);
        assert!(world.body(a).unwrap().position.x < 0.0);
    }

    #[test]
    fn static_bodies_do_not_move() {
        let mut world = empty_world();
        let id = world.add_static(Shape::Circle { radius: 1.0 }, Vec2::ZERO);
        world.apply_impulse(id, Vec2::new(100.0, 100.0)).unwrap();
        world.step(1.0 / 60.0);
        assert_eq!(world.body(id).unwrap().position, Vec2::ZERO);
        assert_eq!(world.body(id).unwrap().velocity, Vec2::ZERO);
    }

    #[test]
    fn distance_joint_reduces_constraint_error() {
        let mut world = empty_world();
        let a = world.add_static(Shape::Circle { radius: 0.2 }, Vec2::ZERO);
        let b = world.add_body(Shape::Circle { radius: 0.2 }, Vec2::new(8.0, 0.0), 1.0);
        world.add_joint(a, b, 2.0, 1.0).unwrap();
        for _ in 0..10 {
            world.step(1.0 / 120.0);
        }
        let distance = (world.body(b).unwrap().position - world.body(a).unwrap().position).length();
        assert!((distance - 2.0).abs() < 0.1, "distance was {distance}");
    }

    #[test]
    fn verlet_free_fall_is_finite() {
        let mut world = World::new(
            Bounds::new(Vec2::new(-100.0, -100.0), Vec2::new(100.0, 100.0)),
            Vec2::new(0.0, -9.81),
            Integrator::Verlet,
        );
        let id = world.add_body(Shape::Circle { radius: 0.5 }, Vec2::new(0.0, 50.0), 1.0);
        for _ in 0..60 {
            world.step(1.0 / 120.0);
        }
        let body = world.body(id).unwrap();
        assert!(body.position.is_finite());
        assert!(body.position.y < 50.0);
    }

    #[test]
    fn snapshot_contains_complete_state() {
        let world = World::demo(Integrator::Euler);
        let snapshot = world.snapshot();
        assert_eq!(snapshot.bodies.len(), world.bodies().len());
        assert_eq!(snapshot.joints.len(), world.joints().len());
        assert_eq!(snapshot.bounds, world.bounds());
    }
}
