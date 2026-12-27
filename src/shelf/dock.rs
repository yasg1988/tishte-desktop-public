use super::*;
use serde_json::Value;
use std::{fs, path::PathBuf};

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum Density {
    Compact,
    #[default]
    Standard,
    Large,
}
impl Density {
    pub fn read() -> Self {
        match crate::preference()
            .and_then(|p| fs::read_to_string(p.with_file_name("density.txt")).ok())
            .as_deref()
            .map(str::trim)
        {
            Some("compact") => Self::Compact,
            Some("large") => Self::Large,
            _ => Self::Standard,
        }
    }
    pub fn unit(self, dpi: i32) -> i32 {
        dpi.max(96)
            * match self {
                Self::Compact => 48,
                Self::Standard => 64,
                Self::Large => 76,
            }
            / 96
    }
    pub fn min(self, dpi: i32) -> i32 {
        dpi.max(96)
            * match self {
                Self::Compact => 32,
                Self::Standard => 36,
                Self::Large => 48,
            }
            / 96
    }
}

#[derive(Default)]
pub(super) struct Dock {
    order: Vec<String>,
    hidden: Vec<String>,
    system_hidden: Vec<String>,
    pins: Vec<Entry>,
}
fn settings() -> Option<PathBuf> {
    crate::preference().map(|p| p.with_file_name("dock.json"))
}
impl Dock {
    pub fn version() -> Option<std::time::SystemTime> {
        fs::metadata(settings()?).ok()?.modified().ok()
    }
    pub fn load() -> Self {
        let Some(data) = settings()
            .and_then(|p| fs::read(p).ok())
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        else {
            return Self::default();
        };
        let list =
            |k: &str| serde_json::from_value::<Vec<String>>(data[k].clone()).unwrap_or_default();
        // Only resolve Start Menu shortcuts observed on this PC. Restoring a backup
        // never injects a command line or arbitrary executable into the dock.
        let keys = list("pins");
        let pins = if keys.is_empty() {
            vec![]
        } else {
            desktop::programs()
                .into_iter()
                .filter(|e| keys.contains(&items::alias(&e.title)))
                .collect()
        };
        Self {
            order: list("order"),
            hidden: list("hidden"),
            system_hidden: list("system_hidden"),
            pins,
        }
    }
    #[cfg(not(test))]
    fn save(&self) {
        if let Some(path) = settings() {
            let keys: Vec<_> = self.pins.iter().map(|p| items::alias(&p.title)).collect();
            let order: Vec<_> = self
                .order
                .iter()
                .filter(|k| !k.starts_with("#hwnd:"))
                .collect();
            let data = serde_json::json!({"order":order,"hidden":self.hidden,"system_hidden":self.system_hidden,"pins":keys});
            let tmp = path.with_extension("json.new");
            let _ = fs::create_dir_all(path.parent().unwrap())
                .and_then(|_| fs::write(&tmp, data.to_string()))
                .and_then(|_| fs::rename(tmp, path));
        }
    }
    pub fn merged(&self, system: &[Entry], selected: &[Entry]) -> Vec<Entry> {
        let mut seen = std::collections::HashSet::new();
        system
            .iter()
            .cloned()
            .chain(self.pins(selected))
            .filter(|e| {
                let key = items::alias(&e.title);
                !(self.system_hidden.contains(&key)
                    && system.iter().any(|p| items::alias(&p.title) == key))
                    && seen.insert(key)
            })
            .collect()
    }
    pub fn toggle_system(&mut self, key: &str) {
        if self.system_hidden.iter().any(|k| k == key) {
            self.system_hidden.retain(|k| k != key);
        } else {
            self.system_hidden.push(key.into());
        }
        #[cfg(not(test))]
        self.save();
    }
    pub fn pins(&self, selected: &[Entry]) -> Vec<Entry> {
        // pins.txt is shared with Start. Older versions also kept explicit taskbar pins.
        selected
            .iter()
            .chain(
                self.pins
                    .iter()
                    .filter(|e| !self.hidden.contains(&items::alias(&e.title))),
            )
            .cloned()
            .collect()
    }
    pub fn toggle(&mut self, item: &Item, selected: &[Entry]) -> Option<PathBuf> {
        let key = &item.key;
        // Remove old per-dock copies so an unpinned item stays unpinned on restart.
        if self.pins.iter().any(|p| items::alias(&p.title) == *key) || self.hidden.contains(key) {
            self.pins.retain(|p| items::alias(&p.title) != *key);
            self.hidden.retain(|k| k != key);
            #[cfg(not(test))]
            self.save();
        }
        match &item.entry.target {
            Target::Shortcut(path) => selected
                .iter()
                .any(|p| p.target == item.entry.target)
                .then(|| path.clone()),
            Target::Window(_) => desktop::programs()
                .into_iter()
                .find_map(|p| match p.target {
                    Target::Shortcut(path) if items::alias(&p.title) == *key => Some(path),
                    _ => None,
                }),
        }
    }
    pub fn arrange(&self, apps: &mut [Item]) {
        if !self.order.is_empty() {
            apps.sort_by_key(|it| {
                self.order
                    .iter()
                    .position(|key| key == &it.key)
                    .unwrap_or(usize::MAX)
            });
        }
    }
    pub fn reorder(&mut self, apps: &mut Vec<Item>, key: &str, to: usize) {
        let Some(from) = apps.iter().position(|i| i.key == key) else {
            return;
        };
        if from == to || to >= apps.len() {
            return;
        }
        let moved = apps.remove(from);
        apps.insert(to, moved);
        // Keep positions of apps that have temporarily closed.
        // A shared host lacks a stable key, so keep its position only
        // for the currently open window and never persist its handle.
        self.order
            .retain(|k| !k.starts_with("#hwnd:") || apps.iter().any(|it| it.key == *k));
        let mut active = apps.iter().map(|i| &i.key);
        for k in &mut self.order {
            if apps.iter().any(|i| i.key == *k)
                && let Some(next) = active.next()
            {
                *k = next.clone();
            }
        }
        self.order.extend(active.cloned());
        #[cfg(not(test))]
        self.save();
    }
}
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub(super) struct Screen {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}
impl Screen {
    pub fn at(pos: POINT) -> Self {
        unsafe {
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as _,
                ..Default::default()
            };
            if GetMonitorInfoW(MonitorFromPoint(pos, MONITOR_DEFAULTTOPRIMARY), &mut info) == 0 {
                return Self {
                    width: GetSystemMetrics(SM_CXSCREEN),
                    height: GetSystemMetrics(SM_CYSCREEN),
                    ..Default::default()
                };
            }
            let r = info.rcMonitor;
            Self {
                left: r.left,
                top: r.top,
                width: r.right - r.left,
                height: r.bottom - r.top,
            }
        }
    }
    pub fn trigger(self, p: POINT) -> bool {
        let y = p.y - self.top;
        y >= self.height - 8 && y < self.height && (p.x - self.left - self.width / 2).abs() < 300
    }
    pub fn place(self, mut layout: Layout) -> Layout {
        layout.screen = self;
        layout.x += self.left;
        layout.y += self.top;
        layout
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn system_order_merges_local_aliases() {
        let e = |name: &str| Entry {
            title: name.into(),
            target: Target::Shortcut(name.into()),
        };
        let mut dock = Dock::default();
        let win = [e("Google Chrome"), e("Codex")];
        let local = [e("ChatGPT-Codex"), e("Word")];
        let names = |d: &Dock| {
            d.merged(&win, &local)
                .into_iter()
                .map(|e| e.title)
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&dock), ["Google Chrome", "Codex", "Word"]);
        dock.toggle_system("chatgpt");
        assert_eq!(names(&dock), ["Google Chrome", "Word"]);
        dock.toggle_system("chatgpt");
        assert_eq!(names(&dock).len(), 3);
    }
    #[test]
    fn order_preserves_closed_apps() {
        let mut dock = Dock {
            order: vec!["a".into(), "b".into(), "c".into()],
            ..Default::default()
        };
        let mut items = vec![];
        for key in ["a", "c", "d"] {
            let entry = Entry {
                title: key.into(),
                target: Target::Shortcut(key.into()),
            };
            items.push(Item {
                entry,
                icon: None,
                key: key.into(),
                windows: vec![],
            });
        }
        dock.reorder(&mut items, "d", 0);
        assert_eq!(dock.order, ["d", "b", "a", "c"]);
        items.reverse();
        dock.arrange(&mut items);
        assert_eq!(items[0].key, "d");
        let selected = std::slice::from_ref(&items[0].entry);
        assert_eq!(dock.pins(selected).len(), 1);
        assert_eq!(dock.toggle(&items[0], selected), Some(PathBuf::from("d")));
        assert!(dock.pins(&[]).is_empty());
    }
    #[test]
    fn offset_monitor() {
        let s = Screen {
            left: -1920,
            top: -140,
            width: 1920,
            height: 1080,
        };
        let l = s.place(Layout::new(1920, 1080, 96, 8, true));
        assert_eq!(l.hit(l.x + 1, l.y + l.height / 2), 0);
        assert!(s.trigger(POINT { x: -960, y: 939 }));
        assert!(!s.trigger(POINT { x: 960, y: 939 }));
    }
    #[test]
    fn density_scales() {
        for dpi in [96, 120, 144, 192] {
            let [a, b, c] = [Density::Compact, Density::Standard, Density::Large]
                .map(|d| (d.unit(dpi), d.min(dpi)));
            assert!(a.0 < b.0 && b.0 < c.0 && a.1 < b.1 && b.1 < c.1);
        }
    }
}
