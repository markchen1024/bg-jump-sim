# bg-jump-sim 第二步上半（能上手跑跳）实施计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 在模拟器里放下一个能操作的角色：按 Mark 游戏里的键位跑、跳、转向，撞的是屏幕上画出来的那套碰撞面；火箭靴、降落伞、德鲁伊的形态做成按键触发的效果；能存点、回存点、看上一跳的读数。

**Architecture:** 新 crate `bgjs-move` 是移动内核：把 benilla 自己的玩家移动代码（`benilla-app/src/player/` 里的 `mover.rs`、`edge.rs` 和 `state.rs` 的常数）搬出来，删掉游泳、击退、悬浮、载具这些用不到的分支，世界查询仍走 `benilla_world::collision::WorldCollision`（avian 的单面扫掠），但碰撞体改由我们的 `CollisionSet` 生成，benilla 自己生成的碰撞体全部拿掉。`bgjs-sim` 加一个 `character` 模块：模式切换、固定步长驱动、输入、第三人称镜头、效果、练习辅助、屏幕文字。

**Tech Stack:** Rust 1.98.1（MSVC），Bevy 0.18.1，avian3d 0.6（benilla-world 已经带着），benilla-world / benilla-assets（path 依赖），serde + toml 0.8。

**Spec:** `docs/superpowers/specs/2026-12-09-bg-jump-sim-design.md`（第 6.3、6.4、6.6、6.7 节，以及第 12 节“第二步的排法”）。校准和试遍（6.5）不在这份计划里。

## Global Constraints

- benilla 原有的文件不改。搬出来的代码放在 `bgjs-move` 里，文件头写明出自 benilla 的哪个文件、哪个提交（913e527）；`FORK.md` 记一笔。
- 新 crate 名字以 `bgjs-` 开头，放 `crates/` 下；`version/edition/license` 用 `.workspace = true`，`[lints] workspace = true`。
- 内核不依赖画面：`bgjs-move` 里不出现网格、材质、相机、窗口。同样的输入序列和步长序列必须得到逐位相同的结果。
- 内核里的数照 benilla 的原值，不改：重力 `19.291_105`，起跳 `7.955_547`，最大下落 `60.148_003`，缓落 `7.0`，能站 `normal.y >= 0.642_788`，台阶 `1.0`，碰撞体半径 `1.0 / 3.0`、高 `2.027_777_7`，跑 `7.0`、倒退 `4.5`、走 `2.5`，键盘转向 `π` 弧度/秒，移动或腾空时乘 `0.75`。
- 加速效果只改跑速（倒退和走不变），多个加速同时生效时取最高的一个，不叠加（vmangos 的 `UpdateSpeed` 规则）。
- 内核用固定步长推进：模拟帧率默认 60，一帧画面最多补 8 步，多出来的时间丢掉。
- 屏幕上只要在角色模式，就一直显示“未校准”：规则来自 1.12.1，还没和现在的游戏对过。
- 角色模式的键：W/S 前后，A/D 转向（按住右键时是平移），空格跳，鼠标左键拖动转镜头，右键拖动转角色和镜头，两键同按向前跑，滚轮缩放。模拟器自己的键不占这些；新加的键是 Enter、数字 1–9、`-`、`=`、T、R，全部登记在 `crates/bgjs-sim/src/keys.rs`。
- 效果的数值是默认值，写在 `<仓库>/bgjs/effects.toml`（没有就按默认值生成），屏幕上显示当前生效的数。文件坏了就用默认值并在屏幕上说明，不能崩。
- 屏幕文字用中文，找不到中文字体时退回英文（`text::t(zh, en)`）。
- 暴雪的数据和从它导出的东西不进仓库；需要数据的测试用 `benilla_formats::wow_data_or_skip!()`，打印的数字不写进提交的文件。
- 这台机器内存紧：不带真实地图的检查用 `BGJS_DEMO=1`；带真实地图的运行只在 Mark 要求打开时做。
- 每完成一个任务就提交；提交信息末尾带 `Co-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>`。
- 每次提交前：`cargo fmt -p bgjs-move -p bgjs-sim`；`cargo clippy -q -p bgjs-collision -p bgjs-move -p bgjs-sim --all-targets -- -D warnings` 零错误；`cargo test -q -p bgjs-collision -p bgjs-move -p bgjs-sim` 全过。

## Review Focus

- 角色落在站不住的面上、半空中或墙里：应当滑下去、掉下去或自己走出来，不能卡死，也不能穿到地面以下一直掉（掉出地图后 R 能回存点，没有存点时回到放下的位置）。
- 画面卡了一下（一帧 0.5 秒）：内核最多补 8 步，角色不能瞬移穿墙，之后恢复正常速度。
- 真实地图的面数（一百多万）：生成碰撞体不能让窗口长时间无响应，生成期间屏幕上有提示，生成完之前不能放下角色。
- benilla 的碰撞体是陆续生成的：晚到的也要拿掉，角色不能站在 benilla 的碰撞体上。
- 效果文件缺项、数值离谱（负的持续时间、几千的百分比）、两个效果同一个键：有明确的处理和提示。

---

### Task 1: 移动内核搬进 `bgjs-move`

**Files:**
- Create: `crates/bgjs-move/Cargo.toml`, `crates/bgjs-move/src/lib.rs`, `crates/bgjs-move/src/consts.rs`, `crates/bgjs-move/src/body.rs`, `crates/bgjs-move/src/mover.rs`, `crates/bgjs-move/src/edge.rs`, `crates/bgjs-move/src/testkit.rs`
- 出处：`crates/benilla-app/src/player/mover.rs:1-962`、`edge.rs`、`state.rs:1-116`

**Interfaces:**
- Consumes: `benilla_world::collision::{WorldCollision, BodyHit, MoverTraceExclusions}`，`avian3d::prelude::*`。
- Produces:
  - `pub struct Body { pub pos: Vec3 /* 脚底，Bevy 坐标 */, pub vel_y: f32, pub horiz_vel: Vec3, pub launch_vz: f32, pub slow_fall: bool, pub airborne: bool, .. }`，`Default`、`Clone`、`PartialEq`。
  - `pub struct Intent { pub dir: Vec3 /* 零向量 = 不移动 */, pub speed: f32, pub jump: bool, pub nudge_speed: f32 }`
  - `pub struct Outcome { pub grounded: bool, pub jumped: bool, pub air_nudged: bool, pub gated: bool }`
  - `pub fn step(body: &mut Body, world: &WorldCollision<'_, '_>, shape: &Collider, intent: &Intent, dt: Duration) -> Outcome`
  - `pub fn body_shape() -> Collider`（胶囊，半径 1/3，总高 2.0278）
  - `consts` 里的全部常数 `pub`。
  - `#[cfg(any(test, feature = "testkit"))] pub mod testkit`：`pub fn world(tris: &[[Vec3; 3]]) -> App`（无窗口，带 avian），`pub fn run<T>(app: &mut App, f: impl FnOnce(&WorldCollision) -> T) -> T`，`pub fn flat(half: f32) -> Vec<[Vec3; 3]>`，`pub fn ledge(height: f32) -> Vec<[Vec3; 3]>`，`pub fn ramp(degrees: f32) -> Vec<[Vec3; 3]>`。

搬的时候的改动只有这些：`Player` 换成 `Body`；`player.airborne_since.is_some()` 换成 `body.airborne`（benilla 在同一帧里用同一个式子写这两个值）；水面、悬浮、击退、定身、传送后的等待这几个分支按“没有”化简掉；`move_trace`、`step_probe::watch`、`trace::line` 的调用删掉；`time` 换成 `dt`。

- [ ] **Step 1: 建 crate 和 testkit，写失败的测试** `crates/bgjs-move/src/mover.rs` 的 `tests`：
  - `a_standing_jump_rises_and_lands_by_the_book`：平地原地跳，60 帧/秒；最高点比起跳点高 `JUMP_SPEED² / (2·GRAVITY)`（1.6404）差不超过 0.01；从起跳到落地 `2·JUMP_SPEED / GRAVITY`（0.8248 秒）差不超过一步。
  - `a_running_jump_carries_its_speed`：`speed = 7.0` 向 −Z 跑着跳，落地时水平位移在 `7.0 × 0.8248` 的 ±0.15 内；`speed = 11.9` 时按比例。
  - `the_path_of_a_jump_is_fixed_at_take_off`：起跳后把 `dir` 转 90°，落点的横向偏移小于 0.01。
  - `a_jump_from_standing_may_be_nudged_once`：原地跳，空中给 `dir`，水平速度等于 `nudge_speed`（2.5），再换方向不变。
  - `slow_fall_caps_the_drop`：从 30 码高处落下，`slow_fall = true`，任何一步的下落都不超过 `7.0 × dt + 1e-4`；中途打开时下一步就降到 7.0。
  - `a_slope_under_fifty_degrees_is_walked_and_a_steeper_one_is_not`：30° 的坡走得上去（高度增加超过 1 码）；60° 的坡 2 秒后高度增加不到 0.7 码。
  - `a_ledge_of_a_yard_is_stepped_and_a_taller_one_is_not`：0.9 码的台阶走上去；1.3 码的被挡住。
  - `a_face_blocks_only_from_its_front`：一面竖墙，从正面走被挡，从背面走穿过。
  - `the_same_steps_give_the_same_bits`：同一串意图跑两遍，每一步的 `Body` 都 `==`。
- [ ] **Step 2: 跑测试看它失败** Run: `cargo test -q -p bgjs-move` Expected: 编译失败，`step` 未定义。
- [ ] **Step 3: 搬代码**，按上面的改动清单。
- [ ] **Step 4: 跑测试** Run: `cargo test -q -p bgjs-move` Expected: 9 个全过。
- [ ] **Step 5: 提交** `git add crates/bgjs-move Cargo.lock && git commit`

### Task 2: 碰撞面变成角色撞的碰撞体

**Files:**
- Create: `crates/bgjs-move/src/world.rs`
- Modify: `crates/bgjs-move/src/lib.rs`, `crates/bgjs-move/Cargo.toml`（加 `bgjs-collision`）
- Test: `crates/bgjs-move/src/world.rs`，`crates/bgjs-collision/tests/warsong.rs`（需要数据的那一个）

**Interfaces:**
- Consumes: `bgjs_collision::{CollisionSet, Face, Tri}`，Task 1 的 `step`、`testkit`。
- Produces:
  - `#[derive(Component)] pub struct SetCollider;`
  - `pub fn meshes(set: &CollisionSet) -> Vec<(Vec<Vec3>, Vec<[u32; 3]>)>`：按 `source.tile` 分桶，Bevy 坐标，保持文件里的绕向；没有面积的面丢掉。
  - `pub fn spawn_colliders(commands: &mut Commands, set: &CollisionSet) -> usize`：每桶一个 `(RigidBody::Static, Collider::trimesh, Transform::default(), SetCollider)`，返回桶数。
  - `pub fn drop_engine_colliders(mut commands: Commands, added: Query<Entity, (Added<Collider>, Without<SetCollider>)>)`：把不是我们的碰撞体的 `Collider` 拿掉。

- [ ] **Step 1: 写失败的测试**
  - `the_demo_ground_holds_a_body`：`CollisionSet::demo()` 生成碰撞体，角色从 `(0, 1, 0)` 落下，停在 `y ≈ 0`。
  - `the_demo_air_wall_and_crate_block_from_outside`：朝演示场景的空气墙走被挡；朝箱子的四个侧面走都被挡。
  - `a_face_without_area_makes_no_triangle`：退化的面不进网格。
  - `a_collider_that_is_not_the_sets_is_dropped`：放一个不带 `SetCollider` 的碰撞体，跑一帧，它的 `Collider` 没了，带标记的还在。
  - （需要数据）`a_props_hull_is_wound_the_way_its_own_normals_point`：战歌里每个摆件的碰撞面，按绕向算的法线和文件里存的法线同向；不同向的数量打印出来并断言为 0。不成立就在 `bgjs-collision/src/m2.rs` 里按文件的法线把面翻过来。
- [ ] **Step 2: 跑测试看它失败** Run: `cargo test -q -p bgjs-move world` Expected: 编译失败。
- [ ] **Step 3: 实现 `world.rs`**。
- [ ] **Step 4: 跑测试** Run: `cargo test -q -p bgjs-move`；有数据时再跑 `cargo test -q -p bgjs-collision --test warsong` Expected: 全过。
- [ ] **Step 5: 提交**

### Task 3: 按键到移动（驾驶）

**Files:**
- Create: `crates/bgjs-move/src/drive.rs`
- Modify: `crates/bgjs-move/src/lib.rs`

**Interfaces:**
- Consumes: Task 1 的 `Body`、`Intent`、`Outcome`、`step`。
- Produces:
  - `pub struct Controls { pub forward: bool, pub back: bool, pub left: bool, pub right: bool, pub steer_by_mouse: bool, pub jump: bool, pub mouse_yaw: f32 }`（`Default`、`Copy`）。`left/right` 在 `steer_by_mouse` 时是平移，否则是转向。`mouse_yaw` 是这一步鼠标让角色转过的弧度，向左为正。
  - `pub struct Speeds { pub run: f32, pub run_back: f32, pub walk: f32, pub turn_rate: f32 }`；`impl Speeds { pub fn with_run_scale(scale: f32) -> Speeds }`（只乘跑速）。
  - `pub struct Pilot { pub body: Body, pub yaw: f32 }`（`yaw` 绕 +Y，0 朝 −Z 也就是北）。
  - `pub fn turned(yaw: f32, c: &Controls, s: &Speeds, slowed: bool, dt: f32) -> f32`
  - `pub fn intent(yaw: f32, c: &Controls, s: &Speeds) -> Intent`
  - `pub fn pilot_step(pilot: &mut Pilot, c: &Controls, s: &Speeds, world: &WorldCollision<'_, '_>, shape: &Collider, dt: Duration) -> Outcome`

- [ ] **Step 1: 写失败的测试**
  - `a_keyboard_turn_is_half_a_circle_a_second_and_slower_on_the_move`：静止 1 秒转 π；`slowed` 时转 0.75π。
  - `backing_up_is_slower_and_a_speed_effect_does_not_help_it`：`with_run_scale(1.7)` 下前进 11.9、后退 4.5。
  - `a_diagonal_is_no_faster`：前进加平移，`intent.dir` 是单位向量，速度还是跑速。
  - `opposite_keys_cancel`：前后同按不动；左右同按不转。
  - `turning_in_the_air_does_not_bend_the_jump`：跑跳中用 `mouse_yaw` 转 90°，落点仍在起跳方向上（横向偏移小于 0.01），`pilot.yaw` 变了。
  - `a_hundred_replays_agree`：一段 600 步的输入（跑、跳、转、平移、缓落开关）重放 100 次，最后的 `Pilot` 全部 `==`。
- [ ] **Step 2: 跑测试看它失败** Run: `cargo test -q -p bgjs-move drive` Expected: 编译失败。
- [ ] **Step 3: 实现 `drive.rs`**（转向和方向的写法照 `benilla-app/src/player/controller.rs:634-684`，选速度照 `net.rs:226` 的 `current_speed`）。
- [ ] **Step 4: 跑测试** Run: `cargo test -q -p bgjs-move` Expected: 全过。
- [ ] **Step 5: 提交**

### Task 4: 效果（火箭靴、降落伞、形态）

**Files:**
- Create: `crates/bgjs-sim/src/character/effects.rs`, `crates/bgjs-sim/src/character/mod.rs`（先只有 `pub mod effects;`）
- Modify: `crates/bgjs-sim/src/lib.rs`, `crates/bgjs-sim/Cargo.toml`（加 `bgjs-move`）

**Interfaces:**
- Produces:
  - `pub struct Effect { pub name: String, pub key: u8 /* 1..=9 */, pub speed_percent: f32, pub slow_fall: bool, pub seconds: Option<f32> /* None = 开关 */ }`
  - `pub struct Effects { pub list: Vec<Effect>, pub manual_percent: f32, .. }`
  - `impl Effects { pub fn defaults() -> Effects; pub fn from_toml(text: &str) -> (Effects, Vec<String> /* 说明 */); pub fn to_toml(&self) -> String; pub fn press(&mut self, key: u8) -> Option<String>; pub fn tick(&mut self, dt: f32); pub fn remaining(&self, i: usize) -> Option<f32>; pub fn is_on(&self, i: usize) -> bool; pub fn run_scale(&self) -> f32; pub fn slow_fall(&self) -> bool; pub fn nudge_manual(&mut self, by: f32) }`
  - `pub fn load(path: &Path) -> (Effects, Vec<String>)`：文件没有就写一份默认的。
- 默认值：`1` 火箭靴 +70% 20 秒；`2` 降落伞披风 缓落 10 秒；`3` 旅行形态 +40% 开关；`4` 猎豹形态 +30% 开关；`5` 急奔 +70% 15 秒。`manual_percent` 范围 −90..=400，步长 5。

- [ ] **Step 1: 写失败的测试**
  - `the_fastest_running_effect_wins_and_they_do_not_add`：靴子和旅行形态同开，`run_scale() == 1.7`。
  - `a_timed_effect_runs_out_and_a_toggle_stays`：靴子 20.1 秒后没了；旅行形态还在，再按一次关掉。
  - `pressing_a_running_timed_effect_starts_its_time_again`。
  - `the_manual_percent_multiplies_on_top`：手动 +10% 加靴子，`1.7 × 1.1`。
  - `the_parachute_is_slow_fall_for_ten_seconds`。
  - `the_file_round_trips`；`a_broken_file_falls_back_and_says_so`；`a_wild_number_is_clamped_and_said`（负的秒数、5000%）；`two_effects_on_one_key_keep_the_first_and_say_so`。
- [ ] **Step 2: 跑测试看它失败** Run: `cargo test -q -p bgjs-sim effects` Expected: 编译失败。
- [ ] **Step 3: 实现**。
- [ ] **Step 4: 跑测试** Expected: 全过。
- [ ] **Step 5: 提交**

### Task 5: 练习辅助的计算（上一跳的读数、存点）

**Files:**
- Create: `crates/bgjs-sim/src/character/practice.rs`
- Modify: `crates/bgjs-sim/src/character/mod.rs`

**Interfaces:**
- Produces:
  - `pub struct JumpStats { pub rise: f32, pub drop: f32, pub across: f32, pub seconds: f32, pub take_off_speed: f32, pub from: Vec3, pub to: Vec3 }`
  - `pub struct Recorder { pub last: Option<JumpStats>, pub trail: Vec<Vec3>, pub trails: VecDeque<Vec<Vec3>> /* 最近 5 跳 */ }`；`impl Recorder { pub fn feed(&mut self, pos: Vec3, horiz_speed: f32, grounded: bool, dt: f32) }`：离地时开始记，落地时结算。
  - `pub struct SavePoint { pub pos: Vec3, pub yaw: f32 }`

- [ ] **Step 1: 写失败的测试**：`a_flight_is_measured_from_take_off_to_landing`（喂一条抛物线：升高、水平、秒数都对）；`walking_records_nothing`；`a_step_off_a_ledge_counts_as_a_flight_with_no_rise`；`only_the_last_five_trails_are_kept`。
- [ ] **Step 2: 跑测试看它失败**。
- [ ] **Step 3: 实现**。
- [ ] **Step 4: 跑测试** Expected: 全过。
- [ ] **Step 5: 提交**

### Task 6: 角色模式接进程序

**Files:**
- Modify: `crates/bgjs-sim/src/character/mod.rs`, `crates/bgjs-sim/src/app.rs`, `crates/bgjs-sim/src/camera.rs`（飞行只在飞行模式下跑）, `crates/bgjs-sim/src/keys.rs`
- Create: `crates/bgjs-sim/src/character/input.rs`, `crates/bgjs-sim/src/character/view.rs`

**Interfaces:**
- Consumes: Task 1–5 的全部；`crate::load::CollisionWorld`；`crate::pick` 的射线求交。
- Produces:
  - `#[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug)] pub enum Mode { #[default] Fly, Character }`
  - `#[derive(Resource)] pub struct Character { pub pilot: Pilot, pub effects: Effects, pub recorder: Recorder, pub save: Option<SavePoint>, pub placed_at: SavePoint, pub outcome: Outcome, pub sim_fps: f32, pub notes: Vec<String>, .. }`
  - `#[derive(Resource, Default, PartialEq, Eq, Clone, Copy)] pub enum Colliders { #[default] None, Building, Ready }`
  - `pub struct CharacterPlugin;`
  - `input.rs`：`pub fn controls(keys: &ButtonInput<KeyCode>, buttons: &ButtonInput<MouseButton>, mouse_dx: f32, sensitivity: f32) -> Controls`；`pub fn steps_owed(carry: &mut f32, frame_dt: f32, sim_fps: f32) -> u32`（最多 8，多的丢掉）。
  - `view.rs`：`pub struct Orbit { pub yaw: f32, pub pitch: f32, pub distance: f32 }`；`pub fn eye(orbit: &Orbit, head: Vec3, blocked_at: Option<f32>) -> Vec3`。
  - `keys.rs`：`pub enum CharacterAction { Toggle, Effect(u8), ManualDown, ManualUp, Save, Return }`，`pub fn character_action(key: KeyCode) -> Option<CharacterAction>`；`ALL` 里加角色模式的行。

行为：
- 碰撞集到了就在后台线程生成碰撞体（`AsyncComputeTaskPool`），期间 `Colliders::Building`；生成完才允许 Enter。
- Enter：飞行 → 角色，放在屏幕中心那条视线打到的碰撞面上（脚底抬高 0.1 码），打不到就放在镜头位置；朝向取镜头的朝向。角色 → 飞行：镜头留在原地。
- 每帧：`steps_owed` 步，每步 `effects.tick`、`pilot_step`、`recorder.feed`。跳跃键在这一帧的第一步生效。
- 替身：和碰撞体同大的半透明胶囊，加一个指朝向的小块；轨迹用 gizmos 画。
- 镜头：围着头顶下方 0.3 码处转；滚轮 2–30 码，默认 10；从头到镜头位置扫一条线，被我们的碰撞体挡住就拉近。

- [ ] **Step 1: 写失败的测试**（`input.rs`、`view.rs`、`keys.rs` 里的纯函数）
  - `a_and_d_turn_until_the_right_button_is_held`；`both_buttons_run_forward`；`space_is_a_jump_only_on_the_press`。
  - `a_long_frame_owes_at_most_eight_steps_and_forgets_the_rest`：`frame_dt = 0.5` 得 8，下一帧 `1/60` 得 1。
  - `the_eye_sits_behind_and_above_and_comes_in_when_blocked`。
  - `character_keys_stay_off_the_moving_keys`：`character_action` 对 W、A、S、D、空格返回 `None`；`ALL` 里没有重复的键。
- [ ] **Step 2: 跑测试看它失败**。
- [ ] **Step 3: 实现纯函数，再接系统**。
- [ ] **Step 4: 跑测试** Run: `cargo test -q -p bgjs-sim` Expected: 全过。
- [ ] **Step 5: 无数据实跑** Run: `BGJS_DEMO=1 BGJS_CHECK=12 BGJS_KEYS=Enter,Space cargo run -q -p bgjs-sim` Expected: 最后一行 `BGJS_CHECK ok`。
- [ ] **Step 6: 提交**

### Task 7: 屏幕文字、按键表、演示场地

**Files:**
- Modify: `crates/bgjs-sim/src/hud.rs`, `crates/bgjs-sim/src/keys.rs`, `crates/bgjs-collision/src/set.rs`（演示场景加练习用的台子）, `FORK.md`

**Interfaces:**
- Consumes: `Character`、`Mode`、`Colliders`、`Effects`、`JumpStats`。
- Produces: `hud.rs` 里 `pub fn character_lines(m: &CharacterModel) -> Vec<String>`，`CharacterModel` 是只读的借用结构。

屏幕上（角色模式）：第一行“角色模式 · 未校准：规则来自 1.12.1，还没和现在的游戏对过”；速度（当前跑速、倍率的来由）；生效的效果和剩余秒数；状态（地面 / 腾空 / 缓落）；位置（魔兽坐标）；上一跳（升高、水平、滞空、起跳速度）；存点有没有。飞行模式下多一行“Enter：在准星处放下角色”，碰撞体没生成完时写“正在准备角色用的碰撞体…”。

演示场景加：0.9、1.5、1.9 码高的三个箱子排成一排，一座 20 码高的台子，一道 6 码宽的沟。

- [ ] **Step 1: 写失败的测试**：`the_character_panel_says_uncalibrated_first`；`an_effect_shows_its_number_and_its_time_left`；`the_last_jump_is_read_out`；`fly_mode_says_how_to_drop_a_character_and_waits_for_the_colliders`；演示场景新加的面数进了统计、旧的断言照常。
- [ ] **Step 2: 跑测试看它失败**。
- [ ] **Step 3: 实现**。
- [ ] **Step 4: 跑测试** Expected: 全过。
- [ ] **Step 5: 无数据实跑并截图** Run: `BGJS_DEMO=1 BGJS_KEYS=Enter,Digit1,Space BGJS_SHOT=<scratch>/play-demo.png cargo run -q -p bgjs-sim`，读截图：替身、文字、轨迹都在。
- [ ] **Step 6: 提交**

### Task 8: 实跑检查

- [ ] `BGJS_DEMO=1` 下脚本操作：跑上 30° 的坡；被 60° 的坡挡住；跳上 1.5 码的箱子；跳不上 1.9 码的；从 20 码的台子上跳下并中途开降落伞；T 存点、R 回来。每一项看日志里的位置或截图。
- [ ] 重跑整套测试和 clippy。
- [ ] 更新 `FORK.md` 的按键表和环境变量表。
- [ ] 提交。

## 等 Mark 打开真实地图时再做

- [ ] 战歌里生成碰撞体要多久、占多少内存；生成期间窗口不卡死。
- [ ] 在部落和联盟基地里各放一次角色：站得住地面和建筑的地板，被墙和空气墙挡住，不会站在看不见的东西上。
- [ ] 镜头贴墙时碰撞面闪不闪（第一步留下的那一项）。
- [ ] Mark 试几个他会的跳点，记下哪些对得上、哪些对不上。这是校准（设计 6.5）的起点。
