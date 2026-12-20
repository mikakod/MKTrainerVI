
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetClientRect, GetForegroundWindow, GetWindowThreadProcessId, IsIconic, IsWindowVisible};
use windows_sys::core::BOOL;


unsafe fn usable_window(h: HWND) -> bool {
    if h.is_null() {
        return false;
    }
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(h, &mut pid);
        let mut r: RECT = std::mem::zeroed();
        GetClientRect(h, &mut r);
        pid == GetCurrentProcessId()
            && IsWindowVisible(h) != 0
            && IsIconic(h) == 0
            && r.right - r.left > 320
            && r.bottom - r.top > 200
            && !crate::menu::is_overlay(h)
            && !crate::esp::is_overlay(h)
    }
}

unsafe extern "system" fn pick(h: HWND, out: LPARAM) -> BOOL {
    if unsafe { usable_window(h) } {
        unsafe { *(out as *mut HWND) = h };
        return 0;
    }
    1
}

pub(crate) fn game_window() -> Option<HWND> {
    if crate::custom_radio::picking_folder() { return None; }
    let fg = unsafe { GetForegroundWindow() };
    if unsafe { usable_window(fg) } {
        return Some(fg);
    }
    let mut h: HWND = std::ptr::null_mut();
    unsafe { EnumWindows(Some(pick), &mut h as *mut HWND as LPARAM) };
    (!h.is_null()).then_some(h)
}

#[cfg(test)]
fn crc32(data: &[u8]) -> u32 {
    let mut c = !0u32;
    for &b in data {
        c ^= u32::from(b);
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

#[cfg(test)]
fn png(w: usize, h: usize, rgb: &[u8]) -> Vec<u8> {
    let mut raw = Vec::with_capacity(h * (w * 3 + 1));
    for y in 0..h {
        raw.push(0);
        raw.extend_from_slice(&rgb[y * w * 3..(y + 1) * w * 3]);
    }
    let mut z = vec![0x78, 0x01];
    for (i, block) in raw.chunks(65535).enumerate() {
        let last = (i + 1) * 65535 >= raw.len();
        z.push(last as u8);
        z.extend((block.len() as u16).to_le_bytes());
        z.extend((!(block.len() as u16)).to_le_bytes());
        z.extend_from_slice(block);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in &raw {
        a = (a + u32::from(x)) % 65521;
        b = (b + a) % 65521;
    }
    z.extend(((b << 16) | a).to_be_bytes());
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    let mut chunk = |kind: &[u8], data: &[u8]| {
        out.extend((data.len() as u32).to_be_bytes());
        let mut c = kind.to_vec();
        c.extend_from_slice(data);
        out.extend_from_slice(&c);
        out.extend(crc32(&c).to_be_bytes());
    };
    let mut ihdr = Vec::new();
    ihdr.extend((w as u32).to_be_bytes());
    ihdr.extend((h as u32).to_be_bytes());
    ihdr.extend([8, 2, 0, 0, 0]);
    chunk(b"IHDR", &ihdr);
    chunk(b"IDAT", &z);
    chunk(b"IEND", &[]);
    out
}

#[cfg(test)]
pub fn save(path: &std::path::Path, w: usize, h: usize, rgb: &[u8]) -> bool {
    std::fs::write(path, png(w, h, rgb)).is_ok()
}
