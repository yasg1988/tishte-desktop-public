use super::*;
use serde_json::{Value, json};
use std::sync::mpsc::{self, Receiver, Sender};

/// Enumerate once on first use, then on F5. Resolve only visible Store icons.
#[derive(Default)]
struct Store {
    started: bool,
    programs: Option<Receiver<Vec<Entry>>>,
    requests: Option<Sender<PathBuf>>,
    images: Option<Receiver<(PathBuf, Option<ColorImage>)>>,
}
impl Folders {
    pub fn update_store(
        &mut self,
        ctx: &Context,
        apps: &mut Vec<Entry>,
        icons: &mut HashMap<PathBuf, Option<TextureHandle>>,
        refresh: bool,
    ) {
        let store = &mut self.store;
        if store.programs.is_none() && (!store.started || refresh) {
            let (send, recv) = mpsc::channel();
            store.programs = Some(recv);
            store.started = true;
            let ctx = ctx.clone();
            let current = if refresh { None } else { Some(apps.clone()) };
            std::thread::spawn(move || {
                let apps = desktop::menu_programs(current.unwrap_or_else(desktop::programs));
                let _ = send.send(apps);
                ctx.request_repaint();
            });
        }
        if let Some(rx) = &store.programs {
            match rx.try_recv() {
                Ok(found) => {
                    *apps = found;
                    store.programs = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => store.programs = None,
                _ => {}
            }
        }
        if let Some(rx) = &store.images {
            for (path, image) in rx.try_iter() {
                if let Some(tex) = icons.get_mut(&path) {
                    *tex = image.map(|im| ctx.load_texture("store", im, TextureOptions::LINEAR));
                }
            }
        }
    }
    pub fn request_icon(&mut self, ctx: &Context, path: PathBuf) {
        let store = &mut self.store;
        if store.requests.is_none() {
            let (send, recv) = mpsc::channel::<PathBuf>();
            let (images, rx) = mpsc::channel();
            store.requests = Some(send);
            store.images = Some(rx);
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let _apt = native::Apartment::enter();
                for path in recv {
                    let image = native::icon(&path);
                    if images.send((path, image)).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            });
        }
        if let Some(tx) = &store.requests {
            let _ = tx.send(path);
        }
    }
}

const FIRST_NATIVE: usize = 1_000_000;
pub(super) fn unique(entries: &mut Vec<&Entry>) {
    let mut names = std::collections::HashSet::new();
    entries.retain(|e| names.insert(desktop::menu_name(e)));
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
    store: Store,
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
            store: Store::default(),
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
            self.native.entry(id).or_insert_with(|| {
                let raw = part.to_string_lossy();
                let title = desktop::program_roots()
                    .iter()
                    .filter_map(|root| crate::native::display_name(&root.join(&path)))
                    .find(|s| s != raw.as_ref())
                    .unwrap_or_else(|| raw.into_owned());
                (title, parent)
            });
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
                    .map(|v| lang::folder_label(&v.0, lang).to_owned())
                    .unwrap_or_else(|| NAMES[id.min(10)][lang].to_string())
            })
    }
    pub(super) fn heading(&self, id: usize, l: usize) -> String {
        let title = self.name(id, l);
        let detail = self.description(id, l);
        if detail.is_empty() {
            title
        } else {
            format!("{detail} · {title}")
        }
    }
    fn description(&self, id: usize, l: usize) -> &'static str {
        if self.data["names"][id.to_string()]
            .as_str()
            .is_some_and(|n| !n.trim().is_empty())
        {
            return "";
        }
        self.native
            .get(&id)
            .map_or("", |(name, _)| lang::product_role(name, l))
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
// Shape both lines together so the brand and its translated description
// can wrap independently. Reserve the measured height before placing icons.
pub(super) fn folder_label(
    p: &Painter,
    width: f32,
    name: &str,
    detail: &str,
    ink: Color32,
    header: bool,
) -> std::sync::Arc<eframe::egui::Galley> {
    let sizes = if header {
        [22., 19., 17., 15.]
    } else {
        [13., 12.5, 12., 11.5]
    };
    for (index, size) in sizes.into_iter().enumerate() {
        let font = if header {
            FontId::new(size, FontFamily::Name("bold".into()))
        } else {
            FontId::proportional(size)
        };
        let mut job = eframe::egui::text::LayoutJob::simple(name.to_owned(), font, ink, width);
        job.halign = Align::Center;
        job.wrap.break_anywhere = false;
        if !detail.is_empty() {
            job.append(
                &format!("\n{detail}"),
                0.,
                TextFormat::simple(
                    FontId::proportional(size.min(12.)),
                    ink.gamma_multiply(0.86),
                ),
            );
        }
        let last = index + 1 == sizes.len();
        if last {
            job.wrap.max_rows = if header { 2 } else { 4 };
        }
        let galley = p.layout_job(job);
        if last || galley.size().y <= if header { 46. } else { 51. } {
            return galley;
        }
    }
    unreachable!()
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
        let mut name = self.folders.name(id, lang);
        let role = self.folders.description(id, lang);
        let caption = folder_label(p, r.width() - 10., &name, role, ink, false);
        let label_space = (caption.size().y + 6.).clamp(38., 64.);
        let side = (r.width() - 24.).min(r.height() - label_space);
        let w = side * [0.82, 1., 1.][size];
        let h = if nx == 4 { w * 0.75 } else { w };
        let tile = Rect::from_center_size(pos2(r.center().x, r.top() + side / 2. + 1.), vec2(w, h));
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
        let full = format!("{}  ·  {}", name, apps.len());
        let b = b.on_hover_text(if role.is_empty() {
            full.clone()
        } else {
            format!("{role} · {full}")
        });
        let painter = p.with_clip_rect(r);
        let y = r.bottom() - (label_space + caption.size().y) / 2.;
        painter.galley(pos2(r.center().x, y), caption, ink);
        // Keep the count off the text baseline, including double-digit counts.
        let count = apps.len().to_string();
        let badge_width = (12. + 7. * count.len() as f32).max(20.);
        let center = pos2(
            (tile.right() + 3.).min(r.right() - badge_width / 2. - 2.),
            tile.top() + 9.,
        );
        let badge = Rect::from_center_size(center, vec2(badge_width, 18.));
        painter.rect_filled(badge, 9, Color32::from_rgba_unmultiplied(28, 36, 55, 218));
        painter.rect_stroke(
            badge,
            9,
            Stroke::new(1., Color32::from_white_alpha(135)),
            StrokeKind::Inside,
        );
        painter.text(
            center,
            Align2::CENTER_CENTER,
            count,
            FontId::proportional(11.),
            Color32::WHITE,
        );
        let mut enter = b.clicked();
        b.context_menu(|ui| {
            if ui.text_edit_singleline(&mut name).changed() {
                self.folders.data["names"][&k] = json!(name);
                self.folders.save(demo);
            }
            ui.horizontal(|ui| {
                for (i, title) in [
                    "2 × 2",
                    "3 × 3",
                    "4 × 3",
                    ["Авто", "Автоматла", "Автоматла", "Автоматик"][lang],
                ]
                .iter()
                .enumerate()
                {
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
    fn check_app_layout(apps: &[Entry]) {
        let ctx = Context::default();
        let mut defs = FontDefinitions::default();
        crate::shell::fonts(&mut defs);
        ctx.set_fonts(defs);
        for scale in [1., 1.25, 1.5, 2.] {
            ctx.set_pixels_per_point(scale);
            let _ = ctx.run(RawInput::default(), |ctx| {
                let p = ctx.debug_painter();
                for menu in [616., 760., 880., 908., 960.] {
                    for list in [false, true] {
                        let width = (menu - 32.) / menu_columns(menu, list) as f32
                            - if list { 70. } else { 10. };
                        for e in apps {
                            for l in 0..4 {
                                let c = AppCaption::new(&p, e, l, width, list, Color32::WHITE);
                                for g in std::iter::once(&c.name).chain(c.detail.iter()) {
                                    assert!(
                                        !g.elided && g.size().x <= width + 1.,
                                        "{} at {menu}, {scale}, list={list}, {:?} vs {width}",
                                        g.text(),
                                        g.size()
                                    );
                                }
                                assert!(
                                    c.height() <= if list { 52. } else { 70. },
                                    "{} height {} in list={list} scale={scale}",
                                    c.name.text(),
                                    c.height()
                                );
                            }
                        }
                    }
                }
            });
        }
    }
    #[test]
    fn long_program_names_fit_all_languages_and_views() {
        let entries = [
            "Windows Defender Firewall with Advanced Security",
            "Windows PowerShell ISE 5.1 (x86)",
            "ODBC Data Sources (64-bit)",
            "ODBC Data Sources (32-bit)",
            "Application Verifier (X64)",
            "Remote Desktop Connection",
            "Visual Studio Installer",
        ]
        .map(|name| Entry {
            title: name.into(),
            target: Target::Shortcut("tool.lnk".into()),
        });
        check_app_layout(&entries);
    }
    fn check_folder_layout(labels: &[(String, String)]) {
        let ctx = Context::default();
        let mut defs = FontDefinitions::default();
        crate::shell::fonts(&mut defs);
        ctx.set_fonts(defs);
        for scale in [1., 1.25, 1.5, 2.] {
            ctx.set_pixels_per_point(scale);
            let _ = ctx.run(RawInput::default(), |ctx| {
                let p = ctx.debug_painter();
                for menu in [760., 880., 960.] {
                    let width = (menu - 32.) / 6. - 10.;
                    for (name, detail) in labels {
                        let g = folder_label(&p, width, name, detail, Color32::WHITE, false);
                        assert!(
                            !g.elided && g.size().x <= width + 1. && g.size().y <= 60.,
                            "{name} / {detail} at {width} x {scale}: {:?}",
                            g.size()
                        );
                        let head = format!("‹   {detail} · {name}");
                        let h = folder_label(&p, menu - 402., &head, "", Color32::WHITE, true);
                        assert!(
                            !h.elided && h.size().y <= 48.,
                            "header {head} at {menu} x {scale}"
                        );
                    }
                }
            });
        }
    }
    #[test]
    fn folder_captions_wrap_without_losing_endings() {
        let mut labels = vec![];
        for l in 0..4 {
            for raw in [
                "Telegram Desktop",
                "Visual Studio 2026",
                "Windows PowerShell",
                "Application Verifier (X64)",
                "Windows App Certification Kit",
                "Windows Software Development Kit",
                "Accessibility",
                "Средства Microsoft Office",
            ] {
                labels.push((
                    lang::folder_label(raw, l).to_string(),
                    lang::product_role(raw, l).to_string(),
                ));
            }
        }
        check_folder_layout(&labels);
    }
    #[test]
    fn brand_folders_explain_their_contents_in_each_language() {
        let mut f = Folders::new(true);
        for brand in [
            "Git",
            "OpenAI",
            "Visual Studio",
            "Windows PowerShell",
            "Telegram Desktop",
        ] {
            let id = f.directory(std::path::Path::new(brand)).unwrap();
            for l in 0..4 {
                assert!(!f.description(id, l).is_empty());
                if l > 0 {
                    assert_ne!(f.description(id, l), f.description(id, 0));
                }
            }
            f.data["names"][id.to_string()] = json!("Мой проект");
            assert_eq!(f.description(id, 2), "");
        }
    }
    #[test]
    fn languages_follow_native_tree_and_keep_user_titles() {
        let mut f = Folders::new(true);
        let id = f
            .directory(std::path::Path::new("Administrative Tools"))
            .unwrap();
        for (l, expected) in [
            "Инструменты Windows",
            "Windows ӱзгар-влак",
            "Windows ӹзгӓрвлӓ",
            "Windows кораллары",
        ]
        .iter()
        .enumerate()
        {
            assert_eq!(f.name(id, l), *expected);
        }
        f.data["names"][id.to_string()] = json!("Мои инструменты");
        for l in 0..4 {
            assert_eq!(f.name(id, l), "Мои инструменты");
        }
    }

    #[test]
    #[ignore = "report labels from the current Windows profile"]
    fn live_start_labels() {
        let mut f = Folders::new(true);
        let apps = desktop::menu_programs(desktop::programs());
        let mut items = apps.iter().collect();
        f.groups(&mut items);
        let mut labels = vec![];
        for id in f.native.keys() {
            for l in 0..4 {
                labels.push((f.name(*id, l), f.description(*id, l).to_owned()));
            }
            println!("folder {:?}", [0, 1, 2, 3].map(|l| f.heading(*id, l)));
        }
        check_folder_layout(&labels);
        check_app_layout(&apps);
        for e in apps {
            println!("app {:?}", [0, 1, 2, 3].map(|l| lang::tooltip(&e, l)));
        }
    }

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
    fn store_item_in_nested_folder_survives_reload() {
        let mut f = Folders::new(true);
        let link = Entry {
            title: "Other".into(),
            target: Target::Shortcut(desktop::program_roots()[0].join(r"Tools\More\Other.lnk")),
        };
        let app = Entry {
            title: "App".into(),
            target: Target::Shortcut(r"shell:AppsFolder\Test.Product_123456789abcd!App".into()),
        };
        let mut root = vec![&app, &link];
        let top = f.groups(&mut root)[0].0;
        assert_eq!(root.len(), 1);
        f.enter(top, 0);
        let child = f.groups(&mut vec![&app, &link])[0].0;
        f.move_to(&app_drag(&app), child);
        let mut restored = Folders::new(true);
        restored.data = f.data;
        let mut root = vec![&app, &link];
        assert_eq!(restored.groups(&mut root)[0].1.len(), 2);
        assert!(root.is_empty());
        restored.enter(top, 0);
        restored.enter(child, 0);
        let mut direct = vec![&app, &link];
        assert!(restored.groups(&mut direct).is_empty());
        assert_eq!(direct.len(), 2);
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
