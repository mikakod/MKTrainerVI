//! Identify the person actually present in the ESP scan. Story missions can
//! clear the character-switch partner while both leads are still nearby.
use super::{Ent, sample::Key};
use crate::scriptthread::{handle_of, native};
use std::sync::Mutex;

type Handle = [u64; 2];
const GET_CURRENT_PLAYER_ID: u64 = 0x726F_FB79_50D1_EB82;
const GET_PERSCHAR_INDEX_FROM_PED_INDEX: u64 = 0xC2AF_EF69_CD5E_1C47;
const GET_PERSCHAR_INFO_HASH: u64 = 0xE14D_40F7_F7B2_B95D;
const LUCIA_MODEL: u64 = 0x6b13_b6b4_3f95_9856;
const JASON_MODEL: u64 = 0xfbf1_dae4_1545_b75d;


#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::esp) enum Partner {
    Jason,
    Lucia,
}

impl Partner {
    pub(super) fn for_lead(active: usize) -> Option<Self> {
        match active {
            0 => Some(Self::Lucia),
            1 => Some(Self::Jason),
            _ => None,
        }
    }

    fn from_record(hash: u32) -> Option<Self> {
        match hash {
            0xd058_819f => Some(Self::Lucia),
            0x072b_3ff4 => Some(Self::Jason),
            _ => None,
        }
    }
}

// A single hint, never a cached verdict. Only a fresh reverse lookup can
// short-circuit the rest of the crowd, regardless of the switch partner.
#[derive(Clone, Copy)]
struct Hint {
    me: Handle,
    key: Key,
    ped: Handle,
    who: Partner,
}

static LAST: Mutex<Option<Hint>> = Mutex::new(None);

impl Hint {
    fn matches(&self, e: &Ent) -> bool {
        !e.vehicle && self.key == (e.ptr, e.generation, e.arch)
    }
}

pub(in crate::esp) struct PartnerScan {
    me: Handle,
    expected: Option<Partner>,
    secondary: Option<Handle>,
    confirmed: Option<Hint>,
}

impl PartnerScan {
    pub(in crate::esp) fn new(base: u64, me: Handle, ents: &[Ent], guards: &[Handle]) -> Self {
        let active = crate::character::lead().or_else(|| {
            let id = native(GET_CURRENT_PLAYER_ID, &[])?[0] as u32;
            crate::character::LEADS.iter().position(|&lead| lead == id)
        });
        let secondary = crate::player::partner_handle();
        let mut scan = Self { me, expected: active.and_then(Partner::for_lead), secondary, confirmed: None };
        let last = *LAST.lock().unwrap_or_else(|p| p.into_inner());
        scan.confirmed = last.filter(|hint| scan.recheck(hint, ents, guards, |ptr| handle_of(base, ptr), native));
        scan
    }

    fn recheck(
        &self, hint: &Hint, ents: &[Ent], guards: &[Handle],
        handle: impl FnOnce(u64) -> Handle, query: impl Fn(u64, &[u64]) -> Option<[u64; 4]>,
    ) -> bool {
        if self.me != hint.me || self.expected != Some(hint.who) || guards.contains(&hint.ped) {
            return false;
        }
        let Some(e) = ents.iter().find(|e| hint.matches(e)) else { return false };
        crate::player::partner_z_ok(e.pos[2]) && handle(e.ptr) == hint.ped
            && Partner::from_record(Self::record(hint.ped, query)) == Some(hint.who)
    }

    pub(in crate::esp) fn candidate(&self, e: &Ent) -> bool {
        self.confirmed.is_none_or(|hint| hint.matches(e))
    }

    // Script thread only, during the existing 250 ms classification pass.
    pub(in crate::esp) fn identify(&self, e: &Ent, h: Handle, guards: &[Handle]) -> Option<Partner> {
        if let Some(hint) = self.confirmed {
            return (hint.matches(e) && h == hint.ped).then_some(hint.who);
        }
        if e.vehicle || !crate::player::partner_z_ok(e.pos[2]) || guards.contains(&h) {
            return None;
        }
        let record = Self::record(h, native);
        let who = self.resolve(h, record, || {
            use crate::mem::{ptr_ok, read};
            if !ptr_ok(e.arch) {
                return None;
            }
            let key = read::<u64>(e.arch + 0x60)?;
            if !matches!(key, LUCIA_MODEL | JASON_MODEL) || crate::people::spawned_here(e.ptr, h) {
                return None;
            }
            Some(key)
        })?;
        if record != 0 {
            *LAST.lock().unwrap_or_else(|p| p.into_inner()) = Some(Hint {
                me: self.me, key: (e.ptr, e.generation, e.arch), ped: h, who,
            });
        }
        Some(who)
    }

    fn record(h: Handle, query: impl Fn(u64, &[u64]) -> Option<[u64; 4]>) -> u32 {
        let record = query(GET_PERSCHAR_INDEX_FROM_PED_INDEX, &h)
            .filter(|pc| pc[0] != 0)
            .and_then(|pc| query(GET_PERSCHAR_INFO_HASH, &pc[..2]))
            .map_or(0, |r| r[0] as u32);
        record
    }

    fn resolve(&self, h: Handle, record: u32, model: impl FnOnce() -> Option<u64>) -> Option<Partner> {
        if self.me[0] == 0 || h[0] == 0 || h == self.me {
            return None;
        }
        // Read identity from this ped, even when the forward lookup returned
        // a stale handle. Never promote another named story character.
        let who = match record {
            0 if self.secondary == Some(h) && self.expected.is_some() => return self.expected,
            0 => match model()? {
                LUCIA_MODEL => Partner::Lucia,
                JASON_MODEL => Partner::Jason,
                _ => return None,
            },
            hash => Partner::from_record(hash)?,
        };
        self.expected.is_none_or(|expected| who == expected).then_some(who)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_reconfirmed_partner_can_skip_the_crowd() {
        let hint = Hint { me: [5, 6], key: (40, 2, 30), ped: [7, 8], who: Partner::Lucia };
        let mut scan = PartnerScan { me: hint.me, expected: Some(hint.who), secondary: Some([9, 9]), confirmed: None };
        let ent = |ptr| Ent { ptr, generation: 2, arch: 30, vehicle: false, pos: [0.; 3], rows: [[0.; 3]; 3] };
        let mut crowd: Vec<_> = (1..=80).map(ent).collect();
        let record = |id, args: &[u64]| match id {
            GET_PERSCHAR_INDEX_FROM_PED_INDEX if args == hint.ped => Some([19, 23, 0, 0]),
            GET_PERSCHAR_INFO_HASH if args == [19, 23] => Some([0xd058_819f, 0, 0, 0]),
            _ => panic!("unexpected identity lookup"),
        };
        assert!(scan.recheck(&hint, &crowd, &[], |ptr| { assert_eq!(ptr, 40); hint.ped }, record));
        scan.confirmed = Some(hint);
        assert_eq!(crowd.iter().filter(|e| scan.candidate(e)).count(), 1);
        assert_eq!(scan.identify(&crowd[39], hint.ped, &[]), Some(Partner::Lucia));
        assert_eq!(scan.identify(&crowd[39], [7, 9], &[]), None);
        scan.confirmed = None;
        assert!(crowd.iter().all(|e| scan.candidate(e)));
        assert!(!scan.recheck(&hint, &crowd, &[], |_| hint.ped, |_, _| None));
        assert!(!scan.recheck(&hint, &crowd, &[], |_| [7, 9], record));
        assert!(!scan.recheck(&hint, &crowd, &[hint.ped], |_| hint.ped, record));
        scan.me = hint.ped;
        assert!(!scan.recheck(&hint, &crowd, &[], |_| hint.ped, record));
        scan.me = hint.me;
        crowd[39].generation += 1;
        assert!(!scan.recheck(&hint, &crowd, &[], |_| hint.ped, record));
        crowd[39] = ent(40);
        crowd[39].arch += 1;
        assert!(!scan.recheck(&hint, &crowd, &[], |_| hint.ped, record));
    }

    #[test]
    fn resolve_both_leads_from_the_ped_without_a_switch_partner() {
        for (name, who, model) in [
            ("player_lucia", Partner::Lucia, LUCIA_MODEL),
            ("player_jason", Partner::Jason, JASON_MODEL),
        ] {
            let mut scan = PartnerScan { me: [5, 6], expected: None, secondary: None, confirmed: None };
            let ped = [7, 8];
            let query = |id, args: &[u64]| match id {
                GET_PERSCHAR_INDEX_FROM_PED_INDEX if args == ped => Some([19, 23, 0, 0]),
                GET_PERSCHAR_INFO_HASH if args == [19, 23] => Some([u64::from(crate::garage::joaat(name)), 0, 0, 0]),
                _ => panic!("unexpected identity lookup"),
            };
            let record = PartnerScan::record(ped, query);
            assert_eq!(scan.resolve(ped, record, || None), Some(who));
            assert_eq!(scan.resolve(ped, 0, || Some(model)), Some(who));
            scan.expected = Some(who);
            scan.secondary = Some([10, 11]);
            assert_eq!(scan.resolve(ped, record, || None), Some(who));
            assert_eq!(scan.resolve(scan.me, record, || Some(model)), None);
            scan.me = ped;
            assert_eq!(scan.resolve(ped, record, || Some(model)), None);
        }
    }

    #[test]
    fn reject_unrelated_characters_and_copies_of_the_current_lead() {
        let ped = [3, 4];
        let mut scan = PartnerScan { me: [1, 2], expected: Some(Partner::Lucia), secondary: None, confirmed: None };
        assert_eq!(scan.resolve(ped, 0, || Some(JASON_MODEL)), None);
        assert_eq!(scan.resolve(ped, 0, || Some(123)), None);
        scan.secondary = Some(ped);
        assert_eq!(scan.resolve(ped, 0, || None), Some(Partner::Lucia));
        assert_eq!(scan.resolve(ped, 123, || Some(LUCIA_MODEL)), None);
    }
}
