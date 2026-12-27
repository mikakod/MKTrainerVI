
use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE_READWRITE, PAGE_EXECUTE_WRITECOPY,
    PAGE_READWRITE, PAGE_WRITECOPY, VirtualQuery,
};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

const MAX_READ_BYTES: usize = 512 << 20;

pub fn read_bytes(at: u64, len: usize) -> Option<Vec<u8>> {
    if len > MAX_READ_BYTES {
        return None;
    }
    let mut buf = Vec::new();
    buf.try_reserve_exact(len).ok()?;
    buf.resize(len, 0);
    let mut got = 0usize;
    let ok = unsafe {
        ReadProcessMemory(GetCurrentProcess(), at as *const _, buf.as_mut_ptr().cast(), len, &mut got)
    };
    (ok != 0 && got == len).then_some(buf)
}

/// # Safety
/// Every bit pattern must be valid for this type. Copy alone also permits
/// references, bools and enums with invalid representations.
pub(crate) unsafe trait ReadValue: Copy {}
macro_rules! read_values {
    ($($t:ty),*) => { $(unsafe impl ReadValue for $t {})* };
}
read_values!(u8, u16, u32, u64, usize, i8, i16, i32, i64, isize, f32, f64);
unsafe impl<T: ReadValue, const N: usize> ReadValue for [T; N] {}

pub fn read<T: ReadValue>(at: u64) -> Option<T> {
    if size_of::<T>() > MAX_READ_BYTES {
        return None;
    }
    let mut buf = std::mem::MaybeUninit::<T>::uninit();
    let mut got = 0usize;
    let ok = unsafe {
        ReadProcessMemory(GetCurrentProcess(), at as *const _, buf.as_mut_ptr().cast(), size_of::<T>(), &mut got)
    };
    (ok != 0 && got == size_of::<T>()).then(|| unsafe { buf.assume_init() })
}

// Only cache a single block within this scan. Never read beyond the pool or
// treat an unreadable block as empty. Unlocked callers recheck live candidates.
pub(crate) fn pool_candidates<const RECHECK: bool>(
    flags: u64, count: u32, mask: u32,
) -> impl Iterator<Item = u64> {
    const BLOCK: u64 = 64;
    let end = u64::from(count.min(65536));
    let mut block = None;
    let mut occupied = 0;
    (0..end).filter(move |&i| {
        let offset = i % BLOCK;
        if offset == 0 {
            // Dense unlocked blocks save few calls. Use individual reads for
            // the next block until at least a quarter of slots are empty.
            let dense = RECHECK && occupied > BLOCK * 3 / 4;
            occupied = 0;
            block = if !dense && end - i >= BLOCK {
                read::<[u32; BLOCK as usize]>(flags + i * 4)
            } else {
                None
            };
        }
        if let Some(values) = &block {
            if values[offset as usize] & mask != mask {
                return false;
            }
            if !RECHECK {
                return true;
            }
        }
        let live = read::<u32>(flags + i * 4).unwrap_or(0) & mask == mask;
        if RECHECK && live {
            occupied += 1;
        }
        live
    })
}

pub fn ptr_ok(at: u64) -> bool {
    at >= 0x1_0000 && (at >> 47) == 0 && (at & 3) == 0
}

pub fn is_writable(at: u64, len: usize) -> bool {
    if at < 0x1_0000 || (at >> 47) != 0 || len == 0 {
        return false;
    }
    let Some(end) = at.checked_add(len as u64) else { return false };
    if end > 1 << 47 { return false; }
    let mut cur = at;
    while cur < end {
        let mut mbi: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        if unsafe { VirtualQuery(cur as *const _, &mut mbi, size_of::<MEMORY_BASIC_INFORMATION>()) } == 0 {
            return false;
        }
        // Reject guard pages and unexpected modifiers even on writable mappings.
        if mbi.State != MEM_COMMIT || !matches!(mbi.Protect, PAGE_READWRITE | PAGE_WRITECOPY | PAGE_EXECUTE_READWRITE | PAGE_EXECUTE_WRITECOPY) {
            return false;
        }
        let Some(next) = (mbi.BaseAddress as u64).checked_add(mbi.RegionSize as u64) else {
            return false;
        };
        if next <= cur {
            return false;
        }
        cur = next;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writable_requires_a_valid_nonempty_range() {
        let mut data = [0u8; 32];
        let at = data.as_mut_ptr() as u64;
        assert!(is_writable(at + 1, 31));
        assert!(!is_writable(at, 0));
        assert!(!is_writable(0, 4));
        assert!(!is_writable(at, usize::MAX));
        assert!(!is_writable((1 << 47) - 4, 8));
    }

    #[test]
    fn stack_read_succeeds_and_null_fails() {
        let val: u64 = 0x1234_5678_9abc_def0;
        assert_eq!(read::<u64>(&val as *const u64 as u64), Some(val));
        assert_eq!(read::<u64>(0), None);
    }
}
