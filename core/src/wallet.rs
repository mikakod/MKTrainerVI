
use crate::fingerprint::Fingerprint;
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

fn accounts(all: &[crate::garage::Item]) -> Vec<u64> {
    all.iter().filter(|i| i.hash == ACCOUNT && all.iter().any(|p| p.ptr == i.parent && p.hash == BANKS))
        .map(|i| i.ptr).collect()
}

// Bank currency path and synchronous visitor ABI documented in Kerosene's wallet.cpp.
// Keep only the first cash stack (checking). Later matches may be savings.
#[repr(C, align(16))]
struct BankVisitor {
    payload: [u64; 10],
    invoke: extern "system" fn(*const u64, u64, u32) -> u32,
    copy: u64,
    destroy: u64,
}

extern "system" fn visit_bank(payload: *const u64, element: u64, variant: u32) -> u32 {
    if !ptr_ok(element) { return 0; }
    let Some(list) = read::<u64>(element + 8).filter(|&p| ptr_ok(p)) else { return 1 };
    let Some(count) = read::<u16>(element + 16).filter(|&n| n != 0) else { return 1 };
    unsafe {
        let result = *payload as *mut u64;
        if *result != 0 { return 0; }
        let lookup: extern "system" fn(u64, u16, u32, u32) -> u64 = std::mem::transmute(*payload.add(1));
        *result = lookup(list, count, CASH, variant);
        u32::from(*result == 0)
    }
}

fn checking_stack(base: u64, inv: u64) -> Option<u64> {
    for (offset, prefix) in [
        (0x0012_9270, Fingerprint::<8>::new("42026ee2056536adf9ff32b02851f14b9c6eb77f296afca0a7b053efd6effbb3")),
        (0x0333_8d40, Fingerprint::<8>::new("d6cb3c2e1575fc3b9b8dafa0f3ac07c07ae9e78c2a2262432453e386c31a98ea")),
        (0x02eb_7360, Fingerprint::<8>::new("3eb2569bd3f98b83b19844151aeb65f0aad8c1e6c80e3fcee72f8ca98a255a24")),
        (0x02eb_6ca0, Fingerprint::<8>::new("6f799aa62415bce02ddf0c50f989d71e480b49785192d43a5436024cef454489")),
        (0x008d_04c0, Fingerprint::<8>::new("b45f2aee25b6048b44708a65bd58d6a6414f0a5ee127c61fb70204b9dc6bd58b")),
        (0x4380, Fingerprint::<8>::new("ff8427e5ad24eb18ee67b63cfd16bf1b0ff8b4588b33f102a592a92dc4a0f889")),
    ] {
        prefix.read(base + offset)?;
    }
    let mut stack = 0u64;
    let mut visitor = BankVisitor {
        payload: [0; 10], invoke: visit_bank, copy: base + 0x008d_04c0, destroy: base + 0x4380,
    };
    visitor.payload[0] = &raw mut stack as u64;
    visitor.payload[1] = base + 0x02eb_6ca0;
    unsafe {
        let ready: extern "system" fn(u32, u64) -> u32 = std::mem::transmute(base + 0x0012_9270);
        let currency: extern "system" fn(u32) -> u64 = std::mem::transmute(base + 0x0333_8d40);
        let walk: extern "system" fn(u64, u64, *mut BankVisitor) = std::mem::transmute(base + 0x02eb_7360);
        if ready(read(inv + 12)?, read(inv + 16)?) == 0 { return None; }
        let def = currency(BANK_PATHSET);
        if !ptr_ok(def) { return None; }
        walk(inv, def, &mut visitor);
    }
    ptr_ok(stack).then_some(stack)
}

const MAX_BANK: i64 = 999_999_999;
const FILL_TARGET: i64 = 400_000;

// VISE's PATHSET_PLAYER_CURRENCY_BANK: the bucket hash the game's own
// resolver walks for BuckMe (Kerosene's kBucketHash[1]).
const BANK_PATHSET: u32 = 0x545A_A73A;

#[derive(Clone, Copy)]
pub(crate) enum Deposit { Fill, Add(i64) }

impl Deposit {
    fn target(self, before: i64) -> Result<i64, &'static str> {
        if !(0..=MAX_BANK).contains(&before) { return Err("Bank balance outside supported range"); }
        match self {
            Self::Fill if before >= FILL_TARGET => Err("Bank already at or above $400,000"),
            Self::Fill => Ok(FILL_TARGET),
            Self::Add(n) if n <= 0 => Err("Enter a positive dollar amount"),
            Self::Add(n) if n > MAX_BANK - before => Err("Deposit would exceed $999,999,999"),
            Self::Add(n) => Ok(before + n),
        }
    }
}

// All bank changes must go through inventory. A direct quantity edit
// changes the getter immediately without submitting anything to the game.
fn submit_deposit(
    request: Deposit, before: i64, submit: impl FnOnce(i64) -> Result<(), String>,
) -> Result<i64, String> {
    let target = request.target(before)?;
    submit(target - before)?;
    Ok(target)
}

// Kerosene's BuckMe lookup identifies checking by the first cash result
// on the bank currency path. Only the flat inventory needs the creation
// slot as proof of membership, in addition to the account ancestry.
enum CheckingCash {
    BankPath(u64),
    Inventory(u64),
}

impl CheckingCash {
    fn destination(&self) -> Result<(u64, u32), &'static str> {
        let ptr = match *self {
            Self::BankPath(p) | Self::Inventory(p) => p,
        };
        if !ptr_ok(ptr) { return Err("Invalid bank item"); }
        let def = read::<u64>(ptr + 0x38).filter(|&p| ptr_ok(p)).ok_or("Bank item definition unavailable")?;
        if read::<u32>(def + 8) != Some(CASH) { return Err("Bank item is not cash"); }
        let slot = read::<u32>(ptr + 0x40).ok_or("Bank slot unreadable")?;
        if slot == SLOT { return Err("Bank lookup returned wallet cash"); }
        if matches!(self, Self::Inventory(_)) && slot != BANK_SLOT {
            return Err("Checking slot changed");
        }
        let parent = read::<u64>(ptr + 0x30).filter(|&p| ptr_ok(p)).ok_or("Bank parent unavailable")?;
        if parent == ptr || slot == 0 { return Err("Invalid checking destination"); }
        Ok((parent, slot))
    }
}

fn deposit(g: &Game, ped: u64, request: Deposit) -> Result<(i64, i64), String> {
    if crate::game::player_ped(g).ok() != Some(ped) { return Err("Player changed".into()); }
    let inv = crate::garage::inventory(g, ped);
    if !ptr_ok(inv) { return Err("Inventory unavailable".into()); }
    let before = live_bank_balance(g).ok_or("Bank balance unavailable")?;
    let target = submit_deposit(request, before, |delta| {
        // The game's own credit sequence, resolved under the bank pathset, so
        // the destination is the checking container the resolver would pick.
        match crate::garage::credit_pathset(g, ped, BANK_PATHSET, CASH, delta) {
            Ok(Some(id)) => {
                crate::log!("bank: transaction {id:#x}, delta {delta}, before {before}");
                Ok(())
            }
            Ok(None) => {
                // Nothing was submitted: fall back to the explicit container
                // and slot, which the game accepts for a first stack.
                let (parent, slot) = explicit_destination(g, ped, before)?;
                let id = crate::garage::create_stack(g, ped, parent, slot, CASH, delta)?;
                crate::log!("bank: transaction {id:#x} fallback, slot {slot:#x}, delta {delta}, before {before}");
                Ok(())
            }
            Err(e) => {
                crate::log!("bank: error {e}");
                Err(e)
            }
        }
    })?;
    Ok((before, target))
}

// The explicit container and slot of checking cash, used only when the
// resolver reports no destination. Only the flat inventory needs the creation
// slot as proof of membership, in addition to the account ancestry.
fn explicit_destination(g: &Game, ped: u64, before: i64) -> Result<(u64, u32), String> {
    let inv = crate::garage::inventory(g, ped);
    if !ptr_ok(inv) { return Err("Inventory unavailable".into()); }
    if let Some(ptr) = checking_stack(g.base, inv) {
        return CheckingCash::BankPath(ptr).destination().map_err(Into::into);
    }
    let all = crate::garage::checked_items(g, ped)?;
    let accts = accounts(&all);
    let [account] = accts.as_slice() else { return Err("Checking account unavailable".into()) };
    let mut matches = all.iter().filter(|i| i.parent == *account && i.hash == CASH && i.slot == BANK_SLOT);
    match (matches.next(), matches.next()) {
        (Some(item), None) => CheckingCash::Inventory(item.ptr).destination().map_err(Into::into),
        (None, None) if before == 0 => Ok((*account, BANK_SLOT)),
        (None, None) => Err("Could not locate checking cash".into()),
        _ => Err("Multiple checking stacks found".into()),
    }
}

pub(crate) fn change_bank(g: &Game, request: Deposit) -> String {
    let Ok(ped) = crate::game::player_ped(g) else { return "No player".into() };
    let game = *g;
    let (before, target) = match crate::gamethread::call_if_pending(move || deposit(&game, ped, request)) {
        Some(Ok(change)) => change,
        Some(Err(e)) => {
            crate::log!("bank: error {e}");
            return e;
        }
        None => {
            crate::log!("bank: error request timed out");
            return "Bank request timed out, check balance".into();
        }
    };
    // Allow inventory processing on subsequent frames. Never resubmit on
    // a slow acknowledgement or treat the partial inventory sum as confirmation.
    let result = confirm_deposit(before, target, |ms| {
        if !crate::nap(std::time::Duration::from_millis(ms)) ||
            crate::game::player_ped(g).ok() != Some(ped) {
            return Err("Bank check interrupted");
        }
        live_bank_balance(g).ok_or("Bank balance unavailable")
    });
    crate::log!("bank: expected {target}, result {result:?}");
    refresh(g);
    match result {
        Err(reason) => format!("{reason}, check bank"),
        Ok(after) if after == target => format!("Live bank {} -> {}", dollars(before), dollars(after)),
        Ok(after) if after == before => format!("Bank unchanged at {}", dollars(before)),
        Ok(after) => format!("Bank {}, expected {}", dollars(after), dollars(target)),
    }
}

// Read only. A second submission could duplicate a late deposit.
fn confirm_deposit(before: i64, target: i64, mut sample: impl FnMut(u64) -> Result<i64, &'static str>) -> Result<i64, &'static str> {
    let mut after = before;
    for ms in [500, 250, 500, 750, 1000] {
        after = sample(ms)?;
        if after == target { break; }
    }
    Ok(after)
}

fn bank_stacks(all: &[crate::garage::Item]) -> Vec<(u64, i64)> {
    let accts = accounts(all);
    all.iter()
        .filter(|i| i.hash == CASH && i.slot == BANK_SLOT && accts.contains(&i.parent))
        .map(|i| (i.ptr, read::<i64>(i.ptr + 0x18).unwrap_or(0)))
        .collect()
}

/// Sum of checking-account cash stacks only (used to empty them). Prefer [`bank_balance`] for display.
pub(crate) fn bank_total(all: &[crate::garage::Item]) -> i64 {
    bank_stacks(all).iter().map(|x| x.1).sum()
}

fn live_bank_balance(g: &Game) -> Option<i64> {
    let f = g.base + BANK_GET;
    crate::gamethread::call(move || unsafe {
        let get: unsafe extern "system" fn() -> i64 = std::mem::transmute(f);
        get()
    })
}

pub(crate) fn bank_balance(g: &Game) -> i64 {
    live_bank_balance(g).unwrap_or_else(|| {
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

pub(crate) fn dollars(n: i64) -> String {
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

fn checking_removals(all: &[crate::garage::Item], balance: i64) -> Option<Vec<crate::garage::ItemSelection>> {
    let accts = accounts(all);
    let [account] = accts.as_slice() else { return None };
    if !(1..=MAX_BANK).contains(&balance) { return None; }
    let mut remaining = balance;
    let mut plan = Vec::new();
    for &item in all.iter().filter(|i| i.hash == CASH && i.slot == BANK_SLOT && i.parent == *account) {
        let stack = crate::garage::ItemSelection::capture(item)?;
        if !(1..=remaining).contains(&stack.count) { return None; }
        remaining -= stack.count;
        plan.push(stack);
    }
    (remaining == 0).then_some(plan)
}

pub fn empty_bank(g: &Game) -> String {
    let Ok(ped) = crate::game::player_ped(g) else { return "no player".into() };
    let Some(total) = live_bank_balance(g) else { return "Bank balance unavailable".into() };
    if total == 0 { return "the bank is already empty".into(); }
    let Ok(all) = crate::garage::checked_items(g, ped) else { return "Inventory unavailable".into() };
    let Some(stacks) = checking_removals(&all, total) else {
        return "Checking balance could not be verified. No changes made.".into();
    };
    for (done, &stack) in stacks.iter().enumerate() {
        if let Err(why) = crate::garage::remove_item(g, ped, stack) {
            return format!("{why} ({done}/{} removals submitted). Check the balance.", stacks.len());
        }
    }
    if !crate::nap(std::time::Duration::from_millis(500)) || crate::game::player_ped(g).ok() != Some(ped) {
        return "Bank check interrupted".into();
    }
    refresh(g);
    if live_bank_balance(g) == Some(0) {
        format!("bank emptied (${total} gone)")
    } else {
        "Bank change unconfirmed. Check the balance before retrying.".into()
    }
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
    fn bank_path_accepts_alternate_slot_but_inventory_stays_strict() {
        // Exercise the real memory checks with a local item and definition.
        let mut def = [0u32; 3];
        def[2] = CASH;
        let mut item = [0u64; 9];
        let parent = def.as_ptr() as u64;
        item[6] = parent;
        item[7] = def.as_ptr() as u64;
        item[8] = 0x1234_5678;
        let ptr = item.as_mut_ptr() as u64;
        let native = CheckingCash::BankPath(ptr);
        let fallback = CheckingCash::Inventory(ptr);
        assert_eq!(native.destination(), Ok((parent, 0x1234_5678)));
        assert!(fallback.destination().is_err());
        item[8] = BANK_SLOT.into();
        assert_eq!(fallback.destination(), Ok((parent, BANK_SLOT)));
        item[8] = SLOT.into();
        assert!(native.destination().is_err());
        item[8] = BANK_SLOT.into();
        def[2] = 0;
        assert!(native.destination().is_err());
        std::hint::black_box((item, def));
    }

    #[test]
    fn bank_confirmation_handles_delays_and_timeouts() {
        let mut samples = [100, 100, 200].into_iter();
        assert_eq!(confirm_deposit(100, 200, |_| Ok(samples.next().unwrap())), Ok(200));
        let mut elapsed = 0;
        assert_eq!(confirm_deposit(100, 200, |ms| { elapsed += ms; Ok(100) }), Ok(100));
        assert_eq!(elapsed, 3000);
        assert_eq!(confirm_deposit(100, 200, |_| Err("interrupted")), Err("interrupted"));
    }

    #[test]
    fn deposits_submit_only_the_increment_each_time() {
        let mut total = 150;
        let mut sent = Vec::new();
        for amount in [10_000, 50_000, 10_000, 10_000, 10_000] {
            total = submit_deposit(Deposit::Add(amount), total, |delta| {
                sent.push(delta);
                Ok(())
            }).unwrap();
        }
        assert_eq!(total, 90_150);
        assert_eq!(sent, [10_000, 50_000, 10_000, 10_000, 10_000]);
        assert_eq!(submit_deposit(Deposit::Fill, total, |delta| {
            assert_eq!(delta, 309_850);
            Ok(())
        }), Ok(FILL_TARGET));
        assert!(submit_deposit(Deposit::Add(1), total, |_| Err("refused".into())).is_err());
        assert!(submit_deposit(Deposit::Fill, FILL_TARGET, |_| panic!()).is_err());
        assert_eq!(Deposit::Fill.target(0), Ok(400_000));
        assert!(Deposit::Fill.target(500_000).is_err());
        assert!(Deposit::Add(0).target(0).is_err());
        assert!(Deposit::Add(i64::MAX).target(1).is_err());
        assert_eq!(Deposit::Add(1).target(MAX_BANK-1), Ok(MAX_BANK));
        assert_eq!(std::mem::offset_of!(BankVisitor, invoke), 0x50);
    }
    #[test]
    fn bank_removal_requires_an_exact_readable_checking_balance() {
        use crate::garage::Item;
        let def = [0u64, u64::from(CASH)];
        let mut row = [0u64, 0, 0, 150, 42, 0, 2, def.as_ptr() as u64, u64::from(BANK_SLOT)];
        let mut all = vec![
            Item { ptr: 1, hash: BANKS, parent: 0, slot: 0 },
            Item { ptr: 2, hash: ACCOUNT, parent: 1, slot: 0 },
            Item { ptr: row.as_ptr() as u64, hash: CASH, parent: 2, slot: BANK_SLOT },
            Item { ptr: 3, hash: CASH, parent: 2, slot: 0xCE54_8CF5 },
        ];
        let plan = checking_removals(&all, 150).unwrap();
        assert_eq!(plan.len(), 1);
        for balance in [-1, 0, 149, 151, i64::MAX] {
            assert!(checking_removals(&all, balance).is_none());
        }
        row[4] = 0;
        assert!(checking_removals(&all, 150).is_none());
        row[4] = 43;
        assert_ne!(checking_removals(&all, 150).unwrap(), plan);
        all.push(Item { ptr: 4, hash: ACCOUNT, parent: 1, slot: 0 });
        assert!(checking_removals(&all, 150).is_none());
        std::hint::black_box((&row, &def));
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
