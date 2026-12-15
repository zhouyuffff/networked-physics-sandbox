//! Authoritative multi-client TCP server for the physics sandbox.

use anyhow::{Context, Result};
use clap::{Parser, ValueEnum};
use sandbox::physics::{Integrator, World};
use sandbox::protocol::{
    decode_frame, encode_frame, snapshot_message, ClientMessage, ServerMessage, PHYSICS_TICK_RATE,
    PROTOCOL_VERSION, SNAPSHOT_RATE,
};
use std::net::SocketAddr;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{broadcast, mpsc};
use tokio::time::{timeout, MissedTickBehavior};
use tracing::{info, warn};

#[derive(Debug, Clone, Copy, ValueEnum)]
enum IntegratorArg {
    Euler,
    Verlet,
}

impl From<IntegratorArg> for Integrator {
    fn from(value: IntegratorArg) -> Self {
        match value {
            IntegratorArg::Euler => Self::Euler,
            IntegratorArg::Verlet => Self::Verlet,
        }
    }
}

#[derive(Debug, Parser)]
#[command(
    name = "sandbox-server",
    about = "Authoritative networked physics server"
)]
struct Args {
    /// TCP address on which clients connect.
    #[arg(long, default_value = "127.0.0.1:7600")]
    listen: SocketAddr,
    /// Numerical integration method.
    #[arg(long, value_enum, default_value_t = IntegratorArg::Euler)]
    integrator: IntegratorArg,
    /// Fixed simulation steps per second.
    #[arg(long, default_value_t = PHYSICS_TICK_RATE)]
    tick_rate: u32,
    /// Complete world broadcasts per second.
    #[arg(long, default_value_t = SNAPSHOT_RATE)]
    snapshot_rate: u32,
}

struct CommandEnvelope {
    client_id: u64,
    message: ClientMessage,
    reply: mpsc::UnboundedSender<ServerMessage>,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "sandbox_server=info".into()),
        )
        .init();
    let args = Args::parse();
    if args.tick_rate == 0 || args.snapshot_rate == 0 || args.snapshot_rate > args.tick_rate {
        anyhow::bail!("rates must be positive and snapshot-rate must not exceed tick-rate");
    }

    let listener = TcpListener::bind(args.listen)
        .await
        .with_context(|| format!("failed to bind {}", args.listen))?;
    info!(address = %args.listen, integrator = ?args.integrator, "server listening");

    let (command_tx, command_rx) = mpsc::channel::<CommandEnvelope>(1024);
    let (snapshot_tx, _) = broadcast::channel::<ServerMessage>(8);
    tokio::spawn(run_simulation(
        World::demo(args.integrator.into()),
        args.tick_rate,
        args.snapshot_rate,
        command_rx,
        snapshot_tx.clone(),
    ));

    let mut next_client_id = 1_u64;
    loop {
        let (stream, peer) = listener.accept().await.context("failed to accept client")?;
        stream.set_nodelay(true).ok();
        let client_id = next_client_id;
        next_client_id += 1;
        info!(client_id, %peer, "client connected");
        tokio::spawn(handle_client(
            stream,
            client_id,
            command_tx.clone(),
            snapshot_tx.subscribe(),
            args.tick_rate,
            args.snapshot_rate,
        ));
    }
}

async fn handle_client(
    stream: TcpStream,
    client_id: u64,
    commands: mpsc::Sender<CommandEnvelope>,
    mut snapshots: broadcast::Receiver<ServerMessage>,
    tick_rate: u32,
    snapshot_rate: u32,
) {
    let (reader, mut writer) = stream.into_split();
    let mut lines = BufReader::new(reader).lines();

    let hello = match timeout(Duration::from_secs(5), lines.next_line()).await {
        Ok(Ok(Some(line))) => decode_frame::<ClientMessage>(&line),
        Ok(Ok(None)) => return,
        Ok(Err(error)) => {
            warn!(client_id, %error, "handshake read failed");
            return;
        }
        Err(_) => {
            warn!(client_id, "handshake timed out");
            return;
        }
    };

    let name = match hello {
        Ok(ClientMessage::Hello { version, name }) if version == PROTOCOL_VERSION => {
            let name: String = name.trim().chars().take(40).collect();
            if name.is_empty() {
                "anonymous".into()
            } else {
                name
            }
        }
        Ok(ClientMessage::Hello { .. }) => {
            send_message(
                &mut writer,
                &ServerMessage::Error {
                    message: format!(
                        "protocol mismatch; server requires version {PROTOCOL_VERSION}"
                    ),
                },
            )
            .await
            .ok();
            return;
        }
        Ok(_) => {
            send_message(
                &mut writer,
                &ServerMessage::Error {
                    message: "the first message must be hello".into(),
                },
            )
            .await
            .ok();
            return;
        }
        Err(message) => {
            send_message(&mut writer, &ServerMessage::Error { message })
                .await
                .ok();
            return;
        }
    };

    if send_message(
        &mut writer,
        &ServerMessage::Welcome {
            version: PROTOCOL_VERSION,
            client_id,
            physics_tick_rate: tick_rate,
            snapshot_rate,
        },
    )
    .await
    .is_err()
    {
        return;
    }
    info!(client_id, %name, "handshake completed");
    let (reply_tx, mut reply_rx) = mpsc::unbounded_channel();

    loop {
        tokio::select! {
            line = lines.next_line() => {
                match line {
                    Ok(Some(line)) => match decode_frame::<ClientMessage>(&line) {
                        Ok(message) => {
                            let envelope = CommandEnvelope { client_id, message, reply: reply_tx.clone() };
                            if commands.send(envelope).await.is_err() {
                                break;
                            }
                        }
                        Err(message) => {
                            if reply_tx.send(ServerMessage::Error { message }).is_err() { break; }
                        }
                    },
                    Ok(None) => break,
                    Err(error) => {
                        warn!(client_id, %error, "client read failed");
                        break;
                    }
                }
            }
            message = reply_rx.recv() => {
                match message {
                    Some(message) => if send_message(&mut writer, &message).await.is_err() { break; },
                    None => break,
                }
            }
            message = snapshots.recv() => {
                match message {
                    Ok(message) => if send_message(&mut writer, &message).await.is_err() { break; },
                    Err(broadcast::error::RecvError::Lagged(skipped)) => {
                        warn!(client_id, skipped, "slow client skipped snapshots");
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        }
    }
    info!(client_id, "client disconnected");
}

async fn send_message<W>(writer: &mut W, message: &ServerMessage) -> Result<()>
where
    W: tokio::io::AsyncWrite + Unpin,
{
    let encoded = encode_frame(message).context("failed to encode server message")?;
    writer
        .write_all(encoded.as_bytes())
        .await
        .context("failed to write frame")?;
    Ok(())
}

async fn run_simulation(
    mut world: World,
    tick_rate: u32,
    snapshot_rate: u32,
    mut commands: mpsc::Receiver<CommandEnvelope>,
    snapshots: broadcast::Sender<ServerMessage>,
) {
    let dt = 1.0 / f64::from(tick_rate);
    let broadcast_every = u64::from(tick_rate / snapshot_rate);
    let mut interval = tokio::time::interval(Duration::from_secs_f64(dt));
    interval.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut frame = 0_u64;
    let mut tick = 0_u64;
    let mut sequence = 0_u64;
    let mut simulation_time = 0.0_f64;
    let mut paused = false;

    loop {
        interval.tick().await;
        frame = frame.wrapping_add(1);
        while let Ok(envelope) = commands.try_recv() {
            handle_command(
                envelope,
                &mut world,
                &mut paused,
                &mut tick,
                &mut simulation_time,
            );
        }
        if !paused {
            world.step(dt);
            tick = tick.wrapping_add(1);
            simulation_time += dt;
        }
        if frame % broadcast_every == 0 {
            sequence = sequence.wrapping_add(1);
            let _ = snapshots.send(snapshot_message(
                sequence,
                tick,
                simulation_time,
                paused,
                &world,
            ));
        }
    }
}

fn handle_command(
    envelope: CommandEnvelope,
    world: &mut World,
    paused: &mut bool,
    tick: &mut u64,
    simulation_time: &mut f64,
) {
    let result = apply_command(&envelope.message, world, paused, tick, simulation_time);
    if let Err(message) = result {
        let _ = envelope.reply.send(ServerMessage::Error {
            message: message.clone(),
        });
        warn!(client_id = envelope.client_id, %message, "command rejected");
    }
}

fn apply_command(
    message: &ClientMessage,
    world: &mut World,
    paused: &mut bool,
    tick: &mut u64,
    simulation_time: &mut f64,
) -> Result<(), String> {
    match message {
        ClientMessage::Hello { .. } => Err("duplicate hello".into()),
        ClientMessage::ApplyImpulse { body_id, impulse } => {
            if !impulse.is_finite() {
                return Err("impulse must be finite".into());
            }
            world.apply_impulse(*body_id, impulse.clamped(100.0))
        }
        ClientMessage::ApplyForce { body_id, force } => {
            if !force.is_finite() {
                return Err("force must be finite".into());
            }
            world.apply_force(*body_id, force.clamped(1000.0))
        }
        ClientMessage::SpawnBody {
            shape,
            position,
            velocity,
            mass,
        } => {
            if world.bodies().len() >= 512 {
                return Err("the 512-body safety limit has been reached".into());
            }
            if !shape.is_valid() || !position.is_finite() || !velocity.is_finite() {
                return Err("invalid body parameters".into());
            }
            if !mass.is_finite() || *mass < 0.1 || *mass > 1000.0 {
                return Err("mass must be between 0.1 and 1000".into());
            }
            let id = world.add_body(*shape, *position, *mass);
            world.body_mut(id).expect("new body").velocity = velocity.clamped(100.0);
            Ok(())
        }
        ClientMessage::CreateJoint {
            body_a,
            body_b,
            rest_length,
            stiffness,
        } => {
            if *rest_length <= 0.0 || *rest_length > 50.0 {
                return Err("joint length must be in 0..=50".into());
            }
            world
                .add_joint(*body_a, *body_b, *rest_length, *stiffness)
                .map(|_| ())
        }
        ClientMessage::SetGravity { gravity } => {
            if !gravity.is_finite() {
                return Err("gravity must be finite".into());
            }
            world.set_gravity(gravity.clamped(100.0));
            Ok(())
        }
        ClientMessage::SetMaterial {
            body_id,
            restitution,
            friction,
        } => {
            if !restitution.is_finite() || !(0.0..=1.0).contains(restitution) {
                return Err("restitution must be in 0..=1".into());
            }
            if !friction.is_finite() || !(0.0..=2.0).contains(friction) {
                return Err("friction must be in 0..=2".into());
            }
            let body = world
                .body_mut(*body_id)
                .ok_or_else(|| format!("body {body_id} does not exist"))?;
            body.restitution = *restitution;
            body.friction = *friction;
            Ok(())
        }
        ClientMessage::RemoveBody { body_id } => world.remove_body(*body_id).map(|_| ()),
        ClientMessage::SetPaused { paused: requested } => {
            *paused = *requested;
            Ok(())
        }
        ClientMessage::Reset => {
            *world = World::demo(world.integrator());
            *tick = 0;
            *simulation_time = 0.0;
            *paused = false;
            Ok(())
        }
    }
}
