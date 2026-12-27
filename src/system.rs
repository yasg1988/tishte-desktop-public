use eframe::egui::{Color32, Context};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    ptr::null_mut,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    Storage::FileSystem::GetDiskFreeSpaceExW,
    System::{SystemInformation::*, Threading::*},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

pub fn handle(cc: &eframe::CreationContext<'_>) -> isize {
    match cc.window_handle().unwrap().as_raw() {
        RawWindowHandle::Win32(w) => w.hwnd.get(),
        _ => 0,
    }
}
pub struct Hotkey {
    thread_id: u32,
    pub alt: bool,
    signal: Arc<AtomicBool>,
}
impl Hotkey {
    pub fn start(hwnd: isize, ctx: Context) -> Option<Self> {
        let (tx, rx) = mpsc::channel();
        let signal = Arc::new(AtomicBool::new(false));
        let wake = signal.clone();
        thread::spawn(move || unsafe {
            let mut msg = MSG::default();
            PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE);
            let regular = RegisterHotKey(
                null_mut(),
                1,
                MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                VK_SPACE as u32,
            ) != 0;
            let alt = crate::preference()
                .and_then(|p| std::fs::read_to_string(p.with_file_name("alt.txt")).ok())
                .is_some_and(|s| s == "1")
                && RegisterHotKey(null_mut(), 2, MOD_ALT | MOD_NOREPEAT, VK_SPACE as u32) != 0;
            if !regular && !alt {
                return;
            }
            if tx.send((GetCurrentThreadId(), alt)).is_err() {
                return;
            }
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                if msg.message == WM_HOTKEY {
                    wake.store(true, Ordering::Release);
                    if IsIconic(hwnd as HWND) != 0 {
                        ShowWindowAsync(hwnd as HWND, SW_RESTORE);
                    }
                    SetForegroundWindow(hwnd as HWND);
                    ctx.request_repaint();
                }
            }
            if regular {
                UnregisterHotKey(null_mut(), 1);
            }
            if alt {
                UnregisterHotKey(null_mut(), 2);
            }
        });
        let (thread_id, alt) = rx.recv_timeout(Duration::from_secs(1)).ok()?;
        Some(Self {
            thread_id,
            alt,
            signal,
        })
    }
    pub fn pressed(&self) -> bool {
        self.signal.swap(false, Ordering::Acquire)
    }
}
impl Drop for Hotkey {
    fn drop(&mut self) {
        unsafe {
            PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0);
        }
    }
}

pub fn place(hwnd: isize, compact: bool, scale: f32) {
    unsafe {
        let window = hwnd as HWND;
        let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return;
        }
        let r = info.rcWork;
        let width = (670. * scale).round() as i32;
        let height = ((if compact { 76. } else { 548. }) * scale).round() as i32;
        let x = r.left + (r.right - r.left - width).max(0) / 2;
        let y = (r.bottom - height - (12. * scale) as i32).max(r.top);
        SetWindowPos(
            window,
            if compact {
                HWND_TOPMOST
            } else {
                HWND_NOTOPMOST
            },
            x,
            y,
            width,
            height,
            SWP_NOACTIVATE,
        );
    }
}

fn times() -> (u64, u64) {
    let mut idle = FILETIME::default();
    let mut kernel = idle;
    let mut user = idle;
    unsafe {
        GetSystemTimes(&mut idle, &mut kernel, &mut user);
    }
    let count = |v: FILETIME| ((v.dwHighDateTime as u64) << 32) | v.dwLowDateTime as u64;
    (count(idle), count(kernel) + count(user))
}
#[derive(Default)]
pub struct Stats {
    last: (u64, u64),
    pub cpu: u64,
    pub ram: u32,
    pub disk: u64,
}
impl Stats {
    pub fn refresh(&mut self) {
        let t = times();
        let total = t.1.saturating_sub(self.last.1);
        if total > 0 {
            self.cpu = 100 - (100 * t.0.saturating_sub(self.last.0) / total).min(100);
        }
        self.last = t;
        let mut m = MEMORYSTATUSEX {
            dwLength: size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        let mut free = 0;
        unsafe {
            GlobalMemoryStatusEx(&mut m);
            GetDiskFreeSpaceExW(windows_sys::w!("C:\\"), &mut free, null_mut(), null_mut());
        }
        self.ram = m.dwMemoryLoad;
        self.disk = free >> 30;
    }
}
pub fn wallpaper() -> Option<Color32> {
    let mut buf = [0u16; 512];
    if unsafe {
        SystemParametersInfoW(
            SPI_GETDESKWALLPAPER,
            buf.len() as u32,
            buf.as_mut_ptr().cast(),
            0,
        )
    } == 0
    {
        return None;
    }
    let path = String::from_utf16(&buf[..buf.iter().position(|v| *v == 0)?]).ok()?;
    if path.starts_with("\\\\") {
        return None;
    }
    let mut reader = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(12000);
    limits.max_image_height = Some(12000);
    limits.max_alloc = Some(180_000_000);
    reader.limits(limits);
    let tiny = reader.decode().ok()?.thumbnail(32, 32).to_rgb8();
    let (mut sum, mut weights) = ([0u64; 3], 0u64);
    for p in tiny.pixels() {
        let weight = 1 + (*p.0.iter().max()? - *p.0.iter().min()?) as u64;
        for (v, c) in sum.iter_mut().zip(p.0) {
            *v += weight * c as u64
        }
        weights += weight;
    }
    let [r, g, b] = sum.map(|v| (107 + v * 143 / (255 * weights.max(1))) as u8);
    Some(Color32::from_rgb(r, g, b))
}
pub enum Update {
    Tint(Color32),
    Track(String),
    Weather(String),
    Folder(bool),
}
pub fn worker(tx: mpsc::Sender<Update>) {
    thread::spawn(move || {
        use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager as Manager;
        use windows::Win32::System::WinRT::*;
        if let Some(color) = wallpaper() {
            let _ = tx.send(Update::Tint(color));
        }
        if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_err() {
            return;
        }
        if let Ok(manager) = Manager::RequestAsync().and_then(|p| p.join()) {
            loop {
                let track = manager
                    .GetCurrentSession()
                    .and_then(|s| s.TryGetMediaPropertiesAsync()?.join())
                    .map(|m| {
                        let title = m.Title().unwrap_or_default().to_string();
                        let artist = m.Artist().unwrap_or_default().to_string();
                        if artist.is_empty() {
                            title
                        } else {
                            format!("{artist} · {title}")
                        }
                    })
                    .unwrap_or_default();
                if tx.send(Update::Track(track)).is_err() {
                    break;
                }
                thread::sleep(Duration::from_secs(3));
            }
        }
        unsafe {
            RoUninitialize();
        }
    });
}
pub fn weather(tx: mpsc::Sender<Update>) {
    thread::spawn(move || {
        use std::os::windows::process::CommandExt;
        let request = || -> Option<String> {
            let curl = std::path::PathBuf::from(std::env::var_os("SystemRoot")?)
                .join(r"System32\curl.exe");
            let response = std::process::Command::new(curl)
              .creation_flags(0x08000000) // CREATE_NO_WINDOW
              .args(["-q","-fsS","--max-time","10","--max-filesize","65536",
                "https://api.open-meteo.com/v1/forecast?latitude=56.63&longitude=47.89&current=temperature_2m"])
              .output().ok()?;
            if !response.status.success() {
                return None;
            }
            let json: serde_json::Value = serde_json::from_slice(&response.stdout).ok()?;
            Some(format!(
                "{:+.0} °C",
                json["current"]["temperature_2m"].as_f64()?
            ))
        };
        let result = request();
        let _ = tx.send(Update::Weather(result.unwrap_or_else(|| "— °C".into())));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cpu_and_memory_ranges() {
        let mut stats = Stats::default();
        stats.refresh();
        thread::sleep(Duration::from_millis(100));
        stats.refresh();
        assert!(stats.cpu <= 100 && stats.ram > 0 && stats.ram <= 100);
    }
    #[test]
    #[ignore = "explicit Open-Meteo check for the fixed Yoshkar-Ola location"]
    fn live_weather() {
        let (tx, rx) = mpsc::channel();
        weather(tx);
        let Update::Weather(value) = rx.recv_timeout(Duration::from_secs(20)).unwrap() else {
            panic!()
        };
        assert!(
            value.ends_with(" °C") && value.chars().any(|c| c.is_ascii_digit()),
            "No live temperature returned"
        );
    }
}
