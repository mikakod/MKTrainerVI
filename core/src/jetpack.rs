//! Physics-driven ped jetpack with closed-loop force control and smooth hover/landing.
//!
//! Uses verified 1.0.2.1 natives (`APPLY_FORCE_TO_ENTITY`, `GET_FRAME_COUNT`,
//! `GET_FRAME_TIME`) and Kerosene's 2-frame averaged PI controller & high-fall
//! recovery patterns (MIT) so airborne flight feels responsive and smooth.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

const DOES_ENTITY_EXIST: u64 = 0xD1F0_E988_2BD4_2914;
const GET_ENTITY_COORDS: u64 = 0x6C66_0BB2_5792_A0F9;
const SET_ENTITY_COORDS_NO_OFFSET: u64 = 0x53E2_5C7A_DC65_CCAE;
const GET_ENTITY_HEADING: u64 = 0x91D0_AAF8_3DCF_226A;
const SET_ENTITY_HEADING: u64 = 0xBA3B_9AE4_30D4_63F9;
const GET_ENTITY_SPEED_VECTOR: u64 = 0x95BE_623A_0D24_F67E;
const SET_ENTITY_VELOCITY: u64 = 0x9169_2E90_E366_4484;
const APPLY_FORCE_TO_ENTITY: u64 = 0xCCC0_F63B_0EA1_70A2;
const SET_PED_GRAVITY: u64 = 0x4952_69F5_600B_B849;
const SET_ENTITY_HAS_GRAVITY: u64 = 0x5EF7_C058_F312_48D7;
const IS_ENTITY_IN_AIR: u64 = 0xB68D_FF49_7791_C813;
const IS_PED_DEAD_OR_DYING: u64 = 0x7736_AFC7_CCE8_2124;
const IS_PED_SWIMMING: u64 = 0xED6A_4B3D_621C_D89C;
const SET_ENTITY_INVINCIBLE: u64 = 0x3BD9_0347_5A3C_78C9;
const SET_PED_CAN_RAGDOLL: u64 = 0xA95A_B1D5_4ED7_C88F;
const SET_PED_CAN_RAGDOLL_FROM_PLAYER_IMPACT: u64 = 0x16F5_45DA_2066_C11A;
const SET_RAGDOLL_BLOCKING_FLAGS: u64 = 0x988D_727B_D996_A138;
const CLEAR_RAGDOLL_BLOCKING_FLAGS: u64 = 0x302F_F5B4_2792_EFE0;
const CLEAR_PED_TASKS_IMMEDIATELY: u64 = 0x834C_DF67_555C_B075;
const GET_GROUND_Z_AND_NORMAL: u64 = 0x9CE6_1954_D5D6_3565;
const GET_GAMEPLAY_CAM_ROT: u64 = 0xA7D6_A859_FDAD_2D4A;
const GET_FRAME_COUNT: u64 = 0x030E_FF3E_8820_56A7;
const GET_FRAME_TIME: u64 = 0xEB31_C3C7_A18D_FDD6;
const DISABLE_CONTROL_ACTION: u64 = 0xF863_0943_0166_4992;

const ALL_RAGDOLL_BLOCKS: u64 = 0x2_F7F7;

const ACCEL_H: f32 = 4.2;
const DRAG_H: f32 = 2.6;
const ACCEL_UP: f32 = 5.5;
const ACCEL_DOWN: f32 = 4.5;
const DRAG_HOVER: f32 = 4.2;

const KP_H: f32 = 0.9;
const KI_H: f32 = 3.5;
const KP_Z: f32 = 1.0;
const KI_Z: f32 = 3.2;
const INTEG_MAX: f32 = 20.0;
const FORCE_MAX: f32 = 36.0;

const HEADING_RATE: f32 = 8.5;
const FLARE_HEIGHT: f32 = 4.5;
const FLARE_SPEED: f32 = 2.5;
const FLARE_TRIGGER_VZ: f32 = -5.0;
const HIGH_FALL_DROP: f32 = 3.0;

const SPEED_TIERS: [(f32, f32, f32, f32); 4] = [
    (8.0, 15.0, 5.0, 9.0),
    (16.0, 32.0, 9.0, 16.0),
    (28.0, 52.0, 14.0, 24.0),
    (45.0, 75.0, 20.0, 34.0),
];

const BLOCKED_CONTROLS: [&str; 4] = ["INPUT_JUMP", "INPUT_DUCK", "INPUT_COVER", "INPUT_DIVE"];

static NEEDS_TICK: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Off,
    Grounded {
        air_elapsed: f32,
    },
    Liftoff {
        elapsed: f32,
        retries: u8,
    },
    Airborne,
    LandingGrace {
        since: Instant,
        landed_at: Option<Instant>,
    },
}

struct State {
    phase: Phase,
    ped: [u64; 2],
    last_frame: Option<u32>,
    last_time: Option<Instant>,
    target_vel: [f32; 3],
    prev_vel: Option<[f32; 3]>,
    integ: [f32; 3],
    last_pos: Option<[f32; 3]>,
    peak_z: f32,
    blocked_frames: u32,
    stuck_air: f32,
    grav_at: Option<Instant>,
    prev_speed_held: bool,
    next_speed_held: bool,
}

impl State {
    const fn new() -> Self {
        Self {
            phase: Phase::Off,
            ped: [0; 2],
            last_frame: None,
            last_time: None,
            target_vel: [0.0; 3],
            prev_vel: None,
            integ: [0.0; 3],
            last_pos: None,
            peak_z: 0.0,
            blocked_frames: 0,
            stuck_air: 0.0,
            grav_at: None,
            prev_speed_held: false,
            next_speed_held: false,
        }
    }

    fn set_phase(&mut self, phase: Phase) {
        self.phase = phase;
        NEEDS_TICK.store(!matches!(phase, Phase::Off), Ordering::Relaxed);
    }

    fn reset_flight(&mut self) {
        self.target_vel = [0.0; 3];
        self.prev_vel = None;
        self.integ = [0.0; 3];
        self.last_pos = None;
        self.blocked_frames = 0;
        self.stuck_air = 0.0;
        self.grav_at = None;
    }
}

static STATE: Mutex<State> = Mutex::new(State::new());

pub(crate) fn needs_tick() -> bool {
    NEEDS_TICK.load(Ordering::Relaxed)
}

#[derive(Clone, Copy, Default)]
struct Inputs {
    fwd: f32,
    right: f32,
    up: f32,
    boost: bool,
}

fn f(x: f32) -> u64 {
    u64::from(x.to_bits())
}

fn native(id: u64, args: &[u64]) -> Option<[u64; 4]> {
    crate::scriptthread::native(id, args)
}

fn ent(id: u64, h: [u64; 2], rest: &[u64]) {
    native(id, &[&h[..], rest].concat());
}

fn vec_of(r: &[u64]) -> [f32; 3] {
    crate::scriptthread::to_v3(r)
}

fn finite3(v: [f32; 3]) -> bool {
    v.iter().all(|x| x.is_finite())
}

fn exists(e: [u64; 2]) -> bool {
    e[0] != 0 && native(DOES_ENTITY_EXIST, &e).is_some_and(|r| r[0] & 0xff != 0)
}

fn flag(id: u64, args: &[u64]) -> bool {
    native(id, args).is_some_and(|r| r[0] & 0xff != 0)
}

fn coords(e: [u64; 2]) -> Option<[f32; 3]> {
    native(GET_ENTITY_COORDS, &[e[0], e[1], 0]).map(|r| vec_of(&r)).filter(|&p| finite3(p))
}

fn speed_vec(e: [u64; 2]) -> Option<[f32; 3]> {
    native(GET_ENTITY_SPEED_VECTOR, &[e[0], e[1], 0]).map(|r| vec_of(&r)).filter(|&v| finite3(v))
}

fn ground_z(pos: [f32; 3]) -> Option<f32> {
    let mut z = 0f32;
    let mut n = [0u64; 2];
    let at = crate::scriptthread::v3([pos[0], pos[1], pos[2] + 1.0]);
    native(GET_GROUND_Z_AND_NORMAL, &[at[0], at[1], &mut z as *mut f32 as u64, n.as_mut_ptr() as u64])
        .filter(|r| r[0] & 0xff != 0 && z.is_finite())
        .map(|_| z)
}

fn set_gravity(ped: [u64; 2], on: bool) {
    let v = u64::from(on);
    ent(SET_PED_GRAVITY, ped, &[v]);
    ent(SET_ENTITY_HAS_GRAVITY, ped, &[v]);
}

fn hold_up(ped: [u64; 2]) {
    ent(SET_PED_CAN_RAGDOLL, ped, &[0]);
    ent(SET_PED_CAN_RAGDOLL_FROM_PLAYER_IMPACT, ped, &[0]);
    ent(SET_RAGDOLL_BLOCKING_FLAGS, ped, &[ALL_RAGDOLL_BLOCKS]);
    ent(SET_ENTITY_INVINCIBLE, ped, &[1]);
}

fn release_protection(ped: [u64; 2]) {
    if !exists(ped) {
        return;
    }
    if !crate::player::GOD.load(Ordering::Relaxed) {
        ent(SET_ENTITY_INVINCIBLE, ped, &[0]);
    }
    let no_ragdoll = crate::toggles::is_on(crate::toggles::RAGDOLL);
    ent(SET_PED_CAN_RAGDOLL, ped, &[u64::from(!no_ragdoll)]);
    if !crate::toggles::is_on(crate::toggles::STAGGER) {
        ent(CLEAR_RAGDOLL_BLOCKING_FLAGS, ped, &[ALL_RAGDOLL_BLOCKS]);
        ent(SET_PED_CAN_RAGDOLL_FROM_PLAYER_IMPACT, ped, &[1]);
    }
}

fn disable_controls() {
    for name in BLOCKED_CONTROLS {
        native(DISABLE_CONTROL_ACTION, &[0, u64::from(crate::garage::joaat(name)), 1]);
    }
}

fn clear_fall_if_high(ped: [u64; 2], peak_z: f32, pos_z: f32) {
    if peak_z - pos_z >= HIGH_FALL_DROP {
        ent(CLEAR_PED_TASKS_IMMEDIATELY, ped, &[0, 0]);
        ent(SET_ENTITY_VELOCITY, ped, &crate::scriptthread::v3([0.0; 3]));
    }
}

fn read_inputs(s: &mut State) -> Inputs {
    if crate::menu::is_open() {
        return Inputs::default();
    }
    let prev_down = crate::pressed(0x22);
    let next_down = crate::pressed(0x21);
    if !std::mem::replace(&mut s.prev_speed_held, prev_down) && prev_down {
        crate::toggles::prev_fly();
    }
    if !std::mem::replace(&mut s.next_speed_held, next_down) && next_down {
        crate::toggles::cycle_fly();
    }
    let k = |vk: u16| if crate::pressed(vk) { 1.0f32 } else { 0.0 };
    let (lx, ly, lt, rt) = crate::hotkey::pad_axes();
    let btns = crate::hotkey::pad_mask();
    let mut fwd = k(0x57) - k(0x53) + ly;
    let mut right = k(0x44) - k(0x41) + lx;
    let h_mag = fwd.hypot(right);
    if h_mag > 1.0 {
        fwd /= h_mag;
        right /= h_mag;
    }
    let up = (k(0x20) - k(0x11) + rt - lt).clamp(-1.0, 1.0);
    let rb_boost = (btns & crate::hotkey::PAD_RB != 0) && (btns & crate::hotkey::PAD_DPAD_LEFT == 0);
    let boost = crate::pressed(0x10) || rb_boost;
    Inputs { fwd, right, up, boost }
}

fn step_frame_dt(s: &mut State) -> Option<f32> {
    let now = Instant::now();
    let frame = native(GET_FRAME_COUNT, &[]).map(|r| r[0] as u32);
    if let Some(f) = frame {
        if s.last_frame == Some(f) {
            return None;
        }
        s.last_frame = Some(f);
    } else if s.last_time.is_some_and(|t| now.duration_since(t).as_secs_f32() < 0.004) {
        return None;
    }
    let wall_dt = s.last_time.replace(now).map_or(1.0 / 60.0, |t| now.duration_since(t).as_secs_f32());
    let game_dt = native(GET_FRAME_TIME, &[])
        .map(|r| f32::from_bits(r[0] as u32))
        .filter(|&d| d.is_finite() && (0.001..=0.1).contains(&d));
    Some(game_dt.unwrap_or_else(|| wall_dt.clamp(0.001, 0.1)))
}

/// Projects camera vectors onto the XY plane and returns `(fwd_xy, right_xy, yaw_rad)`.
fn horiz_basis_from_axes(cam_fwd: [f32; 3], cam_right: [f32; 3]) -> ([f32; 2], [f32; 2], f32) {
    let f_len = cam_fwd[0].hypot(cam_fwd[1]);
    let fwd = if f_len >= 0.05 {
        [cam_fwd[0] / f_len, cam_fwd[1] / f_len]
    } else {
        let r_len = cam_right[0].hypot(cam_right[1]);
        if r_len >= 0.05 {
            let rx = cam_right[0] / r_len;
            let ry = cam_right[1] / r_len;
            [-ry, rx]
        } else {
            [0.0, 1.0]
        }
    };
    let right = [fwd[1], -fwd[0]];
    let yaw = (-fwd[0]).atan2(fwd[1]);
    (fwd, right, yaw)
}

/// Converts `GET_GAMEPLAY_CAM_ROT(2)` (radians) to `(fwd_xy, right_xy, yaw_rad)`.
fn horiz_basis_from_rot(rot_rad: [f32; 3]) -> ([f32; 2], [f32; 2], f32) {
    let yaw = rot_rad[2];
    let fwd = [-yaw.sin(), yaw.cos()];
    let right = [yaw.cos(), yaw.sin()];
    (fwd, right, yaw)
}

fn live_horiz_basis() -> Option<([f32; 2], [f32; 2], f32)> {
    if let Some((f, r)) = crate::esp::camera_axes() {
        return Some(horiz_basis_from_axes(f, r));
    }
    native(GET_GAMEPLAY_CAM_ROT, &[2])
        .map(|r| vec_of(&r))
        .filter(|&r| finite3(r))
        .map(horiz_basis_from_rot)
}

fn speed_profile(tier_idx: usize, boost: bool) -> (f32, f32) {
    let (hc, hb, vc, vb) = SPEED_TIERS[tier_idx % SPEED_TIERS.len()];
    if boost { (hb, vb) } else { (hc, vc) }
}

fn apply_landing_flare(vz: f32, clearance: Option<f32>) -> f32 {
    if vz >= FLARE_TRIGGER_VZ {
        return vz;
    }
    let Some(dist) = clearance else { return vz };
    if !(0.0..FLARE_HEIGHT).contains(&dist) {
        return vz;
    }
    let t = (1.0 - dist / FLARE_HEIGHT).clamp(0.0, 1.0);
    let cap = -FLARE_SPEED * t + vz * (1.0 - t);
    vz.max(cap)
}

fn step_target_vel(
    cur: [f32; 3],
    fwd_xy: [f32; 2],
    right_xy: [f32; 2],
    inp: Inputs,
    h_max: f32,
    v_max: f32,
    dt: f32,
) -> [f32; 3] {
    let mut cmd_x = (fwd_xy[0] * inp.fwd + right_xy[0] * inp.right) * h_max;
    let mut cmd_y = (fwd_xy[1] * inp.fwd + right_xy[1] * inp.right) * h_max;
    let cmd_h = cmd_x.hypot(cmd_y);
    if cmd_h > h_max && cmd_h > 1e-4 {
        let s = h_max / cmd_h;
        cmd_x *= s;
        cmd_y *= s;
    }
    let h_active = inp.fwd.abs() > 0.01 || inp.right.abs() > 0.01;
    let h_alpha = 1.0 - (-if h_active { ACCEL_H } else { DRAG_H } * dt).exp();
    let vx = cur[0] + (if h_active { cmd_x } else { 0.0 } - cur[0]) * h_alpha;
    let vy = cur[1] + (if h_active { cmd_y } else { 0.0 } - cur[1]) * h_alpha;

    let (v_goal, v_rate) = if inp.up > 0.01 {
        (inp.up * v_max, ACCEL_UP)
    } else if inp.up < -0.01 {
        (inp.up * v_max * 1.15, ACCEL_DOWN)
    } else {
        (0.0, DRAG_HOVER)
    };
    let v_alpha = 1.0 - (-v_rate * dt).exp();
    let vz = cur[2] + (v_goal - cur[2]) * v_alpha;
    [vx, vy, vz]
}

fn step_pi_force(
    target: [f32; 3],
    vel: [f32; 3],
    prev_vel: &mut Option<[f32; 3]>,
    integ: &mut [f32; 3],
    dt: f32,
) -> [f32; 3] {
    let m = match *prev_vel {
        Some(p) => [0.5 * (vel[0] + p[0]), 0.5 * (vel[1] + p[1]), 0.5 * (vel[2] + p[2])],
        None => vel,
    };
    *prev_vel = Some(vel);
    let err = [target[0] - m[0], target[1] - m[1], target[2] - m[2]];
    let mut out = [0.0f32; 3];
    for i in 0..3 {
        integ[i] = (integ[i] + err[i] * dt).clamp(-INTEG_MAX, INTEG_MAX);
        let (kp, ki) = if i < 2 { (KP_H, KI_H) } else { (KP_Z, KI_Z) };
        out[i] = (kp * err[i] + ki * integ[i]).clamp(-FORCE_MAX, FORCE_MAX);
    }
    out
}

fn wrap_pi(mut a: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    while a > PI {
        a -= TAU;
    }
    while a < -PI {
        a += TAU;
    }
    a
}

fn step_heading(cur: f32, target: f32, dt: f32) -> Option<f32> {
    let delta = wrap_pi(target - cur);
    if delta.abs() <= 0.01 {
        return None;
    }
    let step = (HEADING_RATE * dt).min(1.0);
    Some(wrap_pi(cur + delta * step))
}

fn start_liftoff(s: &mut State, ped: [u64; 2], pos: [f32; 3], vel: [f32; 3]) {
    set_gravity(ped, false);
    hold_up(ped);
    let lift = [pos[0], pos[1], pos[2] + 0.35];
    if finite3(lift) {
        let at = crate::scriptthread::v3(lift);
        ent(SET_ENTITY_COORDS_NO_OFFSET, ped, &[at[0], at[1], 0, 1, 1, f(-1.0)]);
    }
    let launch = [vel[0], vel[1], vel[2].max(6.0)];
    if finite3(launch) {
        ent(SET_ENTITY_VELOCITY, ped, &crate::scriptthread::v3(launch));
    }
    s.reset_flight();
    s.target_vel = launch;
    s.prev_vel = Some(launch);
    s.last_pos = Some(lift);
    s.peak_z = lift[2];
    s.grav_at = Some(Instant::now());
    s.set_phase(Phase::Liftoff { elapsed: 0.0, retries: 0 });
}

fn enter_airborne(s: &mut State, ped: [u64; 2], pos: [f32; 3], vel: [f32; 3]) {
    set_gravity(ped, false);
    hold_up(ped);
    s.reset_flight();
    s.target_vel = [vel[0].clamp(-45.0, 45.0), vel[1].clamp(-45.0, 45.0), vel[2].clamp(-25.0, 25.0)];
    s.prev_vel = Some(vel);
    s.last_pos = Some(pos);
    s.peak_z = pos[2];
    s.grav_at = Some(Instant::now());
    s.set_phase(Phase::Airborne);
}

fn finish_touchdown(s: &mut State, ped: [u64; 2], pos_z: f32) {
    set_gravity(ped, true);
    clear_fall_if_high(ped, s.peak_z, pos_z);
    release_protection(ped);
    s.reset_flight();
    s.peak_z = pos_z;
    s.set_phase(Phase::Grounded { air_elapsed: 0.0 });
}

fn enter_grace(s: &mut State, ped: [u64; 2]) {
    set_gravity(ped, true);
    s.reset_flight();
    s.set_phase(Phase::LandingGrace { since: Instant::now(), landed_at: None });
}

pub(crate) fn tick(ped: [u64; 2], in_veh: bool, first: bool, sticky: bool) {
    let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if in_veh || crate::toggles::is_on(crate::toggles::NOCLIP) || crate::toggles::is_on(crate::toggles::FREECAM) {
        if !matches!(s.phase, Phase::Off) {
            force_restore_locked(&mut s, ped);
        }
        return;
    }
    if !exists(ped) || flag(IS_PED_DEAD_OR_DYING, &[ped[0], ped[1], 1]) || flag(IS_PED_SWIMMING, &ped) {
        if !matches!(s.phase, Phase::Off) {
            force_restore_locked(&mut s, ped);
        }
        return;
    }
    if s.ped != ped {
        if s.ped[0] != 0 && exists(s.ped) && !matches!(s.phase, Phase::Off) {
            set_gravity(s.ped, true);
            release_protection(s.ped);
        }
        s.ped = ped;
        s.reset_flight();
        if !matches!(s.phase, Phase::Off) {
            s.set_phase(Phase::Grounded { air_elapsed: 0.0 });
        }
    }
    let Some(dt) = step_frame_dt(&mut s) else { return };
    let in_air = flag(IS_ENTITY_IN_AIR, &ped);
    let Some(pos) = coords(ped) else { return };
    let vel = speed_vec(ped).unwrap_or([0.0; 3]);
    if first || matches!(s.phase, Phase::Off | Phase::LandingGrace { .. }) {
        if in_air {
            enter_airborne(&mut s, ped, pos, vel);
        } else {
            s.reset_flight();
            s.set_phase(Phase::Grounded { air_elapsed: 0.0 });
        }
    }
    let inp = read_inputs(&mut s);

    match s.phase {
        Phase::Off => {}
        Phase::Grounded { mut air_elapsed } => {
            if inp.up > 0.1 {
                start_liftoff(&mut s, ped, pos, vel);
            } else if in_air {
                air_elapsed += dt;
                if air_elapsed > 0.25 || vel[2] < -3.5 {
                    enter_airborne(&mut s, ped, pos, vel);
                } else {
                    s.set_phase(Phase::Grounded { air_elapsed });
                }
            } else {
                s.set_phase(Phase::Grounded { air_elapsed: 0.0 });
            }
        }
        Phase::Liftoff { mut elapsed, mut retries } => {
            set_gravity(ped, false);
            hold_up(ped);
            disable_controls();
            if in_air {
                s.set_phase(Phase::Airborne);
                return;
            }
            elapsed += dt;
            if inp.up <= 0.1 && elapsed >= 0.06 {
                set_gravity(ped, true);
                release_protection(ped);
                s.reset_flight();
                s.set_phase(Phase::Grounded { air_elapsed: 0.0 });
                return;
            }
            if elapsed >= 0.35 {
                if retries == 0 && inp.up > 0.1 {
                    retries = 1;
                    elapsed = 0.0;
                    let lift = [pos[0], pos[1], pos[2] + 0.55];
                    if finite3(lift) {
                        let at = crate::scriptthread::v3(lift);
                        ent(SET_ENTITY_COORDS_NO_OFFSET, ped, &[at[0], at[1], 0, 1, 1, f(-1.0)]);
                    }
                    let launch = [vel[0], vel[1], 6.0];
                    ent(SET_ENTITY_VELOCITY, ped, &crate::scriptthread::v3(launch));
                    s.set_phase(Phase::Liftoff { elapsed, retries });
                } else {
                    set_gravity(ped, true);
                    release_protection(ped);
                    s.reset_flight();
                    s.set_phase(Phase::Grounded { air_elapsed: 0.0 });
                }
                return;
            }
            let launch = [vel[0], vel[1], vel[2].max(6.0)];
            if finite3(launch) {
                ent(SET_ENTITY_VELOCITY, ped, &crate::scriptthread::v3(launch));
            }
            s.set_phase(Phase::Liftoff { elapsed, retries });
        }
        Phase::Airborne => {
            let grav_due = sticky || s.grav_at.is_none_or(|t| t.elapsed().as_secs_f32() >= 0.5);
            if grav_due {
                set_gravity(ped, false);
                s.grav_at = Some(Instant::now());
            }
            hold_up(ped);
            disable_controls();
            s.peak_z = s.peak_z.max(pos[2]);

            let prev_z = s.last_pos.map_or(pos[2], |p| p[2]);
            let stationary = inp.up <= 0.05 && (pos[2] - prev_z).abs() < 0.03 && s.target_vel[2] <= 0.5;
            if stationary && ground_z(pos).is_some_and(|gz| (pos[2] - gz) <= 1.5) {
                s.stuck_air += dt;
            } else {
                s.stuck_air = 0.0;
            }

            if (!in_air && inp.up <= 0.05) || s.stuck_air >= 0.25 {
                finish_touchdown(&mut s, ped, pos[2]);
                return;
            }

            if let Some(prev_pos) = s.last_pos {
                let want_h = s.target_vel[0].hypot(s.target_vel[1]) * dt;
                let moved_h = (pos[0] - prev_pos[0]).hypot(pos[1] - prev_pos[1]);
                if want_h > 0.04 && moved_h < 0.25 * want_h {
                    s.blocked_frames += 1;
                    if s.blocked_frames >= 4 {
                        s.integ[0] *= 0.5;
                        s.integ[1] *= 0.5;
                        s.target_vel[0] += (vel[0] - s.target_vel[0]) * 0.5;
                        s.target_vel[1] += (vel[1] - s.target_vel[1]) * 0.5;
                    }
                } else {
                    s.blocked_frames = 0;
                }
            }
            s.last_pos = Some(pos);

            let Some((fwd_xy, right_xy, cam_yaw)) = live_horiz_basis() else { return };
            let tier = crate::toggles::FLY_SPEED.load(Ordering::Relaxed) as usize;
            let (h_max, v_max) = speed_profile(tier, inp.boost);
            let mut tv = step_target_vel(s.target_vel, fwd_xy, right_xy, inp, h_max, v_max, dt);
            if tv[2] < FLARE_TRIGGER_VZ {
                let clearance = ground_z(pos).map(|gz| pos[2] - gz);
                tv[2] = apply_landing_flare(tv[2], clearance);
            }
            s.target_vel = tv;

            let st = &mut *s;
            let force = step_pi_force(tv, vel, &mut st.prev_vel, &mut st.integ, dt);
            if finite3(force) {
                let fv = crate::scriptthread::v3(force);
                let zero = crate::scriptthread::v3([0.0; 3]);
                ent(APPLY_FORCE_TO_ENTITY, ped, &[1, fv[0], fv[1], zero[0], zero[1], 0, 0, 1, 1, 0, 1]);
            }

            let steering = inp.fwd.abs() > 0.01 || inp.right.abs() > 0.01 || inp.up.abs() > 0.01;
            if steering {
                if let Some(cur_h) = native(GET_ENTITY_HEADING, &ped).map(|r| f32::from_bits(r[0] as u32)).filter(|h| h.is_finite()) {
                    if let Some(next_h) = step_heading(cur_h, cam_yaw, dt) {
                        ent(SET_ENTITY_HEADING, ped, &[f(next_h)]);
                    }
                }
            }
        }
        Phase::LandingGrace { .. } => {}
    }
}

pub(crate) fn off(ped: [u64; 2], immediate: bool) {
    let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if matches!(s.phase, Phase::Off) {
        return;
    }
    if immediate || !exists(ped) {
        force_restore_locked(&mut s, ped);
        return;
    }
    if matches!(s.phase, Phase::Liftoff { .. } | Phase::Airborne) {
        s.ped = ped;
        enter_grace(&mut s, ped);
    } else {
        force_restore_locked(&mut s, ped);
    }
}

pub(crate) fn grace_tick(ped: [u64; 2]) {
    let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let Phase::LandingGrace { since, mut landed_at } = s.phase else { return };
    if s.ped != ped || !exists(ped) || flag(IS_PED_DEAD_OR_DYING, &[ped[0], ped[1], 1]) || flag(IS_PED_SWIMMING, &ped) {
        force_restore_locked(&mut s, ped);
        return;
    }
    hold_up(ped);
    let in_air = flag(IS_ENTITY_IN_AIR, &ped);
    if let Some(pos) = coords(ped) {
        s.peak_z = s.peak_z.max(pos[2]);
        if !in_air && landed_at.is_none() {
            landed_at = Some(Instant::now());
            clear_fall_if_high(ped, s.peak_z, pos[2]);
            s.set_phase(Phase::LandingGrace { since, landed_at });
        }
    }
    let done = landed_at.is_some_and(|t| t.elapsed().as_secs_f32() >= 1.0) || since.elapsed().as_secs_f32() >= 10.0;
    if done {
        release_protection(ped);
        s.reset_flight();
        s.set_phase(Phase::Off);
    }
}

pub(crate) fn force_restore(ped: [u64; 2]) {
    let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
    force_restore_locked(&mut s, ped);
}

fn force_restore_locked(s: &mut State, ped: [u64; 2]) {
    if exists(ped) {
        set_gravity(ped, true);
        release_protection(ped);
    } else if s.ped[0] != 0 && exists(s.ped) {
        set_gravity(s.ped, true);
        release_protection(s.ped);
    }
    s.reset_flight();
    s.ped = [0; 2];
    s.set_phase(Phase::Off);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::{FRAC_PI_2, PI};

    #[test]
    fn camera_basis_cardinals_and_nadir_fallback() {
        let eps = 1e-4;
        // North: yaw = 0 -> fwd = (0, 1), right = (1, 0)
        let (fn0, rn0, yn0) = horiz_basis_from_rot([0.0, 0.0, 0.0]);
        assert!(fn0[0].abs() < eps && (fn0[1] - 1.0).abs() < eps);
        assert!((rn0[0] - 1.0).abs() < eps && rn0[1].abs() < eps);
        assert!(yn0.abs() < eps);

        // West: yaw = +90 deg -> fwd = (-1, 0), right = (0, 1)
        let (fw, rw, yw) = horiz_basis_from_rot([0.0, 0.0, FRAC_PI_2]);
        assert!((fw[0] + 1.0).abs() < eps && fw[1].abs() < eps);
        assert!(rw[0].abs() < eps && (rw[1] - 1.0).abs() < eps);
        assert!((yw - FRAC_PI_2).abs() < eps);

        // Axes projection matches North/West/South/East and nadir fallback
        let (fa, ra, ya) = horiz_basis_from_axes([0.0, 0.8, -0.6], [1.0, 0.0, 0.0]);
        assert!(fa[0].abs() < eps && (fa[1] - 1.0).abs() < eps);
        assert!((ra[0] - 1.0).abs() < eps && ra[1].abs() < eps);
        assert!(ya.abs() < eps);

        // Looking straight down: cam_fwd XY is ~0, derive fwd from cam_right=(0, 1, 0) -> West (-1, 0)
        let (fd, rd, yd) = horiz_basis_from_axes([0.0, 0.0, -1.0], [0.0, 1.0, 0.0]);
        assert!((fd[0] + 1.0).abs() < eps && fd[1].abs() < eps);
        assert!(rd[0].abs() < eps && (rd[1] - 1.0).abs() < eps);
        assert!((yd - FRAC_PI_2).abs() < eps);
    }

    #[test]
    fn target_vel_accelerates_and_coasts_smoothly() {
        let dt = 1.0 / 60.0;
        let mut v = [0.0; 3];
        let inp = Inputs { fwd: 1.0, right: 1.0, up: 0.0, boost: false };
        // Single step does not snap instantly to h_max (16 m/s)
        v = step_target_vel(v, [0.0, 1.0], [1.0, 0.0], inp, 16.0, 9.0, dt);
        let speed1 = v[0].hypot(v[1]);
        assert!(speed1 > 0.5 && speed1 < 3.0);

        // After ~1.5 s, diagonal speed converges to <= h_max (not sqrt(2) * h_max)
        for _ in 0..90 {
            v = step_target_vel(v, [0.0, 1.0], [1.0, 0.0], inp, 16.0, 9.0, dt);
        }
        let speed_steady = v[0].hypot(v[1]);
        assert!(speed_steady > 15.5 && speed_steady <= 16.01);

        // Releasing keys coasts smoothly (does not snap to 0)
        let released = Inputs::default();
        v = step_target_vel(v, [0.0, 1.0], [1.0, 0.0], released, 16.0, 9.0, dt);
        let speed_coast = v[0].hypot(v[1]);
        assert!(speed_coast > 14.0 && speed_coast < speed_steady);

        // Landing flare tapers steep descent near ground
        assert_eq!(apply_landing_flare(-12.0, None), -12.0);
        assert_eq!(apply_landing_flare(-12.0, Some(6.0)), -12.0);
        let mid = apply_landing_flare(-12.0, Some(2.25));
        assert!(mid > -12.0 && mid < -2.5);
        let low = apply_landing_flare(-12.0, Some(0.0));
        assert!((low + 2.5).abs() < 1e-4);
    }

    #[test]
    fn pi_force_averages_jitter_and_clamps() {
        let dt = 1.0 / 60.0;
        let mut prev = Some([0.0, 0.0, 8.5]);
        let mut integ = [0.0; 3];
        // Alternating +/-1.5 m/s jitter around target 10.0 m/s
        let f1 = step_pi_force([0.0, 0.0, 10.0], [0.0, 0.0, 11.5], &mut prev, &mut integ, dt);
        // Averaged reading is 10.0 -> error = 0 -> zero proportional spike
        assert!(f1[2].abs() < 1e-4);

        // Large steady error saturates cleanly within FORCE_MAX and INTEG_MAX
        for _ in 0..500 {
            let f = step_pi_force([100.0, -100.0, 50.0], [0.0; 3], &mut prev, &mut integ, dt);
            assert!(f.iter().all(|&x| x.abs() <= FORCE_MAX + 1e-4));
        }
        assert!(integ.iter().all(|&x| x.abs() <= INTEG_MAX + 1e-4));
    }

    #[test]
    fn heading_wraps_shortest_arc() {
        // Turning from +170 deg toward -170 deg wraps across +/-PI (+20 deg), not -340 deg
        let cur = 170.0_f32.to_radians();
        let target = (-170.0_f32).to_radians();
        let next = step_heading(cur, target, 1.0 / 60.0).unwrap();
        let delta = wrap_pi(next - cur);
        assert!(delta > 0.0 && delta < 0.1);
        assert!(wrap_pi(PI - 0.1) > 0.0);
        assert!(step_heading(1.0, 1.005, 1.0 / 60.0).is_none());
    }
}
