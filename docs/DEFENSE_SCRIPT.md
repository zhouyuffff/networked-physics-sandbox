# Networked Physics Sandbox — 英文答辩讲稿与演示预案

**建议总时长：** 7–8 分钟  
**核心目标：** 让评委清楚看到“一个服务器权威世界、多个客户端一致交互”，并用实验和测试证明实现质量。

## 一、上台前检查

1. 解压完整项目，确认 `release` 中有三个 EXE。
2. 双击项目根目录的 `launch_demo.bat`。
3. 等服务器、Alice 和 Bob 都启动；两个客户端使用 `--auto-connect` 自动连接。
4. 按 R 重置场景，确认两边物体编号一致。
5. 再打开答辩 PPT。演示时保留服务器和客户端窗口。
6. 整个过程不需要互联网。不要把服务器暴露到公网。

## 二、时间分配

| 部分 | 页码 | 建议时间 |
|---|---|---:|
| 项目与目标 | 1–2 | 45 秒 |
| 架构与物理算法 | 3–4 | 1 分 40 秒 |
| 数值实验与协议 | 5–6 | 1 分 20 秒 |
| 现场 Demo | 7 | 1 分 40 秒 |
| 测试与管理 | 8–9 | 55 秒 |
| 限制与结论 | 10–11 | 40 秒 |

如果只有 5 分钟：第 4 页只讲碰撞冲量，第 6 页只讲握手和快照，第 9 页用一句话带过；不要压缩 Demo 中“两个客户端同步”的证据。

## 三、逐页英文讲稿

### Slide 1 — Cover（20 秒）

> Good afternoon, everyone. Our project is a networked physics sandbox written in Rust. We built the physics engine, an authoritative server, and an interactive desktop client. The key question is simple: how can multiple users interact with the same physical world without their states drifting apart?

### Slide 2 — Requirements（25 秒）

> The project has four main parts. The physics engine supports circles, rectangles, forces, collisions, friction, and distance joints. The server advances the world at a fixed rate. The client provides direct interaction. Around these parts, we also built Git history, Rustdoc, automated tests, a report, and this presentation.

### Slide 3 — Architecture（45 秒）

> This diagram shows our main design decision. Clients send commands, but they never run their own authoritative simulation. One Tokio task owns the world and applies every mutation. Complete snapshots are broadcast at thirty hertz. This gives every client the same body identifiers and the same state. The cost is server and bandwidth usage, but the model is easier to verify and prevents local divergence.

### Slide 4 — Physics（50 秒）

> We use semi-implicit Euler and velocity Verlet for integration. For contacts, we calculate a normal impulse from the relative velocity, restitution, and inverse masses. A positional correction removes penetration gradually over six solver iterations. Coulomb friction limits the tangential impulse by the normal impulse. Our scope is deliberately non-rotating: circles and axis-aligned rectangles, without angular dynamics.

### Slide 5 — Numerical Evidence（40 秒）

> We ran a reproducible four-second free-fall experiment. With Euler, reducing the time step from thirty to two hundred and forty hertz reduced the position error from zero point six five four to zero point zero eight one seven five: an eight-times improvement. Verlet stayed near floating-point rounding error in this constant-gravity case. We do not claim the same accuracy for every collision scene.

### Slide 6 — Protocol（35 秒）

> The protocol uses versioned JSON frames over TCP. A client first sends hello and receives a connection ID. Commands are validated and applied by the server. Errors are returned only to the relevant client. Frames and queues are bounded. If a client falls behind, old snapshots can be skipped because every snapshot contains the complete current world.

### Slide 7 — Live Demo（约 100 秒）

> Now we will demonstrate the actual running system. Alice and Bob are connected to the same local server. Watch both windows, especially the object identifiers.

操作 1：Alice 拖动一个动态物体并松开。

> Alice applies an impulse by dragging a body. Bob receives the resulting state from the same authoritative world. Neither client decides the physics result locally.

操作 2：Bob 右键生成一个物体。

> Bob can also create a body. The server assigns its identifier, so both clients refer to exactly the same object.

操作 3：点击“月球”，展示低重力；再切回“地球”。

> We can change the shared gravity at runtime. This is also a server command, so the environment changes consistently for both users.

操作 4：选中一个物体，修改弹性或摩擦，点击“应用材质参数”。

> Material parameters are editable as well. Restitution controls bouncing, and friction limits tangential sliding during contact.

操作 5：按空格暂停。

> Pause stops the physics tick, but the user interface and network connections remain responsive.

如果演示时间充足，再用 Shift 创建关节；时间不足不要匆忙操作。

### Slide 8 — Testing（30 秒）

> We have twenty-four passing tests and zero failures. Fourteen are library unit tests, nine are regression tests, and one is an end-to-end network test. The network test starts the real server, connects Alice and Bob, and verifies impulses, gravity, material editing, spawning, deletion, pause, and reset.

### Slide 9 — Project Management（20 秒）

> The Git repository separates feature, documentation, and packaging commits. The same commands rebuild the server, client, tests, documentation, and numerical experiment. Individual peer evaluation should follow real Git and Discussion Board evidence rather than generic role descriptions.

### Slide 10 — Limitations（20 秒）

> We also want to make the boundaries clear. This version does not implement rotation, authentication, TLS, persistence, or client prediction. The broad phase is quadratic, and snapshots are complete rather than compressed. These are deliberate prototype limits, not hidden features.

### Slide 11 — Conclusion（20 秒）

> In summary, our project delivers one shared world with one authoritative state. It combines physics, networking, interaction, documentation, and automated validation in one runnable Rust project. Thank you for listening. We are ready for your questions and will now demonstrate or explain any part in more detail.

## 四、常见提问与英文回答

### 1. Why did you choose Rust?

> Rust gives us explicit ownership, strong types, and predictable native binaries. Its Result-based error handling also fits our protocol and physics library. We use Tokio for asynchronous networking and egui for the desktop interface.

### 2. Why not let each client simulate locally?

> Independent simulations would eventually disagree after commands and collisions. The authoritative model keeps one source of truth. Clients interpolate only for presentation, and that display state never flows back into the simulation.

### 3. Why send complete snapshots instead of deltas?

> Complete snapshots are easier to recover and test. A missed intermediate update does not corrupt the next state. The trade-off is bandwidth. Delta compression is a future optimization, after correctness is established.

### 4. What did the numerical experiment actually prove?

> It measured our free-fall scenario under constant gravity. Euler's error decreased approximately with the time step, while velocity Verlet matched the analytic position up to floating-point rounding. It does not prove equal accuracy under every collision or joint configuration.

### 5. How do you keep contacts stable?

> We use a fixed sixty-hertz step, six contact and joint iterations, a small penetration slop, partial positional correction, restitution, and friction limited by the normal impulse.

### 6. How do you handle slow clients?

> TCP preserves order, and the broadcast channel is bounded. A lagging client may skip old snapshots. The next complete snapshot restores the latest world without requiring every intermediate frame.

### 7. How is concurrency managed without data races?

> Only the simulation task mutates the world. Connection tasks send commands through a bounded MPSC queue. Snapshots are distributed through Tokio broadcast channels.

### 8. What is the interpolation delay?

> The presentation delay is one point two five snapshot intervals, about forty-one point seven milliseconds at thirty hertz. We interpolate between known snapshots and do not extrapolate beyond the latest one.

### 9. What are the main limitations?

> No rotation, authentication, TLS, persistence, or client prediction. Collision broad phase is currently O(n squared). These limits are documented in the report.

### 10. How do you verify the multiplayer behavior?

> The end-to-end test uses real loopback TCP connections. One client sends commands and the other client's snapshots are checked for the resulting changes.

### 11. What is the educational value of the project?

> It connects numerical methods, data-oriented physics, asynchronous networking, protocol validation, GUI interaction, and reproducible testing in one observable system.

### 12. How should individual contributions be evaluated?

> Use actual commits, Discussion Board activity, code ownership, demo work, and presentation participation. The role list in the report is a collaboration plan, not a claim about work that someone did not perform.

## 五、现场故障处理

### 服务器无法启动或端口被占用

1. 关闭旧的 `sandbox-server.exe`；
2. 再运行 `launch_demo.bat`；
3. 仍失败时在项目根目录运行 `release\sandbox-server.exe`，查看终端错误。

### 客户端断开

点击“重新连接”。服务器仍保留当前世界。若已重置服务器，客户端会收到新的完整快照。

### 界面卡顿或物体太多

按空格暂停，再按 R 重置；不要为展示规模连续生成数百个物体。

### 现场无法启动 GUI

展示 `artifacts\gui-demo.png`，明确说明这是实际运行截图而非当前实时画面，然后继续讲架构、实验和测试。不要把静态截图冒充现场 Demo。

## 六、表达要求

- 先说结论，再指向图表或窗口；
- 每句话只表达一个意思，避免为了显得复杂而使用长句；
- 首次出现时解释 TCP、GUI、Rustdoc 等缩写；
- Demo 时给观众留两秒观察另一个客户端；
- 不会的问题先说明边界，再给出验证方法，不要现场编造数字；
- 至少完整彩排两次：一次关注时间，一次关注窗口切换和鼠标操作。
