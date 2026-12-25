//! The helper, not the GUI, owns the temporary visibility change. Explorer
//! keeps its own taskbar preferences. Only the primary tray is ever touched.
use std::{
    env, io,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    process::{self, Child, Command},
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        System::Threading::*,
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::w,
};

const WATCH: &str = "--taskbar-watch";
const KEY_ID: i32 = 0x3a41;
const PING_MS: u32 = 250;
const HANG_LIMIT: Duration = Duration::from_secs(8);

fn owner(hwnd: HWND) -> u32 {
    let mut id = 0;
    unsafe { GetWindowThreadProcessId(hwnd, &mut id) };
    id
}

fn own(h: HANDLE) -> io::Result<OwnedHandle> {
    if h.is_null() {
        return Err(io::Error::last_os_error());
    }
    // Only called for handles returned by CreateEvent/OpenEvent/OpenProcess.
    Ok(unsafe { OwnedHandle::from_raw_handle(h) })
}

fn event(pid: u32, window: isize, kind: &str, create: bool) -> io::Result<OwnedHandle> {
    let name: Vec<u16> = format!("Local\\Tishte.Tray.{pid}.{window}.{kind}\0")
        .encode_utf16()
        .collect();
    if create {
        let h = own(unsafe { CreateEventW(null(), 1, 0, name.as_ptr()) })?;
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        Ok(h)
    } else {
        own(unsafe {
            OpenEventW(
                EVENT_MODIFY_STATE | SYNCHRONIZATION_SYNCHRONIZE,
                0,
                name.as_ptr(),
            )
        })
    }
}

pub struct Guard {
    child: Child,
    stop: OwnedHandle,
    window: isize,
}
impl Guard {
    pub fn start(window: isize) -> io::Result<Self> {
        let pid = process::id();
        if owner(window as HWND) != pid {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let stop = event(pid, window, "stop", true)?;
        let ready = event(pid, window, "ready", true)?;
        let child = Command::new(env::current_exe()?)
            .arg(WATCH)
            .arg(pid.to_string())
            .arg(window.to_string())
            .spawn()?;
        let guard = Self {
            child,
            stop,
            window,
        };
        let handles = [ready.as_raw_handle(), guard.child.as_raw_handle()];
        // The helper must have a working emergency shortcut before hiding.
        match unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, 3000) } {
            WAIT_OBJECT_0 => Ok(guard),
            WAIT_TIMEOUT => Err(io::ErrorKind::TimedOut.into()),
            _ => Err(io::Error::other("Windows taskbar recovery unavailable")),
        }
    }
    pub fn is_alive(&self) -> bool {
        if unsafe { WaitForSingleObject(self.child.as_raw_handle(), 0) } == WAIT_TIMEOUT {
            return true;
        }
        self.recover();
        false
    }
    fn recover(&self) {
        // If the helper itself died, the GUI still has the exact HWND that
        // the helper marked before hiding. Never show a replacement tray.
        let window = self.window as HWND;
        if owner(window) == process::id() {
            let marked = unsafe { RemovePropW(window, w!("Tishte.Tray.Hidden")) };
            if !marked.is_null() && primary() == Some(marked) {
                unsafe { ShowWindowAsync(marked, SW_SHOWNA) };
            }
        }
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        unsafe {
            SetEvent(self.stop.as_raw_handle());
            WaitForSingleObject(self.child.as_raw_handle(), 1000);
        }
        self.recover();
    }
}

fn primary() -> Option<HWND> {
    let tray = unsafe { FindWindowW(w!("Shell_TrayWnd"), null()) };
    let shell = unsafe { GetShellWindow() };
    let pid = owner(tray);
    (pid != 0 && pid == owner(shell)).then_some(tray)
}

struct Watch {
    window: HWND,
    pid: u32,
    hidden: Option<HWND>,
}
impl Watch {
    fn tick(&mut self) {
        let Some(tray) = primary() else { return };
        if unsafe { IsWindowVisible(tray) } == 0 {
            return;
        }
        // No visibility change unless the backup recovery record exists.
        if unsafe { SetPropW(self.window, w!("Tishte.Tray.Hidden"), tray) } == 0 {
            return;
        }
        self.hidden = Some(tray);
        unsafe { ShowWindowAsync(tray, SW_HIDE) };
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        if let Some(tray) = self.hidden
            && primary() == Some(tray)
        {
            // Queue the show even if the earlier hide is still pending.
            if unsafe { ShowWindowAsync(tray, SW_SHOWNA) } != 0 && owner(self.window) == self.pid {
                unsafe { RemovePropW(self.window, w!("Tishte.Tray.Hidden")) };
            }
        }
        unsafe { UnregisterHotKey(null_mut(), KEY_ID) };
    }
}

fn watch(pid: u32, window: isize) -> io::Result<()> {
    let process = own(unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) })?;
    let stop = event(pid, window, "stop", false)?;
    let ready = event(pid, window, "ready", false)?;
    let window = window as HWND;
    if pid == 0 || owner(window) != pid {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut msg = MSG::default();
    unsafe {
        PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE);
        if RegisterHotKey(
            null_mut(),
            KEY_ID,
            MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_NOREPEAT,
            VK_F12 as u32,
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
    }
    let mut state = Watch {
        window,
        pid,
        hidden: None,
    };
    let handles = [process.as_raw_handle(), stop.as_raw_handle()];
    if unsafe { SetEvent(ready.as_raw_handle()) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut last_response = Instant::now();
    while unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, 250) } == WAIT_TIMEOUT {
        if owner(window) != pid {
            break;
        }
        if unsafe { PeekMessageW(&mut msg, null_mut(), WM_HOTKEY, WM_HOTKEY, PM_REMOVE) } != 0 {
            unsafe {
                ShowWindowAsync(window, SW_MINIMIZE);
                PostMessageW(window, WM_CLOSE, 0, 0);
            }
            break;
        }
        if unsafe {
            SendMessageTimeoutW(
                window,
                WM_NULL,
                0,
                0,
                SMTO_BLOCK | SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT,
                PING_MS,
                null_mut(),
            )
        } == 0
        {
            if last_response.elapsed() >= HANG_LIMIT {
                break;
            }
            continue;
        }
        last_response = Instant::now();
        if unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, 0) } != WAIT_TIMEOUT {
            break;
        }
        state.tick();
    }
    Ok(())
}

pub fn run_watchdog() -> bool {
    let mut args = env::args().skip(1);
    if args.next().as_deref() != Some(WATCH) {
        return false;
    }
    if let (Some(pid), Some(window)) = (
        args.next().and_then(|s| s.parse().ok()),
        args.next().and_then(|s| s.parse().ok()),
    ) {
        let _ = watch(pid, window);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skip_an_invalid_gui_without_starting_a_helper() {
        assert!(matches!(Guard::start(0),Err(err) if err.kind()==io::ErrorKind::InvalidInput));
    }

    #[test]
    fn another_guard_cannot_reuse_the_stop_signal() {
        let pid = process::id();
        let stop = event(pid, 0, "test-stop", true).unwrap();
        let peer = event(pid, 0, "test-stop", false).unwrap();
        assert!(
            matches!(event(pid,0,"test-stop",true),Err(err) if err.kind()==io::ErrorKind::AlreadyExists)
        );
        unsafe {
            assert_eq!(WaitForSingleObject(peer.as_raw_handle(), 0), WAIT_TIMEOUT);
            assert_ne!(SetEvent(stop.as_raw_handle()), 0);
            assert_eq!(WaitForSingleObject(peer.as_raw_handle(), 0), WAIT_OBJECT_0);
        }
    }
}
