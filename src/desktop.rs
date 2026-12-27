use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    env, fs,
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    ptr::null_mut,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Dwm::*,
    System::SystemInformation::GetLocalTime,
    UI::{Input::KeyboardAndMouse::*, Shell::ShellExecuteW, WindowsAndMessaging::*},
};

#[derive(Clone, PartialEq, Eq)]
pub enum Target {
    Window(isize),
    Shortcut(PathBuf),
}
#[derive(Clone, PartialEq, Eq)]
pub struct Entry {
    pub title: String,
    pub target: Target,
}

pub fn backdrop(cc: &eframe::CreationContext<'_>) {
    if let Ok(handle) = cc.window_handle()
        && let RawWindowHandle::Win32(w) = handle.as_raw()
    {
        let hwnd = w.hwnd.get() as HWND;
        // DWM may decline the backdrop on older systems or remote desktops.
        unsafe {
            let kind = DWMSBT_TRANSIENTWINDOW;
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_SYSTEMBACKDROP_TYPE as u32,
                (&kind as *const i32).cast(),
                4,
            );
            let round = DWMWCP_ROUND;
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                (&round as *const i32).cast(),
                4,
            );
        }
    }
}
pub fn clock() -> String {
    let mut t = SYSTEMTIME::default();
    unsafe { GetLocalTime(&mut t) };
    format!("{:02}:{:02}", t.wHour, t.wMinute)
}
pub fn windows() -> Vec<Entry> {
    unsafe extern "system" fn collect(h: HWND, data: LPARAM) -> i32 {
        // EnumWindows is synchronous. The caller keeps this vector alive until return.
        unsafe {
            let mut pid = 0;
            GetWindowThreadProcessId(h, &mut pid);
            if pid == std::process::id()
                || IsWindowVisible(h) == 0
                || GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0
                || h == GetShellWindow()
            {
                return 1;
            }
            let mut cloaked = 0u32;
            DwmGetWindowAttribute(
                h,
                DWMWA_CLOAKED as u32,
                (&mut cloaked as *mut u32).cast(),
                4,
            );
            if cloaked != 0 {
                return 1;
            }
            let mut buf = [0u16; 1024];
            let n = GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32);
            if n > 0 {
                let title = String::from_utf16_lossy(&buf[..n as usize]);
                if !title.trim().is_empty() {
                    (*(data as *mut Vec<Entry>)).push(Entry {
                        title,
                        target: Target::Window(h as isize),
                    });
                }
            }
        }
        1
    }
    let mut list = Vec::<Entry>::new();
    unsafe {
        EnumWindows(Some(collect), (&mut list as *mut Vec<Entry>) as isize);
    }
    list
}
/// Respect redirected Start menus. The user directory wins on equal relative paths.
pub fn program_roots() -> &'static [PathBuf] {
    use windows::Win32::{
        System::Com::CoTaskMemFree,
        UI::Shell::{
            FOLDERID_CommonPrograms, FOLDERID_Programs, KF_FLAG_DONT_VERIFY, SHGetKnownFolderPath,
        },
    };
    static ROOTS: std::sync::OnceLock<Vec<PathBuf>> = std::sync::OnceLock::new();
    ROOTS.get_or_init(|| {
        [
            (FOLDERID_Programs, "APPDATA"),
            (FOLDERID_CommonPrograms, "ProgramData"),
        ]
        .into_iter()
        .filter_map(|(id, var)| {
            // The allocated PWSTR belongs to us even if UTF-16 conversion fails.
            let path = unsafe {
                SHGetKnownFolderPath(&id, KF_FLAG_DONT_VERIFY, None)
                    .ok()
                    .and_then(|raw| {
                        let p = raw.to_string().ok();
                        CoTaskMemFree(Some(raw.0.cast()));
                        p.map(PathBuf::from)
                    })
            };
            path.or_else(|| {
                env::var_os(var)
                    .map(|base| PathBuf::from(base).join(r"Microsoft\Windows\Start Menu\Programs"))
            })
        })
        .collect()
    })
}
pub fn program_relative(p: &Path) -> Option<&Path> {
    program_roots()
        .iter()
        .find_map(|root| p.strip_prefix(root).ok())
}
pub fn programs() -> Vec<Entry> {
    fn scan(dir: &Path, entries: &mut Vec<Entry>, depth: u8) {
        if depth == 0 {
            return;
        }
        let Ok(files) = fs::read_dir(dir) else { return };
        for f in files.flatten() {
            let Ok(ft) = f.file_type() else { continue };
            if ft.is_dir() {
                use std::os::windows::fs::MetadataExt;
                if !f.metadata().is_ok_and(|m| m.file_attributes() & 0x400 == 0) {
                    continue;
                }

                scan(&f.path(), entries, depth - 1)
            } else if ft.is_file()
                && f.path()
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"))
            {
                let Some(title) = f
                    .path()
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                else {
                    continue;
                };
                entries.push(Entry {
                    title,
                    target: Target::Shortcut(f.path()),
                });
            }
        }
    }
    let mut entries = vec![];
    for dir in program_roots() {
        scan(dir, &mut entries, 32);
    }
    merge_shortcuts(&mut entries);
    entries.sort_by_cached_key(|e| e.title.to_lowercase());
    entries
}
fn merge_shortcuts(entries: &mut Vec<Entry>) {
    let mut seen = std::collections::HashSet::new();
    entries.retain(|e| match &e.target {
        Target::Shortcut(p) => seen.insert(
            program_relative(p)
                .unwrap_or(p)
                .to_string_lossy()
                .to_lowercase(),
        ),
        Target::Window(_) => false,
    });
}
pub fn open(target: &Target) -> bool {
    unsafe {
        match target {
            Target::Window(win) => {
                let h = *win as HWND;
                if IsWindow(h) == 0 {
                    return false;
                }
                if IsIconic(h) != 0 {
                    ShowWindowAsync(h, SW_RESTORE);
                }
                SetForegroundWindow(h) != 0
            }
            Target::Shortcut(p) => {
                let path: Vec<u16> = p.as_os_str().encode_wide().chain([0]).collect();
                ShellExecuteW(
                    null_mut(),
                    std::ptr::null(),
                    path.as_ptr(),
                    std::ptr::null(),
                    std::ptr::null(),
                    SW_SHOWNORMAL,
                ) as isize
                    > 32
            }
        }
    }
}
pub fn media(i: usize) {
    let k = [
        VK_MEDIA_PREV_TRACK,
        VK_MEDIA_PLAY_PAUSE,
        VK_MEDIA_NEXT_TRACK,
    ][i] as u8;
    unsafe {
        keybd_event(k, 0, 0, 0);
        keybd_event(k, 0, KEYEVENTF_KEYUP, 0);
    }
}

// Request the standard Windows notification center without reading its contents.
pub fn notifications() {
    unsafe {
        if [VK_LWIN, VK_RWIN, VK_MENU, VK_CONTROL, VK_SHIFT, VK_N]
            .iter()
            .any(|key| GetAsyncKeyState(*key as i32) < 0)
        {
            return;
        }
        let mut keys = [INPUT::default(); 4];
        for (input, (key, flags)) in keys.iter_mut().zip([
            (VK_LWIN, KEYEVENTF_EXTENDEDKEY),
            (VK_N, 0),
            (VK_N, KEYEVENTF_KEYUP),
            (VK_LWIN, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP),
        ]) {
            input.r#type = INPUT_KEYBOARD;
            input.Anonymous.ki = KEYBDINPUT {
                wVk: key,
                dwFlags: flags,
                ..Default::default()
            };
        }
        SendInput(keys.len() as u32, keys.as_ptr(), size_of::<INPUT>() as i32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn relative_shortcut_precedence() {
        let roots = program_roots();
        let make = |i: usize, name: &str| Entry {
            title: "Editor".into(),
            target: Target::Shortcut(roots[i].join(name)),
        };
        let first = make(0, r"Tools\Editor.lnk");
        let mut items = vec![
            first.clone(),
            make(1, r"TOOLS\editor.lnk"),
            make(1, r"Office\Editor.lnk"),
            make(1, "Editor.lnk"),
        ];
        merge_shortcuts(&mut items);
        assert_eq!(items.len(), 3);
        assert!(items[0] == first);
    }
    #[test]
    fn start_menu_entries_are_shortcuts() {
        let entries = programs();
        println!("Start menu shortcuts: {}", entries.len());
        assert!(entries.iter().all(|e|matches!(&e.target,Target::Shortcut(p) if p.is_absolute() && p.extension().is_some_and(|x|x.eq_ignore_ascii_case("lnk")))));
    }
    #[test]
    fn native_enumeration() {
        let list = windows();
        println!("Visible windows: {}", list.len());
        assert!(
            list.iter()
                .all(|e| !e.title.is_empty() && matches!(e.target,Target::Window(h) if h!=0))
        );
        assert_eq!(clock().len(), 5);
    }
}
