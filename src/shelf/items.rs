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
pub(super) struct Art {
    original: native::Raster,
    sizes: std::cell::RefCell<Vec<native::Raster>>,
}
impl Art {
    pub fn new(original: native::Raster) -> Self {
        let original = if original.width() > 128 {
            native::scaled(&original, 128)
        } else {
            original
        };
        Self {
            original,
            sizes: Default::default(),
        }
    }
    pub fn draw(&self, pixels: &mut [u32], width: i32, x: i32, y: i32, side: i32) {
        if side <= 0
            || x < 0
            || y < 0
            || x + side > width
            || (y + side) * width > pixels.len() as i32
        {
            return;
        }
        let mut cache = self.sizes.borrow_mut();
        if !cache.iter().any(|i| i.width() == side as u32) {
            if cache.len() >= 4 {
                cache.remove(0);
            }
            cache.push(native::scaled(&self.original, side as u32));
        }
        let im = cache.iter().find(|i| i.width() == side as u32).unwrap();
        for (dx, dy, p) in im.enumerate_pixels() {
            let [r, g, b, a] = p.0;
            if a == 0 {
                continue;
            }
            let dst = &mut pixels[((y + dy as i32) * width + x + dx as i32) as usize];
            let mut bytes = dst.to_le_bytes();
            for (out, src) in bytes.iter_mut().zip([b, g, r, a]) {
                *out = src.saturating_add(((*out as u16 * (255 - a as u16) + 127) / 255) as u8);
            }
            *dst = u32::from_le_bytes(bytes);
        }
    }
}
pub(super) struct Item {
    pub entry: Entry,
    pub icon: Option<Art>,
    pub key: String,
    pub windows: Vec<Entry>,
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
pub(super) fn alias(title: &str) -> String {
    match title.trim().to_lowercase().as_str() {
        "file explorer" | "проводник" => "explorer",
        "google chrome" => "chrome",
        "microsoft edge" => "msedge",
        "word" | "microsoft word" => "winword",
        "microsoft excel" => "excel",
        "microsoft outlook" => "outlook",
        "microsoft onenote" => "onenote",
        "telegram desktop" => "telegram",
        "visual studio code" => "code",
        "microsoft store" => "winstore.app",
        "powerpoint" | "microsoft powerpoint" => "powerpnt",
        "windows powershell" => "powershell",
        "chatgpt-codex" | "codex" => "chatgpt",
        "access" | "microsoft access" => "msaccess",
        other => other,
    }
    .to_owned()
}
impl Item {
    fn new(entry: Entry, key: String) -> Self {
        let icon = match &entry.target {
            Target::Shortcut(p) => native::shell_icon(p),
            Target::Window(id) => {
                let h = *id as HWND;
                executable(h)
                    .and_then(|p| native::shell_icon(&p))
                    .or_else(|| native::render(window_icon(h)?.0, 32))
            }
        }
        .map(Art::new);
        Self {
            entry,
            key,
            icon,
            windows: Vec::new(),
        }
    }
    pub fn targets(&self) -> &[Entry] {
        if self.windows.is_empty() {
            std::slice::from_ref(&self.entry)
        } else {
            &self.windows
        }
    }
}

fn window_key(entry: &Entry) -> String {
    let Target::Window(id) = entry.target else {
        unreachable!()
    };
    let path = executable(id as HWND);
    let key = path
        .as_ref()
        .and_then(|p| p.file_stem())
        .map(|n| alias(&n.to_string_lossy()))
        .unwrap_or_default();
    // Shared hosts and inaccessible processes do not identify an application.
    if matches!(
        key.as_str(),
        "" | "applicationframehost" | "rundll32" | "dllhost" | "javaw" | "mmc"
    ) {
        format!("#hwnd:{id}")
    } else {
        key
    }
}

// Track paint inputs without storing window titles in settings.
pub(super) fn signature(items: &[Item]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for i in items {
        i.key.hash(&mut h);
        match &i.entry.target {
            Target::Shortcut(p) => p.hash(&mut h),
            Target::Window(id) => id.hash(&mut h),
        }
        for w in &i.windows {
            if let Target::Window(id) = w.target {
                id.hash(&mut h);
            }
            w.title.hash(&mut h);
        }
    }
    h.finish()
}
pub(super) fn refresh(items: &mut Vec<Item>, pins: &[Entry]) {
    let windows = desktop::windows()
        .into_iter()
        .map(|e| (window_key(&e), e))
        .collect();
    regroup(items, pins, windows, Item::new);
}

fn regroup(
    items: &mut Vec<Item>,
    pins: &[Entry],
    mut windows: Vec<(String, Entry)>,
    new: impl Fn(Entry, String) -> Item,
) {
    let mut old = std::mem::take(items);
    // Preserve the order of both apps and cards when Windows changes Z order.
    // Index previous positions once. A group with dozens of documents
    // shouldn't rescan all cards on each comparison during the refresh.
    {
        use std::collections::HashMap;
        let mut groups = HashMap::new();
        let mut positions = HashMap::new();
        for (index, item) in old.iter().enumerate() {
            groups.insert(item.key.as_str(), index);
            for (rank, entry) in item.windows.iter().enumerate() {
                if let Target::Window(hwnd) = entry.target {
                    positions.insert((index, hwnd), rank);
                }
            }
        }
        windows.sort_by_key(|(key, e)| {
            let group = groups.get(key.as_str()).copied().unwrap_or(usize::MAX);
            let rank = match e.target {
                Target::Window(h) => positions.get(&(group, h)).copied().unwrap_or(usize::MAX),
                _ => usize::MAX,
            };
            (group, rank)
        });
    }
    let mut add = |key: String, entry: &Entry, is_pin: bool| {
        if let Some(item) = items.iter_mut().find(|it| it.key == key) {
            if !is_pin {
                item.windows.push(entry.clone())
            }
            return;
        }
        let mut item = if let Some(pos) = old.iter().position(|it| {
            it.key == key
                && (it.entry.target == entry.target
                    || matches!(
                        (&it.entry.target, &entry.target),
                        (Target::Window(_), Target::Window(_))
                    ))
        }) {
            let mut it = old.swap_remove(pos);
            it.windows.clear();
            it.entry = entry.clone();
            it
        } else {
            new(entry.clone(), key)
        };
        if !is_pin {
            item.windows.push(entry.clone())
        }
        items.push(item)
    };
    for pin in pins {
        add(alias(&pin.title), pin, true)
    }
    for (key, e) in windows {
        add(key, &e, false)
    }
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
#[cfg(test)]
mod grouping {
    use super::*;
    fn window(id: isize) -> Entry {
        Entry {
            title: format!("document {id}"),
            target: Target::Window(id),
        }
    }
    fn fake(entry: Entry, key: String) -> Item {
        Item {
            entry,
            key,
            icon: None,
            windows: vec![],
        }
    }
    #[test]
    fn pinned_and_running_windows_keep_one_slot() {
        let pins = [Entry {
            title: "ChatGPT-Codex".into(),
            target: Target::Shortcut("chat.lnk".into()),
        }];
        let mut items = vec![];
        let group = |id| (alias("ChatGPT"), window(id));
        regroup(
            &mut items,
            &pins,
            vec![group(1), group(2), ("word".into(), window(3))],
            fake,
        );
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].targets().len(), 2);
        regroup(&mut items, &pins, vec![group(2), group(1)], fake);
        assert_eq!(items.len(), 1);
        assert!(items[0].targets()[0].target == Target::Window(1));
        regroup(&mut items, &pins, vec![group(2)], fake);
        assert!(items[0].targets()[0].target == Target::Window(2));
        regroup(&mut items, &pins, vec![], fake);
        assert!(items[0].targets() == pins);
        regroup(&mut items, &[], vec![group(1), group(2)], fake);
        assert_eq!(items.len(), 1);
    }
    #[test]
    fn many_documents_keep_stable_groups_across_focus_changes() {
        let pins = [
            "Microsoft Word",
            "Word",
            "Telegram Desktop",
            "Microsoft PowerPoint",
        ]
        .map(|name| Entry {
            title: name.into(),
            target: Target::Shortcut(name.into()),
        });
        let mut items = vec![];
        let mut windows = (1..=300)
            .map(|n| {
                (
                    ["telegram", "powerpnt", "winword"][n as usize % 3].into(),
                    window(n),
                )
            })
            .collect::<Vec<(String, Entry)>>();
        regroup(&mut items, &pins, windows.clone(), fake);
        assert_eq!(items.len(), 3);
        assert!(items.iter().all(|g| g.windows.len() == 100));
        let before = signature(&items);
        windows.reverse();
        regroup(&mut items, &pins, windows, fake);
        assert_eq!(signature(&items), before);
    }
    #[test]
    #[ignore = "Checks the local desktop without recording window titles"]
    fn live_group_count() {
        let _apt = native::Apartment::enter();
        let mut items = Vec::new();
        let pins = desktop::programs()
            .into_iter()
            .filter(|e| alias(&e.title) == "chatgpt")
            .collect::<Vec<_>>();
        refresh(&mut items, &pins);
        let groups = items
            .iter()
            .filter(|g| g.key == "chatgpt")
            .collect::<Vec<_>>();
        println!(
            "Codex groups {}, windows {}",
            groups.len(),
            groups.iter().map(|g| g.windows.len()).sum::<usize>()
        );
        assert_eq!(groups.len(), 1);
        assert!(groups[0].windows.len() >= 2);
    }
}
