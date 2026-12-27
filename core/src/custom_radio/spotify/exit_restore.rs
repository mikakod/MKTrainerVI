//! Observe close requests on the game window's own UI thread. Only the
//! Spotify controller touches Core Audio, including the final mixer reset.

use std::ptr::null_mut;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::Duration;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CWPSTRUCT, CallNextHookEx, GetWindowThreadProcessId, HHOOK, MSG, PM_REMOVE, SC_CLOSE,
    SetWindowsHookExW, UnhookWindowsHookEx, WH_CALLWNDPROC, WH_GETMESSAGE, WM_CLOSE, WM_DESTROY,
    WM_ENDSESSION, WM_SYSCOMMAND,
};

// One Spotify controller owns the watch. The callback never borrows its data
// or holds a pointer into the controller thread's stack.
#[derive(Default)]
struct Signal {
    window: usize,
    closing: Option<CloseReason>,
}

static SIGNAL: Mutex<Signal> = Mutex::new(Signal {
    window: 0,
    closing: None,
});
static RESET_DONE: Condvar = Condvar::new();
static IN_FLIGHT: AtomicUsize = AtomicUsize::new(0);
const CLOSE_BUDGET: Duration = Duration::from_millis(200);

// Hosts can keep rendering and ticking while they suspend the title and save.
const CLOSE_GRACE: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CloseReason {
    Request,
    Destroyed,
    SessionEnd,
}

fn close_reason(message: u32, wp: WPARAM) -> Option<CloseReason> {
    // Some hosts can consume either request and finish the process
    // without ever destroying the presentation window. Ignore SC_* low bits.
    match message {
        WM_CLOSE => Some(CloseReason::Request),
        WM_SYSCOMMAND if wp & 0xfff0 == SC_CLOSE as usize => Some(CloseReason::Request),
        WM_DESTROY => Some(CloseReason::Destroyed),
        WM_ENDSESSION if wp != 0 => Some(CloseReason::SessionEnd),
        _ => None,
    }
}

pub(super) struct ClosingWindow {
    window: HWND,
    reason: CloseReason,
}

impl ClosingWindow {
    // Called only when the game is still ticking. A cancelled close can
    // continue on the same window, a display change needs a replacement.
    pub(super) fn can_resume(&self, elapsed: Duration) -> bool {
        match self.reason {
            CloseReason::SessionEnd => false,
            CloseReason::Destroyed => crate::shot::game_window().is_some_and(|w| w != self.window),
            CloseReason::Request => {
                elapsed >= CLOSE_GRACE
                    && crate::shot::game_window()
                        .is_some_and(|w| unsafe { IsWindowEnabled(w) != 0 })
            }
        }
    }
}

fn observe_close(window: HWND, message: u32, wp: WPARAM) {
    let Some(reason) = close_reason(message, wp) else {
        return;
    };
    let mut signal = SIGNAL.lock().unwrap_or_else(|p| p.into_inner());
    if signal.window != window as usize || window.is_null() || signal.closing.is_some() {
        return;
    }
    signal.closing = Some(reason);
    super::notify_wake();
    // The host may exit as soon as we pass on the close request.
    // Never wait indefinitely for an audio device or driver.
    let _ = RESET_DONE.wait_timeout_while(signal, CLOSE_BUDGET, |s| s.closing.is_some());
}

unsafe extern "system" fn sent(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    IN_FLIGHT.fetch_add(1, Ordering::SeqCst);
    if code >= 0 && lp != 0 {
        let msg = unsafe { &*(lp as *const CWPSTRUCT) };
        observe_close(msg.hwnd, msg.message, msg.wParam);
    }
    let result = unsafe { CallNextHookEx(null_mut(), code, wp, lp) };
    IN_FLIGHT.fetch_sub(1, Ordering::SeqCst);
    result
}

// Posted commands can bypass WH_CALLWNDPROC. Ignore non-consuming peeks
// and pass every message through unchanged.
unsafe extern "system" fn posted(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    IN_FLIGHT.fetch_add(1, Ordering::SeqCst);
    if code >= 0 && wp == PM_REMOVE as usize && lp != 0 {
        let msg = unsafe { &*(lp as *const MSG) };
        observe_close(msg.hwnd, msg.message, msg.wParam);
    }
    let result = unsafe { CallNextHookEx(null_mut(), code, wp, lp) };
    IN_FLIGHT.fetch_sub(1, Ordering::SeqCst);
    result
}

fn window_thread(window: HWND) -> Option<u32> {
    let mut pid = 0;
    let tid = unsafe { GetWindowThreadProcessId(window, &mut pid) };
    // A zero thread ID would install a desktop-wide hook.
    (tid != 0 && pid == unsafe { GetCurrentProcessId() }).then_some(tid)
}

/// Owns the last set of Spotify sessions the controller successfully changed.
/// An empty scan during an output change must not lose the pending reset.
#[derive(Default)]
pub(super) struct ExitRestore {
    sessions: Vec<super::SessionVolume>,
    window: HWND,
    hooks: [HHOOK; 2],
}

impl ExitRestore {
    pub(super) fn update(&mut self, sessions: Vec<super::SessionVolume>) {
        if sessions.is_empty() {
            return;
        }
        self.sessions = sessions;
        if self.window.is_null()
            && let Some(window) = crate::shot::game_window()
        {
            self.watch(window);
        }
    }

    fn watch(&mut self, window: HWND) {
        let Some(tid) = window_thread(window) else {
            return;
        };
        self.window = window;
        SIGNAL.lock().unwrap_or_else(|p| p.into_inner()).window = window as usize;
        self.hooks = unsafe {
            [
                SetWindowsHookExW(WH_CALLWNDPROC, Some(sent), null_mut(), tid),
                SetWindowsHookExW(WH_GETMESSAGE, Some(posted), null_mut(), tid),
            ]
        };
        crate::log!(
            "custom_radio: Spotify close notifications sent={} posted={}",
            !self.hooks[0].is_null(),
            !self.hooks[1].is_null()
        );
    }

    pub(super) fn closing_window(&self) -> Option<ClosingWindow> {
        // A known window can be minimized or obscured by the folder picker.
        // Check its identity, not visibility. Polling also covers a failed hook.
        if self.window.is_null() {
            return None;
        }
        let reason = SIGNAL.lock().unwrap_or_else(|p| p.into_inner()).closing;
        let reason = reason.or_else(|| {
            window_thread(self.window)
                .is_none()
                .then_some(CloseReason::Destroyed)
        })?;
        Some(ClosingWindow {
            window: self.window,
            reason,
        })
    }
}

impl Drop for ExitRestore {
    fn drop(&mut self) {
        let mut applied = 0;
        for session in &self.sessions {
            applied += usize::from(session.set(1.0, [1.0; 2], false));
        }
        let reason = std::mem::take(&mut *SIGNAL.lock().unwrap_or_else(|p| p.into_inner())).closing;
        RESET_DONE.notify_all();
        for hook in self.hooks {
            if !hook.is_null() {
                unsafe { UnhookWindowsHookEx(hook) };
            }
        }
        if !self.sessions.is_empty() {
            crate::log!(
                "custom_radio: Spotify reset ({reason:?}), mixer writes accepted on {applied}/{} sessions",
                self.sessions.len()
            );
        }
    }
}

// UnhookWindowsHookEx can return while a callback is still returning to Windows.
pub(super) fn drain_callbacks() {
    while IN_FLIGHT.load(Ordering::SeqCst) != 0 {
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::{SC_MINIMIZE, WM_QUERYENDSESSION, WM_SIZE};

    #[test]
    fn close_requests_do_not_depend_on_window_destruction() {
        assert_eq!(close_reason(WM_CLOSE, 0), Some(CloseReason::Request));
        for flags in 0..=15 {
            assert_eq!(
                close_reason(WM_SYSCOMMAND, SC_CLOSE as usize | flags),
                Some(CloseReason::Request)
            );
        }
        assert_eq!(close_reason(WM_DESTROY, 0), Some(CloseReason::Destroyed));
        assert_eq!(
            close_reason(WM_ENDSESSION, 1),
            Some(CloseReason::SessionEnd)
        );
    }

    #[test]
    fn unrelated_commands_and_cancelled_logoff_leave_spotify_alone() {
        assert_eq!(close_reason(WM_SYSCOMMAND, SC_MINIMIZE as usize), None);
        assert_eq!(close_reason(WM_ENDSESSION, 0), None);
        assert_eq!(close_reason(WM_QUERYENDSESSION, 0), None);
        assert_eq!(close_reason(WM_SIZE, SC_CLOSE as usize), None);
        assert_eq!(window_thread(null_mut()), None);
    }

    #[test]
    fn queued_close_signals_on_removal_without_dispatch_or_destroy() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, HWND_MESSAGE, PM_NOREMOVE, PeekMessageW, PostMessageW,
        };

        // A message-only window keeps this test independent of the desktop,
        // the game and any real Spotify session.
        let class: Vec<_> = "STATIC\0".encode_utf16().collect();
        unsafe {
            let window = CreateWindowExW(
                0,
                class.as_ptr(),
                std::ptr::null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                null_mut(),
                null_mut(),
                std::ptr::null(),
            );
            assert!(!window.is_null());
            let mut restore = ExitRestore::default();
            restore.watch(window);
            let mut msg = MSG::default();
            assert_ne!(PostMessageW(window, WM_CLOSE, 0, 0), 0);
            assert_ne!(
                PeekMessageW(&mut msg, window, WM_CLOSE, WM_CLOSE, PM_NOREMOVE),
                0
            );
            assert!(restore.closing_window().is_none());
            assert_ne!(
                PeekMessageW(&mut msg, window, WM_CLOSE, WM_CLOSE, PM_REMOVE),
                0
            );
            assert_eq!(msg.message, WM_CLOSE);
            let closed = restore.closing_window().expect("posted close was missed");
            assert_eq!(closed.reason, CloseReason::Request);
            assert!(!closed.can_resume(Duration::from_secs(1)));
            drop(restore);
            DestroyWindow(window);
        }
    }
}
