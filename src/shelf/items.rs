use super::*;
use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf};
use windows_sys::Win32::System::Threading::*;

pub(super) struct Icon(pub HICON);
impl Drop for Icon {
    fn drop(&mut self) {
        unsafe {
            DestroyIcon(self.0);
        }
    }
}
pub(super) struct Item {
    pub entry: Entry,
    pub icon: Option<Icon>,
    pub key: String,
}
fn executable(h: HWND) -> Option<PathBuf> {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(h, &mut pid);
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if p.is_null() {
            return None;
        }
        let mut buf = [0; 1024];
        let mut n = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(p, 0, buf.as_mut_ptr(), &mut n);
        CloseHandle(p);
        (ok != 0).then(|| PathBuf::from(OsString::from_wide(&buf[..n as usize])))
    }
}
fn window_icon(h: HWND) -> Option<Icon> {
    unsafe {
        for kind in [ICON_BIG, ICON_SMALL2, ICON_SMALL] {
            let mut icon = 0;
            if SendMessageTimeoutW(
                h,
                WM_GETICON,
                kind as usize,
                0,
                SMTO_ABORTIFHUNG | SMTO_BLOCK,
                30,
                &mut icon,
            ) != 0
                && icon != 0
            {
                let owned = CopyIcon(icon as HICON);
                if !owned.is_null() {
                    return Some(Icon(owned));
                }
            }
        }
        for kind in [GCLP_HICON, GCLP_HICONSM] {
            let icon = GetClassLongPtrW(h, kind) as HICON;
            if !icon.is_null() {
                let owned = CopyIcon(icon);
                if !owned.is_null() {
                    return Some(Icon(owned));
                }
            }
        }
        None
    }
}
fn alias(title: &str) -> String {
    match title.to_ascii_lowercase().as_str() {
        "file explorer" | "Проводник" => "explorer",
        "google chrome" => "chrome",
        "microsoft edge" => "msedge",
        "word" => "winword",
        "powerpoint" => "powerpnt",
        "windows powershell" => "powershell",
        "chatgpt-codex" => "chatgpt",
        "access" => "msaccess",
        other => other,
    }
    .to_owned()
}
impl Item {
    fn new(entry: Entry) -> Self {
        let (icon, key) = match &entry.target {
            Target::Shortcut(p) => (native::shell_icon(p).map(Icon), alias(&entry.title)),
            Target::Window(id) => {
                let h = *id as HWND;
                let path = executable(h);
                let key = path
                    .as_ref()
                    .and_then(|p| p.file_stem())
                    .map(|s| s.to_string_lossy().to_ascii_lowercase())
                    .unwrap_or_default();
                let icon = window_icon(h).or_else(|| native::shell_icon(path.as_ref()?).map(Icon));
                (icon, key)
            }
        };
        Self { entry, icon, key }
    }
    pub fn window(&self) -> Option<isize> {
        if let Target::Window(h) = self.entry.target {
            Some(h)
        } else {
            None
        }
    }
}
// Preserve positions across foreground changes. A second window gets its own slot.
pub(super) fn refresh(items: &mut Vec<Item>, pins: &[Entry]) {
    let mut windows = desktop::windows();
    let mut old = std::mem::take(items);
    windows.sort_by_key(|e| {
        old.iter()
            .position(|o| o.entry.target == e.target)
            .unwrap_or(usize::MAX)
    });
    let mut take = |e: Entry| {
        if let Some(i) = old.iter().position(|o| o.entry.target == e.target) {
            let mut item = old.swap_remove(i);
            item.entry = e;
            item
        } else {
            Item::new(e)
        }
    };
    let mut running: Vec<_> = windows.into_iter().map(&mut take).collect();
    for pin in pins {
        let key = alias(&pin.title);
        if let Some(i) = running.iter().position(|o| !key.is_empty() && o.key == key) {
            items.push(running.remove(i));
        } else {
            items.push(take(pin.clone()));
        }
    }
    items.extend(running);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn app_names() {
        assert_eq!(alias("ChatGPT-Codex"), "chatgpt");
        assert_eq!(alias("Word"), "winword");
        assert_eq!(alias("Telegram"), "telegram");
    }
}
