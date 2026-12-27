use super::*;
use serde_json::{Value, json};
const OFTEN: usize = usize::MAX;
const RECENT: usize = usize::MAX - 1;
fn smart(id: usize) -> bool {
    id == OFTEN || id == RECENT
}
fn auxiliary(name: &str) -> bool {
    [
        "деинсталл",
        "удалить ",
        "uninstall",
        "диспетчер записи",
        "журнал телеметрии",
        "языковые параметры",
    ]
    .iter()
    .any(|s| name.starts_with(s))
}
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
    fn uses(&self, e: &Entry) -> u64 {
        self.data["uses"][key(e)].as_u64().unwrap_or(0)
    }
    pub fn recent(&mut self, apps: &[Entry]) {
        if self.count == apps.len() {
            return;
        }
        self.count = apps.len();
        self.created.clear();
        for e in apps {
            if let Target::Shortcut(p) = &e.target
                && let Ok(time) = p.metadata().and_then(|m| m.created())
                && time.elapsed().is_ok_and(|d| d.as_secs() < 30 * 86400)
            {
                self.created.insert(key(e), time);
            }
        }
    }
    pub fn select(&self, items: &mut Vec<&Entry>, id: usize) {
        match id {
            OFTEN => {
                items.retain(|e| self.uses(e) > 0);
                items.sort_by_cached_key(|e| std::cmp::Reverse(self.uses(e)));
                items.truncate(12);
            }
            RECENT => {
                items.retain(|e| self.created.contains_key(&key(e)));
                items.sort_by_cached_key(|e| std::cmp::Reverse(self.created[&key(e)]));
                items.truncate(12);
            }
            _ => items.retain(|e| self.id(e) == id),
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
const RULES: [&str; 9] = [
    "word|excel|powerpoint|outlook|onenote|publisher|office|access 20|microsoft access|wps |libreoffice|acrobat",
    "chrome|edge|firefox|opera|браузер|browser|brave|vivaldi",
    "telegram|whatsapp|discord|zoom|teams|skype|signal|viber",
    "chatgpt|codex|claude|copilot|ollama|gemini|deepseek",
    "visual studio|git |github|android studio|powershell|terminal|терминал|python|rustup|jetbrains|idea|docker|node.js",
    "paint|figma|photoshop|illustrator|blender|corel|inkscape|gimp|фотограф|ножницы",
    "vlc|плеер|player|obs studio|spotify|music|музык|камера|video|audacity",
    "steam|xbox|игры|epic games|minecraft|gog galaxy",
    "windows|диспетчер|проводник|параметры|панель управ|калькулятор|блокнот|реестр|system|настройки|службы|диск|task manager|explorer|notepad",
];
fn category(name: &str) -> usize {
    let n = name.to_lowercase();
    if auxiliary(&n) {
        return 9;
    }
    RULES
        .iter()
        .position(|s| s.split('|').any(|t| n.contains(t)))
        .unwrap_or(9)
}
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
    pub parent: usize,
    pub files: search::Files,
    created: std::collections::HashMap<String, std::time::SystemTime>,
    count: usize,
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
            parent: 0,
            files: Default::default(),
            created: Default::default(),
            count: 0,
        }
    }
    pub fn save(&mut self, demo: bool) {
        if !demo {
            self.data["view"] = json!(self.view);
            pref("folders.json", &self.data.to_string());
        }
    }
    pub fn id(&self, e: &Entry) -> usize {
        self.data["apps"][key(e)]
            .as_u64()
            .map(|v| v as usize)
            .unwrap_or_else(|| category(&e.title))
    }
    pub fn name(&self, id: usize, lang: usize) -> String {
        self.data["names"][id.to_string()]
            .as_str()
            .filter(|v| !v.trim().is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| {
                match id {
                    OFTEN => ["Частые", "Чӱчкыдын", "Чӹчкӹдӹ", "Еш кулланыла"][lang],
                    RECENT => ["Недавно добавлены", "У-влак", "Увлӓ", "Яңалар"][lang],
                    _ => NAMES[id.min(10)][lang],
                }
                .to_string()
            })
    }
    pub fn move_to(&mut self, drag: &Drag, id: usize) {
        if smart(id) {
            return;
        }
        if let Drag::Folder(old) = drag
            && smart(*old)
        {
            return;
        }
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
            .unwrap_or(id as u64)
    }
    pub fn pair(&mut self, source: &Drag, e: &Entry) {
        if let Drag::App(k) = source
            && k != &key(e)
        {
            let id = self.data["next"].as_u64().unwrap_or(10).max(10) as usize;
            self.data["next"] = json!(id + 1);
            self.move_to(source, id);
            self.move_to(&Drag::App(key(e)), id);
            self.active = Some(id);
            self.view = 0;
        }
    }
    pub fn groups<'a>(&self, items: &[&'a Entry]) -> Vec<(usize, Vec<&'a Entry>)> {
        let mut out = std::collections::BTreeMap::new();
        for &e in items {
            out.entry(self.id(e)).or_insert_with(Vec::new).push(e);
        }
        let mut out: Vec<_> = out.into_iter().collect();
        out.sort_by_key(|(id, _)| self.rank(*id));
        for id in [OFTEN, RECENT] {
            let mut dynamic = items.to_vec();
            self.select(&mut dynamic, id);
            if !dynamic.is_empty() {
                out.push((id, dynamic));
            }
        }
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
        let side = (r.width() - 12.).min(164.);
        let w = side * [0.82, 1., 1.][size];
        let h = if nx == 4 { w * 0.75 } else { w };
        let tile = Rect::from_center_size(r.center() - vec2(0., 15.), vec2(w, h));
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
            22,
            tint.gamma_multiply(if b.contains_pointer() { 0.34 } else { 0.18 }),
        );
        p.rect_stroke(
            tile,
            22,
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
                    self.folders.parent = self.page;
                    self.folders.pair(&source, e);
                    self.page = 0;
                } else {
                    self.folders.move_to(&source, id)
                }
                self.folders.save(demo);
            }
            if icon.on_hover_text(lang::tooltip(e, lang)).clicked() {
                if selected == 0 {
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
            self.folders.parent = self.page;
            self.page = 0;
            self.folders.active = Some(id);
        }
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn dynamic_groups() {
        let mut f = Folders::new(true);
        let item = |title: &str| Entry {
            title: title.into(),
            target: Target::Shortcut(title.into()),
        };
        let apps = [item("Telegram Desktop"), item("Telegram"), item("Word")];
        let mut entries = apps.iter().collect::<Vec<_>>();
        unique(&mut entries);
        assert_eq!(entries.len(), 2);
        f.data["uses"]["Word"] = json!(4);
        f.select(&mut entries, OFTEN);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].title, "Word");
        assert_eq!(category("Uninstall Telegram"), 9);
    }
    use super::*;
    #[test]
    fn categories() {
        for (name, id) in [
            ("Word", 0),
            ("Excel", 0),
            ("PowerPoint", 0),
            ("Chrome", 1),
            ("Codex", 3),
            ("Git Bash", 4),
            ("Notepad", 8),
            ("unknown", 9),
        ] {
            assert_eq!(category(name), id);
        }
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
        assert_eq!(restored.id(&a), 10);
        assert_eq!(f.groups(&[&a, &b]).len(), 1);
        f.move_to(&app_drag(&a), 0);
        assert_eq!(f.groups(&[&a, &b]).len(), 2);
        for lang in 0..4 {
            assert!(!f.name(9, lang).is_empty());
        }
    }
}
