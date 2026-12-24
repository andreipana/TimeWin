//! Measures time from process creation until its first top-level window is shown,
//! using an out-of-context WinEvent hook (EVENT_OBJECT_SHOW).

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub enum Outcome {
    /// First top-level window became visible after this long.
    Visible(Duration),
    /// Process exited (with this code) before any window was shown.
    Exited(u32),
    Timeout,
}

// The WinEvent callback has no user-data pointer, so results go through statics.
// Safe because the callback runs on the thread that called `run`, one run at a time.
static SHOWN: AtomicBool = AtomicBool::new(false);
static SHOWN_QPC: AtomicI64 = AtomicI64::new(0);

fn qpc() -> i64 {
    let mut v = 0i64;
    unsafe { QueryPerformanceCounter(&mut v) };
    v
}

fn qpc_freq() -> i64 {
    let mut v = 0i64;
    unsafe { QueryPerformanceFrequency(&mut v) };
    v
}

unsafe extern "system" fn on_event(
    _hook: HWINEVENTHOOK,
    _event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _thread: u32,
    _time_ms: u32,
) {
    let now = qpc(); // take the timestamp before doing any other work
    if SHOWN.load(Ordering::Relaxed) || hwnd.is_null() {
        return;
    }
    if id_object != OBJID_WINDOW || id_child != CHILDID_SELF as i32 {
        return;
    }
    // Top-level only (ignore child controls), and actually visible on screen.
    let style = unsafe { GetWindowLongW(hwnd, GWL_STYLE) } as u32;
    if style & WS_CHILD != 0 || unsafe { IsWindowVisible(hwnd) } == 0 {
        return;
    }
    SHOWN_QPC.store(now, Ordering::Relaxed);
    SHOWN.store(true, Ordering::Relaxed);
}

/// Quote one argument according to the CommandLineToArgvW / MSVCRT rules.
fn quote_arg(arg: &str, out: &mut String) {
    if !arg.is_empty() && !arg.contains([' ', '\t', '\n', '\x0b', '"']) {
        out.push_str(arg);
        return;
    }
    out.push('"');
    let mut backslashes = 0;
    for c in arg.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                out.extend(std::iter::repeat('\\').take(backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
            }
            _ => {
                out.extend(std::iter::repeat('\\').take(backslashes));
                out.push(c);
                backslashes = 0;
            }
        }
    }
    out.extend(std::iter::repeat('\\').take(backslashes * 2));
    out.push('"');
}

fn command_line(command: &[String]) -> Vec<u16> {
    let mut s = String::new();
    for (i, a) in command.iter().enumerate() {
        if i > 0 {
            s.push(' ');
        }
        quote_arg(a, &mut s);
    }
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

struct OwnedHandle(HANDLE);
impl Drop for OwnedHandle {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

/// Launch `command`, wait for its first visible top-level window, and return the elapsed time.
pub fn run(command: &[String], timeout: Duration, kill_after: bool) -> Result<Outcome, String> {
    SHOWN.store(false, Ordering::Relaxed);
    let freq = qpc_freq();

    let mut cmdline = command_line(command);
    let mut si: STARTUPINFOW = unsafe { std::mem::zeroed() };
    si.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
    let mut pi: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };

    let t0 = qpc();
    let ok = unsafe {
        CreateProcessW(
            std::ptr::null(),
            cmdline.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            CREATE_SUSPENDED,
            std::ptr::null(),
            std::ptr::null(),
            &si,
            &mut pi,
        )
    };
    if ok == 0 {
        return Err(format!(
            "CreateProcess failed for `{}` (error {})",
            command[0],
            unsafe { GetLastError() }
        ));
    }
    let process = OwnedHandle(pi.hProcess);
    let thread = OwnedHandle(pi.hThread);

    // Hook is installed while the process is still suspended, so no event can be missed.
    let hook = unsafe {
        SetWinEventHook(
            EVENT_OBJECT_SHOW,
            EVENT_OBJECT_SHOW,
            std::ptr::null_mut(),
            Some(on_event),
            pi.dwProcessId,
            0,
            WINEVENT_OUTOFCONTEXT,
        )
    };
    if hook.is_null() {
        unsafe { TerminateProcess(process.0, 1) };
        return Err("SetWinEventHook failed".into());
    }

    unsafe { ResumeThread(thread.0) };

    let deadline = Instant::now() + timeout;
    let outcome = loop {
        // Pump messages; WinEvent callbacks are delivered through this thread's queue.
        let mut msg: MSG = unsafe { std::mem::zeroed() };
        while unsafe { PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) } != 0 {
            unsafe {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if SHOWN.load(Ordering::Relaxed) {
            let ticks = SHOWN_QPC.load(Ordering::Relaxed) - t0;
            break Outcome::Visible(Duration::from_secs_f64(ticks as f64 / freq as f64));
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break Outcome::Timeout;
        }
        let handles: [HANDLE; 1] = [process.0];
        let r = unsafe {
            MsgWaitForMultipleObjects(
                1,
                handles.as_ptr(),
                0,
                remaining.as_millis().min(u32::MAX as u128 - 1) as u32,
                QS_ALLINPUT,
            )
        };
        if r == WAIT_OBJECT_0 {
            // Process ended; one last drain in case the event is already queued.
            while unsafe { PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) } != 0 {
                unsafe { DispatchMessageW(&msg) };
            }
            if SHOWN.load(Ordering::Relaxed) {
                continue;
            }
            let mut code = 0u32;
            unsafe { GetExitCodeProcess(process.0, &mut code) };
            break Outcome::Exited(code);
        }
    };

    unsafe { UnhookWinEvent(hook) };
    if kill_after {
        unsafe {
            TerminateProcess(process.0, 0);
            WaitForSingleObject(process.0, 5000);
        }
    }
    let _: *mut c_void = process.0; // keep handles alive until here
    Ok(outcome)
}
