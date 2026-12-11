
use crate::locate::Game;
use crate::mem::{ptr_ok, read, read_bytes};
use std::sync::Mutex;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};

const CASH: u32 = 0x7C40_7083;
const SLOT: u32 = 0xF824_8DC6;
const STOCK: i64 = 20_000;
const RAISED: i64 = 0x7FFF_FFFF;
const FILL_FREE: u32 = 1_000_000;

#[derive(Default)]
struct CapLease {
    owned: Option<u64>,
    active: bool,
}

impl CapLease {
    fn update(&mut self, entry: Option<u64>, mut exchange: impl FnMut(u64, i64, i64) -> Option<i64>) {
        if self.owned != entry && let Some(old) = self.owned.take() {
            exchange(old, RAISED, STOCK);
        }
        self.active = false;
        if let Some(at) = entry {
            match exchange(at, STOCK, RAISED) {
                Some(STOCK) => {
                    self.owned = Some(at); // We actually changed this cap.
                    self.active = true;
                }
                Some(RAISED) => self.active = true, // May belong to someone else.
                _ => self.owned = None,
            }
        }
    }
}

static CAP: Mutex<CapLease> = Mutex::new(CapLease { owned: None, active: false });
static NEXT: AtomicU64 = AtomicU64::new(0);

fn find_entry(table: &[u8], slot: u32) -> Option<usize> {
    table.chunks_exact(16).position(|e| u32::from_le_bytes(e[8..12].try_into().unwrap()) == slot)
}

pub fn fill_amount() -> u32 {
    if CAP.lock().unwrap_or_else(|e| e.into_inner()).active { FILL_FREE } else { STOCK as u32 }
}

fn entry_at(g: &Game) -> Option<u64> {
    let (db_p, def_f) = (g.base + g.build.offsets.item_db, g.base + g.build.offsets.item_def);
    let def = crate::gamethread::call(move || unsafe {
        let db = read::<u64>(db_p).filter(|&d| ptr_ok(d))?;
        let f: unsafe extern "system" fn(u64, u32) -> u64 = std::mem::transmute(def_f);
        Some(f(db, CASH))
    })??;
    if !ptr_ok(def) {
        return None;
    }
    let table = read::<u64>(def + 0x40).filter(|&t| ptr_ok(t))?;
    let n = (read::<u16>(def + 0x48)? as usize).min(4096);
    let i = find_entry(&read_bytes(table, n * 16)?, SLOT)?;
    Some(table + i as u64 * 16)
}

fn exchange_cap(at: u64, from: i64, to: i64) -> Option<i64> {
    if !at.is_multiple_of(align_of::<AtomicI64>() as u64) || !crate::mem::is_writable(at, 8) || read::<u32>(at + 8) != Some(SLOT) {
        return None;
    }
    // A check followed by a plain store could overwrite a concurrent cap change.
    let cap = unsafe { AtomicI64::from_ptr(at as *mut i64) };
    Some(cap.compare_exchange(from, to, Ordering::SeqCst, Ordering::SeqCst).unwrap_or_else(|actual| actual))
}

pub fn tick(g: &Game) {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    if now < NEXT.load(Ordering::Relaxed) {
        return;
    }
    NEXT.store(now + 1000, Ordering::Relaxed);
    let want = crate::toggles::is_on(crate::toggles::WALLET);
    if !want {
        restore();
        return;
    }
    let Some(at) = entry_at(g) else {
        CAP.lock().unwrap_or_else(|e| e.into_inner()).active = false;
        return;
    };
    CAP.lock().unwrap_or_else(|e| e.into_inner()).update(Some(at), exchange_cap);
}

pub fn restore() {
    CAP.lock().unwrap_or_else(|e| e.into_inner()).update(None, exchange_cap);
}

const CHARACTER_SLOTS: [u32; 2] = [0xDEA7_1BFA, 0xD07C_7F8D];
const BANKS: u32 = 0x33D9_3B8C;
const ACCOUNT: u32 = 0x00FC_0216;
const BANK_SLOT: u32 = 0x9E5F_7B71;
/// Game's own bank balance getter (BuckMe + savings + residual). Same RVA as Kerosene / VISE on 1.0.2.1.
const BANK_GET: u64 = 0x00B7_C910;

pub static BALANCES: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

fn character_of(all: &[crate::garage::Item], mut p: u64) -> Option<usize> {
    for _ in 0..8 {
        let it = all.iter().find(|i| i.ptr == p)?;
        if let Some(k) = CHARACTER_SLOTS.iter().position(|&s| s == it.slot) {
            return Some(k);
        }
        p = it.parent;
    }
    None
}

fn bank_stacks(all: &[crate::garage::Item]) -> Vec<(u64, i64)> {
    let hash_of = |p: u64| all.iter().find(|i| i.ptr == p).map_or(0, |i| i.hash);
    let accts: Vec<u64> = all.iter().filter(|i| i.hash == ACCOUNT && hash_of(i.parent) == BANKS).map(|i| i.ptr).collect();
    all.iter()
        .filter(|i| i.hash == CASH && i.slot == BANK_SLOT && accts.contains(&i.parent))
        .map(|i| (i.ptr, read::<i64>(i.ptr + 0x18).unwrap_or(0)))
        .collect()
}

/// Sum of checking-account cash stacks only (used to empty them). Prefer [`bank_balance`] for display.
pub(crate) fn bank_total(all: &[crate::garage::Item]) -> i64 {
    bank_stacks(all).iter().map(|x| x.1).sum()
}

/// Bank total as the game counts it (matches ATMs / bank screens).
pub(crate) fn bank_balance(g: &Game) -> i64 {
    let f = g.base + BANK_GET;
    crate::gamethread::call(move || unsafe {
        let get: unsafe extern "system" fn() -> i64 = std::mem::transmute(f);
        get()
    })
    .unwrap_or_else(|| {
        crate::game::player_ped(g).ok().map(|ped| bank_total(&crate::garage::items(g, ped))).unwrap_or(0)
    })
}

pub fn refresh(g: &Game) {
    let Ok(ped) = crate::game::player_ped(g) else { return };
    let all = crate::garage::items(g, ped);
    if all.is_empty() {
        return;
    }
    let mut cash = [0i64; 2];
    for i in all.iter().filter(|i| i.hash == CASH && i.slot == SLOT) {
        if let Some(k) = character_of(&all, i.parent) {
            cash[k] += read::<i64>(i.ptr + 0x18).unwrap_or(0);
        }
    }
    let bank = bank_balance(g);
    *BALANCES.lock().unwrap_or_else(|p| p.into_inner()) = balances_text(cash, bank);
}

fn dollars(n: i64) -> String {
    let neg = if n < 0 { "-" } else { "" };
    let digits = n.unsigned_abs().to_string();
    let mut body = String::new();
    for (i, c) in digits.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            body.push(',');
        }
        body.push(c);
    }
    format!("{neg}${}", body.chars().rev().collect::<String>())
}

pub(crate) fn balances_text(cash: [i64; 2], bank: i64) -> String {
    format!("{} / {} · {} {}", dollars(cash[0]), dollars(cash[1]), crate::lang::tr("bank"), dollars(bank))
}

pub fn empty_bank(g: &Game) -> String {
    let Ok(ped) = crate::game::player_ped(g) else { return "no player".into() };
    let stacks = bank_stacks(&crate::garage::items(g, ped));
    if stacks.is_empty() {
        return "the bank is already empty".into();
    }
    let total: i64 = stacks.iter().map(|x| x.1).sum();
    let failed = stacks.iter().filter(|s| crate::garage::remove_item(g, ped, s.0).is_err()).count();
    crate::nap(std::time::Duration::from_millis(500));
    refresh(g);
    crate::log!("wallet: bank emptied (${total}, {failed} stacks refused)");
    if failed == 0 { format!("bank emptied (${total} gone)") } else { format!("{failed} of {} bank stacks refused", stacks.len()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn entry(max: i64, slot: u32) -> [u8; 16] {
        let mut e = [0u8; 16];
        e[..8].copy_from_slice(&max.to_le_bytes());
        e[8..12].copy_from_slice(&slot.to_le_bytes());
        e
    }
    #[test]
    fn cap_lease_restores_only_its_own_changes() {
        let mut lease = CapLease::default();
        let mut caps = [RAISED, STOCK, 42_000];
        let tick = |lease: &mut CapLease, at, caps: &mut [i64; 3]| lease.update(at, |i, from, to| {
            let slot = &mut caps[i as usize];
            let was = *slot;
            if was == from { *slot = to; }
            Some(was)
        });
        tick(&mut lease, Some(0), &mut caps);
        assert!(lease.active && lease.owned.is_none());
        tick(&mut lease, Some(1), &mut caps);
        tick(&mut lease, Some(1), &mut caps);
        assert_eq!(lease.owned, Some(1));
        tick(&mut lease, Some(2), &mut caps);
        assert!(!lease.active);
        assert_eq!(caps, [RAISED, STOCK, 42_000]);
        tick(&mut lease, Some(1), &mut caps);
        caps[1] = 90_000;
        tick(&mut lease, None, &mut caps);
        tick(&mut lease, None, &mut caps);
        assert_eq!(caps, [RAISED, 90_000, 42_000]);
    }

    #[test]
    fn cap_exchange_requires_matching_value_and_cash_slot() {
        #[repr(C)]
        struct LocalEntry { cap: AtomicI64, slot: u32, pad: u32 }
        let mut row = LocalEntry { cap: AtomicI64::new(STOCK), slot: SLOT, pad: 0 };
        let at = &raw mut row as u64;
        assert_eq!(exchange_cap(at, STOCK, RAISED), Some(STOCK));
        assert_eq!(exchange_cap(at, STOCK, 1), Some(RAISED));
        assert_eq!(row.cap.load(Ordering::SeqCst), RAISED);
        row.slot = 0;
        assert_eq!(exchange_cap(at, RAISED, STOCK), None);
        assert_eq!(row.cap.load(Ordering::SeqCst), RAISED);
        assert_eq!(row.slot, 0);
    }

    #[test]
    fn groups_the_bank_balance() {
        assert_eq!(dollars(0), "$0");
        assert_eq!(dollars(20_000), "$20,000");
        assert_eq!(dollars(400_000), "$400,000");
        assert_eq!(dollars(1_000_000), "$1,000,000");
        assert_eq!(dollars(-1500), "-$1,500");
        assert_eq!(balances_text([20_000, 0], 400_000), "$20,000 / $0 · bank $400,000");
        assert_eq!(balances_text([0, 1_500], 0), "$0 / $1,500 · bank $0");
    }
    #[test]
    fn finds_slot() {
        let t = [entry(400_000, 0x9E5F_7B71), entry(20_000, SLOT), entry(-1, 0xCE54_8CF5)].concat();
        assert_eq!(find_entry(&t, SLOT), Some(1));
        assert_eq!(find_entry(&t, 1), None);
        assert_eq!(find_entry(&t[..40], SLOT), Some(1));
        assert_eq!(find_entry(&[], SLOT), None);
    }
    #[test]
    fn walks_items() {
        use crate::garage::Item;
        let it = |ptr, hash, parent, slot| Item { ptr, hash, parent, slot };
        let all = [it(1, 0x48C5_8E62, 0, 0), it(2, 0x4F31_C2D3, 1, CHARACTER_SLOTS[1]), it(3, 0x7B78_A969, 2, 0), it(4, 0xED7F_9A66, 3, 0), it(5, CASH, 4, SLOT), it(6, BANKS, 1, 0), it(7, ACCOUNT, 6, 0), it(8, CASH, 7, BANK_SLOT), it(9, CASH, 6, BANK_SLOT), it(10, CASH, 7, 0xCE54_8CF5), it(11, 0x1111_1111, 7, 0), it(12, CASH, 11, 1)];
        assert_eq!(character_of(&all, 4), Some(1));
        assert_eq!(character_of(&all, 7), None);
        assert_eq!(bank_stacks(&all).iter().map(|x| x.0).collect::<Vec<_>>(), [8]);
    }
}
