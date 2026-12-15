//! Snapshot interpolation for smooth client-side rendering.
//!
//! Interpolation changes presentation only. It never sends local physics state
//! back to the authoritative server and never creates or resolves contacts.

use crate::physics::{BodyId, Vec2, WorldSnapshot};
use std::collections::BTreeMap;

/// Blends positions and velocities between two complete world snapshots.
///
/// `alpha = 0` returns the previous body transforms and `alpha = 1` returns the
/// current transforms. Values outside that range are clamped. Bodies that only
/// exist in the current snapshot appear immediately without extrapolation.
/// Joint topology, shapes, bounds, and gravity always come from `current`.
pub fn interpolate_world(
    previous: &WorldSnapshot,
    current: &WorldSnapshot,
    alpha: f64,
) -> WorldSnapshot {
    let alpha = if alpha.is_finite() {
        alpha.clamp(0.0, 1.0)
    } else {
        1.0
    };
    let previous_transforms: BTreeMap<BodyId, (Vec2, Vec2)> = previous
        .bodies
        .iter()
        .map(|body| (body.id, (body.position, body.velocity)))
        .collect();
    let mut result = current.clone();
    for body in &mut result.bodies {
        if let Some(&(old_position, old_velocity)) = previous_transforms.get(&body.id) {
            body.position = old_position + (body.position - old_position) * alpha;
            body.velocity = old_velocity + (body.velocity - old_velocity) * alpha;
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::{Bounds, Integrator, Shape, World};

    fn snapshot(id: u64, x: f64, velocity_x: f64) -> WorldSnapshot {
        let mut world = World::new(
            Bounds::new(Vec2::new(-20.0, 0.0), Vec2::new(20.0, 20.0)),
            Vec2::ZERO,
            Integrator::Euler,
        );
        let actual_id = world.add_body(Shape::Circle { radius: 1.0 }, Vec2::new(x, 5.0), 1.0);
        assert_eq!(actual_id, id);
        world.body_mut(id).unwrap().velocity = Vec2::new(velocity_x, 0.0);
        world.snapshot()
    }

    #[test]
    fn midpoint_interpolates_position_and_velocity() {
        let previous = snapshot(1, 0.0, 2.0);
        let current = snapshot(1, 10.0, 6.0);
        let blended = interpolate_world(&previous, &current, 0.5);
        assert_eq!(blended.bodies[0].position.x, 5.0);
        assert_eq!(blended.bodies[0].velocity.x, 4.0);
    }

    #[test]
    fn new_bodies_appear_and_alpha_is_clamped() {
        let previous = snapshot(1, 0.0, 2.0);
        let mut world = World::new(
            Bounds::new(Vec2::new(-20.0, 0.0), Vec2::new(20.0, 20.0)),
            Vec2::ZERO,
            Integrator::Euler,
        );
        world.add_body(Shape::Circle { radius: 1.0 }, Vec2::new(10.0, 5.0), 1.0);
        world.add_body(Shape::Circle { radius: 0.5 }, Vec2::new(3.0, 8.0), 1.0);
        let current = world.snapshot();
        let blended = interpolate_world(&previous, &current, 4.0);
        assert_eq!(blended.bodies[0].position.x, 10.0);
        assert_eq!(blended.bodies[1].position, Vec2::new(3.0, 8.0));
    }
}
