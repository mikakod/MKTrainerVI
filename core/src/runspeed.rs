//! Run Speed slider (ground-only force boost). Adapted from Kerosene's measured approach (MIT).
//! Animation root-motion resets velocity on the ground; a relative force each frame adds speed
//! without flinging. Never push in the air — that stacks and can throw the ped hundreds of metres.

use crate::lang::tr;
use crate::scriptthread::{PLAYER_PED_ID, native};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

// Hashes from ViceHook natives.h (1.0.2.1).
const GET_ENTITY_SPEED_VECTOR: u64 = 0x95BE_623A_0D24_F67E;
const GET_ENTITY_FORWARD_VECTOR: u64 = 0xA44F_6468_DBED_263F;
const SET_ENTITY_VELOCITY: u64 = 0x9169_2E90_E366_4484;
const APPLY_FORCE_TO_ENTITY: u64 = 0xCCC0_F63B_0EA1_70A2;
const SET_PED_MOVE_RATE_OVERRIDE: u64 = 0x5AF5_C62E_F7A4_07F0;
const IS_ENTITY_IN_AIR: u64 = 0xB68D_FF49_7791_C813;
const IS_PED_ON_FOOT: u64 = 0x4C80_A64D_FE01_1982;
const IS_PED_FALLING: u64 = 0x0E3B_205C_046D_5EFD;
const IS_PED_JUMPING: u64 = 0xFF5F_4068_3125_43A6;
const IS_PED_RAGDOLL: u64 = 0xA7E3_A4AA_B81B_1688;
const IS_PED_SWIMMING: u64 = 0xED6A_4B3D_621C_D89C;
const IS_PED_CLIMBING: u64 = 0xB740_19DC_AC17_34B0;
const IS_PED_SPRINTING: u64 = 0xD3F0_3E97_A81B_A832;
const IS_PED_RUNNING: u64 = 0xE890_D75D_3AD7_9003;
const IS_PED_WALKING: u64 = 0xD464_F8E5_21B3_E7B4;

/// Mult index into STEPS. 0 = off (1x).
pub static STEP: AtomicU32 = AtomicU32::new(0);
pub const STEPS: [f32; 6] = [1.0, 1.25, 1.5, 2.0, 3.0, 5.0];

const PER_UNIT: f32 = 0.8;
const MAX_FORCE: f32 = 70.0;
const INTEGRAL: f32 = 2.5;
const RAMP_TIME: f32 = 0.3;

struct Boost {
    integ: f32,
    ramp: f32,
    ground_speed: f32,
    since_push: f32,
    ped: u64,
}

impl Default for Boost {
    fn default() -> Self {
        Self { integ: 0.0, ramp: 0.0, ground_speed: 0.0, since_push: 99.0, ped: 0 }
    }
}

static BOOST: Mutex<Boost> = Mutex::new(Boost { integ: 0.0, ramp: 0.0, ground_speed: 0.0, since_push: 99.0, ped: 0 });

fn f(x: f32) -> u64 {
    u64::from(x.to_bits())
}

pub fn label() -> String {
    let i = STEP.load(Ordering::Relaxed) as usize % STEPS.len();
    let m = STEPS[i];
    if i == 0 {
        format!("{}: {}", tr("Run Speed"), tr("off"))
    } else {
        format!("{}: {m:.2}x", tr("Run Speed"))
    }
}

pub fn step(fwd: bool) -> String {
    let n = STEPS.len() as u32;
    let cur = STEP.load(Ordering::Relaxed) % n;
    let next = if fwd { (cur + 1) % n } else { cur.checked_sub(1).unwrap_or(n - 1) };
    STEP.store(next, Ordering::Relaxed);
    if next == 0 {
        *BOOST.lock().unwrap_or_else(|p| p.into_inner()) = Boost::default();
    }
    label()
}

pub fn mult() -> f32 {
    STEPS[STEP.load(Ordering::Relaxed) as usize % STEPS.len()]
}

pub fn tick() {
    let m = mult();
    if m <= 1.001 {
        return;
    }
    if crate::toggles::is_on(crate::toggles::NOCLIP) || crate::toggles::is_on(crate::toggles::FREECAM) || crate::toggles::is_on(crate::toggles::JETPACK) {
        return;
    }
    let _ = crate::scriptthread::call(move || {
        let Some(r) = native(PLAYER_PED_ID, &[]) else { return };
        let h = [r[0], r[1]];
        if h[0] == 0 {
            return;
        }
        // Move-rate override only helps a little (handler caps ~1.15).
        native(SET_PED_MOVE_RATE_OVERRIDE, &[h[0], h[1], f(m.min(1.15))]);

        let Some(sv) = native(GET_ENTITY_SPEED_VECTOR, &[h[0], h[1], 0]) else { return };
        let [vx, vy, vz] = crate::scriptthread::to_v3(&sv);
        let hs = (vx * vx + vy * vy).sqrt();

        let air = yes(IS_ENTITY_IN_AIR, &h) || yes(IS_PED_FALLING, &h) || yes(IS_PED_JUMPING, &h);
        let blocked = air
            || !yes(IS_PED_ON_FOOT, &h)
            || yes(IS_PED_RAGDOLL, &h)
            || yes(IS_PED_SWIMMING, &h)
            || yes(IS_PED_CLIMBING, &h);

        let mut b = BOOST.lock().unwrap_or_else(|p| p.into_inner());
        if b.ped != h[0] {
            *b = Boost { ped: h[0], ..Boost::default() };
        }
        const DT: f32 = 1.0 / 60.0;
        b.since_push += DT;

        if blocked {
            b.integ = 0.0;
            b.ramp = 0.0;
            if air && b.since_push < 0.6 && hs > b.ground_speed + 0.5 && hs > 0.1 {
                let k = b.ground_speed / hs;
                native(SET_ENTITY_VELOCITY, &[h[0], h[1], f(vx * k), f(vy * k), f(vz)]);
            }
            return;
        }

        let base = if yes(IS_PED_SPRINTING, &h) {
            7.0
        } else if yes(IS_PED_RUNNING, &h) {
            4.5
        } else if yes(IS_PED_WALKING, &h) {
            1.6
        } else {
            0.0
        };
        if base <= 0.0 || hs < 0.5 * base {
            b.integ = 0.0;
            b.ramp = 0.0;
            return;
        }
        let target = base * m;
        b.ground_speed = hs.min(target);
        let ff = (target - base) / PER_UNIT;
        b.integ = (b.integ + INTEGRAL * (target - hs) * DT / PER_UNIT).clamp(-ff, MAX_FORCE);
        b.ramp = (b.ramp + DT / RAMP_TIME).min(1.0);
        let force = ((ff + b.integ) * b.ramp).clamp(0.0, MAX_FORCE);
        if force <= 0.0 {
            return;
        }
        let Some(fw) = native(GET_ENTITY_FORWARD_VECTOR, &h) else { return };
        let [fx, fy, _] = crate::scriptthread::to_v3(&fw);
        let lx = (vx * fy - vy * fx) / hs;
        let ly = (vx * fx + vy * fy) / hs;
        let force_v = crate::scriptthread::v3([lx * force, ly * force, 0.0]);
        let zero = crate::scriptthread::v3([0.0, 0.0, 0.0]);
        // APPLY_FORCE_TO_ENTITY(entity, forceType, force, offset, bone, isDirRel, ignoreUpVec, isForceRel, p12, p13)
        native(
            APPLY_FORCE_TO_ENTITY,
            &[h[0], h[1], 1, force_v[0], force_v[1], zero[0], zero[1], 0, 1, 1, 1, 0, 1],
        );
        b.since_push = 0.0;
    });
}

fn yes(id: u64, h: &[u64; 2]) -> bool {
    native(id, &[h[0], h[1]]).is_some_and(|r| r[0] & 0xff != 0)
}

pub fn shutdown() {
    STEP.store(0, Ordering::Relaxed);
    *BOOST.lock().unwrap_or_else(|p| p.into_inner()) = Boost::default();
}
