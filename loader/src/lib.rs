
use std::io::Write;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use windows_sys::Win32::Foundation::{CloseHandle, FreeLibrary, HINSTANCE, HMODULE};
use windows_sys::Win32::System::LibraryLoader::{DisableThreadLibraryCalls, GetModuleFileNameW, GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::SystemServices::DLL_PROCESS_ATTACH;
use windows_sys::Win32::System::Threading::CreateThread;

type Start = unsafe extern "C" fn(*const u16) -> i32;
type Stop = unsafe extern "C" fn();
type PrepareUnload = unsafe extern "C" fn() -> i32;

fn wide(p: &Path) -> Vec<u16> {
    p.as_os_str().encode_wide().chain([0]).collect()
}

fn log(dir: &Path, text: &str) {
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("mktrainervi.log")) {
        let secs = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
        let _ = writeln!(f, "[{secs:.3}] loader: {text}");
    }
}

unsafe extern "system" fn loader_thread(param: *mut core::ffi::c_void) -> u32 {
    let _ = std::panic::catch_unwind(|| {
        let module = param as HINSTANCE;
        let mut buf = [0u16; 1024];
        let n = unsafe { GetModuleFileNameW(module, buf.as_mut_ptr(), buf.len() as u32) } as usize;
        let n = n.min(buf.len());
        let dir = PathBuf::from(String::from_utf16_lossy(&buf[..n]))
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        run(dir);
    });
    0
}

#[unsafe(no_mangle)]
extern "system" fn DllMain(module: HINSTANCE, reason: u32, _: *mut core::ffi::c_void) -> i32 {
    if reason == DLL_PROCESS_ATTACH {
        unsafe {
            DisableThreadLibraryCalls(module);
            let h = CreateThread(std::ptr::null(), 0, Some(loader_thread), module as *const core::ffi::c_void, 0, std::ptr::null_mut());
            if !h.is_null() {
                CloseHandle(h);
            }
        }
    }
    1
}

fn core_path(dir: &Path) -> PathBuf {
    std::fs::read_to_string(dir.join("mktrainervi.dev"))
        .ok()
        .map(|s| PathBuf::from(s.trim()))
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| dir.join("mktrainervi").join("mktrainervi_core.dll"))
}

struct Loaded {
    module: HMODULE,
    stop: Stop,
    prepare: Option<PrepareUnload>,
    copy: PathBuf,
}

fn unload(old: Loaded) {
    unsafe {
        (old.stop)();
        FreeLibrary(old.module);
    }
    let _ = std::fs::remove_file(old.copy);
}

fn ready_to_unload(current: Option<&Loaded>) -> bool {
    current.and_then(|core| core.prepare).is_none_or(|prepare| unsafe { prepare() != 0 })
}

fn load(dir: &Path, src: &Path, live: &Path, n: u32) -> Result<Loaded, String> {
    let copy = live.join(format!("core-{}-{n}.dll", std::process::id()));
    std::fs::copy(src, &copy).map_err(|e| format!("copy {}: {e}", src.display()))?;
    let module = unsafe { LoadLibraryW(wide(&copy).as_ptr()) };
    if module.is_null() {
        let err = std::io::Error::last_os_error();
        let _ = std::fs::remove_file(&copy);
        return Err(format!("LoadLibrary failed ({err})"));
    }
    let start = unsafe { GetProcAddress(module, c"mk_start".as_ptr().cast()) };
    let stop = unsafe { GetProcAddress(module, c"mk_stop".as_ptr().cast()) };
    let (Some(start), Some(stop)) = (start, stop) else {
        unsafe { FreeLibrary(module) };
        let _ = std::fs::remove_file(&copy);
        return Err("core lacks mk_start/mk_stop".into());
    };
    let (start, stop): (Start, Stop) = unsafe { (std::mem::transmute(start), std::mem::transmute(stop)) };
    if unsafe { start(wide(dir).as_ptr()) } == 0 {
        unsafe { FreeLibrary(module) };
        let _ = std::fs::remove_file(&copy);
        return Err("mk_start refused".into());
    }
    let prepare = unsafe { GetProcAddress(module, c"mk_prepare_unload".as_ptr().cast()) }
        .map(|f| unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, PrepareUnload>(f) });
    Ok(Loaded { module, stop, prepare, copy })
}

#[cfg(feature = "embed")]
const EMBEDDED_CORE: Option<&[u8]> = Some(include_bytes!(env!("MK_CORE")));
#[cfg(not(feature = "embed"))]
const EMBEDDED_CORE: Option<&[u8]> = None;

const OLD_FILES: [(&str, &str); 8] = [
    ("names.txt", "49d1d561dc6651d12a9fc18cc3b70445f853e07218b9c76b3feccc016b92bf6a"),
    ("names2.txt", "5f401dcde7ddeaeb5432992ddb142ccb48bc8990eb2f6517118cab04466e7bd2"),
    ("props.txt", "746736901dc28f0df4e039464ca62ae581c14dc8304e5b4e4d922dfd1e9241ec"),
    ("property-names.tsv", "f5710e7a3dac40aed1d310b1e828bb8fd195aeb65caf14bea1b12c1edd2eebb5"),
    ("liveries.tsv", "983b5a08d064e381bb3d9603f4e2adb71075d41393a4448704880dffd0bd41db"),
    ("unique-variants.tsv", "db6e584309a938dd2a5550b67db577bbf7f507c63296462c9d5c44e8bb9c048f"),
    ("vehicle-presets.tsv", "f948a69ee9b43ea6d22d4de4b367dcf7367bb0a03fa1d0d205410160ef71fd20"),
    ("README.txt", "7b042c638b901e1eb889d7d2493acaec013a896bfe0bbb7f428fc28f6064bd95"),
];

fn sha256(p: &Path) -> Option<String> {
    use windows_sys::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};
    let data = std::fs::read(p).ok()?;
    let mut out = [0u8; 32];
    let st = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, std::ptr::null(), 0, data.as_ptr(), data.len() as u32, out.as_mut_ptr(), 32) };
    (st == 0).then(|| out.iter().map(|b| format!("{b:02x}")).collect())
}

fn clean_old_install(dir: &Path) {
    let home = dir.join("mktrainervi");
    let old_home = dir.join("mikatrainer");
    let mut gone = Vec::new();
    let mut remove = |p: PathBuf| {
        if std::fs::remove_file(&p).is_ok() {
            gone.push(p.display().to_string());
        }
    };
    for (name, sum) in OLD_FILES {
        for p in [dir.join(name), home.join(name), old_home.join(name)] {
            if sha256(&p).as_deref() == Some(sum) {
                remove(p);
            }
        }
    }
    remove(home.join("mktrainervi_core.dll"));
    remove(old_home.join("mikatrainer_core.dll"));
    if !gone.is_empty() {
        let _ = std::fs::create_dir_all(&home);
        log(&home, &format!("removed files of an earlier release: {}", gone.join(", ")));
    }
}

fn run(dir: PathBuf) {
    if EMBEDDED_CORE.is_some() {
        clean_old_install(&dir);
    }
    let live = std::env::temp_dir().join("mktrainervi-live");
    let _ = std::fs::create_dir_all(&live);
    if let Ok(old) = std::fs::read_dir(&live) {
        for e in old.flatten() {
            let _ = std::fs::remove_file(e.path());
        }
    }
    let src = match EMBEDDED_CORE {
        Some(bytes) => {
            let p = live.join(format!("core-{}-embedded.dll", std::process::id()));
            let _ = std::fs::write(&p, bytes);
            p
        }
        None => core_path(&dir),
    };
    if EMBEDDED_CORE.is_some() {
        let _ = std::fs::create_dir_all(dir.join("mktrainervi"));
    }
    let dir = match dir.join("mktrainervi") {
        home if home.is_dir() => home,
        _ => dir,
    };
    log(&dir, &format!("watching {}", src.display()));
    let request = dir.join("unload.request");
    let _ = std::fs::remove_file(&request);
    let mut current: Option<Loaded> = None;
    let mut seen: Option<(SystemTime, u64)> = None;
    let mut n = 0;
    loop {
        if request.exists() {
            let _ = std::fs::remove_file(&request);
            if !ready_to_unload(current.as_ref()) {
                log(&dir, "unload refused; current core remains active");
                std::thread::sleep(Duration::from_secs(1));
                continue;
            }
            if let Some(old) = current.take() {
                unload(old);
                log(&dir, "core stopped and unloaded on request");
            }
            if EMBEDDED_CORE.is_some() {
                let _ = std::fs::remove_file(&src);
                break;
            }
        }
        if let Ok(meta) = std::fs::metadata(&src) {
            let stamp = (meta.modified().unwrap_or(SystemTime::UNIX_EPOCH), meta.len());
            if stamp.1 > 0 && seen != Some(stamp) {
                std::thread::sleep(Duration::from_millis(500));
                if let Ok(meta2) = std::fs::metadata(&src)
                    && (meta2.modified().unwrap_or(SystemTime::UNIX_EPOCH), meta2.len()) == stamp
                {
                    seen = Some(stamp);
                    if !ready_to_unload(current.as_ref()) {
                        log(&dir, "reload refused; return to your original character and request reload again");
                        continue;
                    }
                    if let Some(old) = current.take() {
                        unload(old);
                        log(&dir, "core stopped and unloaded");
                    }
                    n += 1;
                    match load(&dir, &src, &live, n) {
                        Ok(l) => {
                            log(&dir, &format!("core #{n} started"));
                            current = Some(l);
                        }
                        Err(e) => log(&dir, &format!("core #{n} not started: {e}")),
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn unload_respects_current_core_and_accepts_legacy_cores() {
        unsafe extern "C" fn stop() {}
        unsafe extern "C" fn refuse() -> i32 { 0 }
        unsafe extern "C" fn allow() -> i32 { 1 }
        let mut core = super::Loaded { module: std::ptr::null_mut(), stop, prepare: None, copy: std::path::PathBuf::new() };
        assert!(super::ready_to_unload(None));
        assert!(super::ready_to_unload(Some(&core)));
        core.prepare = Some(refuse);
        assert!(!super::ready_to_unload(Some(&core)));
        core.prepare = Some(allow);
        assert!(super::ready_to_unload(Some(&core)));
    }

    #[test]
    fn clean_old_install_removes_only_shipped_bytes() {
        let Ok(data) = std::env::var("MK_DATA") else { return };
        let dir = std::env::temp_dir().join(format!("mk-clean-{}", std::process::id()));
        let home = dir.join("mktrainervi");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::copy(std::path::Path::new(&data).join("names.txt"), dir.join("names.txt")).unwrap();
        std::fs::copy(std::path::Path::new(&data).join("liveries.tsv"), home.join("liveries.tsv")).unwrap();
        std::fs::write(dir.join("vehicles.txt"), "another mod's file").unwrap();
        std::fs::write(dir.join("README.txt"), "MKTrainerVI (experimental) - edited").unwrap();
        std::fs::write(home.join("mktrainervi_core.dll"), "old core").unwrap();
        std::fs::write(dir.join("mktrainervi.log"), "[1.0] loader: watching x\n").unwrap();
        std::fs::write(dir.join("other.log"), "[1.0] loader: not ours by name\n").unwrap();
        super::clean_old_install(&dir);
        assert!(!dir.join("names.txt").exists() && !home.join("liveries.tsv").exists());
        assert!(dir.join("vehicles.txt").exists() && dir.join("README.txt").exists() && dir.join("other.log").exists());
        assert!(!home.join("mktrainervi_core.dll").exists() && dir.join("mktrainervi.log").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
