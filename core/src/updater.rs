//! Background GitHub release check for MKTrainerVI.
//!
//! Queries GitHub's latest-release endpoint once on launch via Windows WinHTTP
//! (no external HTTP crates), compares `tag_name` against `CARGO_PKG_VERSION`,
//! and exposes the newer version to the loading toast and `Settings -> Update`.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::thread::JoinHandle;
use windows_sys::Win32::Networking::WinHttp::{
    INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
    WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_QUERY_FLAG_NUMBER,
    WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen,
    WinHttpOpenRequest, WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData,
    WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts,
};

pub const RELEASES_URL: &str = "https://github.com/mikakod/MKTrainerVI/releases";
const API_HOST: &str = "api.github.com";
const API_PATH: &str = "/repos/mikakod/MKTrainerVI/releases/latest";
const MAX_BODY_BYTES: usize = 64 * 1024;

static AVAILABLE: Mutex<Option<String>> = Mutex::new(None);
static STARTED: AtomicBool = AtomicBool::new(false);
static WORKER: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);

pub fn start() {
    if STARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    let handle = std::thread::spawn(check_once);
    *WORKER.lock().unwrap_or_else(|p| p.into_inner()) = Some(handle);
}

pub fn available_version() -> Option<String> {
    AVAILABLE.lock().unwrap_or_else(|p| p.into_inner()).clone()
}

pub fn has_update() -> bool {
    AVAILABLE.lock().unwrap_or_else(|p| p.into_inner()).is_some()
}

pub fn shutdown() {
    if let Some(worker) = WORKER.lock().unwrap_or_else(|p| p.into_inner()).take() {
        let _ = worker.join();
    }
    *AVAILABLE.lock().unwrap_or_else(|p| p.into_inner()) = None;
    STARTED.store(false, Ordering::Release);
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

struct HandleGuard(*mut c_void);

impl Drop for HandleGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                WinHttpCloseHandle(self.0);
            }
        }
    }
}

fn check_once() {
    if crate::stopping() {
        return;
    }
    let Some(body) = fetch_latest_release_json() else {
        return;
    };
    let Some(tag) = extract_json_string(&body, "tag_name") else {
        crate::log!("updater: latest release response had no tag_name");
        return;
    };
    let current = env!("CARGO_PKG_VERSION");
    if is_newer(&tag, current) {
        let normalized = normalize_tag(&tag);
        crate::log!("updater: newer version available: {normalized} (current v{current})");
        *AVAILABLE.lock().unwrap_or_else(|p| p.into_inner()) = Some(normalized);
    } else {
        crate::log!("updater: up to date (latest {tag}, current v{current})");
    }
}

fn fetch_latest_release_json() -> Option<String> {
    let ua = wide(concat!("MKTrainerVI/", env!("CARGO_PKG_VERSION")));
    let session = unsafe {
        let h = WinHttpOpen(
            ua.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            std::ptr::null(),
            std::ptr::null(),
            0,
        );
        if !h.is_null() {
            h
        } else {
            WinHttpOpen(
                ua.as_ptr(),
                WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
                std::ptr::null(),
                std::ptr::null(),
                0,
            )
        }
    };
    if session.is_null() {
        crate::log!("updater: WinHttpOpen failed");
        return None;
    }
    let _session_guard = HandleGuard(session);

    if crate::stopping() {
        return None;
    }

    unsafe {
        WinHttpSetTimeouts(session, 3000, 3000, 3000, 4000);
    }

    let host = wide(API_HOST);
    let conn = unsafe { WinHttpConnect(session, host.as_ptr(), INTERNET_DEFAULT_HTTPS_PORT, 0) };
    if conn.is_null() {
        crate::log!("updater: WinHttpConnect failed");
        return None;
    }
    let _conn_guard = HandleGuard(conn);

    if crate::stopping() {
        return None;
    }

    let method = wide("GET");
    let path = wide(API_PATH);
    let req = unsafe {
        WinHttpOpenRequest(
            conn,
            method.as_ptr(),
            path.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        )
    };
    if req.is_null() {
        crate::log!("updater: WinHttpOpenRequest failed");
        return None;
    }
    let _req_guard = HandleGuard(req);

    if crate::stopping() {
        return None;
    }

    let headers = wide("Accept: application/vnd.github+json\r\n");
    let sent = unsafe {
        WinHttpSendRequest(
            req,
            headers.as_ptr(),
            (headers.len() - 1) as u32,
            std::ptr::null(),
            0,
            0,
            0,
        )
    };
    if sent == 0 {
        crate::log!("updater: WinHttpSendRequest failed");
        return None;
    }

    if crate::stopping() {
        return None;
    }

    if unsafe { WinHttpReceiveResponse(req, std::ptr::null_mut()) } == 0 {
        crate::log!("updater: WinHttpReceiveResponse failed");
        return None;
    }

    let mut status: u32 = 0;
    let mut status_len = std::mem::size_of::<u32>() as u32;
    let queried = unsafe {
        WinHttpQueryHeaders(
            req,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            std::ptr::null(),
            (&mut status as *mut u32).cast::<c_void>(),
            &mut status_len,
            std::ptr::null_mut(),
        )
    };
    if queried == 0 || status != 200 {
        crate::log!("updater: HTTP status {status}");
        return None;
    }

    let mut body = Vec::new();
    loop {
        if crate::stopping() {
            return None;
        }
        let mut avail: u32 = 0;
        if unsafe { WinHttpQueryDataAvailable(req, &mut avail) } == 0 || avail == 0 {
            break;
        }
        let remaining = MAX_BODY_BYTES.saturating_sub(body.len());
        if remaining == 0 {
            break;
        }
        let to_read = (avail as usize).min(remaining);
        let start = body.len();
        body.resize(start + to_read, 0);
        let mut read: u32 = 0;
        let ok = unsafe {
            WinHttpReadData(
                req,
                body[start..].as_mut_ptr().cast::<c_void>(),
                to_read as u32,
                &mut read,
            )
        };
        body.truncate(start + read as usize);
        if ok == 0 || read == 0 {
            break;
        }
    }

    Some(String::from_utf8_lossy(&body).into_owned())
}

fn read_json_string(json: &str, start: usize) -> Option<(String, usize)> {
    let bytes = json.as_bytes();
    if bytes.get(start) != Some(&b'"') {
        return None;
    }
    let mut out = String::new();
    let mut i = start + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => return Some((out, i + 1)),
            b'\\' => {
                i += 1;
                let esc = *bytes.get(i)?;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000C}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let hex = std::str::from_utf8(bytes.get(i + 1..i + 5)?).ok()?;
                        let code = u32::from_str_radix(hex, 16).ok()?;
                        if let Some(ch) = char::from_u32(code) {
                            out.push(ch);
                        }
                        i += 4;
                    }
                    other => out.push(other as char),
                }
                i += 1;
            }
            _ => {
                let ch = json[i..].chars().next()?;
                out.push(ch);
                i += ch.len_utf8();
            }
        }
    }
    None
}

fn extract_json_string(json: &str, key: &str) -> Option<String> {
    let bytes = json.as_bytes();
    let mut i = 0;
    let mut depth = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'{' => {
                depth += 1;
                i += 1;
            }
            b'}' => {
                depth = depth.saturating_sub(1);
                i += 1;
            }
            b'"' => {
                let (s, next) = read_json_string(json, i)?;
                i = next;
                let mut j = i;
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < bytes.len() && bytes[j] == b':' {
                    j += 1;
                    while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                        j += 1;
                    }
                    if s == key && depth == 1 {
                        let (val, _) = read_json_string(json, j)?;
                        return Some(val);
                    }
                    i = j;
                }
            }
            _ => {
                i += 1;
            }
        }
    }
    None
}

fn parse_version(s: &str) -> Option<((u32, u32, u32), bool)> {
    let s = s.trim();
    let s = s.strip_prefix('v').or_else(|| s.strip_prefix('V')).unwrap_or(s);
    let (core, is_prerelease) = match s.find(['-', '+']) {
        Some(idx) => (&s[..idx], s.as_bytes()[idx] == b'-'),
        None => (s, false),
    };
    let mut parts = core.split('.');
    let major: u32 = parts.next()?.parse().ok()?;
    let minor: u32 = parts.next()?.parse().ok()?;
    let patch: u32 = match parts.next() {
        Some(p) => p.parse().ok()?,
        None => 0,
    };
    if parts.next().is_some() {
        return None;
    }
    Some(((major, minor, patch), is_prerelease))
}

fn is_newer(remote: &str, current: &str) -> bool {
    let Some((rv, rpre)) = parse_version(remote) else {
        return false;
    };
    let Some((cv, cpre)) = parse_version(current) else {
        return false;
    };
    rv > cv || (rv == cv && !rpre && cpre)
}

fn normalize_tag(tag: &str) -> String {
    let t = tag.trim();
    if let Some(rest) = t.strip_prefix('V') {
        format!("v{rest}")
    } else if t.starts_with('v') {
        t.to_string()
    } else {
        format!("v{t}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_tag_name_from_github_release_json() {
        let json = r#"{"body":"Mentions \"tag_name\": \"v9.9.9\" in prose","tag_name": "v0.1.3","draft":false}"#;
        assert_eq!(extract_json_string(json, "tag_name").as_deref(), Some("v0.1.3"));
        assert_eq!(extract_json_string(json, "missing"), None);

        let nested = r#"{"nested":{"tag_name":"v9.9.9"},"tag_name":"v0.1.3"}"#;
        assert_eq!(extract_json_string(nested, "tag_name").as_deref(), Some("v0.1.3"));

        let braces_in_string = r#"{"url":"https://example.com/{foo}","tag_name":"v0.1.3"}"#;
        assert_eq!(extract_json_string(braces_in_string, "tag_name").as_deref(), Some("v0.1.3"));

        let mut truncated = br#"{"tag_name":"v0.1.3","body":"notes "#.to_vec();
        truncated.push(0xE2); // incomplete multi-byte UTF-8 sequence at cap boundary
        let lossy = String::from_utf8_lossy(&truncated);
        assert_eq!(extract_json_string(&lossy, "tag_name").as_deref(), Some("v0.1.3"));
    }

    #[test]
    fn parses_versions_and_compares_newer() {
        assert_eq!(parse_version("v0.1.3"), Some(((0, 1, 3), false)));
        assert_eq!(parse_version("V1.2"), Some(((1, 2, 0), false)));
        assert_eq!(parse_version("0.2.0-beta.1"), Some(((0, 2, 0), true)));
        assert_eq!(parse_version("0.2.0+build5"), Some(((0, 2, 0), false)));
        assert_eq!(parse_version("not-a-version"), None);

        assert!(is_newer("v0.1.3", "0.1.2"));
        assert!(is_newer("v0.2.0", "0.1.9"));
        assert!(is_newer("v1.0.0", "0.9.9"));
        assert!(is_newer("v0.1.2", "0.1.2-beta"));
        assert!(!is_newer("v0.1.2", "0.1.2"));
        assert!(!is_newer("v0.1.1", "0.1.2"));
        assert!(!is_newer("v0.1.2-beta", "0.1.2"));
        assert!(!is_newer("garbage", "0.1.2"));
    }

    #[test]
    fn normalizes_version_tag_prefix() {
        assert_eq!(normalize_tag("0.1.3"), "v0.1.3");
        assert_eq!(normalize_tag("v0.1.3"), "v0.1.3");
        assert_eq!(normalize_tag(" V0.2.0 "), "v0.2.0");
    }
}
