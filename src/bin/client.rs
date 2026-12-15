//! Interactive `egui` client; rendering never blocks the network worker.

use anyhow::{Context, Result};
use clap::Parser;
use eframe::egui::{
    self, CentralPanel, Color32, ComboBox, Context as EguiContext, FontData, FontDefinitions,
    FontFamily, FontId, Layout, Panel, Pos2, Rect, RichText, Sense, Stroke, StrokeKind,
    Vec2 as GuiVec2,
};
use sandbox::interpolate::interpolate_world;
use sandbox::physics::{Body, BodyId, Bounds, Integrator, Shape, Vec2, WorldSnapshot};
use sandbox::protocol::{
    decode_frame, encode_frame, ClientMessage, ServerMessage, PROTOCOL_VERSION,
};
use std::sync::mpsc as std_mpsc;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::sync::mpsc;

#[derive(Debug, Parser)]
#[command(
    name = "sandbox-client",
    about = "Interactive networked physics sandbox client"
)]
struct Args {
    /// Authoritative server address.
    #[arg(long, default_value = "127.0.0.1:7600")]
    server: String,
    /// Display name sent during the handshake.
    #[arg(long, default_value = "Rust player")]
    name: String,
    /// Connect to the server as soon as the window opens.
    #[arg(long)]
    auto_connect: bool,
}

#[derive(Debug)]
enum ConnectionEvent {
    Connected,
    Message(ServerMessage),
    Disconnected(String),
}

#[derive(Debug)]
struct NetworkEvent {
    connection: u64,
    event: ConnectionEvent,
}

#[derive(Clone)]
struct ViewSnapshot {
    sequence: u64,
    tick: u64,
    simulation_time: f64,
    paused: bool,
    integrator: Integrator,
    world: WorldSnapshot,
}

#[derive(Clone)]
struct TimedSnapshot {
    view: ViewSnapshot,
    received_at: Instant,
}

#[derive(Clone, Copy)]
struct DragState {
    body_id: BodyId,
    started_at: Vec2,
    current: Vec2,
}

#[derive(Clone, Copy, PartialEq)]
enum SpawnKind {
    Circle,
    Rectangle,
}

struct SandboxApp {
    address: String,
    name: String,
    commands: Option<mpsc::UnboundedSender<ClientMessage>>,
    events_tx: std_mpsc::Sender<NetworkEvent>,
    events_rx: std_mpsc::Receiver<NetworkEvent>,
    connection: u64,
    connection_status: String,
    connected: bool,
    physics_tick_rate: u32,
    snapshot_rate: u32,
    previous: Option<TimedSnapshot>,
    latest: Option<ViewSnapshot>,
    latest_received: Option<Instant>,
    selected: Option<BodyId>,
    drag: Option<DragState>,
    spawn_kind: SpawnKind,
    spawn_radius: f64,
    spawn_mass: f64,
    gravity_y: f64,
    gravity_editing: bool,
    material_body: Option<BodyId>,
    material_restitution: f64,
    material_friction: f64,
    last_error: Option<String>,
}

impl SandboxApp {
    fn new(address: String, name: String) -> Self {
        let (events_tx, events_rx) = std_mpsc::channel();
        Self {
            address,
            name,
            commands: None,
            events_tx,
            events_rx,
            connection: 0,
            connection_status: "未连接".into(),
            connected: false,
            physics_tick_rate: 60,
            snapshot_rate: 30,
            previous: None,
            latest: None,
            latest_received: None,
            selected: None,
            drag: None,
            spawn_kind: SpawnKind::Circle,
            spawn_radius: 0.7,
            spawn_mass: 2.0,
            gravity_y: -9.81,
            gravity_editing: false,
            material_body: None,
            material_restitution: 0.65,
            material_friction: 0.55,
            last_error: None,
        }
    }

    fn connect(&mut self) {
        self.commands = None;
        self.connection = self.connection.wrapping_add(1);
        self.connected = false;
        self.connection_status = "正在连接……".into();
        self.last_error = None;
        self.previous = None;
        self.latest = None;
        self.latest_received = None;
        self.selected = None;
        self.drag = None;
        let (commands, receiver) = mpsc::unbounded_channel();
        self.commands = Some(commands);
        let events = self.events_tx.clone();
        let address = self.address.clone();
        let name = self.name.clone();
        let connection = self.connection;
        thread::spawn(move || {
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(error) => {
                    send_event(
                        &events,
                        connection,
                        ConnectionEvent::Disconnected(error.to_string()),
                    );
                    return;
                }
            };
            runtime.block_on(network_worker(address, name, connection, events, receiver));
        });
    }

    fn set_gravity(&mut self, gravity_y: f64) {
        self.gravity_y = gravity_y;
        self.gravity_editing = false;
        self.send(ClientMessage::SetGravity {
            gravity: Vec2::new(0.0, gravity_y),
        });
    }

    fn reset_scene(&mut self) {
        self.selected = None;
        self.drag = None;
        self.material_body = None;
        self.gravity_y = -9.81;
        self.gravity_editing = false;
        self.send(ClientMessage::Reset);
    }

    fn send(&mut self, message: ClientMessage) {
        if let Some(commands) = &self.commands {
            if commands.send(message).is_err() {
                self.last_error = Some("网络任务已经停止".into());
                self.connected = false;
            }
        } else {
            self.last_error = Some("请先连接服务器".into());
        }
    }

    fn process_events(&mut self) {
        while let Ok(event) = self.events_rx.try_recv() {
            if event.connection != self.connection {
                continue;
            }
            match event.event {
                ConnectionEvent::Connected => {
                    self.connected = true;
                    self.connection_status = format!("已连接到 {}", self.address);
                }
                ConnectionEvent::Disconnected(reason) => {
                    self.connected = false;
                    self.connection_status = "连接已断开".into();
                    self.last_error = Some(reason);
                }
                ConnectionEvent::Message(ServerMessage::Welcome {
                    client_id,
                    physics_tick_rate,
                    snapshot_rate,
                    ..
                }) => {
                    self.physics_tick_rate = physics_tick_rate;
                    self.snapshot_rate = snapshot_rate;
                    self.connection_status = format!("已连接 · 客户端 #{client_id}");
                }
                ConnectionEvent::Message(ServerMessage::Snapshot {
                    sequence,
                    tick,
                    simulation_time,
                    paused,
                    integrator,
                    world,
                }) => {
                    if self
                        .latest
                        .as_ref()
                        .is_none_or(|old| sequence > old.sequence)
                    {
                        let received_at = Instant::now();
                        let reset = self.latest.as_ref().is_some_and(|old| tick < old.tick);
                        if reset {
                            self.previous = None;
                        } else if let (Some(view), Some(previous_received)) =
                            (self.latest.take(), self.latest_received)
                        {
                            self.previous = Some(TimedSnapshot {
                                view,
                                received_at: previous_received,
                            });
                        }
                        if !self.gravity_editing {
                            self.gravity_y = world.gravity.y;
                        }
                        if self
                            .selected
                            .is_some_and(|id| world.bodies.iter().all(|body| body.id != id))
                        {
                            self.selected = None;
                            self.material_body = None;
                            self.drag = None;
                        }
                        self.latest = Some(ViewSnapshot {
                            sequence,
                            tick,
                            simulation_time,
                            paused,
                            integrator,
                            world,
                        });
                        self.latest_received = Some(received_at);
                    }
                }
                ConnectionEvent::Message(ServerMessage::Error { message }) => {
                    self.last_error = Some(message);
                }
            }
        }
    }

    fn render_snapshot(&self) -> Option<ViewSnapshot> {
        let current = self.latest.clone()?;
        let (Some(previous), Some(current_received)) = (&self.previous, self.latest_received)
        else {
            return Some(current);
        };
        let delay = Duration::from_secs_f64(1.25 / f64::from(self.snapshot_rate.max(1)));
        let now = Instant::now();
        let render_time = now.checked_sub(delay).unwrap_or(now);
        if render_time >= current_received {
            return Some(current);
        }
        let interval = current_received
            .duration_since(previous.received_at)
            .as_secs_f64();
        if interval <= 0.0 {
            return Some(current);
        }
        let alpha = if render_time <= previous.received_at {
            0.0
        } else {
            render_time
                .duration_since(previous.received_at)
                .as_secs_f64()
                / interval
        };
        let mut interpolated = current.clone();
        interpolated.world = interpolate_world(&previous.view.world, &current.world, alpha);
        Some(interpolated)
    }

    fn top_panel(&mut self, ui: &mut egui::Ui) {
        Panel::top("top")
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgb(18, 25, 34))
                    .inner_margin(egui::Margin::symmetric(12, 6)),
            )
            .show(ui, |ui| {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("NETWORKED PHYSICS SANDBOX")
                            .strong()
                            .size(18.0)
                            .color(Color32::from_rgb(230, 237, 242)),
                    );
                    ui.separator();
                    ui.label("服务器");
                    ui.add(egui::TextEdit::singleline(&mut self.address).desired_width(160.0));
                    ui.label("名称");
                    ui.add(egui::TextEdit::singleline(&mut self.name).desired_width(110.0));
                    if ui
                        .button(if self.connected {
                            "重新连接"
                        } else {
                            "连接"
                        })
                        .clicked()
                    {
                        self.connect();
                    }
                    ui.separator();
                    ui.label(if self.connected {
                        RichText::new(&self.connection_status).color(Color32::LIGHT_GREEN)
                    } else {
                        RichText::new(&self.connection_status).color(Color32::LIGHT_GRAY)
                    });
                });
                ui.add_space(8.0);
            });
    }

    fn side_panel(&mut self, ui: &mut egui::Ui) {
        Panel::right("controls")
            .resizable(false)
            .exact_size(290.0)
            .frame(egui::Frame::new()
                .fill(Color32::from_rgb(21, 29, 39))
                .inner_margin(egui::Margin::symmetric(12, 10)))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| {
            ui.add_space(10.0);
            ui.heading("模拟控制");
            ui.add_space(8.0);
            let paused = self.latest.as_ref().is_some_and(|snapshot| snapshot.paused);
            ui.horizontal(|ui| {
                let pause_button = egui::Button::new(
                    RichText::new(if paused { "继续模拟" } else { "暂停模拟" })
                        .color(Color32::WHITE),
                )
                .fill(if paused {
                    Color32::from_rgb(62, 125, 89)
                } else {
                    Color32::from_rgb(177, 80, 52)
                });
                if ui.add_sized([118.0, 30.0], pause_button).clicked() {
                    self.send(ClientMessage::SetPaused { paused: !paused });
                }
                if ui.add_sized([105.0, 30.0], egui::Button::new("重置场景")).clicked() {
                    self.reset_scene();
                }
            });
            ui.label("快捷键：空格暂停 / 继续，R 重置");
            ui.add_space(10.0);
            ui.separator();
            ui.heading("重力环境");
            ui.horizontal(|ui| {
                if ui.button("零重力").clicked() {
                    self.set_gravity(0.0);
                }
                if ui.button("月球").clicked() {
                    self.set_gravity(-1.62);
                }
                if ui.button("地球").clicked() {
                    self.set_gravity(-9.81);
                }
            });
            if ui.add(egui::Slider::new(&mut self.gravity_y, -20.0..=5.0).text("重力 Y")).changed() {
                self.gravity_editing = true;
            }
            ui.horizontal(|ui| {
                if ui.button(if self.gravity_editing { "应用重力 *" } else { "应用重力" }).clicked() {
                    self.set_gravity(self.gravity_y);
                }
                if let Some(snapshot) = &self.latest {
                    ui.label(format!("当前 g = {:.2}", snapshot.world.gravity.y));
                }
            });
            ui.add_space(10.0);
            ui.separator();
            ui.heading("生成物体");
            ComboBox::from_id_salt("spawn-kind")
                .selected_text(match self.spawn_kind {
                    SpawnKind::Circle => "圆形",
                    SpawnKind::Rectangle => "矩形",
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.spawn_kind, SpawnKind::Circle, "圆形");
                    ui.selectable_value(&mut self.spawn_kind, SpawnKind::Rectangle, "矩形");
                });
            ui.add(egui::Slider::new(&mut self.spawn_radius, 0.25..=1.8).text("尺寸"));
            ui.add(egui::Slider::new(&mut self.spawn_mass, 0.1..=30.0).text("质量"));
            ui.label("在画布空白处右键生成");
            ui.add_space(10.0);
            ui.separator();
            ui.heading("选中物体");
            match self.selected_body() {
                Some(body) => {
                    let id = body.id;
                    let mass = body.mass;
                    let is_static = body.is_static;
                    let restitution = body.restitution;
                    let friction = body.friction;
                    ui.monospace(format!("ID      #{id}"));
                    ui.label(format!("位置    ({:.2}, {:.2})", body.position.x, body.position.y));
                    ui.label(format!("速度    ({:.2}, {:.2})", body.velocity.x, body.velocity.y));
                    ui.label(format!("速率    {:.2} 单位/秒", body.velocity.length()));
                    ui.label(if is_static { "静态物体（无限质量）" } else { "动态物体" });
                    ui.label(format!("材质    弹性 {:.2} · 摩擦 {:.2}", restitution, friction));
                    if self.material_body != Some(id) {
                        self.material_body = Some(id);
                        self.material_restitution = restitution;
                        self.material_friction = friction;
                    }
                    ui.add(egui::Slider::new(&mut self.material_restitution, 0.0..=1.0).text("弹性"));
                    ui.add(egui::Slider::new(&mut self.material_friction, 0.0..=2.0).text("摩擦"));
                    if ui.button("应用材质参数").clicked() {
                        self.send(ClientMessage::SetMaterial {
                            body_id: id,
                            restitution: self.material_restitution,
                            friction: self.material_friction,
                        });
                    }
                    if !is_static {
                        if ui.button("施加向右风力").clicked() {
                            self.send(ClientMessage::ApplyForce {
                                body_id: id,
                                force: Vec2::new(80.0 * mass, 0.0),
                            });
                        }
                        if ui.button("向上推动").clicked() {
                            self.send(ClientMessage::ApplyImpulse {
                                body_id: id,
                                impulse: Vec2::new(0.0, 8.0 * mass),
                            });
                        }
                    }
                    ui.add_space(5.0);
                    ui.label("按住 Shift 点击另一个物体，可在两者之间创建距离关节。");
                    if ui.button(RichText::new("删除此物体 · Delete").color(Color32::LIGHT_RED)).clicked() {
                        self.send(ClientMessage::RemoveBody { body_id: id });
                        self.selected = None;
                        self.material_body = None;
                        self.drag = None;
                    }
                }
                None => {
                    ui.label("点击一个物体查看状态");
                }
            }
            ui.add_space(10.0);
            ui.separator();
            ui.heading("操作说明");
            ui.label("• 拖动物体并松开：沿拖动方向施加冲量\n• 右键空白：生成新物体\n• Shift + 点击：连接两个物体\n• Delete：删除选中的物体\n• 所有操作均由服务器验证和执行");
            if let Some(snapshot) = &self.latest {
                ui.add_space(10.0);
                ui.separator();
                let snapshot_age = self
                    .latest_received
                    .map(|time| time.elapsed().as_millis())
                    .unwrap_or(0);
                ui.monospace(format!(
                    "tick {} · snap {}\n{} Hz physics · {} Hz network\ninterp. · age {} ms\nt = {:.2} s · {:?}\n{} bodies · {} joints",
                    snapshot.tick,
                    snapshot.sequence,
                    self.physics_tick_rate,
                    self.snapshot_rate,
                    snapshot_age,
                    snapshot.simulation_time,
                    snapshot.integrator,
                    snapshot.world.bodies.len(),
                    snapshot.world.joints.len()
                ));
            }
            if let Some(error) = &self.last_error {
                ui.add_space(8.0);
                ui.colored_label(Color32::LIGHT_RED, error);
            }
                    });
        });
    }

    fn selected_body(&self) -> Option<&Body> {
        let id = self.selected?;
        self.latest
            .as_ref()?
            .world
            .bodies
            .iter()
            .find(|body| body.id == id)
    }

    fn canvas(&mut self, ui: &mut egui::Ui) {
        CentralPanel::default()
            .frame(egui::Frame::new().fill(Color32::from_rgb(10, 16, 24)))
            .show(ui, |ui| {
                let Some(snapshot) = self.render_snapshot() else {
                    ui.with_layout(
                        Layout::centered_and_justified(egui::Direction::TopDown),
                        |ui| {
                            ui.label(
                                RichText::new("连接服务器后，共享物理世界会显示在这里")
                                    .size(18.0)
                                    .color(Color32::GRAY),
                            );
                        },
                    );
                    return;
                };
                let (response, painter) =
                    ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
                let transform = ViewTransform::new(response.rect, snapshot.world.bounds);
                painter.rect_filled(response.rect, 0.0, Color32::from_rgb(10, 16, 24));
                self.paint_grid(&painter, &transform, snapshot.world.bounds);
                self.paint_world(&painter, &transform, &snapshot.world);
                self.paint_overlay(&painter, &transform, &snapshot);
                self.paint_spawn_preview(&painter, &response, &transform, &snapshot.world);
                self.paint_drag(&painter, &transform, &snapshot.world);
                self.handle_canvas_input(&response, &transform, &snapshot.world);
            });
    }

    fn paint_grid(&self, painter: &egui::Painter, transform: &ViewTransform, bounds: Bounds) {
        let mut x = bounds.min.x.ceil();
        while x <= bounds.max.x {
            let major = (x.round() as i64).rem_euclid(4) == 0;
            let stroke = Stroke::new(
                if major { 1.1 } else { 0.7 },
                if major {
                    Color32::from_rgb(35, 50, 65)
                } else {
                    Color32::from_rgb(23, 34, 46)
                },
            );
            painter.line_segment(
                [
                    transform.to_screen(Vec2::new(x, bounds.min.y)),
                    transform.to_screen(Vec2::new(x, bounds.max.y)),
                ],
                stroke,
            );
            x += 2.0;
        }
        let mut y = bounds.min.y.ceil();
        while y <= bounds.max.y {
            let major = (y.round() as i64).rem_euclid(4) == 0;
            let stroke = Stroke::new(
                if major { 1.1 } else { 0.7 },
                if major {
                    Color32::from_rgb(35, 50, 65)
                } else {
                    Color32::from_rgb(23, 34, 46)
                },
            );
            painter.line_segment(
                [
                    transform.to_screen(Vec2::new(bounds.min.x, y)),
                    transform.to_screen(Vec2::new(bounds.max.x, y)),
                ],
                stroke,
            );
            y += 2.0;
        }
        let arena = Rect::from_min_max(
            transform.to_screen(Vec2::new(bounds.min.x, bounds.max.y)),
            transform.to_screen(Vec2::new(bounds.max.x, bounds.min.y)),
        );
        painter.rect_stroke(
            arena,
            0.0,
            Stroke::new(2.0, Color32::from_rgb(70, 94, 115)),
            StrokeKind::Outside,
        );
    }

    fn paint_world(
        &self,
        painter: &egui::Painter,
        transform: &ViewTransform,
        world: &WorldSnapshot,
    ) {
        for joint in &world.joints {
            if let (Some(a), Some(b)) = (
                world.bodies.iter().find(|body| body.id == joint.body_a),
                world.bodies.iter().find(|body| body.id == joint.body_b),
            ) {
                painter.line_segment(
                    [
                        transform.to_screen(a.position),
                        transform.to_screen(b.position),
                    ],
                    Stroke::new(2.0, Color32::from_rgb(222, 174, 82)),
                );
            }
        }
        for body in &world.bodies {
            let centre = transform.to_screen(body.position);
            let selected = self.selected == Some(body.id);
            let colour = body_colour(body);
            let outline = if selected {
                Stroke::new(2.5, Color32::from_rgb(250, 190, 145))
            } else {
                Stroke::new(1.2, Color32::from_rgb(8, 13, 19))
            };
            match body.shape {
                Shape::Circle { radius } => {
                    let radius = (radius * transform.scale) as f32;
                    painter.circle_filled(
                        centre + GuiVec2::new(3.0, 5.0),
                        radius,
                        Color32::from_rgba_unmultiplied(0, 0, 0, 65),
                    );
                    if selected {
                        painter.circle_stroke(
                            centre,
                            radius + 6.0,
                            Stroke::new(1.5, Color32::from_rgb(232, 126, 82)),
                        );
                    }
                    painter.circle_filled(centre, radius, colour);
                    painter.circle_stroke(centre, radius, outline);
                    if !body.is_static {
                        painter.circle_filled(
                            centre + GuiVec2::new(-radius * 0.26, -radius * 0.28),
                            radius * 0.42,
                            Color32::from_rgba_unmultiplied(255, 255, 255, 30),
                        );
                    }
                }
                Shape::Rect { half_extents } => {
                    let rect = Rect::from_min_max(
                        transform
                            .to_screen(body.position + Vec2::new(-half_extents.x, half_extents.y)),
                        transform
                            .to_screen(body.position + Vec2::new(half_extents.x, -half_extents.y)),
                    );
                    painter.rect_filled(
                        rect.translate(GuiVec2::new(4.0, 5.0)),
                        3.0,
                        Color32::from_rgba_unmultiplied(0, 0, 0, 65),
                    );
                    if selected {
                        painter.rect_stroke(
                            rect.expand(6.0),
                            3.0,
                            Stroke::new(1.5, Color32::from_rgb(232, 126, 82)),
                            StrokeKind::Outside,
                        );
                    }
                    painter.rect_filled(rect, 3.0, colour);
                    painter.rect_stroke(rect, 3.0, outline, StrokeKind::Inside);
                }
            }
            painter.text(
                centre,
                egui::Align2::CENTER_CENTER,
                format!("#{}", body.id),
                FontId::monospace(12.0),
                Color32::WHITE,
            );
            if !body.is_static && body.velocity.length_squared() > 0.04 {
                let tip = body.position + body.velocity.clamped(4.0) * 0.35;
                paint_arrow(
                    painter,
                    centre,
                    transform.to_screen(tip),
                    Color32::from_rgba_unmultiplied(226, 237, 243, 175),
                );
            }
        }
    }

    fn paint_overlay(
        &self,
        painter: &egui::Painter,
        transform: &ViewTransform,
        snapshot: &ViewSnapshot,
    ) {
        let bounds = snapshot.world.bounds;
        let top_left = transform.to_screen(Vec2::new(bounds.min.x, bounds.max.y));
        let top_right = transform.to_screen(Vec2::new(bounds.max.x, bounds.max.y));
        let bottom_left = transform.to_screen(bounds.min);
        painter.text(
            top_left + GuiVec2::new(16.0, 22.0),
            egui::Align2::LEFT_CENTER,
            "SHARED WORLD",
            FontId::proportional(13.0),
            Color32::from_rgba_unmultiplied(207, 222, 232, 170),
        );
        painter.text(
            top_right + GuiVec2::new(-16.0, 22.0),
            egui::Align2::RIGHT_CENTER,
            if snapshot.paused {
                "已暂停"
            } else {
                "实时模拟"
            },
            FontId::proportional(13.0),
            if snapshot.paused {
                Color32::from_rgb(240, 190, 100)
            } else {
                Color32::from_rgb(135, 207, 159)
            },
        );
        painter.text(
            bottom_left + GuiVec2::new(16.0, 20.0),
            egui::Align2::LEFT_CENTER,
            format!(
                "{} 个物体 · {} 个关节 · 拖动施力 / 右键生成",
                snapshot.world.bodies.len(),
                snapshot.world.joints.len()
            ),
            FontId::proportional(12.0),
            Color32::from_rgba_unmultiplied(207, 222, 232, 145),
        );
    }

    fn paint_spawn_preview(
        &self,
        painter: &egui::Painter,
        response: &egui::Response,
        transform: &ViewTransform,
        world: &WorldSnapshot,
    ) {
        if self.drag.is_some() {
            return;
        }
        let Some(pointer) = response.ctx.pointer_hover_pos() else {
            return;
        };
        if !response.rect.contains(pointer) {
            return;
        }
        let position = transform.to_world(pointer);
        if find_body(world, position).is_some() {
            return;
        }
        let stroke = Stroke::new(1.5, Color32::from_rgba_unmultiplied(239, 137, 92, 115));
        match self.spawn_kind {
            SpawnKind::Circle => {
                painter.circle_stroke(
                    pointer,
                    (self.spawn_radius * transform.scale) as f32,
                    stroke,
                );
            }
            SpawnKind::Rectangle => {
                let half = Vec2::new(self.spawn_radius, self.spawn_radius * 0.75);
                let rect = Rect::from_min_max(
                    transform.to_screen(position + Vec2::new(-half.x, half.y)),
                    transform.to_screen(position + Vec2::new(half.x, -half.y)),
                );
                painter.rect_stroke(rect, 3.0, stroke, StrokeKind::Inside);
            }
        }
    }

    fn paint_drag(
        &self,
        painter: &egui::Painter,
        transform: &ViewTransform,
        world: &WorldSnapshot,
    ) {
        let Some(drag) = self.drag else { return };
        let Some(body) = world.bodies.iter().find(|body| body.id == drag.body_id) else {
            return;
        };
        let start = transform.to_screen(body.position);
        let end = transform.to_screen(drag.current);
        paint_arrow(painter, start, end, Color32::from_rgb(242, 132, 89));
        painter.circle_filled(end, 6.0, Color32::from_rgb(242, 112, 82));
        let impulse = (drag.current - drag.started_at) * 6.0;
        painter.text(
            end + GuiVec2::new(12.0, -16.0),
            egui::Align2::LEFT_CENTER,
            format!("冲量 {:.1}", impulse.length()),
            FontId::proportional(14.0),
            Color32::WHITE,
        );
    }

    fn handle_canvas_input(
        &mut self,
        response: &egui::Response,
        transform: &ViewTransform,
        world: &WorldSnapshot,
    ) {
        if response.drag_started() {
            if let Some(pointer) = response.interact_pointer_pos() {
                let position = transform.to_world(pointer);
                if let Some(body) = find_body(world, position) {
                    self.selected = Some(body.id);
                    self.drag = Some(DragState {
                        body_id: body.id,
                        started_at: position,
                        current: position,
                    });
                }
            }
        }
        if response.dragged() {
            if let (Some(drag), Some(pointer)) = (&mut self.drag, response.interact_pointer_pos()) {
                drag.current = transform.to_world(pointer);
            }
        }
        if response.drag_stopped() {
            if let Some(drag) = self.drag.take() {
                let impulse = (drag.current - drag.started_at).clamped(20.0) * 6.0;
                self.send(ClientMessage::ApplyImpulse {
                    body_id: drag.body_id,
                    impulse,
                });
            }
        }
        if response.clicked() {
            if let Some(pointer) = response.interact_pointer_pos() {
                let position = transform.to_world(pointer);
                let clicked = find_body(world, position).map(|body| body.id);
                let shift = response.ctx.input(|input| input.modifiers.shift);
                match (shift, self.selected, clicked) {
                    (true, Some(a), Some(b)) if a != b => {
                        let pa = world
                            .bodies
                            .iter()
                            .find(|body| body.id == a)
                            .unwrap()
                            .position;
                        let pb = world
                            .bodies
                            .iter()
                            .find(|body| body.id == b)
                            .unwrap()
                            .position;
                        self.send(ClientMessage::CreateJoint {
                            body_a: a,
                            body_b: b,
                            rest_length: (pb - pa).length(),
                            stiffness: 0.85,
                        });
                        self.selected = Some(b);
                    }
                    _ => self.selected = clicked,
                }
            }
        }
        if response.secondary_clicked() {
            if let Some(pointer) = response.interact_pointer_pos() {
                let position = transform.to_world(pointer);
                let shape = match self.spawn_kind {
                    SpawnKind::Circle => Shape::Circle {
                        radius: self.spawn_radius,
                    },
                    SpawnKind::Rectangle => Shape::Rect {
                        half_extents: Vec2::new(self.spawn_radius, self.spawn_radius * 0.75),
                    },
                };
                self.send(ClientMessage::SpawnBody {
                    shape,
                    position,
                    velocity: Vec2::ZERO,
                    mass: self.spawn_mass,
                });
            }
        }
    }

    fn keyboard_shortcuts(&mut self, ctx: &EguiContext) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        if ctx.input(|input| input.key_pressed(egui::Key::Space)) {
            let paused = self.latest.as_ref().is_some_and(|snapshot| snapshot.paused);
            self.send(ClientMessage::SetPaused { paused: !paused });
        }
        if ctx.input(|input| input.key_pressed(egui::Key::R)) {
            self.reset_scene();
        }
        if ctx.input(|input| input.key_pressed(egui::Key::Delete)) {
            if let Some(body_id) = self.selected {
                self.send(ClientMessage::RemoveBody { body_id });
                self.selected = None;
                self.material_body = None;
            }
        }
    }
}

impl eframe::App for SandboxApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.process_events();
        self.keyboard_shortcuts(&ctx);
        self.top_panel(ui);
        self.side_panel(ui);
        self.canvas(ui);
        ctx.request_repaint_after(Duration::from_millis(16));
    }
}

#[derive(Clone, Copy)]
struct ViewTransform {
    centre_screen: Pos2,
    centre_world: Vec2,
    scale: f64,
}

impl ViewTransform {
    fn new(rect: Rect, bounds: Bounds) -> Self {
        let world_size = bounds.size();
        let scale = 0.94
            * f64::from(rect.width() / world_size.x as f32)
                .min(f64::from(rect.height() / world_size.y as f32));
        Self {
            centre_screen: rect.center(),
            centre_world: bounds.centre(),
            scale,
        }
    }

    fn to_screen(self, position: Vec2) -> Pos2 {
        let relative = position - self.centre_world;
        Pos2::new(
            self.centre_screen.x + (relative.x * self.scale) as f32,
            self.centre_screen.y - (relative.y * self.scale) as f32,
        )
    }

    fn to_world(self, position: Pos2) -> Vec2 {
        self.centre_world
            + Vec2::new(
                f64::from(position.x - self.centre_screen.x) / self.scale,
                -f64::from(position.y - self.centre_screen.y) / self.scale,
            )
    }
}

fn paint_arrow(painter: &egui::Painter, start: Pos2, end: Pos2, colour: Color32) {
    let delta = end - start;
    if delta.length() < 8.0 {
        return;
    }
    painter.line_segment([start, end], Stroke::new(1.8, colour));
    let direction = delta.normalized();
    let perpendicular = GuiVec2::new(-direction.y, direction.x);
    let left = end - direction * 9.0 + perpendicular * 4.5;
    let right = end - direction * 9.0 - perpendicular * 4.5;
    painter.line_segment([end, left], Stroke::new(1.8, colour));
    painter.line_segment([end, right], Stroke::new(1.8, colour));
}

fn body_colour(body: &Body) -> Color32 {
    if body.is_static {
        return Color32::from_rgb(77, 91, 105);
    }
    const PALETTE: [(u8, u8, u8); 6] = [
        (222, 88, 51),
        (65, 145, 196),
        (110, 176, 96),
        (178, 116, 196),
        (222, 174, 82),
        (76, 177, 170),
    ];
    let (r, g, b) = PALETTE[body.id as usize % PALETTE.len()];
    Color32::from_rgb(r, g, b)
}

fn find_body(world: &WorldSnapshot, position: Vec2) -> Option<&Body> {
    world.bodies.iter().rev().find(|body| match body.shape {
        Shape::Circle { radius } => (body.position - position).length() <= radius,
        Shape::Rect { half_extents } => {
            let delta = position - body.position;
            delta.x.abs() <= half_extents.x && delta.y.abs() <= half_extents.y
        }
    })
}

fn send_event(events: &std_mpsc::Sender<NetworkEvent>, connection: u64, event: ConnectionEvent) {
    let _ = events.send(NetworkEvent { connection, event });
}

async fn network_worker(
    address: String,
    name: String,
    connection: u64,
    events: std_mpsc::Sender<NetworkEvent>,
    mut commands: mpsc::UnboundedReceiver<ClientMessage>,
) {
    let result: Result<()> = async {
        let stream = tokio::time::timeout(Duration::from_secs(4), TcpStream::connect(&address))
            .await
            .context("connection timed out")??;
        stream.set_nodelay(true).ok();
        send_event(&events, connection, ConnectionEvent::Connected);
        let (reader, mut writer) = stream.into_split();
        let mut lines = BufReader::new(reader).lines();
        let hello = ClientMessage::Hello { version: PROTOCOL_VERSION, name };
        writer.write_all(encode_frame(&hello)?.as_bytes()).await?;

        loop {
            tokio::select! {
                line = lines.next_line() => {
                    match line {
                        Ok(Some(line)) => match decode_frame::<ServerMessage>(&line) {
                            Ok(message) => send_event(&events, connection, ConnectionEvent::Message(message)),
                            Err(error) => send_event(&events, connection, ConnectionEvent::Message(ServerMessage::Error { message: error })),
                        },
                        Ok(None) => break,
                        Err(error) => return Err(error.into()),
                    }
                }
                command = commands.recv() => {
                    match command {
                        Some(command) => writer.write_all(encode_frame(&command)?.as_bytes()).await?,
                        None => break,
                    }
                }
            }
        }
        Ok(())
    }
    .await;
    let reason = match result {
        Ok(()) => "连接已关闭".into(),
        Err(error) => format!("{error:#}"),
    };
    send_event(&events, connection, ConnectionEvent::Disconnected(reason));
}

fn configure_cjk_fonts(ctx: &EguiContext) {
    let candidates = [
        "C:\\Windows\\Fonts\\simhei.ttf",
        "C:\\Windows\\Fonts\\msyh.ttc",
        "/System/Library/Fonts/PingFang.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    ];
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            let mut fonts = FontDefinitions::default();
            fonts
                .font_data
                .insert("system_cjk".into(), Arc::new(FontData::from_owned(bytes)));
            for family in [FontFamily::Proportional, FontFamily::Monospace] {
                if let Some(fallbacks) = fonts.families.get_mut(&family) {
                    fallbacks.push("system_cjk".into());
                }
            }
            ctx.set_fonts(fonts);
            break;
        }
    }
}

fn main() -> eframe::Result<()> {
    let args = Args::parse();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([960.0, 640.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Networked Physics Sandbox · Rust",
        options,
        Box::new(move |creation_context| {
            configure_cjk_fonts(&creation_context.egui_ctx);
            let mut app = SandboxApp::new(args.server, args.name);
            if args.auto_connect {
                app.connect();
            }
            Ok(Box::new(app))
        }),
    )
}
