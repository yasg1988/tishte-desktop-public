//! Opt-in Windows integration check. Never changes startup registration.
use std::{
    process::{Child, Command},
    thread::sleep,
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{Foundation::*, UI::WindowsAndMessaging::*},
    core::w,
};
fn visible() -> bool {
    unsafe {
        let h = FindWindowW(w!("Shell_TrayWnd"), std::ptr::null());
        !h.is_null() && IsWindowVisible(h) != 0
    }
}
fn wait(mut ok: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(15);
    while !ok() {
        assert!(Instant::now() < until, "Timed out waiting for shell state");
        sleep(Duration::from_millis(125));
    }
}
struct App(Child);
impl Drop for App {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn start() -> App {
    App(Command::new(env!("CARGO_BIN_EXE_tishte-desktop"))
        .arg("--integrated")
        .spawn()
        .unwrap())
}
fn own_window(class: *const u16, title: *const u16, pid: u32) -> HWND {
    unsafe {
        let mut h = std::ptr::null_mut();
        loop {
            h = FindWindowExW(std::ptr::null_mut(), h, class, title);
            let mut owner = 0;
            if h.is_null() {
                return h;
            }
            GetWindowThreadProcessId(h, &mut owner);
            if owner == pid {
                return h;
            }
        }
    }
}
#[test]
#[ignore = "only on an unlocked interactive Windows session with Tishte closed"]
fn restoration() {
    assert!(visible(), "Explorer taskbar must initially be visible");
    for crash in [false, true] {
        let mut app = start();
        let pid = app.0.id();
        wait(|| {
            assert!(app.0.try_wait().unwrap().is_none());
            !visible()
        });
        let window = own_window(std::ptr::null(), w!("Тиште"), pid);
        assert!(!window.is_null());
        let bar = own_window(w!("Tishte.Desktop.Switcher.v1"), std::ptr::null(), pid);
        assert!(!bar.is_null());
        unsafe {
            ShowWindowAsync(window, SW_MINIMIZE);
        }
        wait(|| unsafe { IsIconic(window) != 0 && IsWindowVisible(bar) != 0 });
        let mut other = start();
        wait(|| other.0.try_wait().unwrap().is_some());
        wait(|| unsafe { IsIconic(window) == 0 });
        assert!(!visible());
        if crash {
            app.0.kill().unwrap();
        } else {
            unsafe {
                PostMessageW(window, WM_CLOSE, 0, 0);
            }
        }
        wait(|| app.0.try_wait().unwrap().is_some());
        wait(visible);
        println!("Taskbar restored (forced exit = {crash})");
    }
}
