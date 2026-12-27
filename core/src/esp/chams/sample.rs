//! Script-thread only. Resolve named bones per NPC, never assume that two
//! skeletons use the same indices. Keep at most one async ray per body zone.
use super::super::{IS_PED_DEAD_OR_DYING, IS_PED_HUMAN, camera, dot, sub};
use crate::locate::Game;
use crate::scriptthread::{PLAYER_PED_ID, handle_of, native, to_v3, v3};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

const IS_PED_A_PLAYER: u64 = 0x7393_4974_EDAC_B3CB;
const IS_ENTITY_OCCLUDED: u64 = 0x7B9B_A9DB_EBFE_7717;
const GET_ENTITY_BONE_INDEX_BY_NAME: u64 = 0x3893_EDB1_4535_7016;
const GET_WORLD_POSITION_OF_ENTITY_BONE: u64 = 0xCB97_E35A_7D30_5AF1;
const START_SHAPE_TEST_LOS_PROBE: u64 = 0xC22B_06F1_8116_0A27;
const GET_SHAPE_TEST_RESULT: u64 = 0xAEF7_04E2_1217_5383;

pub(super) const MAX_AGE: Duration = Duration::from_millis(200);
pub(super) type Key = (u64, u32, u64); // pool address, generation, archetype
pub(super) type Vec3 = [f32; 3];
pub(super) type Bones = [u32; 13];
pub(super) type Pose = [Vec3; 13];
type Handle = [u64; 2];


fn bone_indices(h: Handle) -> Option<Bones> {
    static NAMES: OnceLock<Bones> = OnceLock::new();
    let names = NAMES.get_or_init(|| [
        "skel_head",
        "skel_l_upperarm", "skel_l_forearm", "skel_l_hand",
        "skel_r_upperarm", "skel_r_forearm", "skel_r_hand",
        "skel_l_thigh", "skel_l_calf", "skel_l_foot",
        "skel_r_thigh", "skel_r_calf", "skel_r_foot",
    ].map(crate::garage::joaat));
    let mut indices = [0; 13];
    for (i, &hash) in names.iter().enumerate() {
        let index = native(GET_ENTITY_BONE_INDEX_BY_NAME, &[h[0], h[1], u64::from(hash)])?[0] as u32;
        if index >= 4096 || indices[..i].contains(&index) {
            return None;
        }
        indices[i] = index;
    }
    Some(indices)
}

pub(super) fn distance2(a: Vec3, b: Vec3) -> f32 {
    let d = sub(a, b);
    dot(d, d)
}

fn midpoint(a: Vec3, b: Vec3) -> Vec3 {
    std::array::from_fn(|i| (a[i] + b[i]) * 0.5)
}

// Some models or LODs may not supply a pose. Reject missing, collapsed or
// implausibly stretched joints instead of drawing to the world origin.
fn zones(p: &Pose, origin: Vec3) -> Option<[Vec3; 3]> {
    let shoulders = midpoint(p[1], p[4]);
    let hips = midpoint(p[7], p[10]);
    let valid = p.iter().all(|&v| distance2(v, origin) < 2.5 * 2.5)
        && (0.08..1.7).contains(&distance2(p[0], hips))
        && (0.03..0.7).contains(&distance2(p[1], p[4]))
        && (0.03..1.0).contains(&distance2(shoulders, hips))
        && [1, 4, 7, 10].into_iter().all(|i| {
            (0.005..0.65).contains(&distance2(p[i], p[i + 1]))
                && (0.005..0.65).contains(&distance2(p[i + 1], p[i + 2]))
        });
    let chest = midpoint(shoulders, midpoint(shoulders, hips));
    let lower = midpoint(hips, midpoint(p[8], p[11]));
    valid.then_some([p[0], chest, lower])
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Ray {
    Waiting(u32),
    Done(bool),
    Invalid,
}

impl Ray {
    fn start(from: Vec3, to: Vec3, me: Handle) -> Self {
        let [a, b] = v3(from);
        let [c, d] = v3(to);
        // Same camera trace mask and player exclusion as the Kerosene
        // reference, using the non-blocking native.
        match native(START_SHAPE_TEST_LOS_PROBE, &[a, b, c, d, u32::MAX.into(), me[0], me[1], 7]) {
            Some([id, ..]) if !matches!(id as u32, 0 | u32::MAX) => Self::Waiting(id as u32),
            _ => Self::Invalid,
        }
    }

    fn result(self, status: u32, hit: bool, entity: Handle, target: Handle) -> Self {
        match status {
            1 => self,
            2 => Self::Done(!hit || entity == target),
            _ => Self::Invalid,
        }
    }

    fn poll(&mut self, target: Handle) {
        let Self::Waiting(id) = *self else { return };
        // The native writes packed vectors and two-cell handles to aligned
        // outputs during this call. No pointers survive the native invocation.
        #[repr(C, align(16))]
        struct Out([u64; 2]);
        let [mut hit, mut end, mut normal, mut entity] = [const { Out([0; 2]) }; 4];
        let status = native(GET_SHAPE_TEST_RESULT, &[
            u64::from(id), hit.0.as_mut_ptr() as u64, end.0.as_mut_ptr() as u64,
            normal.0.as_mut_ptr() as u64, entity.0.as_mut_ptr() as u64, 0,
        ]).map_or(0, |r| r[0] as u32);
        *self = self.result(status, hit.0[0] & 0xff != 0, entity.0, target);
    }
}

pub(super) struct Survey {
    pub(super) key: Key,
    pub(super) bones: Bones,
    handle: Handle,
    pub(super) origin: Vec3,
    pub(super) pose: Pose,
    rays: [Ray; 3],
    pub(super) entity_visible: Option<bool>,
    pub(super) started: Instant,
}

fn can_highlight(id: Handle, me: Handle, player: bool, partner: bool) -> bool {
    // The secondary lead can also be flagged as a player. Recheck control
    // here because the player may have switched since ESP classified them.
    id[0] != 0 && me[0] != 0 && id != me && (!player || partner)
}

impl Survey {
    pub(super) fn start(g: &Game, key: Key, cached: Option<Bones>, partner: bool, need_visibility: bool) -> Option<Self> {
        let (ptr, generation, arch) = key;
        if crate::spawn::entity_generation(g, 3, ptr)? != generation
            || crate::mem::read::<u64>(ptr + 0x20)? != arch
        {
            return None;
        }
        let h = handle_of(g.base, ptr);
        if !crate::world::entity_exists(h)
            || native(IS_PED_HUMAN, &h)?[0] & 0xff == 0
            || native(IS_PED_DEAD_OR_DYING, &[h[0], h[1], 1])?[0] & 0xff != 0
        {
            return None;
        }
        let [a, b, ..] = native(PLAYER_PED_ID, &[])?;
        if !can_highlight(h, [a, b], native(IS_PED_A_PLAYER, &h)?[0] & 0xff != 0, partner) {
            return None;
        }
        let origin = crate::game::world_position(ptr)?;
        let bones = cached.or_else(|| bone_indices(h))?;
        let mut pose = [[0.0; 3]; 13];
        for (joint, index) in pose.iter_mut().zip(bones) {
            *joint = to_v3(&native(GET_WORLD_POSITION_OF_ENTITY_BONE, &[h[0], h[1], u64::from(index)])?);
        }
        let points = zones(&pose, origin)?;
        let rays = if crate::scriptthread::has_native(GET_SHAPE_TEST_RESULT)
            && let Some(cam) = camera(g)
            && cam.pos.iter().all(|x| x.is_finite())
        {
            points.map(|end| Ray::start(cam.pos, end, [a, b]))
        } else {
            [Ray::Invalid; 3]
        };
        // Keep a validated pose usable when the async probes are unavailable
        // or never finish. Don't query the whole entity on every healthy update.
        let entity_visible = if need_visibility || rays.contains(&Ray::Invalid) {
            native(IS_ENTITY_OCCLUDED, &h).map(|r| r[0] & 0xff == 0)
        } else {
            None
        };
        Some(Self { key, bones, handle: h, origin, pose, rays, entity_visible, started: Instant::now() })
    }

    pub(super) fn fresh(&self) -> bool {
        self.started.elapsed() <= MAX_AGE
    }

    pub(super) fn poll(&mut self) {
        for ray in &mut self.rays {
            ray.poll(self.handle);
        }
    }

    pub(super) fn pending(&self) -> bool {
        self.rays.iter().any(|r| matches!(r, Ray::Waiting(_)))
    }

    pub(super) fn visible(&self) -> [Option<bool>; 3] {
        self.rays.map(|r| match r {
            Ray::Done(visible) => Some(visible),
            Ray::Invalid | Ray::Waiting(_) => None,
        })
    }

    #[cfg(test)]
    pub(super) fn simulated(key: Key, started: Instant, visible: [Option<bool>; 3]) -> Self {
        Self {
            key, started, bones: [0; 13], handle: [1, 0], origin: [0.; 3], pose: [[0.; 3]; 13], entity_visible: None,
            rays: visible.map(|v| v.map_or(Ray::Waiting(1), Ray::Done)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_partner_can_be_player_flagged_but_never_controlled() {
        let me = [1, 7];
        assert!(can_highlight([2, 9], me, true, true));
        assert!(can_highlight([3, 9], me, false, false));
        assert!(!can_highlight([3, 9], me, true, false));
        assert!(!can_highlight(me, me, true, true));
        assert!(!can_highlight(me, me, false, true));
        assert!(!can_highlight([2, 9], [0, 0], true, true));
    }

    #[test]
    fn trace_only_treats_a_clear_path_or_the_target_as_visible() {
        let ray = Ray::Waiting(5);
        let target = [42, 123];
        assert_eq!(ray.result(1, false, [0; 2], target), ray);
        assert_eq!(ray.result(0, false, [0; 2], target), Ray::Invalid);
        assert_eq!(ray.result(2, false, [0; 2], target), Ray::Done(true));
        assert_eq!(ray.result(2, true, target, target), Ray::Done(true));
        assert_eq!(ray.result(2, true, [42, 456], target), Ray::Done(false));
        assert_eq!(ray.result(2, true, [0; 2], target), Ray::Done(false));
    }

    #[test]
    fn separate_body_samples_and_invalid_skeletons() {
        let mut p = [
            [0., 0., 0.75], [-0.2, 0., 0.5], [-0.3, 0., 0.25], [-0.3, 0.1, 0.],
            [0.2, 0., 0.5], [0.3, 0., 0.25], [0.3, 0.1, 0.],
            [-0.1, 0., 0.], [-0.1, 0., -0.4], [-0.1, 0., -0.8],
            [0.1, 0., 0.], [0.1, 0., -0.4], [0.1, 0., -0.8],
        ];
        let [head, chest, lower] = zones(&p, [0.; 3]).unwrap();
        assert_eq!([head[2], chest[2], lower[2]], [0.75, 0.375, -0.2]);
        assert!(zones(&p, [300.; 3]).is_none());
        assert!(zones(&[[0.; 3]; 13], [0.; 3]).is_none());
        p[2][2] = f32::NAN;
        assert!(zones(&p, [0.; 3]).is_none());
    }
}
