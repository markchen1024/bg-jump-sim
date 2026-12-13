//! The mover's numbers, as `benilla-app/src/player/state.rs` has them, with its own notes on
//! where in the 1.12.1 client each one is read.

/// Body radius (yd), the `CMovement` ctor's placeholder 1/3. The reference overwrites it per
/// model from `CreatureModelData` (`0x6174b0`: human male 0.30555, female 0.20835); not built here.
pub const CAPSULE_RADIUS: f32 = 1.0 / 3.0;
/// Body height (yd), the `CMovement` ctor's collision height (`0x616fd8`).
pub const CAPSULE_HEIGHT: f32 = 2.027_777_7;
/// Gravity (yd/s²), the reference's and vmangos's `Movement::gravity`.
pub const GRAVITY: f32 = 19.291_105;
/// Jump take-off speed (yd/s), the reference's.
pub const JUMP_SPEED: f32 = 7.955_547;
/// Terminal fall speed (yd/s), `[0x87d894]` and vmangos's `terminalVelocity`.
pub const TERMINAL_VELOCITY: f32 = 60.148_003;
/// Terminal fall speed under slow fall (yd/s), the whole of Slow Fall: `0x7c5d20` and `0x7c5f50`
/// pick `[0x87d898]` over `[0x87d894]` while `MOVEFLAG_SAFE_FALL` is set.
pub const FEATHER_TERMINAL_VELOCITY: f32 = 7.0;
/// Walkable iff the surface normal is within 50° of up, the reference's limit.
pub const GROUND_COS: f32 = 0.642_788;
/// Downward probe distance (yd) to decide whether the body stands on ground.
pub const GROUND_PROBE: f32 = 0.2;
/// The snap's slope ratio, `[0x80c740]` (atan ≈ 61.6°): the reference's step-vs-fall election
/// `0x6367b0` probes `travel · ratio + slack` below the moved body, plus the rise budget `H` only
/// on a steep support (`0x4000000`, `0x636dfc`). The foot cone's waist (`0x631c0b`) shares it.
pub const STEP_SLOPE_RATIO: f32 = 1.849_399;
/// The snap reach's fixed slack (yd), `[0x7ff9d0]` = 1/36.
pub const STEP_SNAP_SLACK: f32 = 0.027_777_8;
/// The step-up rise ceiling (yd), the reference's `H` (`0x617430`): 1.0 for a player.
pub const STEP_UP_HEIGHT: f32 = 1.0;
/// The step-up certify advance (yd), a floor under the frame's travel: the reference steps
/// `max(H·tan50°, radius + 1/720)` into the face, 1.1918 yd at `H` = 1.0.
pub const STEP_UP_ADVANCE: f32 = 1.191_753_6;
/// The certify reach per yard of rise budget, `tan 50°` (`0x636147`-`0x636190`).
pub const STEP_UP_ADVANCE_PER_YARD: f32 = STEP_UP_ADVANCE / STEP_UP_HEIGHT;
/// The foot cone's height (yd). The reference's solid (`0x631440`) is a box over a cone whose
/// bevels rise `radius · [0x80c740]` from a point at the foot, so an edge below this is ridden up
/// the 61.6° skirt (`0x635c00`) and one above meets the box and takes the step-up.
pub const FOOT_CONE_HEIGHT: f32 = CAPSULE_RADIUS * STEP_SLOPE_RATIO;
/// The landing probe (yd): airborne, walk mode resumes only this close to the floor, so the arc
/// ends where the slide contacts rather than [`GROUND_PROBE`] early.
pub const LAND_PROBE: f32 = 0.05;
/// The cosine of the steepest slope a body let go in the air comes to rest on under
/// [`crate::Rules::pixel_clip`]: 61.6°, the slope of the reference's foot cone
/// ([`STEP_SLOPE_RATIO`]), under which a face is met by the foot and over which by the body's
/// side. A guess that fits players' recordings, measured in no client.
pub const PERCH_COS: f32 = 0.475_635;
/// Stalled airborne frames (see [`WEDGE_STALL_RATIO`]) that count as resting wedged between two
/// steep faces: the fall ends there, and nothing becomes walkable by it.
pub const WEDGE_STILL_FRAMES: u8 = 3;
/// A frame stalls when its descent is under this fraction of gravity's intended `vel_y·dt` while
/// falling faster than [`WEDGE_MIN_FALL`]: free fall achieves ~100%, a steep slide at least 75%.
pub const WEDGE_STALL_RATIO: f32 = 0.15;
/// Fall speed (yd/s) before stalled frames count: a jump apex never qualifies, a wedge soon does.
pub const WEDGE_MIN_FALL: f32 = 1.0;
/// Skin width (yd) kept between the body and geometry on casts.
pub const SKIN_WIDTH: f32 = 0.02;

/// Run, backpedal and walk speeds (yd/s): the server sets them, and the stock ones are these.
pub const RUN_SPEED: f32 = 7.0;
pub const RUN_BACK_SPEED: f32 = 4.5;
pub const WALK_SPEED: f32 = 2.5;
/// Keyboard turn rate (rad/s): the server's value, the client keeping no default.
pub const TURN_RATE: f32 = std::f32::consts::PI;
/// Turn-rate scale while translating or falling (`flags & 0x200f`, `0x7c5c73`).
pub const TURN_RATE_MOVING: f32 = 0.75;
