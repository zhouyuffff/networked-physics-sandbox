use sandbox::interpolate::interpolate_world;
use sandbox::physics::{Bounds, Integrator, Shape, Vec2, World};
use sandbox::protocol::{decode_frame, encode_frame, ClientMessage, MAX_FRAME_BYTES};

fn gravity_world(integrator: Integrator) -> (World, u64) {
    let mut world = World::new(
        Bounds::new(Vec2::new(-1000.0, -1000.0), Vec2::new(1000.0, 1000.0)),
        Vec2::new(0.0, -9.81),
        integrator,
    );
    let id = world.add_body(Shape::Circle { radius: 0.5 }, Vec2::new(0.0, 100.0), 2.0);
    (world, id)
}

#[test]
fn verlet_matches_constant_gravity_analytic_solution() {
    let (mut world, id) = gravity_world(Integrator::Verlet);
    let dt = 1.0 / 120.0;
    for _ in 0..240 {
        world.step(dt);
    }
    let expected = 100.0 - 0.5 * 9.81 * 2.0_f64.powi(2);
    let actual = world.body(id).unwrap().position.y;
    assert!(
        (actual - expected).abs() < 1e-9,
        "actual={actual}, expected={expected}"
    );
}

#[test]
fn euler_position_error_shrinks_with_timestep() {
    fn error(steps_per_second: u32) -> f64 {
        let (mut world, id) = gravity_world(Integrator::Euler);
        let dt = 1.0 / f64::from(steps_per_second);
        for _ in 0..steps_per_second * 2 {
            world.step(dt);
        }
        let expected = 100.0 - 0.5 * 9.81 * 4.0;
        (world.body(id).unwrap().position.y - expected).abs()
    }
    assert!(error(120) < error(30));
    assert!(error(240) < error(120));
}

#[test]
fn floor_bounce_preserves_upward_direction() {
    let mut world = World::new(
        Bounds::new(Vec2::new(-10.0, 0.0), Vec2::new(10.0, 20.0)),
        Vec2::ZERO,
        Integrator::Euler,
    );
    let id = world.add_body(Shape::Circle { radius: 1.0 }, Vec2::new(0.0, 1.0), 1.0);
    world.body_mut(id).unwrap().velocity = Vec2::new(0.0, -3.0);
    world.step(1.0 / 60.0);
    assert!(world.body(id).unwrap().velocity.y > 0.0);
    assert!(world.body(id).unwrap().position.y >= 1.0);
}

#[test]
fn malformed_and_oversized_protocol_frames_fail() {
    assert!(decode_frame::<ClientMessage>("{}").is_err());
    let oversized = " ".repeat(MAX_FRAME_BYTES + 1);
    assert!(decode_frame::<ClientMessage>(&oversized).is_err());
    let hello = ClientMessage::Hello {
        version: 1,
        name: "tester".into(),
    };
    let encoded = encode_frame(&hello).unwrap();
    assert!(encoded.ends_with('\n'));
}

#[test]
fn contact_friction_reduces_tangential_speed() {
    let mut world = World::new(
        Bounds::new(Vec2::new(-100.0, -100.0), Vec2::new(100.0, 100.0)),
        Vec2::new(0.0, -9.81),
        Integrator::Euler,
    );
    let floor = world.add_static(
        Shape::Rect {
            half_extents: Vec2::new(10.0, 0.5),
        },
        Vec2::ZERO,
    );
    let ball = world.add_body(Shape::Circle { radius: 0.6 }, Vec2::new(0.0, 1.0), 1.0);
    world.body_mut(floor).unwrap().friction = 1.0;
    world.body_mut(ball).unwrap().friction = 1.0;
    world.body_mut(ball).unwrap().velocity = Vec2::new(4.0, -1.0);
    world.step(1.0 / 120.0);
    let velocity = world.body(ball).unwrap().velocity;
    assert!(
        velocity.x > 0.0 && velocity.x < 4.0,
        "velocity was {velocity:?}"
    );
    assert!(
        velocity.y > 0.0,
        "normal impulse was not applied: {velocity:?}"
    );
}

#[test]
fn removing_body_also_removes_attached_joints() {
    let mut world = World::demo(Integrator::Euler);
    assert!(!world.joints().is_empty());
    world.remove_body(8).unwrap();
    assert!(world.body(8).is_none());
    assert!(world
        .joints()
        .iter()
        .all(|joint| joint.body_a != 8 && joint.body_b != 8));
    assert!(world.remove_body(8).is_err());
}

#[test]
fn gravity_rejects_non_finite_values() {
    let mut world = World::demo(Integrator::Euler);
    let original = world.gravity();
    world.set_gravity(Vec2::new(f64::NAN, 0.0));
    assert_eq!(world.gravity(), original);
}

#[test]
fn interpolation_never_retains_removed_bodies() {
    let previous = World::demo(Integrator::Euler).snapshot();
    let mut current_world = World::demo(Integrator::Euler);
    current_world.remove_body(8).unwrap();
    let current = current_world.snapshot();
    let blended = interpolate_world(&previous, &current, 0.5);
    assert!(blended.bodies.iter().all(|body| body.id != 8));
}

#[test]
fn new_control_commands_round_trip() {
    let messages = [
        ClientMessage::SetGravity {
            gravity: Vec2::new(0.0, -1.62),
        },
        ClientMessage::SetMaterial {
            body_id: 3,
            restitution: 0.8,
            friction: 1.1,
        },
        ClientMessage::RemoveBody { body_id: 3 },
    ];
    for message in messages {
        let encoded = encode_frame(&message).unwrap();
        let decoded: ClientMessage = decode_frame(encoded.trim_end()).unwrap();
        assert_eq!(decoded, message);
    }
}
