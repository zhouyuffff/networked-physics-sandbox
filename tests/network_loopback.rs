use sandbox::physics::{Shape, Vec2, WorldSnapshot};
use sandbox::protocol::{decode_frame, encode_frame, ClientMessage, ServerMessage};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

struct ServerGuard(Child);

impl Drop for ServerGuard {
    fn drop(&mut self) {
        self.0.kill().ok();
        self.0.wait().ok();
    }
}

fn start_server() -> (ServerGuard, String) {
    let reservation = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = reservation.local_addr().unwrap();
    drop(reservation);
    let child = Command::new(env!("CARGO_BIN_EXE_sandbox-server"))
        .args(["--listen", &address.to_string()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    (ServerGuard(child), address.to_string())
}

fn connect(address: &str, name: &str) -> (TcpStream, BufReader<TcpStream>) {
    let deadline = Instant::now() + Duration::from_secs(10);
    let stream = loop {
        match TcpStream::connect(address) {
            Ok(stream) => break stream,
            Err(error) if Instant::now() < deadline => {
                let _ = error;
                thread::sleep(Duration::from_millis(50));
            }
            Err(error) => panic!("server did not start: {error}"),
        }
    };
    stream.set_nodelay(true).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    stream
        .set_write_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let mut writer = stream.try_clone().unwrap();
    let mut reader = BufReader::new(stream);
    write_message(
        &mut writer,
        &ClientMessage::Hello {
            version: 1,
            name: name.into(),
        },
    );
    match read_message(&mut reader) {
        ServerMessage::Welcome { .. } => {}
        other => panic!("expected welcome, got {other:?}"),
    }
    (writer, reader)
}

fn write_message(stream: &mut TcpStream, message: &ClientMessage) {
    stream
        .write_all(encode_frame(message).unwrap().as_bytes())
        .unwrap();
}

fn read_message(reader: &mut BufReader<TcpStream>) -> ServerMessage {
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    decode_frame(&line).unwrap()
}

fn next_snapshot(reader: &mut BufReader<TcpStream>) -> (u64, WorldSnapshot) {
    loop {
        if let ServerMessage::Snapshot { tick, world, .. } = read_message(reader) {
            return (tick, world);
        }
    }
}

#[test]
fn authoritative_server_synchronizes_two_clients() {
    let (_guard, address) = start_server();
    let (mut alice, mut alice_reader) = connect(&address, "Alice");
    let (_bob, mut bob_reader) = connect(&address, "Bob");

    let (_, initial) = next_snapshot(&mut alice_reader);
    let target = initial
        .bodies
        .iter()
        .find(|body| !body.is_static)
        .expect("demo contains a dynamic body")
        .id;
    write_message(
        &mut alice,
        &ClientMessage::ApplyImpulse {
            body_id: target,
            impulse: Vec2::new(12.0, 5.0),
        },
    );

    let deadline = Instant::now() + Duration::from_secs(5);
    let mut bob_saw_change = false;
    while Instant::now() < deadline {
        let (_, snapshot) = next_snapshot(&mut bob_reader);
        let velocity = snapshot
            .bodies
            .iter()
            .find(|body| body.id == target)
            .unwrap()
            .velocity;
        if velocity.y > 1.0 {
            bob_saw_change = true;
            break;
        }
    }
    assert!(
        bob_saw_change,
        "Bob did not receive Alice's authoritative change"
    );

    write_message(
        &mut alice,
        &ClientMessage::SetGravity {
            gravity: Vec2::new(0.0, 0.0),
        },
    );
    write_message(
        &mut alice,
        &ClientMessage::SetMaterial {
            body_id: target,
            restitution: 0.91,
            friction: 1.2,
        },
    );
    let control_deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let (_, snapshot) = next_snapshot(&mut bob_reader);
        let body = snapshot
            .bodies
            .iter()
            .find(|body| body.id == target)
            .unwrap();
        if snapshot.gravity == Vec2::ZERO && body.restitution == 0.91 && body.friction == 1.2 {
            break;
        }
        assert!(
            Instant::now() < control_deadline,
            "gravity/material controls were not synchronized"
        );
    }

    write_message(
        &mut alice,
        &ClientMessage::SpawnBody {
            shape: Shape::Circle { radius: 0.73 },
            position: Vec2::new(0.0, 12.0),
            velocity: Vec2::ZERO,
            mass: 2.0,
        },
    );
    let spawned = loop {
        let (_, snapshot) = next_snapshot(&mut bob_reader);
        if let Some(body) = snapshot.bodies.iter().find(
            |body| matches!(body.shape, Shape::Circle { radius } if (radius - 0.73).abs() < 1e-9),
        ) {
            break body.id;
        }
        assert!(
            Instant::now() < control_deadline + Duration::from_secs(5),
            "spawn was not synchronized"
        );
    };
    write_message(&mut alice, &ClientMessage::RemoveBody { body_id: spawned });
    loop {
        let (_, snapshot) = next_snapshot(&mut bob_reader);
        if snapshot.bodies.iter().all(|body| body.id != spawned) {
            break;
        }
        assert!(
            Instant::now() < control_deadline + Duration::from_secs(10),
            "removal was not synchronized"
        );
    }

    write_message(&mut alice, &ClientMessage::SetPaused { paused: true });
    let paused_tick = loop {
        let (_tick, _) = next_snapshot(&mut bob_reader);
        if let ServerMessage::Snapshot {
            paused: true,
            tick: paused_tick,
            ..
        } = read_message(&mut bob_reader)
        {
            break paused_tick;
        }
        if Instant::now() > deadline + Duration::from_secs(5) {
            panic!("pause state was not broadcast");
        }
    };
    thread::sleep(Duration::from_millis(120));
    let (later_tick, _) = next_snapshot(&mut bob_reader);
    assert!(paused_tick > 0);
    assert_eq!(later_tick, paused_tick, "physics advanced while paused");

    write_message(&mut alice, &ClientMessage::Reset);
    let reset_observed = loop {
        match read_message(&mut bob_reader) {
            ServerMessage::Snapshot { tick: 0..=3, .. } => break true,
            ServerMessage::Snapshot { .. } => {}
            ServerMessage::Error { message } => panic!("server rejected command: {message}"),
            _ => {}
        }
    };
    assert!(reset_observed);
}
