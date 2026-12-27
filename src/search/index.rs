use super::{Entry, Target, allowed, local_meta};
use std::{
    path::{Component, Path, PathBuf, Prefix},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

const ROOTS: [&str; 3] = ["Documents", "Desktop", "Downloads"];
const FRESH: Duration = Duration::from_secs(60);
const MAX_ITEMS: usize = 15_000;
const MAX_TEXT: usize = 3 * 1024 * 1024;

#[derive(Default)]
pub struct Files {
    query: String,
    due: Option<Instant>,
    scan: Option<Scan>,
    cache: Option<(Instant, Index)>,
    pub hits: Vec<Entry>,
}

struct Scan {
    cancel: Arc<AtomicBool>,
    rx: mpsc::Receiver<Index>,
}

impl Drop for Scan {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl Files {
    pub fn update(&mut self, q: &str, ctx: &eframe::egui::Context) {
        let q = q.trim();
        let now = Instant::now();
        if q.len() > 128 || q.chars().take(3).count() < 3 {
            self.query.clear();
            self.hits.clear();
            self.scan = None;
            self.due = None;
            if self
                .cache
                .as_ref()
                .is_some_and(|(expires, _)| *expires <= now)
            {
                self.cache = None;
            }
            return;
        }

        // A scan belongs to the index, not the text that started it.
        let q = q.to_lowercase();
        let mut dirty = self.query != q;
        self.query = q;
        if let Some(scan) = &self.scan {
            match scan.rx.try_recv() {
                Ok(index) => {
                    self.cache = Some((now + FRESH, index));
                    dirty = true;
                    self.scan = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.scan = None;
                    self.due = Some(now + Duration::from_secs(5));
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if dirty {
            self.hits = self
                .cache
                .as_ref()
                .map(|(_, index)| index.find(&self.query))
                .unwrap_or_default();
        }
        if self.scan.is_some() {
            return;
        }
        if let Some((expires, _)) = &self.cache
            && *expires > now
        {
            ctx.request_repaint_after(*expires - now);
            return;
        }
        let due = self.due.get_or_insert(now + Duration::from_millis(220));
        if *due > now {
            ctx.request_repaint_after(*due - now);
            return;
        }
        self.due = None;
        let (tx, rx) = mpsc::sync_channel(1);
        let cancel = Arc::<AtomicBool>::default();
        self.scan = Some(Scan {
            cancel: cancel.clone(),
            rx,
        });
        let context = ctx.clone();
        let _ = std::thread::Builder::new()
            .name("Tishte local names".into())
            .spawn(move || {
                let roots = profile().into_iter().flat_map(|p| ROOTS.map(|n| p.join(n)));
                let index = Index::build(roots, &cancel);
                if tx.send(index).is_ok() {
                    context.request_repaint();
                }
            });
        ctx.request_repaint_after(Duration::from_secs(3));
    }
}

fn fixed(path: &Path) -> bool {
    use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return false;
    };
    let (Prefix::Disk(letter) | Prefix::VerbatimDisk(letter)) = prefix.kind() else {
        return false;
    };
    let root = [letter as u16, 58, 92, 0];
    // DRIVE_FIXED only. Mapped network letters are not local disks.
    path.is_absolute() && unsafe { GetDriveTypeW(root.as_ptr()) == 3 }
}

fn local_dir(path: &Path) -> bool {
    path.symlink_metadata()
        .is_ok_and(|m| m.is_dir() && local_meta(&m))
}

fn profile() -> Option<PathBuf> {
    let p = PathBuf::from(std::env::var_os("USERPROFILE")?);
    if !fixed(&p) {
        return None;
    }
    // Inspect parents first so a junction cannot redirect a child lookup.
    let mut current = PathBuf::new();
    for part in p.components() {
        current.push(part);
        match part {
            Component::Prefix(_) | Component::RootDir => {}
            Component::Normal(_) if local_dir(&current) => {}
            _ => return None,
        }
    }
    p.canonicalize().ok().filter(|p| fixed(p))
}

pub fn validate(e: &Entry) -> bool {
    let Target::Shortcut(p) = &e.target else {
        return false;
    };
    let Some(home) = profile() else { return false };
    let Ok(rel) = p.strip_prefix(&home) else {
        return false;
    };
    let mut parts = rel.components();
    let Some(Component::Normal(root)) = parts.next() else {
        return false;
    };
    if !ROOTS.iter().any(|n| root == *n) {
        return false;
    }
    let mut dir = home.join(root);
    let mut parts = parts.peekable();
    while let Some(Component::Normal(name)) = parts.next() {
        if !local_dir(&dir) || name.to_string_lossy().starts_with('.') {
            return false;
        }
        dir.push(name);
        if parts.peek().is_none() {
            return dir == *p
                && p.symlink_metadata().is_ok_and(|m| {
                    local_meta(&m)
                        && if e.title.ends_with(" /") {
                            m.is_dir()
                        } else {
                            m.is_file() && allowed(p)
                        }
                })
                && p.canonicalize().is_ok_and(|v| v == *p);
        }
    }
    false
}

struct Row {
    parent: usize,
    name: String,
    lower: String,
    directory: bool,
}

#[derive(Default)]
struct Index {
    dirs: Vec<(PathBuf, u8)>,
    rows: Vec<Row>,
}

impl Index {
    fn find(&self, q: &str) -> Vec<Entry> {
        self.rows
            .iter()
            .filter(|row| row.lower.contains(q))
            .take(24)
            .map(|row| Entry {
                title: if row.directory {
                    format!("{} /", row.name)
                } else {
                    row.name.clone()
                },
                target: Target::Shortcut(self.dirs[row.parent].0.join(&row.name)),
            })
            .collect()
    }

    fn build(roots: impl IntoIterator<Item = PathBuf>, cancel: &AtomicBool) -> Self {
        let mut index = Self::default();
        let end = Instant::now() + Duration::from_secs(2);
        let stopped = || cancel.load(Ordering::Relaxed) || Instant::now() >= end;
        let mut remaining = MAX_ITEMS;
        let mut bytes = MAX_TEXT;
        for root in roots {
            if stopped() {
                return index;
            }
            if fixed(&root) && local_dir(&root) {
                index.dirs.push((root, 0));
            }
        }
        let mut cursor = 0;
        while cursor < index.dirs.len() && !stopped() && remaining > 0 {
            let parent = cursor;
            cursor += 1;
            let (dir, depth) = &index.dirs[parent];
            let depth = *depth;
            if !local_dir(dir) {
                continue;
            }
            let Ok(files) = std::fs::read_dir(dir) else {
                continue;
            };
            for file in files {
                if stopped() || remaining == 0 {
                    return index;
                }
                remaining -= 1;
                let Ok(file) = file else { continue };
                let Ok(meta) = file.metadata() else { continue };
                if !local_meta(&meta) {
                    continue;
                }
                let Ok(name) = file.file_name().into_string() else {
                    continue;
                };
                if name.starts_with('.')
                    || !(meta.is_dir() || meta.is_file() && allowed(Path::new(&name)))
                {
                    continue;
                }
                let lower = name.to_lowercase();
                if meta.is_dir() && matches!(lower.as_str(), "node_modules" | "target") {
                    continue;
                }
                let Some(left) = bytes.checked_sub(name.capacity() + lower.capacity()) else {
                    return index;
                };
                bytes = left;
                if meta.is_dir() && depth < 4 {
                    let path = file.path();
                    let Some(left) = bytes.checked_sub(path.capacity()) else {
                        return index;
                    };
                    bytes = left;
                    index.dirs.push((path, depth + 1));
                }
                index.rows.push(Row {
                    parent,
                    name,
                    lower,
                    directory: meta.is_dir(),
                });
            }
        }
        index
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Index {
        Index {
            dirs: vec![(PathBuf::from(r"C:\Example"), 0)],
            rows: (0..30)
                .map(|n| {
                    let name = format!("Отчёт {n}.pdf");
                    Row {
                        parent: 0,
                        lower: name.to_lowercase(),
                        name,
                        directory: false,
                    }
                })
                .collect(),
        }
    }

    #[test]
    fn typing_reuses_cached_names_and_limits_results() {
        let mut files = Files {
            cache: Some((Instant::now() + FRESH, sample())),
            ..Default::default()
        };
        let ctx = eframe::egui::Context::default();
        files.update("ОТЧ", &ctx);
        assert_eq!(files.hits.len(), 24);
        files.update("отчёт 29", &ctx);
        assert_eq!(files.hits.len(), 1);
        assert_eq!(files.hits[0].title, "Отчёт 29.pdf");
        assert!(files.due.is_none() && files.scan.is_none());
        files.cache.as_mut().unwrap().0 = Instant::now();
        files.update("отчёт 29", &ctx);
        assert!(files.due.is_some());
        assert_eq!(files.hits.len(), 1);
    }

    #[test]
    fn pending_scan_tracks_latest_text_and_stops_on_clear() {
        let (tx, rx) = mpsc::sync_channel(1);
        let cancel = Arc::<AtomicBool>::default();
        let mut files = Files {
            scan: Some(Scan {
                cancel: cancel.clone(),
                rx,
            }),
            ..Default::default()
        };
        let ctx = eframe::egui::Context::default();
        files.update("отч", &ctx);
        files.update("отчёт 29", &ctx);
        assert!(!cancel.load(Ordering::Relaxed));
        tx.send(sample()).unwrap();
        files.update("отчёт 28", &ctx);
        assert_eq!(files.hits[0].title, "Отчёт 28.pdf");
        let (_tx, rx) = mpsc::sync_channel(1);
        let stop = Arc::<AtomicBool>::default();
        files.scan = Some(Scan {
            cancel: stop.clone(),
            rx,
        });
        files.update("", &ctx);
        assert!(stop.load(Ordering::Relaxed));
        assert!(files.hits.is_empty());
    }

    #[test]
    fn rejects_nonlocal_paths_before_io() {
        for p in [
            r"\\server\share",
            r"\\?\UNC\server\share",
            r"C:relative",
            r"Desktop",
        ] {
            assert!(!fixed(Path::new(p)));
        }
    }
}
