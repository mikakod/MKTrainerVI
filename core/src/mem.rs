
use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE_READWRITE, PAGE_EXECUTE_WRITECOPY, PAGE_GUARD,
    PAGE_NOACCESS, PAGE_READWRITE, PAGE_WRITECOPY, VirtualQuery,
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

pub fn read<T: Copy>(at: u64) -> Option<T> {
    let b = read_bytes(at, size_of::<T>())?;
    Some(unsafe { (b.as_ptr() as *const T).read_unaligned() })
}

pub fn ptr_ok(at: u64) -> bool {
    at >= 0x1_0000 && (at >> 47) == 0 && (at & 3) == 0
}

pub fn is_writable(at: u64, len: usize) -> bool {
    const WRITABLE: u32 = PAGE_READWRITE | PAGE_WRITECOPY | PAGE_EXECUTE_READWRITE | PAGE_EXECUTE_WRITECOPY;
    if at < 0x1_0000 || (at >> 47) != 0 || len == 0 {
        return false;
    }
    let Some(end) = at.checked_add(len as u64) else { return false };
    let mut cur = at & !0xfff;
    while cur < end {
        let mut mbi: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        if unsafe { VirtualQuery(cur as *const _, &mut mbi, size_of::<MEMORY_BASIC_INFORMATION>()) } == 0 {
            return false;
        }
        if mbi.State != MEM_COMMIT || (mbi.Protect & (PAGE_NOACCESS | PAGE_GUARD)) != 0 || (mbi.Protect & WRITABLE) == 0 {
            return false;
        }
        let Some(next) = (mbi.BaseAddress as u64).checked_add((mbi.RegionSize as u64).max(0x1000)) else {
            return false;
        };
        if next <= cur {
            return false;
        }
        cur = next;
    }
    true
}
