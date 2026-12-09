# bg-jump-sim 第一步（看）实施计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 在 benilla 的世界查看器上，把战歌峡谷里真正挡人的面按真客户端的规则取出来、分成四类、画成可开关的叠加层，并能点面查看、量距离、存标记点。

**Architecture:** 两个新 crate，benilla 原有的 crate 一行不改。`bgjs-collision` 不画任何东西：用 benilla 的读取器读原始文件，按 benilla-re 记录的规则产出一份 `CollisionSet`（魔兽世界坐标）。`bgjs-sim` 是程序本体 `bgjs`：照 `benilla_world::worldview::run` 的写法自己组装查看器（那个函数不留扩展口，它用到的东西都是公开的），再加上载入、叠加层、点选、标记点、屏幕文字几个插件。

**Tech Stack:** Rust 1.98.1（MSVC），Bevy 0.18.1（workspace 的 features），benilla-formats / benilla-assets / benilla-world / benilla-wmo（path 依赖），anyhow，serde + toml 0.8。

**Spec:** `docs/superpowers/specs/2026-12-09-bg-jump-sim-design.md`（这份计划做它的第 6.2、6.3 节和第 7 节的“第一步：看”）

## Global Constraints

- benilla 原有的文件不改。实在要改，在 `FORK.md` 的表里加一行。
- 新 crate 的名字以 `bgjs-` 开头，放 `crates/` 下（`members = ["crates/*"]` 会自动收进来）；`version/edition/license` 用 `.workspace = true`，`[lints] workspace = true`。
- 运行时不联网。数据只读：只通过 `benilla_formats::Chain` 读 `WOW_DATA` 指的文件夹，不往那里写任何东西。
- 暴雪的数据和从它导出的东西不进仓库。需要数据的测试打印的统计数字不写进提交的文件。
- 需要数据的测试用 `benilla_formats::wow_data_or_skip!()`：没有数据时跳过，不是失败。
- 面的坐标一律是魔兽世界坐标（码，+X 北、+Y 西、+Z 上）。进 Bevy 时才过 `benilla_assets::coords::wow_to_bevy`。
- 摆放的变换一律用 benilla 自己的函数（`placement_rotation`、`wmo_doodad_local`），这样叠加层和画面一定对齐。
- 规则里的数：能站是 `normal.z > 0.642_787_6`（严格大于）；墙高 `32000.0`；建筑面的排除位 `0x04`；无材质 `0xFF`；查找树节点 16 字节，`flags & 0x4` 是叶。
- 叠加层的颜色按 benilla 的“gamma lane”写：`Color::linear_rgb` 里直接放 sRGB 的 0..1 值（世界相机最后统一解码），顶点色同理。材质用 `unlit: true`。
- 模拟器自己的功能键只用 F1–F12、`[`、`]`、PageUp、PageDown、M、B，集中在 `crates/bgjs-sim/src/keys.rs` 一处。
- 屏幕文字用中文；找不到中文字体时退回英文（`text::t(zh, en)`）。
- 每完成一个任务就提交；提交信息末尾带 `Co-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>`。
- 命令都在仓库根目录跑。工具链和输出目录由 `rust-toolchain.toml` 和 `.cargo/config.toml` 决定，不另设环境变量。
- 本机现在没有 1.12.1 的数据。所以每个任务都必须能靠合成数据和 `BGJS_DEMO=1` 的演示场景验证；需要真数据的检查单独列在最后的“等数据”一节。

## Review Focus

1. **没有数据文件夹**：程序照常启动，屏幕上说明缺什么、怎么指定，不 panic。（任务 5 的 `no_data_is_a_state_not_a_panic`，任务 9 的 `no_data_text_says_how_to_fix`）
2. **模型文件缺失或读不出**（建筑的分组文件不在、摆件解析报错）：记进 `LoadStats`，其余照常载入，屏幕上显示个数，不悄悄跳过。（任务 4 的 `missing_models_are_counted_not_fatal`）
3. **查找树数据损坏**（子节点越界、成环、叶的面区间越界）：不死循环、不越界读，计入 `malformed`。（任务 3 的 `bsp_survives_cycles_and_bad_refs`）
4. **地图太大**（东部王国有几百块）：`Scope::WholeMap` 拒绝并说明，`Scope::Auto` 退回到镜头周围；不把机器拖死。（任务 4 的 `whole_map_refuses_big_maps`）
5. **标记点文件被手改坏或版本不对**：不覆盖原文件，屏幕上报错，内存里的标记保留。（任务 8 的 `bad_file_keeps_what_is_in_memory`）

---

### Task 1: 两个 crate 的骨架，`bgjs` 像查看器一样启动

**Files:**
- Create: `crates/bgjs-collision/Cargo.toml`, `crates/bgjs-collision/src/lib.rs`
- Create: `crates/bgjs-sim/Cargo.toml`, `crates/bgjs-sim/build.rs`, `crates/bgjs-sim/src/main.rs`, `crates/bgjs-sim/src/lib.rs`, `crates/bgjs-sim/src/app.rs`, `crates/bgjs-sim/src/camera.rs`
- Modify: `FORK.md`（“Running” 一节改成跑 `bgjs`）

**Interfaces:**
- Produces: `bgjs_sim::run(build: benilla_world::build_id::BuildId) -> benilla_world::AppExit`
- Produces: `camera::parse_at(s: &str) -> Option<[f32; 3]>`（`"x,y"` 时 z 取 100.0），`camera::default_start(map: u32, demo: bool) -> [f32; 3]`（489 → `[1227.0, 1457.0, 330.0]`；demo → `[0.0, 0.0, 0.0]`；其他 → `[SPAWN_XY.0, SPAWN_XY.1, 100.0]`）
- Produces: 环境变量 `BGJS_AT=x,y[,z]`（起始位置），`BGJS_CHECK=<秒>`（跑若干秒后正常退出并打印 `BGJS_CHECK ok`），`BGJS_SHOT=<png>` 加 `BGJS_SHOT_AT=<秒，默认 8>`（截一帧后退出），`BGJS_DEMO=1`（任务 5 用）

- [ ] **Step 1: 写两个 `Cargo.toml` 和 `build.rs`**

`bgjs-collision` 依赖：`anyhow.workspace = true`、`bevy.workspace = true`（只用数学和 `Transform`）、`benilla-formats`（`default-features = false`）、`benilla-assets`（`default-features = false`）、`benilla-wmo`，都是 path 依赖。
`bgjs-sim` 依赖：`bevy.workspace = true`、`anyhow.workspace = true`、`benilla-world`、`benilla-assets`（`default-features = false`）、`benilla-formats`（`default-features = false`）、`bgjs-collision`、`serde = { version = "1", features = ["derive"] }`、`toml = "0.8"`；`[build-dependencies] benilla-buildstamp`；`[[bin]] name = "bgjs"`，`test = false`。`build.rs` 只有 `benilla_buildstamp::emit();`。

- [ ] **Step 2: 写失败的测试** `crates/bgjs-sim/src/camera.rs`

```rust
#[test]
fn parse_at_reads_two_or_three_numbers() {
    assert_eq!(parse_at("1227, 1457"), Some([1227.0, 1457.0, 100.0]));
    assert_eq!(parse_at("1,2,3"), Some([1.0, 2.0, 3.0]));
    assert_eq!(parse_at("nonsense"), None);
    assert_eq!(parse_at("1,2,3,4"), None);
}
#[test]
fn warsong_opens_at_midfield() {
    assert_eq!(default_start(489, false), [1227.0, 1457.0, 330.0]);
    assert_eq!(default_start(489, true), [0.0, 0.0, 0.0]);
}
```

- [ ] **Step 3: 跑** `cargo test -p bgjs-sim --lib camera`，预期编译失败（函数不存在）。

- [ ] **Step 4: 写 `app.rs`、`camera.rs`、`lib.rs`、`main.rs`**

`main.rs` 和 `crates/benilla-worldview/src/main.rs` 一样填 `BuildId`，调 `bgjs_sim::run`。
`app::run` 的组装顺序照 `crates/benilla-world/src/worldview.rs:51-137`：`set_project_folder` → `App::new` → `register_mpq_source`（有数据时）→ `boot::tuned_default_plugins(Window { title: "bgjs", 1600x900, .. })` → `ThreadQosPlugin`、`BgWinPlugin`、`MacQuitPlugin` → `WorldPlugins` → `insert_resource(WorldLive(true))` → 我们的插件 → `register_asset_loaders` → `app.run()`。
`camera.rs`：`ViewCam { yaw, pitch, speed }`，`spawn_view_camera`（组件照 worldview.rs:263-287，位置是起点的 Bevy 坐标加 `(0, 60, 60)` 再 `looking_at` 起点），`fly`（行为照 worldview.rs:291-354：WASD、空格和 C 升降、按住左键或右键转镜头、Ctrl 加速、滚轮调速），挂在 `Startup.after(AssetSet::Open)` 和 `Update.in_set(WorldStage::Input)`。
`BGJS_CHECK`、`BGJS_SHOT` 照 worldview.rs 的 `end_check`、`shoot_and_exit` 写。

- [ ] **Step 5: 跑** `cargo test -p bgjs-sim --lib camera`，预期 2 个通过。

- [ ] **Step 6: 跑** `BGJS_CHECK=5 cargo run -q -p bgjs-sim`（PowerShell：`$env:BGJS_CHECK="5"; cargo run -q -p bgjs-sim`），预期输出里有 `BGJS_CHECK ok`，退出码 0。

- [ ] **Step 7: 提交** `bgjs: the viewer of our own, built from benilla's public pieces`

---

### Task 2: 面的类型、地形的三角面、不可通行地块的墙

**Files:**
- Create: `crates/bgjs-collision/src/face.rs`, `crates/bgjs-collision/src/terrain.rs`
- Modify: `crates/bgjs-collision/src/lib.rs`

**Interfaces:**
- Produces（`face.rs`）：

```rust
pub type Tri = [[f32; 3]; 3];
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum FaceClass { Ground = 0, Visible = 1, Invisible = 2, Fence = 3 }
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Confidence { Verified, Inferred }
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SourceKind { Terrain, Fence, WmoGroup, WmoDoodad, MapDoodad }
#[derive(Clone, PartialEq, Debug)]
pub struct Source {
    pub kind: SourceKind,
    pub model: String,      // 模型路径；地形和墙是 ""
    pub unique_id: u32,     // 摆放的 uniqueId（建筑里的摆件用建筑的）；地形和墙是 0
    pub tile: (u32, u32),   // 放它的那块 ADT
    pub part: u32,          // 地形/墙：index_y*16+index_x；WmoGroup：分组号；WmoDoodad：MODD 序号；MapDoodad：0
}
#[derive(Clone, PartialEq, Debug)]
pub struct Face { pub v: Tri, pub class: FaceClass, pub confidence: Confidence, pub source: u32, pub index: u32 }
pub const WALKABLE_COS: f32 = 0.642_787_6;
pub fn normal(v: &Tri) -> [f32; 3];          // (v1-v0)×(v2-v0) 归一；退化的面返回 [0,0,0]
pub fn walkable(normal_z: f32, cos_limit: f32) -> bool;   // 严格大于
pub fn slope_degrees(normal_z: f32) -> f32;  // acos(clamp(normal_z))，0 是平地，90 是竖墙，大于 90 是朝下的面
```

- Produces（`terrain.rs`）：

```rust
pub const FENCE_HEIGHT: f32 = 32000.0;
/// 一个地块 145 个顶点（17 一行交错：外圈 r*17+c，内圈 r*17+9+c）和洞的掩码 → (cell*4+k, 三角面)。
pub fn chunk_triangles(positions: &[[f32; 3]], holes: u16) -> Vec<(u32, Tri)>;
/// 地块四边的墙，8 个三角面，顺序 y-min、y-max、x-min、x-max，每边两个。
pub fn fence_triangles(positions: &[[f32; 3]]) -> Vec<Tri>;
```

规则（benilla-re `systems/terrain/collide.md`）：一格的四个面按 `(V+17, C, V)`、`(C, V+1, V)`、`(C, V+17, V+18)`、`(C, V+18, V+1)`，其中 `V = r*17+c`，`C = V+9`；洞的第 `(r>>1)*4 + (c>>1)` 位为 1 时这一格不出面。墙从地块最低的 z 往上 `FENCE_HEIGHT`，每边是 `(p, p+e, p+e+u)` 和 `(p, p+e+u, p+u)`，`u = (0,0,FENCE_HEIGHT)`：

| 边 | p | e |
|---|---|---|
| y-min | (minX, minY, minZ) | (+W, 0, 0) |
| y-max | (maxX, maxY, minZ) | (−W, 0, 0) |
| x-min | (minX, maxY, minZ) | (0, −D, 0) |
| x-max | (maxX, minY, minZ) | (0, +D, 0) |

`positions` 不足 145 个时两个函数都返回空。

- [ ] **Step 1: 写失败的测试**（`terrain.rs` 和 `face.rs` 的 `#[cfg(test)]`）

辅助函数 `flat_chunk(z: f32) -> Vec<[f32; 3]>`：西北角在 (100, 200)，格距 `33.333_332 / 8.0`，行往 −X、列往 −Y。

```rust
#[test] fn a_whole_chunk_is_256_faces_all_facing_up() {
    let t = chunk_triangles(&flat_chunk(5.0), 0);
    assert_eq!(t.len(), 256);
    assert!(t.iter().all(|(_, tri)| normal(tri)[2] > 0.999));
}
#[test] fn the_first_cell_follows_the_reference_winding() {
    let p = flat_chunk(0.0);
    let t = chunk_triangles(&p, 0);
    assert_eq!(t[0], (0, [p[17], p[9], p[0]]));
    assert_eq!(t[1], (1, [p[9], p[1], p[0]]));
    assert_eq!(t[2], (2, [p[9], p[17], p[18]]));
    assert_eq!(t[3], (3, [p[9], p[18], p[1]]));
}
#[test] fn a_hole_bit_drops_its_two_by_two_cells() {
    let t = chunk_triangles(&flat_chunk(0.0), 0b1);            // 位 0：行 0-1，列 0-1
    assert_eq!(t.len(), 256 - 16);
    assert!(t.iter().all(|(i, _)| { let cell = i / 4; !(cell / 8 < 2 && cell % 8 < 2) }));
    let t = chunk_triangles(&flat_chunk(0.0), 1 << 15);        // 位 15：行 6-7，列 6-7
    assert!(t.iter().all(|(i, _)| { let cell = i / 4; !(cell / 8 >= 6 && cell % 8 >= 6) }));
}
#[test] fn short_input_gives_nothing() { assert!(chunk_triangles(&[[0.0; 3]; 10], 0).is_empty()); }
#[test] fn the_fence_is_four_walls_facing_out_from_the_lowest_point() {
    let mut p = flat_chunk(7.0); p[40][2] = 3.0;               // 最低点 3.0
    let f = fence_triangles(&p);
    assert_eq!(f.len(), 8);
    let want = [[0.0,-1.0,0.0],[0.0,1.0,0.0],[-1.0,0.0,0.0],[1.0,0.0,0.0]];
    for (side, n) in want.iter().enumerate() {
        for k in 0..2 { let got = normal(&f[side*2+k]); for a in 0..3 { assert!((got[a]-n[a]).abs() < 1e-4); } }
    }
    let (lo, hi) = f.iter().flatten().fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(v[2]), hi.max(v[2])));
    assert_eq!(lo, 3.0); assert_eq!(hi, 3.0 + 32000.0);
}
#[test] fn walkable_is_strict_at_fifty_degrees() {
    assert!(!walkable(WALKABLE_COS, WALKABLE_COS));
    assert!(walkable(WALKABLE_COS + 1e-6, WALKABLE_COS));
    assert!((slope_degrees(1.0)).abs() < 1e-3 && (slope_degrees(0.0) - 90.0).abs() < 1e-3);
}
```

- [ ] **Step 2: 跑** `cargo test -p bgjs-collision`，预期编译失败。
- [ ] **Step 3: 实现**上面的函数。
- [ ] **Step 4: 跑** `cargo test -p bgjs-collision`，预期 6 个通过。
- [ ] **Step 5: 提交** `bgjs-collision: terrain faces and the impassable fence, as the client gathers them`

---

### Task 3: 建筑：查找树够得着的面，选面和分类

**Files:**
- Create: `crates/bgjs-collision/src/bsp.rs`, `crates/bgjs-collision/src/wmo.rs`
- Modify: `crates/bgjs-collision/src/lib.rs`

**Interfaces:**
- Produces（`bsp.rs`）：

```rust
/// 按磁盘上的（倒序）标记在分组文件的 MOGP 里找子块，如 b"NBOM"、b"RBOM"。MOGP 头长 0x44。
pub fn mogp_subchunk<'a>(group_bytes: &'a [u8], magic_on_disk: &[u8; 4]) -> Option<&'a [u8]>;
pub struct BspReach { pub faces: std::collections::BTreeSet<u16>, pub malformed: usize }
/// 从节点 0 往下走能到的 MOBR 面号。节点：u16 flags, i16 neg, i16 pos, u16 n_faces, u32 face_start, f32 dist。
pub fn bsp_reachable(mobn: &[u8], mobr: &[u8]) -> BspReach;
```

- Produces（`wmo.rs`）：

```rust
pub const MOPY_DETAIL: u8 = 0x04;
pub const NO_MATERIAL: u8 = 0xFF;
pub struct Picked { pub index: u32, pub invisible: bool }
pub struct FaceSelection { pub picked: Vec<Picked>, pub detail_skipped: u32, pub unreachable: u32 }
/// mopy 每个三角面一项 (flags, material_id)。留下：查找树够得着、且不带 MOPY_DETAIL 的面。
/// unreachable 数的是“不带 DETAIL 但树够不着”的面：benilla 会撞它们，真客户端不会。
pub fn select_faces(mopy: &[(u8, u8)], reach: &std::collections::BTreeSet<u16>) -> FaceSelection;
pub struct GroupFaces { pub faces: Vec<(u32, Tri, bool)>, pub detail_skipped: u32, pub unreachable: u32, pub malformed_bsp: usize }
/// 一个分组文件 → 建筑自己坐标系里的碰撞面 (面号, 三角面, invisible)。用 benilla_wmo::parse_wmo 读顶点和 MOPY。
pub fn group_faces(group_bytes: &[u8]) -> anyhow::Result<GroupFaces>;
```

- [ ] **Step 1: 写失败的测试**

辅助函数 `node(flags: u16, neg: i16, pos: i16, n: u16, start: u32) -> [u8; 16]` 和 `refs(&[u16]) -> Vec<u8>`。

```rust
#[test] fn a_split_reaches_both_leaves_and_nothing_else() {
    // 0: 分支 → 1, 2；1: 叶 [0,1]；2: 叶 [2]；3: 没人指向的叶 [3]
    let mobn = [node(0,1,2,0,0), node(4,-1,-1,2,0), node(4,-1,-1,1,2), node(4,-1,-1,1,3)].concat();
    let r = bsp_reachable(&mobn, &refs(&[0,1,2,3]));
    assert_eq!(r.faces.into_iter().collect::<Vec<_>>(), vec![0,1,2]);
    assert_eq!(r.malformed, 0);
}
#[test] fn bsp_survives_cycles_and_bad_refs() {
    let cyc = [node(0,1,0,0,0), node(0,0,1,0,0)].concat();          // 互相指
    assert!(bsp_reachable(&cyc, &[]).faces.is_empty());
    let bad = [node(0,7,-1,0,0)].concat();                           // 子节点越界
    assert_eq!(bsp_reachable(&bad, &[]).malformed, 1);
    let span = [node(4,-1,-1,5,0)].concat();                         // 叶的区间越界
    assert_eq!(bsp_reachable(&span, &refs(&[0,1])).malformed, 1);
    assert!(bsp_reachable(&[], &[]).faces.is_empty());
    assert!(bsp_reachable(&[0u8; 7], &[]).faces.is_empty());         // 不够一个节点
}
#[test] fn subchunks_are_found_past_the_mogp_header() {
    // 文件：MVER(4 字节) + MOGP(0x44 头 + YPOM(2 字节) + NBOM(16 字节))
    let bytes = fake_group(&[(b"YPOM", &[0u8, 1]), (b"NBOM", &[9u8; 16])]);
    assert_eq!(mogp_subchunk(&bytes, b"NBOM"), Some(&[9u8; 16][..]));
    assert_eq!(mogp_subchunk(&bytes, b"RBOM"), None);
    assert_eq!(mogp_subchunk(&bytes[..10], b"NBOM"), None);          // 截断的文件
}
#[test] fn detail_and_unreachable_faces_are_left_out_and_counted() {
    let reach = [0u16, 1, 2].into_iter().collect();
    let mopy = [(0x00, 3), (0x04, 3), (0x08, 0xFF), (0x00, 3)];      // 面 1 是 DETAIL；面 3 树够不着
    let s = select_faces(&mopy, &reach);
    assert_eq!(s.picked.iter().map(|p| (p.index, p.invisible)).collect::<Vec<_>>(), vec![(0, false), (2, true)]);
    assert_eq!((s.detail_skipped, s.unreachable), (1, 1));
}
```

- [ ] **Step 2: 跑** `cargo test -p bgjs-collision`，预期编译失败。
- [ ] **Step 3: 实现。** `bsp_reachable` 用显式的栈和 `seen` 表；`group_faces` = `parse_wmo` 取 `vertex_positions`、`vertex_indices`、`material_info`，`mogp_subchunk` 取两块，`bsp_reachable` → `select_faces` → 取顶点（顶点号越界的面跳过并计入 `malformed_bsp`）。文件里没有查找树的分组得到空集。
- [ ] **Step 4: 跑** `cargo test -p bgjs-collision`，预期全部通过。
- [ ] **Step 5: 提交** `bgjs-collision: WMO faces the client's BSP reaches, detail left out, no-material ones marked invisible`

---

### Task 4: 摆件的碰撞网格，整张地图的装配，演示场景

**Files:**
- Create: `crates/bgjs-collision/src/m2.rs`, `crates/bgjs-collision/src/set.rs`, `crates/bgjs-collision/src/map.rs`, `crates/bgjs-collision/tests/warsong.rs`
- Modify: `crates/bgjs-collision/src/lib.rs`

**Interfaces:**
- Consumes: 任务 2、3 的全部；`benilla_formats::{Chain, MapTiles, load_tile_mesh, TileMesh, parse_wmo_root, parse_m2_collision_hull, parse_m2_render_submeshes, load_map_catalog}`；`benilla_assets::coords::{wow_to_bevy, bevy_to_wow, placement_rotation, wmo_doodad_local}`
- Produces（`m2.rs`）：

```rust
/// 摆放里写的 .mdx/.mdl 名字 → 存档里的 .m2 名字（小写）。
pub fn m2_path(raw: &str) -> String;
pub struct Hull { pub tris: Vec<Tri>, pub drawn: Drawn }   // Drawn::{Yes, No, Unread(String)}（终审后由 has_render_geometry: bool 改成三态）
/// 模型自己坐标系里的碰撞网格；没有网格时 Ok(None)。
pub fn m2_hull(bytes: &[u8]) -> anyhow::Result<Option<Hull>>;
```

- Produces（`set.rs`、`map.rs`）：

```rust
#[derive(Clone, Default, Debug)]
pub struct LoadStats {
    pub tiles: u32, pub chunks: u32, pub impassable_chunks: u32,
    pub wmo_instances: u32, pub wmo_groups: u32, pub map_doodads: u32, pub wmo_doodads: u32,
    pub faces_by_class: [u32; 4],
    pub wmo_detail_skipped: u32, pub wmo_unreachable: u32, pub malformed_bsp: u32,
    pub missing: Vec<String>,   // 存档里没有的文件
    pub failed: Vec<String>,    // 读得到但解析失败："路径: 原因"
}
pub struct CollisionSet { pub map_dir: String, pub faces: Vec<Face>, pub sources: Vec<Source>, pub stats: LoadStats }
pub const WHOLE_MAP_TILE_LIMIT: usize = 64;
#[derive(Clone, Copy, Debug)]
pub enum Scope { WholeMap, Around { wow_xy: [f32; 2], radius_tiles: u32 }, Auto { wow_xy: [f32; 2], radius_tiles: u32 } }
pub fn map_dir(chain: &mut Chain, map_id: u32) -> anyhow::Result<String>;
/// 自己坐标系里的点 → 魔兽世界坐标：bevy_to_wow(world.transform_point(wow_to_bevy(p)))。
pub fn place(local: [f32; 3], world: &bevy::prelude::Transform) -> [f32; 3];
impl CollisionSet {
    pub fn load(chain: &mut Chain, map_dir: &str, scope: Scope) -> anyhow::Result<CollisionSet>;
    /// 不用数据的小场景，原点附近：一块平地、30° 和 60° 两个坡、一堵看得见的墙、一堵空气墙、一圈地块墙、一个“推断”的箱子。
    pub fn demo() -> CollisionSet;
    pub(crate) fn push(&mut self, source: Source, class: FaceClass, confidence: Confidence, tris: impl IntoIterator<Item = (u32, Tri)>);
}
```

装配规则：
- 块的范围：`MapTiles::load` 后 `existing_in_radius(x, y, 64)` 得到全部存在的块。`WholeMap` 超过 `WHOLE_MAP_TILE_LIMIT` 块时返回错误，错误信息里有块数；`Auto` 超过时改用 `Around`。
- 每块：`load_tile_mesh`。每个地块 → `chunk_triangles`（`Ground`，`Verified`）；`impassable` 的地块再加 `fence_triangles`（`Fence`，`Verified`）。
- 建筑和地图上的摆件按 `unique_id` 去重（同一个摆放会出现在相邻几块里）。
- 建筑：世界变换是 `Transform { translation: wow_to_bevy(position), rotation: placement_rotation(rotation), scale: ONE }`。根文件用 `parse_wmo_root`；分组文件是 `<根去掉 .wmo>_<三位数>.wmo`（小写）；每个分组 `group_faces` → `place` → `Visible` 或 `Invisible`，`Verified`。
- 建筑里的摆件：取第 0 组，`doodad_set != 0` 时再加那一组；`model` 为空的跳过；变换是 `wmo_world.mul_transform(wmo_doodad_local(position, orientation, scale))`。
- 地图上的摆件：`Transform { translation: wow_to_bevy(position), rotation: placement_rotation(rotation), scale: splat(scale) }`。
- 摆件的面：`m2_hull` 的三角面 → `place`；`drawn` 是 `Drawn::No`（没有任何绘制部分）才是 `Invisible`，`Yes` 和 `Unread`（绘制部分读不出，记进 `LoadStats.drawn_unread`）是 `Visible`；一律 `Inferred`。同一个模型只解析一次（按路径缓存）。
- 文件不在：路径进 `stats.missing`；解析失败：进 `stats.failed`；都继续往下做。

- [ ] **Step 1: 写失败的测试**（`m2.rs`、`map.rs`、`set.rs` 里）

```rust
#[test] fn mdx_names_become_m2() {
    assert_eq!(m2_path("World\\Azeroth\\Elwynn\\Tree01.MDX"), "world\\azeroth\\elwynn\\tree01.m2");
    assert_eq!(m2_path("a\\b.mdl"), "a\\b.m2");
    assert_eq!(m2_path("a\\b.m2"), "a\\b.m2");
}
#[test] fn place_is_identity_then_translation_and_keeps_winding() {
    use bevy::prelude::*; use benilla_assets::coords::wow_to_bevy;
    assert_eq!(place([1.0, 2.0, 3.0], &Transform::IDENTITY), [1.0, 2.0, 3.0]);
    let t = Transform::from_translation(wow_to_bevy([10.0, 20.0, 30.0]));
    let p = place([1.0, 2.0, 3.0], &t);
    for (a, want) in [11.0, 22.0, 33.0].iter().enumerate() { assert!((p[a] - want).abs() < 1e-4); }
    let up: Tri = [[0.0,0.0,0.0],[1.0,0.0,0.0],[0.0,1.0,0.0]];
    let moved = up.map(|v| place(v, &t));
    assert!(normal(&moved)[2] > 0.999);
}
#[test] fn the_demo_scene_has_every_class_and_both_confidences() {
    let d = CollisionSet::demo();
    for c in 0..4 { assert!(d.stats.faces_by_class[c] > 0, "class {c}"); }
    assert_eq!(d.stats.faces_by_class.iter().sum::<u32>() as usize, d.faces.len());
    assert!(d.faces.iter().any(|f| f.confidence == Confidence::Inferred));
    assert!(d.faces.iter().all(|f| (f.source as usize) < d.sources.len()));
    let cos30 = 30f32.to_radians().cos(); let cos60 = 60f32.to_radians().cos();
    assert!(d.faces.iter().any(|f| (normal(&f.v)[2] - cos30).abs() < 1e-3));   // 能站的坡
    assert!(d.faces.iter().any(|f| (normal(&f.v)[2] - cos60).abs() < 1e-3));   // 站不住的坡
}
#[test] fn whole_map_refuses_big_maps() {
    // 纯函数：pub(crate) fn resolve_scope(n_tiles: usize, scope: Scope) -> anyhow::Result<Scope>
    assert!(resolve_scope(65, Scope::WholeMap).unwrap_err().to_string().contains("65"));
    assert!(matches!(resolve_scope(65, Scope::Auto { wow_xy: [0.0, 0.0], radius_tiles: 1 }).unwrap(), Scope::Around { .. }));
    assert!(matches!(resolve_scope(9, Scope::Auto { wow_xy: [0.0, 0.0], radius_tiles: 1 }).unwrap(), Scope::WholeMap));
}
#[test] fn missing_models_are_counted_not_fatal() {
    // 纯函数：pub(crate) fn note_outcome(stats: &mut LoadStats, path: &str, outcome: Result<bool /*found*/, String>)
    let mut s = LoadStats::default();
    note_outcome(&mut s, "a.m2", Ok(false)); note_outcome(&mut s, "b.m2", Err("bad".into())); note_outcome(&mut s, "c.m2", Ok(true));
    assert_eq!(s.missing, vec!["a.m2"]); assert_eq!(s.failed, vec!["b.m2: bad"]);
}
```

`tests/warsong.rs`（需要数据，没有就跳过）：

```rust
#[test] fn warsong_gulch_loads() {
    let data = benilla_formats::wow_data_or_skip!();
    let mut chain = benilla_formats::open_chain(&data).unwrap();
    let dir = bgjs_collision::map_dir(&mut chain, 489).unwrap();
    let set = bgjs_collision::CollisionSet::load(&mut chain, &dir, bgjs_collision::Scope::WholeMap).unwrap();
    assert!(set.stats.tiles >= 1 && set.stats.wmo_instances >= 2);           // 至少两边的基地
    assert!(set.stats.faces_by_class[0] > 0 && set.stats.faces_by_class[1] > 0);
    assert!(set.faces.iter().all(|f| f.v.iter().flatten().all(|c| c.is_finite())));
    assert!(set.stats.failed.is_empty(), "{:?}", set.stats.failed);
    eprintln!("{:#?}", set.stats);                                           // 只看，不提交
}
#[test] fn our_terrain_faces_are_the_ones_benilla_draws() {
    // 取战歌的第一块：每个地块，chunk_triangles 的面（顶点三元组排序后）和 ChunkMesh.indices 的面是同一个集合。
}
```

- [ ] **Step 2: 跑** `cargo test -p bgjs-collision`，预期编译失败。
- [ ] **Step 3: 实现。**
- [ ] **Step 4: 跑** `cargo test -p bgjs-collision`，预期全部通过，`tests/warsong.rs` 的两个打印“skipped”。
- [ ] **Step 5: 提交** `bgjs-collision: a whole map's collision set, and a demo scene that needs no data`

---

### Task 5: 把碰撞数据载进程序

**Files:**
- Create: `crates/bgjs-sim/src/load.rs`
- Modify: `crates/bgjs-sim/src/app.rs`, `crates/bgjs-sim/src/lib.rs`

**Interfaces:**
- Consumes: `bgjs_collision::{CollisionSet, Scope, map_dir}`；`benilla_world::world_map::CurrentMap`；`camera::default_start`、`BGJS_AT`
- Produces:

```rust
#[derive(Resource, Clone)] pub struct CollisionWorld(pub std::sync::Arc<CollisionSet>);
#[derive(Resource, Clone, PartialEq, Debug)]
pub enum LoadState { Waiting, NoData, Loading, Ready, Failed(String) }
pub struct LoadPlugin;
/// 纯函数：决定启动时做什么。
pub enum Plan { Demo, NoData, Load { data: std::path::PathBuf, map: u32 } }
pub fn plan(demo: bool, data: Option<std::path::PathBuf>, map: Option<u32>) -> Option<Plan>;   // map 还不知道时 None
```

做法：`Update` 里一个系统，`LoadState::Waiting` 时调 `plan`（`demo` 来自 `BGJS_DEMO=1`，`data` 来自 `benilla_formats::wow_data()`，`map` 来自 `Option<Res<CurrentMap>>`）。`Load` 时在 `AsyncComputeTaskPool` 上开任务：**自己另开一条存档链**（`benilla_formats::open_chain(&data)`，不去锁 benilla 正在用的那条），`map_dir` → `CollisionSet::load(.., Scope::Auto { 起始位置, radius_tiles: 1 })`。任务完成后插入 `CollisionWorld`，状态变 `Ready`，用 `info!` 打印 `stats`（不含 `missing`/`failed` 的全文，只打个数）。

- [ ] **Step 1: 写失败的测试**

```rust
#[test] fn no_data_is_a_state_not_a_panic() {
    assert!(matches!(plan(false, None, Some(489)), Some(Plan::NoData)));
    assert!(matches!(plan(true, None, None), Some(Plan::Demo)));            // 演示不等地图
    assert!(plan(false, Some("D:/x".into()), None).is_none());              // 等 CurrentMap
    assert!(matches!(plan(false, Some("D:/x".into()), Some(489)), Some(Plan::Load { map: 489, .. })));
}
#[test] fn the_demo_world_becomes_ready() {
    // MinimalPlugins + LoadPlugin，设 BGJS_DEMO 对应的输入（通过可注入的 LoadInputs 资源，不碰进程环境变量），
    // update 两次后 LoadState == Ready，CollisionWorld 存在且 faces 非空。
}
```

- [ ] **Step 2: 跑** `cargo test -p bgjs-sim --lib load`，预期编译失败。
- [ ] **Step 3: 实现。** 环境变量只在 `LoadPlugin::build` 里读一次，存进 `LoadInputs { demo: bool, data: Option<PathBuf> }` 资源，测试直接插这个资源。
- [ ] **Step 4: 跑** `cargo test -p bgjs-sim --lib`，预期全部通过。
- [ ] **Step 5: 跑** `BGJS_DEMO=1 BGJS_CHECK=5 cargo run -q -p bgjs-sim`，预期日志里有 demo 场景的面数和 `BGJS_CHECK ok`。
- [ ] **Step 6: 提交** `bgjs: the collision set loads on its own archive chain, or as a demo with no data`

---

### Task 6: 叠加层

**Files:**
- Create: `crates/bgjs-sim/src/keys.rs`, `crates/bgjs-sim/src/style.rs`, `crates/bgjs-sim/src/overlay/mod.rs`, `crates/bgjs-sim/src/overlay/mesh.rs`
- Modify: `crates/bgjs-sim/src/app.rs`, `crates/bgjs-sim/src/lib.rs`

**Interfaces:**
- Consumes: `CollisionWorld`、`LoadState`
- Produces（`style.rs`）：

```rust
#[derive(Clone, Copy, PartialEq, Debug)] pub enum ColorMode { Class, Slope }
#[derive(Clone, Copy, PartialEq, Debug)] pub enum Opacity { Light, Medium, Solid }   // 0.35 / 0.6 / 1.0
#[derive(Resource, Clone, PartialEq, Debug)]
pub struct OverlayStyle {
    pub on: bool, pub show: [bool; 4], pub mode: ColorMode, pub opacity: Opacity,
    pub slope_limit_deg: f32, pub only_invisible: bool, pub highlight_inferred: bool,
}
impl Default for OverlayStyle { /* on, 四类全开, Class, Light, 50.0, false, false */ }
impl OverlayStyle {
    /// "mode=slope,opacity=solid,only_invisible=1,inferred=1,slope=45,hide=ground+fence,off"；认不出的项忽略。
    pub fn from_spec(spec: &str) -> OverlayStyle;
}
/// 一个面画成什么颜色；None 是不画。rgb 已乘上按法线算的明暗（0.55 + 0.45·|n·L|，L = normalize(0.3, 0.5, 0.8)）。
pub fn face_rgba(face: &Face, style: &OverlayStyle) -> Option<[f32; 4]>;
```

颜色（sRGB 0..1）。按类：地面 `(0.35, 0.75, 0.35)`，看得见的 `(0.30, 0.55, 0.95)`，空气墙 `(1.00, 0.20, 0.85)`，地块墙 `(1.00, 0.85, 0.10)`。按坡度：能站 `(0.30, 0.80, 0.35)`，太陡 `(0.95, 0.35, 0.25)`，朝下 `(0.55, 0.55, 0.70)`。`highlight_inferred` 打开时，`Verified` 的面 rgb 乘 0.35。alpha 是不透明度；空气墙和地块墙再加 0.15（上限 1.0）。`only_invisible` 时只画空气墙和地块墙。

- Produces（`overlay/mesh.rs`）：

```rust
pub struct Bucket { pub tile: (u32, u32), pub positions: Vec<[f32; 3]> /* Bevy 坐标 */, pub colors: Vec<[f32; 4]>, pub faces: Vec<u32> /* 每个三角面在 set.faces 里的下标 */ }
/// 按面的重心所在的 ADT 块分桶（benilla_formats::world_to_tile），每个面三个不共用的顶点。
pub fn build_buckets(set: &CollisionSet, style: &OverlayStyle) -> Vec<Bucket>;
```

- Produces（`overlay/mod.rs`）：`pub struct OverlayPlugin;`，组件 `OverlayPart`。`CollisionWorld` 出现或 `OverlayStyle` 变了就重建：删掉旧的 `OverlayPart`，每个桶一个 `(Mesh3d, MeshMaterial3d<StandardMaterial>, OverlayPart)`。材质：`unlit: true`、`cull_mode: None`、`alpha_mode` 在 `Solid` 时 `Opaque` 否则 `Blend`、`depth_bias: OVERLAY_DEPTH_BIAS`（常数，初值 `4.0`，在演示场景里看着调到不闪）。启动时用 `BGJS_STYLE` 的值调 `from_spec`。
- Produces（`keys.rs`）：F1 帮助，F2 叠加层开关，F3 按类/按坡度，F4 不透明度三档轮换，F5–F8 四类各自的开关（地面、看得见的、空气墙、地块墙），F9 只看空气墙，F10 高亮推断的面，`[` 和 `]` 把坡度分界减/加 1°（限制在 1..=89）。

**“把真实外观关掉”**（设计 6.3）：`Opacity::Solid` 时再试“只画叠加层”：加第二个相机 `OverlayCamera`（`order: 1`，`RenderLayers::layer(1)`，清屏色 `(0.08, 0.08, 0.10)`，每帧把变换抄自 `WorldCamera`），这一档下把世界相机的 `Camera::is_active` 设为假，并把 `OverlayPart` 放到第 1 层。**判定**：用 Step 6 的截图看。画面正常就保留；如果 benilla 自己的最终合成让这一档黑屏或花屏，就删掉第二个相机，`Solid` 只表示不透明的叠加层盖在世界上，并在 `FORK.md` 加一节 “Known gaps” 写明“不能完全关掉真实外观，以及原因”。

- [ ] **Step 1: 写失败的测试**

```rust
#[test] fn a_hidden_class_is_not_drawn() {
    let d = CollisionSet::demo(); let ground = d.faces.iter().find(|f| f.class == FaceClass::Ground).unwrap();
    let mut s = OverlayStyle::default(); assert!(face_rgba(ground, &s).is_some());
    s.show[FaceClass::Ground as usize] = false; assert!(face_rgba(ground, &s).is_none());
    s = OverlayStyle { only_invisible: true, ..Default::default() }; assert!(face_rgba(ground, &s).is_none());
    s = OverlayStyle { on: false, ..Default::default() }; assert!(face_rgba(ground, &s).is_none());
}
#[test] fn slope_colours_split_strictly_at_the_limit() {
    // 法线 z 恰好等于 cos(limit) 的面是“太陡”的颜色；略大于是“能站”的颜色；z < 0 是“朝下”的颜色（比较 r>g 还是 g>r）。
}
#[test] fn opacity_sets_alpha_and_air_walls_get_a_little_more() {
    // Light：地面 alpha 0.35，空气墙 0.50；Solid：都是 1.0。
}
#[test] fn highlighting_inferred_dims_the_verified() { /* Verified 面的 rgb 是不高亮时的 0.35 倍；Inferred 面不变 */ }
#[test] fn the_spec_string_sets_what_it_names_and_ignores_the_rest() {
    let s = OverlayStyle::from_spec("mode=slope, opacity=solid, slope=45, hide=ground+fence, banana=1");
    assert_eq!((s.mode, s.opacity, s.slope_limit_deg), (ColorMode::Slope, Opacity::Solid, 45.0));
    assert_eq!(s.show, [false, true, true, false]);
}
#[test] fn buckets_hold_every_drawn_face_once_in_bevy_space() {
    let d = CollisionSet::demo(); let s = OverlayStyle::default(); let b = build_buckets(&d, &s);
    let n: usize = b.iter().map(|b| b.faces.len()).sum(); assert_eq!(n, d.faces.len());
    for bk in &b { assert_eq!(bk.positions.len(), bk.faces.len() * 3); assert_eq!(bk.colors.len(), bk.positions.len()); }
    let f0 = b[0].faces[0] as usize;
    assert_eq!(bevy::math::Vec3::from(b[0].positions[0]), benilla_assets::coords::wow_to_bevy(d.faces[f0].v[0]));
    let hidden = OverlayStyle { only_invisible: true, ..Default::default() };
    let m: usize = build_buckets(&d, &hidden).iter().map(|b| b.faces.len()).sum();
    assert_eq!(m as u32, d.stats.faces_by_class[2] + d.stats.faces_by_class[3]);
}
```

- [ ] **Step 2: 跑** `cargo test -p bgjs-sim --lib`，预期编译失败。
- [ ] **Step 3: 实现** `style.rs`、`overlay/mesh.rs`，再跑测试到全部通过。
- [ ] **Step 4: 实现** `overlay/mod.rs` 和 `keys.rs`，接进 `app.rs`。
- [ ] **Step 5: 跑** `BGJS_DEMO=1 BGJS_CHECK=5 cargo run -q -p bgjs-sim`，预期 `BGJS_CHECK ok`。
- [ ] **Step 6: 截图核对。** 分别用 `BGJS_STYLE` 为空、`mode=slope`、`only_invisible=1`、`opacity=solid` 跑 `BGJS_DEMO=1 BGJS_SHOT=<scratch>\demo-<名字>.png cargo run -q -p bgjs-sim`，打开四张图看：四类颜色分得清；30° 的坡是“能站”的颜色，60° 的坡是“太陡”的颜色；只看空气墙时只剩空气墙和地块墙；没有闪烁的条纹。按上面的判定决定第二个相机的去留。截图放 scratch 目录，不进仓库。
- [ ] **Step 7: 提交** `bgjs: the collision overlay, by class or by slope, each class on its own key`

---

### Task 7: 点选和量距离

**Files:**
- Create: `crates/bgjs-sim/src/pick.rs`
- Modify: `crates/bgjs-sim/src/app.rs`, `crates/bgjs-sim/src/lib.rs`

**Interfaces:**
- Consumes: `CollisionWorld`、`OverlayStyle`、`face_rgba`（只点得到正在画的面）
- Produces:

```rust
/// 双面的射线-三角面相交，返回沿射线的距离；t <= 1e-4 或平行时 None。
pub fn ray_triangle(origin: [f32; 3], dir: [f32; 3], tri: &Tri) -> Option<f32>;
pub struct PickIndex { /* 每 1024 个连续的面一个包围盒 */ }
impl PickIndex { pub fn new(set: &CollisionSet) -> Self; }
#[derive(Clone, Copy, PartialEq, Debug)] pub struct Hit { pub face: u32, pub point: [f32; 3], pub distance: f32 }
pub fn pick(set: &CollisionSet, index: &PickIndex, shown: &dyn Fn(&Face) -> bool, origin: [f32; 3], dir: [f32; 3]) -> Option<Hit>;
#[derive(Clone, Copy, PartialEq, Debug)] pub struct Measure { pub horizontal: f32, pub rise: f32, pub straight: f32 }
pub fn measure(a: [f32; 3], b: [f32; 3]) -> Measure;       // rise = b.z - a.z
#[derive(Resource, Default)] pub struct Selection { pub current: Option<Hit>, pub anchor: Option<Hit> }
pub struct PickPlugin;
```

操作：左键**点一下**（按下到松开光标移动不到 4 像素；拖动是转镜头）选中光标下最近的面，写进 `Selection::current`；按住 Shift 点，先把原来的 `current` 挪到 `anchor` 再选新的，两点之间就是量出来的距离。射线用 `Camera::viewport_to_world` 得到后过 `bevy_to_wow`。用 `Gizmos` 画：选中面的三条边、命中点的小十字、`anchor` 到 `current` 的连线。

- [ ] **Step 1: 写失败的测试**

```rust
#[test] fn a_ray_hits_a_triangle_from_either_side_and_misses_beside_it() {
    let tri: Tri = [[0.0,0.0,0.0],[2.0,0.0,0.0],[0.0,2.0,0.0]];
    assert!((ray_triangle([0.5,0.5,5.0],[0.0,0.0,-1.0],&tri).unwrap() - 5.0).abs() < 1e-4);
    assert!((ray_triangle([0.5,0.5,-5.0],[0.0,0.0,1.0],&tri).unwrap() - 5.0).abs() < 1e-4);
    assert!(ray_triangle([3.0,3.0,5.0],[0.0,0.0,-1.0],&tri).is_none());
    assert!(ray_triangle([0.5,0.5,5.0],[1.0,0.0,0.0],&tri).is_none());     // 平行
    assert!(ray_triangle([0.5,0.5,5.0],[0.0,0.0,1.0],&tri).is_none());     // 在背后
}
#[test] fn the_index_agrees_with_testing_every_face() {
    // 演示场景上，从 (x, y, 50) 往下的 20×20 条射线：pick(带索引) == 逐面暴力求最近。
}
#[test] fn only_shown_faces_can_be_picked() {
    // 演示场景的平地上方往下打：shown = 全部 → 命中 Ground；shown = 非 Ground → 命中不是 Ground 或 None。
}
#[test] fn measuring_splits_flat_distance_from_rise() {
    let m = measure([0.0,0.0,1.0],[3.0,4.0,13.0]);
    assert_eq!((m.horizontal, m.rise, m.straight), (5.0, 12.0, 13.0));
}
```

- [ ] **Step 2: 跑** `cargo test -p bgjs-sim --lib pick`，预期编译失败。
- [ ] **Step 3: 实现**，跑到全部通过。
- [ ] **Step 4: 跑** `BGJS_DEMO=1 BGJS_CHECK=5 cargo run -q -p bgjs-sim`，预期 `BGJS_CHECK ok`。
- [ ] **Step 5: 提交** `bgjs: click a face to select it, shift-click a second point to measure`

---

### Task 8: 标记点和书签

**Files:**
- Create: `crates/bgjs-sim/src/markers.rs`
- Modify: `crates/bgjs-sim/src/app.rs`, `crates/bgjs-sim/src/lib.rs`, `.gitignore` 不动（标记点文件是我们自己的坐标，可以提交）

**Interfaces:**
- Consumes: `Selection`、`ViewCam`、`CollisionWorld`、`CurrentMap`
- Produces:

```rust
pub const MARKER_FILE_VERSION: u32 = 1;
#[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq, Debug, Default)]
pub struct MarkerFile { pub version: u32, pub map: u32, #[serde(default)] pub markers: Vec<Marker>, #[serde(default)] pub bookmarks: Vec<Bookmark> }
#[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq, Debug)]
pub struct Marker { pub name: String, pub pos: [f32; 3], pub normal: [f32; 3], pub class: String /* ground|visible|invisible|fence */, pub source: String /* 模型路径或 "terrain" */ }
#[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq, Debug)]
pub struct Bookmark { pub name: String, pub pos: [f32; 3], pub yaw: f32, pub pitch: f32 }
pub fn parse(text: &str, map: u32) -> anyhow::Result<MarkerFile>;   // 版本不是 1、或 map 对不上：错误
pub fn to_text(file: &MarkerFile) -> String;
pub fn path_for(map: u32) -> std::path::PathBuf;                    // <benilla_formats::project_folder() 或 exe 所在目录>/bgjs/markers-<map>.toml
pub fn save(path: &std::path::Path, file: &MarkerFile) -> anyhow::Result<()>;   // 先写 .tmp 再改名
pub fn next_name(prefix: &str, taken: &[&str]) -> String;          // "点 1"、"点 2"……跳过已有的
#[derive(Resource, Default)] pub struct Markers { pub file: MarkerFile, pub dirty: bool, pub message: Option<String> }
impl Markers { pub fn reload_from(&mut self, text: &str, map: u32); }   // 失败时保留 self.file，把原因放进 message
pub struct MarkersPlugin;
```

操作：M 在当前选中的点加一个标记（名字 `点 N`）；B 把当前镜头存成书签（`镜头 N`）；PageDown / PageUp 跳到下一个 / 上一个书签；F11 保存；F12 重新读文件。改名字靠直接改 TOML 文件再按 F12。启动时文件存在就读。标记用 `Gizmos` 画成一根 2 码高的竖线加十字。

- [ ] **Step 1: 写失败的测试**

```rust
#[test] fn a_file_survives_a_round_trip() { /* 两个标记一个书签，parse(to_text(f), f.map) == f */ }
#[test] fn a_wrong_version_or_map_is_refused() {
    assert!(parse("version = 2\nmap = 489\n", 489).unwrap_err().to_string().contains("version"));
    assert!(parse("version = 1\nmap = 30\n", 489).unwrap_err().to_string().contains("map"));
}
#[test] fn bad_file_keeps_what_is_in_memory() {
    let mut m = Markers::default(); m.file.markers.push(/* 一个标记 */);
    m.reload_from("this is not toml [[[", 489);
    assert_eq!(m.file.markers.len(), 1); assert!(m.message.is_some());
}
#[test] fn names_count_past_the_ones_taken() {
    assert_eq!(next_name("点", &[]), "点 1");
    assert_eq!(next_name("点", &["点 1", "点 2", "屋顶"]), "点 3");
}
#[test] fn saving_goes_through_a_temp_file() { /* 在 std::env::temp_dir() 下的新目录里 save，再读回来相等，目录里没有 .tmp 剩下 */ }
```

- [ ] **Step 2: 跑** `cargo test -p bgjs-sim --lib markers`，预期编译失败。
- [ ] **Step 3: 实现**，跑到全部通过。
- [ ] **Step 4: 跑** `BGJS_DEMO=1 BGJS_CHECK=5 cargo run -q -p bgjs-sim`，预期 `BGJS_CHECK ok`，仓库里没有多出文件（没按 F11 就不写）。
- [ ] **Step 5: 提交** `bgjs: markers and camera bookmarks, kept in a TOML file one can edit`

---

### Task 9: 屏幕上的文字

**Files:**
- Create: `crates/bgjs-sim/src/text.rs`, `crates/bgjs-sim/src/hud.rs`
- Modify: `crates/bgjs-sim/src/app.rs`, `crates/bgjs-sim/src/lib.rs`, `FORK.md`（按键表）

**Interfaces:**
- Consumes: `LoadState`、`CollisionWorld`、`OverlayStyle`、`Selection`、`Markers`、`ViewCam`
- Produces（`text.rs`）：

```rust
/// 依次试 %WINDIR%\Fonts 下的 simhei.ttf、Deng.ttf、msyh.ttc；都没有就用 Bevy 自带的字体。
#[derive(Resource)] pub struct UiFont { pub handle: Handle<Font>, pub cjk: bool }
pub fn t(cjk: bool, zh: &'static str, en: &'static str) -> &'static str;
```

- Produces（`hud.rs`，纯函数，返回要显示的整段文字）：

```rust
pub struct HudModel<'a> { pub cjk: bool, pub load: &'a LoadState, pub stats: Option<&'a LoadStats>, pub style: &'a OverlayStyle, pub camera_wow: [f32; 3], pub markers_message: Option<&'a str> }
pub fn status_text(m: &HudModel) -> String;        // 左上：载入状态、各类面数、缺失/失败的个数、叠加层的状态、镜头坐标
pub fn selection_text(cjk: bool, set: &CollisionSet, sel: &Selection) -> String;   // 右上：类别、来源、面号、坡度、坐标、依据；有 anchor 时加水平距离/高度差/直线距离
pub fn help_text(cjk: bool) -> String;             // F1 开关：按键表
pub struct HudPlugin;
```

- [ ] **Step 1: 写失败的测试**

```rust
#[test] fn no_data_text_says_how_to_fix() {
    let s = status_text(&HudModel { load: &LoadState::NoData, cjk: true, /* 其余取默认 */ });
    assert!(s.contains("WOW_DATA") && s.contains("1.12.1"));
    let e = status_text(&HudModel { load: &LoadState::NoData, cjk: false, /* … */ });
    assert!(e.contains("WOW_DATA") && e.is_ascii());
}
#[test] fn missing_and_failed_models_show_as_counts() {
    // stats.missing 有 2 个、failed 有 1 个 → 文字里有 "2" 和 "1" 以及“缺失”“读不出”两个词。
}
#[test] fn a_selected_face_reads_out_its_class_slope_and_source() {
    // 演示场景里 60° 的坡：文字里有 "60.0"、它的类别名、"推断" 或 "已核实"。
}
#[test] fn two_points_read_out_the_three_distances() { /* anchor (0,0,1)，current (3,4,13) → 文字里有 "5.00"、"12.00"、"13.00" */ }
#[test] fn every_key_in_keys_rs_is_in_the_help() { /* keys::ALL 里每个键名都出现在 help_text 里 */ }
```

- [ ] **Step 2: 跑** `cargo test -p bgjs-sim --lib hud`，预期编译失败。
- [ ] **Step 3: 实现**，跑到全部通过。界面用 `bevy_ui` 的三个 `Text` 节点（左上、右上、左下），深色半透明底。
- [ ] **Step 4: 截图核对。** `BGJS_DEMO=1 BGJS_SHOT=<scratch>\demo-hud.png cargo run -q -p bgjs-sim`：中文显示正常（不是方块）；再不带 `BGJS_DEMO` 跑一次截图：屏幕上是“没有找到数据”的说明。
- [ ] **Step 5: 跑全部检查。** `cargo fmt --all -- --check`；`cargo clippy -p bgjs-collision -p bgjs-sim --all-targets -- -D warnings`；`cargo test -p bgjs-collision -p bgjs-sim`。预期全部干净。
- [ ] **Step 6: 提交** `bgjs: what is loaded, what is selected and which keys do what, on screen`

---

## 等数据（Mark 给出 1.12.1 的 `Data` 文件夹之后）

这些检查现在跑不了，不属于上面任何一个任务的完成条件，但第一步要它们都过了才算验收：

- [x] `$env:WOW_DATA=<路径>; $env:WOW_MAP="489"; cargo run -p benilla-worldview`：benilla 原样把战歌画出来（设计第 7 节“最先”）。——2026-12-09：在 `bgjs` 自己的窗口里验证（用的是同一套世界插件），战歌的地形、建筑、摆件都画出来了；`benilla-worldview` 本身没有单独跑。
- [x] `cargo test -p bgjs-collision --test warsong`：两个测试真的跑了并通过；看打印的统计，`failed` 为空，`missing` 逐个看原因。——2026-12-09：两个都通过，`failed`、`missing`、`drawn_unread` 都是空的。
- [x] `$env:WOW_MAP="489"; cargo run -p bgjs-sim`：叠加层和画面对得齐（地面、墙、屋顶），没有整体错位；调 `OVERLAY_DEPTH_BIAS` 到不闪。——2026-12-09：中场和联盟基地的截图上对得齐。闪不闪要镜头动起来才看得出，留给 Mark。
- [ ] 建筑自己的面（墙、屋顶、地板）在“淡”和“中”两档下也染上颜色。——2026-12-09：第一次用真实数据看时没有染上，只有“只看碰撞面”那一档看得到。原因：benilla 把建筑的每一批面按它在文件里的序号往镜头方向挪，深度又是相对镜头算的，叠加层只往前挪了 4 步，被建筑自己的面盖住。`OVERLAY_DEPTH_BIAS` 改成了 16384，大小由测试 `a_face_lying_on_a_building_is_drawn_in_front_of_it` 定。改完之后还没在真实地图上看过，要看三件事：建筑染上了没有；镜头贴到墙一码以内闪不闪；从远处看有没有墙后面的面透出来（往前挪的量是距离的千分之二）。
- [x] F4 切到“只看碰撞面”时，真实的地形和建筑确实不画了（演示场景里没有世界可关，只验证了这一档本身画得对）。——2026-12-09：截图确认。
- [ ] Mark 指出的至少一处已知空气墙，以“空气墙”一类出现在正确的位置。
- [ ] Mark 用 M 标几个点（按下就存盘，不用 F11），重启后还在。
- [x] 把 `wmo_unreachable`（benilla 会撞、真客户端不撞的面数）和各类面数报给 Mark。——2026-12-09：已报（数字不写进仓库）。
- [x] 屏幕上的文字压在真实世界的画面上时清楚可读（背景板不透、字不糊、不被 benilla 的后期效果染色）；选中的白框和量距离的线在真实画面上看得见。——2026-12-09：截图确认。
- [x] 屏幕上有没有“只载入了地图的一部分”这一行：战歌应该整张载入（不超过 64 个地图块）；出现了就把块数报给 Mark。——2026-12-09：没有这一行，整张载入。
- [ ] （这一行没有出现；被判成空气墙的摆件数还没数）“不知道画不画的摆件 N”这一行出现的话，把 `drawn_unread` 里的名字逐个看；另外把“摆件里被判成空气墙的”有多少报给 Mark（没有任何绘制部分的摆件）。
- [x] 切换 F2–F10 时有没有明显卡顿（每次切换会重建全部叠加层网格）；在战歌的真实面数下量一次。——2026-12-09：脚本每 0.3 秒按一次键，日志里的间隔保持在 0.28–0.32 秒，量不出卡顿。帧率本身没量。
- [ ] 透明叠加层和世界自己的半透明物体（水面、特效）的前后顺序，转动镜头时有没有跳变。
