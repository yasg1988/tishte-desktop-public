use super::*;
use serde_json::{Value, json};
const FIRST_NATIVE: usize = 1_000_000;
pub(super) fn unique(entries: &mut Vec<&Entry>) {
    let mut names = std::collections::HashSet::new();
    entries.retain(|e| {
        let n = lang::caption(e, 0).trim().to_lowercase();
        names.insert(match n.as_str() {
            "telegram desktop" => "telegram".into(),
            "microsoft word" => "word".into(),
            "microsoft excel" => "excel".into(),
            "microsoft powerpoint" => "powerpoint".into(),
            _ => n,
        })
    });
}
impl Folders {
    pub fn record(&mut self, t: &Target, apps: &[Entry]) {
        if let Target::Shortcut(path) = t
            && apps.iter().any(|e| e.target == *t)
        {
            let k = path.to_string_lossy();
            let n = self.data["uses"][k.as_ref()].as_u64().unwrap_or(0);
            self.data["uses"][k.as_ref()] = json!(n.saturating_add(1));
            self.save(false);
        }
    }
}
const NAMES: [[&str; 4]; 11] = [
    ["Офис", "Офис", "Офис", "Офис"],
    ["Браузеры", "Браузер-влак", "Браузервлӓ", "Браузерлар"],
    ["Общение", "Кутырымо", "Кутырымаш", "Аралашу"],
    [
        "Нейросети",
        "Нейросеть-влак",
        "Нейросетьвлӓ",
        "Нейрочелтәрләр",
    ],
    ["Разработка", "Ыштымаш", "Ыштымаш", "Эшләү"],
    ["Дизайн", "Дизайн", "Дизайн", "Дизайн"],
    ["Медиа", "Медиа", "Медиа", "Медиа"],
    ["Игры", "Модыш-влак", "Модышвлӓ", "Уеннар"],
    ["Система", "Системе", "Система", "Система"],
    ["Другие", "Весышт", "Весӹвлӓ", "Башка"],
    ["Папка", "Папке", "Папка", "Папка"],
];
fn key(e: &Entry) -> String {
    match &e.target {
        Target::Shortcut(p) => p.to_string_lossy().into_owned(),
        _ => e.title.clone(),
    }
}
pub(super) struct Folders {
    pub active: Option<usize>,
    pub view: usize,
    data: Value,
    pub files: search::Files,
    // Native folder identifiers live separately from the old manual groups.
    native: HashMap<usize, (String, Option<usize>)>,
    paths: HashMap<PathBuf, Option<usize>>,
    history: Vec<(Option<usize>, usize)>,
    ranks: HashMap<usize, u64>,
}
#[derive(Clone)]
pub(super) enum Drag {
    App(String),
    Folder(usize),
}
impl Folders {
    pub fn new(demo: bool) -> Self {
        let data = if demo {
            json!({})
        } else {
            serde_json::from_str::<Value>(&read("folders.json"))
                .ok()
                .filter(Value::is_object)
                .unwrap_or(json!({}))
        };
        let view = data["view"].as_u64().unwrap_or(0).min(2) as usize;
        Self {
            active: None,
            view,
            data,
            files: Default::default(),
            native: Default::default(),
            paths: Default::default(),
            history: Default::default(),
            ranks: Default::default(),
        }
    }
    pub fn save(&mut self, demo: bool) {
        if !demo {
            self.data["view"] = json!(self.view);
            pref("folders.json", &self.data.to_string());
        }
    }
    fn directory(&mut self, relative: &std::path::Path) -> Option<usize> {
        if let Some(id) = self.paths.get(relative) {
            return *id;
        }
        let mut parent = None;
        let mut path = PathBuf::new();
        for part in relative.iter() {
            path.push(part);
            let name = path.to_string_lossy().to_lowercase();
            let next = FIRST_NATIVE + self.data["startPaths"].as_object().map_or(0, |o| o.len());
            let id = self.data["startPaths"][&name].as_u64().map_or_else(
                || {
                    self.data["startPaths"][&name] = json!(next);
                    next
                },
                |id| id as usize,
            );
            self.native
                .entry(id)
                .or_insert_with(|| (part.to_string_lossy().into_owned(), parent));
            parent = Some(id);
        }
        self.paths.insert(relative.into(), parent);
        parent
    }
    fn id(&mut self, e: &Entry) -> Option<usize> {
        if let Some(id) = self.data["apps"][key(e)].as_u64() {
            return Some(id as usize);
        }
        let Target::Shortcut(p) = &e.target else {
            return None;
        };
        let dir = desktop::program_relative(p)?.parent()?;
        self.paths.get(dir).copied().flatten()
    }
    pub fn back(&mut self) -> usize {
        let (parent, page) = self.history.pop().unwrap_or_default();
        self.active = parent;
        page
    }
    fn enter(&mut self, id: usize, page: usize) {
        if self.active.is_none() {
            self.history.clear();
        }
        self.history.push((self.active, page));
        self.active = Some(id);
    }
    pub fn name(&self, id: usize, lang: usize) -> String {
        self.data["names"][id.to_string()]
            .as_str()
            .filter(|v| !v.trim().is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| {
                self.native
                    .get(&id)
                    .map(|v| v.0.clone())
                    .unwrap_or_else(|| NAMES[id.min(10)][lang].to_string())
            })
    }
    pub fn move_to(&mut self, drag: &Drag, id: usize) {
        match drag {
            Drag::App(k) => self.data["apps"][k] = json!(id),
            Drag::Folder(old) => {
                let a = self.rank(*old);
                let b = self.rank(id);
                self.data["order"][old.to_string()] = json!(b);
                self.data["order"][id.to_string()] = json!(a);
            }
        }
    }
    fn rank(&self, id: usize) -> u64 {
        self.data["order"][id.to_string()]
            .as_u64()
            .unwrap_or_else(|| self.ranks.get(&id).copied().unwrap_or(id as u64))
    }
    pub fn pair(&mut self, source: &Drag, e: &Entry) {
        if let Drag::App(k) = source
            && k != &key(e)
        {
            let id = self.data["next"].as_u64().unwrap_or(10).max(10) as usize;
            self.data["next"] = json!(id + 1);
            self.move_to(source, id);
            self.move_to(&Drag::App(key(e)), id);
            self.history.clear();
            self.active = Some(id);
            self.view = 0;
        }
    }
    // Keep direct shortcuts in items. Child folder previews include descendants.
    pub fn groups<'a>(&mut self, items: &mut Vec<&'a Entry>) -> Vec<(usize, Vec<&'a Entry>)> {
        let mut out = std::collections::BTreeMap::new();
        // Resolve every parent before applying saved placements, independent of app order.
        for entry in items.iter() {
            if let Target::Shortcut(p) = &entry.target
                && let Some(path) = desktop::program_relative(p).and_then(|p| p.parent())
            {
                self.directory(path);
            }
        }
        items.retain(|&e| {
            let mut folder = self.id(e);
            if folder == self.active {
                return true;
            }
            // Limit ancestry for a corrupt settings file as well as a deep directory.
            for _ in 0..32 {
                let Some(id) = folder else {
                    break;
                };
                folder = self.native.get(&id).and_then(|v| v.1);
                if folder == self.active {
                    out.entry(id).or_insert_with(Vec::new).push(e);
                    break;
                }
            }
            false
        });
        let mut out: Vec<_> = out.into_iter().collect();
        out.sort_by_cached_key(|(id, _)| self.name(*id, 0).to_lowercase());
        self.ranks.clear();
        self.ranks.extend(
            out.iter()
                .enumerate()
                .map(|(rank, (id, _))| (*id, rank as u64)),
        );
        out.sort_by_key(|(id, _)| self.rank(*id));
        out
    }
}
pub(super) fn draggable(ui: &mut Ui, r: Rect, id: impl std::hash::Hash, drag: Drag) -> Response {
    let b = ui
        .interact(r, ui.id().with(id), Sense::click_and_drag())
        .on_hover_cursor(CursorIcon::PointingHand);
    b.dnd_set_drag_payload(drag);
    if b.dragged()
        && let Some(pt) = ui.ctx().pointer_interact_pos()
    {
        ui.ctx()
            .debug_painter()
            .circle_filled(pt, 10., Color32::LIGHT_BLUE);
    }
    b
}
pub(super) fn app_drag(e: &Entry) -> Drag {
    Drag::App(key(e))
}
impl Shell {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn tile(
        &mut self,
        ui: &mut Ui,
        p: &Painter,
        r: Rect,
        id: usize,
        apps: &[&Entry],
        lang: usize,
        ink: Color32,
        demo: bool,
        open: &mut Option<Target>,
    ) {
        let k = id.to_string();
        let selected = self.folders.data["sizes"][&k].as_u64().unwrap_or(3).min(3) as usize;
        let size = if selected == 3 {
            match apps.len() {
                0..=4 => 0,
                5..=9 => 1,
                _ => 2,
            }
        } else {
            selected
        };
        let (nx, ny) = if size == 1 && apps.len() <= 4 {
            (2, 2)
        } else {
            [(2, 2), (3, 3), (4, 3)][size]
        };
        let side = (r.width() - 12.).min(r.height() - 26.);
        let w = side * [0.82, 1., 1.][size];
        let h = if nx == 4 { w * 0.75 } else { w };
        let tile = Rect::from_center_size(r.center() - vec2(0., 12.), vec2(w, h));
        let color = self.folders.data["colors"][&k].as_u64().unwrap_or(0).min(3) as usize;
        let b = draggable(ui, r, ("folder", id), Drag::Folder(id));
        let tint = [
            Color32::WHITE,
            Color32::LIGHT_BLUE,
            Color32::LIGHT_RED,
            Color32::GOLD,
        ][color];
        p.rect_filled(
            tile,
            15,
            tint.gamma_multiply(if b.contains_pointer() { 0.34 } else { 0.18 }),
        );
        p.rect_stroke(
            tile,
            15,
            Stroke::new(1.3, Color32::from_white_alpha(160)),
            StrokeKind::Inside,
        );
        let mut name = self.folders.name(id, lang);
        text(
            p,
            pos2(r.center().x, tile.bottom() + 17.),
            &fitted(
                p,
                &format!("{}  ·  {}", name, apps.len()),
                15.,
                r.width() - 6.,
            ),
            15.,
            ink,
        );
        let mut enter = b.clicked();
        b.context_menu(|ui| {
            if ui.text_edit_singleline(&mut name).changed() {
                self.folders.data["names"][&k] = json!(name);
                self.folders.save(demo);
            }
            ui.horizontal(|ui| {
                for (i, title) in ["2 × 2", "3 × 3", "4 × 3", "Авто"].iter().enumerate() {
                    if ui.selectable_label(i == selected, *title).clicked() {
                        self.folders.data["sizes"][&k] = json!(i);
                        self.folders.save(demo);
                    }
                }
            });
            ui.horizontal(|ui| {
                for (i, c) in [
                    Color32::WHITE,
                    Color32::LIGHT_BLUE,
                    Color32::LIGHT_RED,
                    Color32::GOLD,
                ]
                .iter()
                .enumerate()
                {
                    if ui.button(RichText::new("●").color(*c).size(23.)).clicked() {
                        self.folders.data["colors"][&k] = json!(i);
                        self.folders.save(demo);
                    }
                }
            });
        });
        let inner = tile.shrink(9.);
        let step = inner.width() / nx as f32;
        for (i, e) in apps.iter().take(nx * ny).enumerate() {
            let count = apps.len().min(nx * ny);
            let rows = count.div_ceil(nx);
            let row_len = if count < nx { count } else { nx };
            let c = inner.center()
                + vec2(
                    (i % nx) as f32 + 0.5 - row_len as f32 / 2.,
                    (i / nx) as f32 + 0.5 - rows as f32 / 2.,
                ) * step;
            let cell = Rect::from_center_size(c, Vec2::splat(step));
            if i == nx * ny - 1 && apps.len() > nx * ny {
                text(p, c, &format!("+{}", apps.len() - i), 15., ink);
                continue;
            }
            let icon = draggable(ui, cell, ("mini", id, i), app_drag(e));
            if icon.hovered() {
                p.rect_filled(cell, 10, Color32::from_white_alpha(50));
            }
            self.icon(
                p,
                e,
                Rect::from_center_size(c, Vec2::splat((step * 0.78).min(48.))),
            );
            if let Some(source) = icon.dnd_release_payload::<Drag>() {
                if matches!(source.as_ref(), Drag::App(_)) {
                    self.folders.pair(&source, e);
                    self.page = 0;
                } else {
                    self.folders.move_to(&source, id)
                }
                self.folders.save(demo);
            }
            if icon.on_hover_text(lang::tooltip(e, lang)).clicked() {
                if selected == 0 || id >= FIRST_NATIVE {
                    enter = true
                } else {
                    *open = Some(e.target.clone())
                }
            }
        }
        if let Some(source) = b.dnd_release_payload::<Drag>() {
            self.folders.move_to(&source, id);
            self.folders.save(demo);
        }
        if enter {
            self.folders.enter(id, self.page);
            self.page = 0;
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn start_tree() {
        let mut f = Folders::new(true);
        let roots = desktop::program_roots();
        let link = |i: usize, name: &str| Entry {
            title: name.into(),
            target: Target::Shortcut(roots[i].join(name)),
        };
        let entries = [
            link(0, "Chrome.lnk"),
            link(0, r"Tools\Editor.lnk"),
            link(1, r"tools\More\Editor.lnk"),
            link(1, r"Tools\Console.lnk"),
        ];
        let all = || entries.iter().collect::<Vec<_>>();
        let mut items = all();
        let groups = f.groups(&mut items);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].1.len(), 3);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "Chrome.lnk");
        let top = groups[0].0;
        f.enter(top, 2);
        items = all();
        let children = f.groups(&mut items);
        assert_eq!(items.len(), 2);
        assert_eq!(children.len(), 1);
        assert_eq!(f.name(children[0].0, 0), "More");
        f.enter(children[0].0, 1);
        items = all();
        assert!(f.groups(&mut items).is_empty());
        assert_eq!(items.len(), 1);
        assert_eq!(f.back(), 1);
        assert_eq!(f.active, Some(top));
        assert_eq!(f.back(), 2);
        assert_eq!(f.active, None);
    }
    #[test]
    fn virtual_folders() {
        let mut f = Folders::new(true);
        let e = |n: &str| Entry {
            title: n.into(),
            target: Target::Shortcut(n.into()),
        };
        let a = e("Word");
        let b = e("Chrome");
        f.pair(&app_drag(&a), &b);
        assert_eq!(f.id(&a), f.id(&b));
        let stored = serde_json::to_string(&f.data).unwrap();
        let mut restored = Folders::new(true);
        restored.data = serde_json::from_str(&stored).unwrap();
        assert_eq!(restored.id(&a), restored.id(&b));
        assert_eq!(restored.id(&a), Some(10));
        f.active = None;
        assert_eq!(f.groups(&mut vec![&a, &b]).len(), 1);
        f.move_to(&app_drag(&a), 0);
        assert_eq!(f.groups(&mut vec![&a, &b]).len(), 2);
        for lang in 0..4 {
            assert!(!f.name(9, lang).is_empty());
        }
    }
}
