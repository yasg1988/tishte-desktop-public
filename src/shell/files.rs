//! On-demand directory reader. Does not register shell handlers or build a disk index.
mod namefilter;
use super::*;
use std::{
    io,
    os::windows::fs::MetadataExt,
    path::Path,
    sync::mpsc::{self, Receiver},
};
const MAX: usize = 50_000;
const TITLE: [&str; 4] = ["Файлы", "Файл-влак", "Файлвлӓ", "Файллар"];
// Only translate Windows profile locations. Paths, user folders and filenames stay literal.
const PLACES: &[(&str, [&str; 4])] = &[
    (
        "Desktop",
        ["Рабочий стол", "Паша ӱстел", "Пӓшӓ ӹстел", "Эш өстәле"],
    ),
    (
        "Documents",
        ["Документы", "Документ-влак", "Документвлӓ", "Документлар"],
    ),
    ("Downloads", ["Загрузки", "Пуртымо", "Пуртымы", "Йөкләүләр"]),
    (
        "Pictures",
        ["Изображения", "Сурет-влак", "Сӱретвлӓ", "Рәсемнәр"],
    ),
    ("Music", ["Музыка", "Муро", "Мыры", "Музыка"]),
    ("Videos", ["Видео", "Видео-влак", "Видеовлӓ", "Видеолар"]),
    (
        "Favorites",
        ["Избранное", "Келшыше", "Келшӹшӹ", "Сайланган"],
    ),
    (
        "Searches",
        ["Поиски", "Кычалмаш-влак", "Кӹчӓлмӓшвлӓ", "Эзләүләр"],
    ),
    (
        "Links",
        ["Ссылки", "Сылтеме-влак", "Сылтэмӹвлӓ", "Сылтамалар"],
    ),
];
fn place_label(home: &Path, path: &Path, lang: usize) -> Option<&'static str> {
    if path == home {
        return Some(["Главная", "Тӱҥ", "Тӹнг", "Баш бит"][lang]);
    }
    if path.parent()? != home {
        return None;
    }
    let leaf = path.file_name()?.to_str()?;
    PLACES
        .iter()
        .find(|(name, _)| leaf.eq_ignore_ascii_case(name))
        .map(|(_, labels)| labels[lang])
}
fn tab_label<'a>(home: &Path, path: &'a Path, lang: usize) -> std::borrow::Cow<'a, str> {
    place_label(home, path, lang)
        .map(std::borrow::Cow::Borrowed)
        .unwrap_or_else(|| {
            path.file_name()
                .unwrap_or(path.as_os_str())
                .to_string_lossy()
        })
}

fn status_label(status: &io::Result<()>, lang: usize) -> String {
    use io::ErrorKind::*;
    let Err(e) = status else {
        return ["Готово", "Ямде", "Ямды", "Әзер"][lang].into();
    };
    let label = match e.kind() {
        AlreadyExists => ["Имя занято", "Лӱм уло", "Лӹм улы", "Исем кулланыла"],
        PermissionDenied => [
            "Нет доступа",
            "Кучылташ ок яра",
            "Кычылташ ак яра",
            "Рөхсәт юк",
        ],
        NotFound => [
            "Файл или папка не найдены",
            "Файл але папке мумо огыл",
            "Файл ӓли папка мӱлдӹ",
            "Файл яки папка табылмады",
        ],
        StorageFull => [
            "Нет места на диске",
            "Дискыште вер уке",
            "Дискӹштӹ вер уке",
            "Дискта урын юк",
        ],
        _ => [
            "Ошибка операции",
            "Пашаште йоҥылыш",
            "Пӓшӓштӹ ялгыш",
            "Гамәлне үтәп булмады",
        ],
    }[lang];
    match e.raw_os_error() {
        Some(code) => format!("{label} ({code})"),
        None => label.into(),
    }
}
struct Row {
    path: PathBuf,
    label: String,
    lower: String,
    dir: bool,
    size: u64,
    stamp: u64,
}
fn read_rows(path: &Path) -> io::Result<Vec<Row>> {
    let mut out = vec![];
    for e in fs::read_dir(path)?.flatten() {
        let Ok(meta) = e.metadata() else {
            continue;
        };
        if meta.file_attributes() & 6 != 0 {
            continue;
        }
        let label = e.file_name().to_string_lossy().into_owned();
        out.push(Row {
            path: e.path(),
            lower: label.to_lowercase(),
            label,
            dir: meta.is_dir(),
            size: meta.len(),
            stamp: meta.last_write_time(),
        });
        if out.len() >= MAX {
            break;
        }
    }
    Ok(out)
}
fn valid(p: &Path) -> bool {
    use std::path::{Component, Prefix};
    p.is_absolute()
        && matches!(p.components().next(),Some(Component::Prefix(x)) if matches!(x.kind(),Prefix::Disk(_)|Prefix::UNC(..)))
        && !p.as_os_str().to_string_lossy().contains('\0')
}
fn size(n: u64) -> String {
    if n < 1024 {
        format!("{n} Б")
    } else if n < 1048576 {
        format!("{:.1} КиБ", n as f64 / 1024.).replace('.', ",")
    } else if n < 1073741824 {
        format!("{:.1} МиБ", n as f64 / 1048576.).replace('.', ",")
    } else {
        format!("{:.2} ГиБ", n as f64 / 1073741824.).replace('.', ",")
    }
}
#[derive(Default)]
struct Tab {
    path: PathBuf,
    addr: String,
    query: String,
    back: Vec<PathBuf>,
    forward: Vec<PathBuf>,
    rows: Vec<Row>,
    shown: Vec<usize>,
    reader: Option<Receiver<io::Result<Vec<Row>>>>,
    failed: bool,
    sort: usize,
    lang: usize,
    rev: bool,
    scroll: bool,
}
impl Tab {
    fn go(&mut self, p: PathBuf, remember: bool, ctx: &Context) {
        if self.reader.is_some() || !valid(&p) {
            return;
        }
        if remember && p != self.path {
            if !self.path.as_os_str().is_empty() {
                self.back.push(self.path.clone());
            }
            self.forward.clear();
        }
        self.addr = p.display().to_string();
        self.path = p.clone();
        self.rows.clear();
        self.shown.clear();
        self.query.clear();
        self.failed = false;
        let (tx, rx) = mpsc::channel();
        self.reader = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(read_rows(&p));
            ctx.request_repaint();
        });
    }
    fn refresh(&mut self, home: &Path, lang: usize) {
        self.lang = lang;
        let filter = if namefilter::has_ext_word(&self.query) {
            namefilter::parse(&self.query)
        } else {
            namefilter::NameFilter {
                name: self.query.trim().into(),
                ..Default::default()
            }
        };
        let term = filter.name.to_lowercase();
        self.shown = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                (r.lower.contains(&term)
                    || (r.dir
                        && place_label(home, &r.path, lang)
                            .is_some_and(|s| s.to_lowercase().contains(&term))))
                    && filter.ext_ok(&r.label)
            })
            .map(|(i, _)| i)
            .collect();
        self.shown.sort_unstable_by(|&i, &j| {
            let (a, b) = (&self.rows[i], &self.rows[j]);
            b.dir.cmp(&a.dir).then_with(|| {
                let cmp = match self.sort {
                    1 => b.size.cmp(&a.size),
                    2 => b.stamp.cmp(&a.stamp),
                    _ => std::cmp::Ordering::Equal,
                }
                .then_with(|| a.lower.cmp(&b.lower));
                if self.rev { cmp.reverse() } else { cmp }
            })
        });
        self.scroll = true;
    }
    fn poll(&mut self, home: &Path, lang: usize) {
        if let Some(rx) = &self.reader {
            match rx.try_recv() {
                Ok(Ok(rows)) => {
                    self.rows = rows;
                    self.refresh(home, lang);
                }
                Err(mpsc::TryRecvError::Empty) => return,
                _ => self.failed = true,
            }
            self.reader = None;
        }
    }
}
#[derive(Default)]
pub(super) struct Browser {
    pub show: bool,
    tabs: Vec<Tab>,
    active: usize,
    pins: Vec<PathBuf>,
    dark: bool,
    job: Option<Receiver<io::Result<PathBuf>>>,
    status: Option<io::Result<()>>,
    folder: Option<String>,
}
impl Browser {
    pub(super) fn new(show: bool) -> Self {
        Self {
            show,
            ..Default::default()
        }
    }
    fn tab(&mut self, p: PathBuf, ctx: &Context) {
        if self.tabs.len() >= 8 {
            return;
        }
        self.active = self.tabs.len();
        let mut tab = Tab::default();
        tab.go(p, true, ctx);
        self.tabs.push(tab);
    }
    pub(super) fn draw(&mut self, ctx: &Context, l: usize, demo: bool) {
        let t = |v: [&'static str; 4]| v[l];
        let home = PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default());
        if self.tabs.is_empty() {
            self.pins = read("places.txt")
                .lines()
                .map(PathBuf::from)
                .filter(|p| valid(p))
                .take(16)
                .collect();
            self.tab(home.join("Documents"), ctx);
        }
        let mut show = true;
        let mut new = None;
        let mut close = None;
        let dark = self.dark;
        let (ink, accent, panel) = if dark {
            (
                Color32::from_rgb(237, 247, 255),
                Color32::from_rgb(117, 217, 255),
                Color32::from_rgba_unmultiplied(16, 32, 53, 224),
            )
        } else {
            (
                Color32::from_rgb(20, 38, 59),
                Color32::from_rgb(16, 93, 158),
                Color32::from_rgba_unmultiplied(237, 248, 255, 232),
            )
        };
        if let Some(rx) = &self.job
            && let Ok(result) = rx.try_recv()
        {
            self.job = None;
            self.status = Some(result.map(|dest| {
                for tab in &mut self.tabs {
                    if tab.path == dest {
                        tab.go(dest.clone(), false, ctx);
                    }
                }
            }));
        }
        let writable = !demo && self.job.is_none();
        let mut action = None;
        let width = (ctx.screen_rect().width() - 64.).clamp(340., 960.);
        let height = (ctx.screen_rect().height() - 320.).clamp(142., 510.);
        Window::new(format!("{}   ·   F3", TITLE[l]))
            .id(Id::new("tishte-files"))
            .open(&mut show)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .resizable(false)
            .collapsible(false)
            .frame(
                Frame::window(&ctx.style())
                    .inner_margin(16)
                    .corner_radius(22)
                    .fill(panel)
                    .stroke(Stroke::new(1., Color32::from_white_alpha(172))),
            )
            .show(ctx, |ui| {
                *ui.visuals_mut() = if dark {
                    Visuals::dark()
                } else {
                    Visuals::light()
                };
                ui.visuals_mut().selection.bg_fill = accent.gamma_multiply(0.25);
                ui.visuals_mut().widgets.inactive.corner_radius = 8.into();
                ui.visuals_mut().override_text_color = Some(ink);
                ui.set_width(width);
                ui.spacing_mut().button_padding = vec2(7., 5.);
                ScrollArea::horizontal()
                    .id_salt("file_tabs")
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for (i, tab) in self.tabs.iter().enumerate() {
                                let title = tab_label(&home, &tab.path, l);
                                if ui
                                    .selectable_label(
                                        i == self.active,
                                        fitted(ui.painter(), &title, 14., 115.),
                                    )
                                    .on_hover_text(&tab.addr)
                                    .clicked()
                                {
                                    self.active = i;
                                }
                                if self.tabs.len() > 1 && ui.small_button("×").clicked() {
                                    close = Some(i);
                                }
                            }
                            if ui
                                .add_enabled(self.tabs.len() < 8, Button::new("+"))
                                .clicked()
                            {
                                new = Some(self.tabs[self.active].path.clone());
                            }
                        });
                    });
                let destinations: Vec<_> = self
                    .tabs
                    .iter()
                    .filter(|tab| {
                        !tab.failed
                            && tab.reader.is_none()
                            && tab.path != self.tabs[self.active].path
                    })
                    .map(|tab| tab.path.clone())
                    .collect();
                let tab = &mut self.tabs[self.active];
                tab.poll(&home, l);
                if tab.lang != l {
                    tab.refresh(&home, l);
                }
                let mut target = None;
                ui.add_enabled_ui(tab.reader.is_none(), |ui| {
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(!tab.back.is_empty(), Button::new("←"))
                            .clicked()
                            && let Some(p) = tab.back.pop()
                        {
                            tab.forward.push(tab.path.clone());
                            tab.go(p, false, ctx);
                        }
                        if ui
                            .add_enabled(!tab.forward.is_empty(), Button::new("→"))
                            .clicked()
                            && let Some(p) = tab.forward.pop()
                        {
                            tab.back.push(tab.path.clone());
                            tab.go(p, false, ctx);
                        }
                        if ui.button("↑").clicked() {
                            target = tab.path.parent().map(PathBuf::from);
                        }
                        if ui.button("↻").clicked() {
                            target = Some(tab.path.clone());
                        }
                        let a =
                            ui.add(TextEdit::singleline(&mut tab.addr).desired_width(width - 240.));
                        if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(Key::L)) {
                            a.request_focus();
                        }
                        if (a.lost_focus() && ctx.input(|i| i.key_pressed(Key::Enter)))
                            || ui.button("↵").clicked()
                        {
                            let p = PathBuf::from(tab.addr.trim());
                            if valid(&p) {
                                target = Some(p);
                            } else {
                                tab.failed = true;
                            }
                        }
                        let pinned = self.pins.contains(&tab.path);
                        if ui
                            .add_enabled(
                                !tab.failed && (pinned || self.pins.len() < 16),
                                Button::new(if pinned { "★" } else { "☆" }),
                            )
                            .clicked()
                        {
                            if pinned {
                                self.pins.retain(|p| p != &tab.path);
                            } else {
                                self.pins.push(tab.path.clone());
                            }
                            if !demo {
                                pref(
                                    "places.txt",
                                    &self
                                        .pins
                                        .iter()
                                        .map(|p| p.display().to_string())
                                        .collect::<Vec<_>>()
                                        .join("\n"),
                                );
                            }
                        }
                    });
                });

                ui.separator();
                ui.allocate_ui_with_layout(
                    vec2(width, height),
                    Layout::left_to_right(Align::Min),
                    |ui| {
                        if width > 610. {
                            ui.allocate_ui_with_layout(
                                vec2(158., height),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    ScrollArea::vertical()
                                .id_salt("locations")
                                .max_height(height)
                                .show(ui, |ui| {
                                    let mut place = |ui: &mut Ui, p: PathBuf, name: &str| {
                                        if ui
                                            .selectable_label(
                                                tab.path == p,
                                                fitted(ui.painter(), name, 14., 126.),
                                            )
                                            .on_hover_text(p.to_string_lossy())
                                            .clicked()
                                        {
                                            target = Some(p);
                                        }
                                    };
                                    place(ui,home.clone(),&tab_label(&home,&home,l));
                                    for (folder, labels) in &PLACES[..4] {
                                        place(ui,home.join(folder),labels[l]);
                                    }
                                    ui.separator();
                                    for p in &self.pins {
                                        place(ui,p.clone(),&tab_label(&home,p,l));
                                    }
                                    let drives = unsafe {
                                        windows_sys::Win32::Storage::FileSystem::GetLogicalDrives()
                                    };
                                    for i in 0..26 {
                                        if drives & (1 << i) != 0 {
                                            let label = format!("{}:\\", (b'A' + i) as char);
                                            place(ui, PathBuf::from(&label), &label);
                                        }
                                    }
                                });
                                },
                            );
                            ui.add_space(4.);
                        }
                        let rw = ui.available_width();
                        ui.allocate_ui_with_layout(
                            vec2(rw, height),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.horizontal(|ui| {
                                    if ui
                                        .add(
                                            TextEdit::singleline(&mut tab.query)
                                                .hint_text(t([
                                                    "Поиск файлов · ext:pdf,docx · -ext:lnk",
                                                    "Файлым кычалаш · ext:pdf,docx · -ext:lnk",
                                                    "Файлӹм кӹчӓлӓш · ext:pdf,docx · -ext:lnk",
                                                    "Файл эзләү · ext:pdf,docx · -ext:lnk",
                                                ]))
                                                .desired_width(rw - 44.),
                                        )
                                        .changed()
                                    {
                                        tab.refresh(&home, l);
                                    }
                                    if ui.button("×").clicked() {
                                        tab.query.clear();
                                        tab.refresh(&home, l);
                                    }
                                });
                                ui.horizontal_wrapped(|ui| {
                                    for (i, title) in [
                                        t(["Имя", "Лӱм", "Лӹм", "Исем"]),
                                        t(["Размер", "Кугыт", "Кугыт", "Күләм"]),
                                        t(["Изменено", "Вашталтын", "Вашталтын", "Үзгәртелде"]),
                                    ]
                                    .iter()
                                    .enumerate()
                                    {
                                        if ui
                                            .selectable_label(
                                                tab.sort == i,
                                                format!(
                                                    "{} {}",
                                                    title,
                                                    if tab.sort != i {
                                                        ""
                                                    } else if tab.rev ^ (i > 0) {
                                                        "↓"
                                                    } else {
                                                        "↑"
                                                    }
                                                ),
                                            )
                                            .clicked()
                                        {
                                            tab.rev = tab.sort == i && !tab.rev;
                                            tab.sort = i;
                                            tab.refresh(&home, l);
                                        }
                                    }
                                    ui.label(format!(
                                        "{} / {}{}",
                                        tab.shown.len(),
                                        tab.rows.len(),
                                        if tab.rows.len() == MAX { "+" } else { "" }
                                    ));
                                });
                                if tab.reader.is_some() {
                                    ui.spinner();
                                } else if tab.failed {
                                    ui.label(LANGS[l].error);
                                } else if tab.shown.is_empty() {
                                    ui.label(LANGS[l].empty);
                                }
                                let mut scroll = ScrollArea::vertical()
                                    .id_salt(("files", self.active))
                                    .max_height(height - 104.);
                                if std::mem::take(&mut tab.scroll) {
                                    scroll = scroll.vertical_scroll_offset(0.);
                                }
                                scroll.show_rows(ui, 30., tab.shown.len(), |ui, range| {
                                    for n in range {
                                        let entry = &tab.rows[tab.shown[n]];
                                        let label = if entry.dir {
                                            place_label(&home, &entry.path, l)
                                                .unwrap_or(&entry.label)
                                        } else {
                                            &entry.label
                                        };
                                        let (rect, b) = ui.allocate_exact_size(
                                            vec2(rw - 16., 30.),
                                            Sense::click(),
                                        );
                                        if b.hovered() {
                                            ui.painter().rect_filled(
                                                rect,
                                                6,
                                                accent.gamma_multiply(0.18),
                                            );
                                        }
                                        let p = ui.painter();
                                        let c = rect.left_center() + vec2(12., 0.);
                                        draw_icon(p, c, entry);
                                        p.text(
                                            rect.left_center() + vec2(30., 0.),
                                            Align2::LEFT_CENTER,
                                            fitted(p, label, 15., rect.width() - 129.),
                                            FontId::proportional(15.),
                                            ink,
                                        );
                                        if !entry.dir {
                                            p.text(
                                                rect.right_center() - vec2(5., 0.),
                                                Align2::RIGHT_CENTER,
                                                size(entry.size),
                                                FontId::proportional(13.),
                                                ink.gamma_multiply(0.8),
                                            );
                                        }
                                        if b.double_clicked() || b.clicked_by(PointerButton::Middle)
                                        {
                                            if entry.dir {
                                                if b.clicked_by(PointerButton::Middle) {
                                                    new = Some(entry.path.clone());
                                                } else {
                                                    target = Some(entry.path.clone());
                                                }
                                            } else if !demo
                                                && b.double_clicked()
                                                && search::allowed(&entry.path)
                                            {
                                                app_open(&entry.path);
                                            }
                                        }
                                        b.on_hover_text(label).context_menu(|ui| {
                                            if writable && !entry.dir && !destinations.is_empty() {
                                                ui.label(t([
                                                    "Копировать во вкладку",
                                                    "Вкладкыш копияш",
                                                    "Вкладкыш копиӓш",
                                                    "Кыстыргычка күчерү",
                                                ]));
                                                for dest in &destinations {
                                                    let label = place_label(&home, dest, l)
                                                        .map(std::borrow::Cow::Borrowed)
                                                        .unwrap_or_else(|| dest.to_string_lossy());
                                                    if ui
                                                        .button(fitted(
                                                            ui.painter(),
                                                            &label,
                                                            14.,
                                                            270.,
                                                        ))
                                                        .on_hover_text(dest.to_string_lossy())
                                                        .clicked()
                                                    {
                                                        action = Some(Operation::Copy(
                                                            entry.path.clone(),
                                                            dest.clone(),
                                                        ));
                                                        ui.close();
                                                    }
                                                }
                                                ui.separator();
                                            }
                                            if entry.dir && ui.button("+").clicked() {
                                                new = Some(entry.path.clone());
                                                ui.close();
                                            }
                                            if ui
                                                .button(t([
                                                    "Копировать путь",
                                                    "Корным копияш",
                                                    "Корным копиӓш",
                                                    "Юлны күчерү",
                                                ]))
                                                .clicked()
                                            {
                                                ctx.copy_text(entry.path.display().to_string());
                                                ui.close();
                                            }
                                        });
                                    }
                                });
                                ui.horizontal_wrapped(|ui| {
                                    if writable
                                        && !tab.failed
                                        && tab.reader.is_none()
                                        && ui
                                            .button(t([
                                                "+ Новая папка",
                                                "+ У папке",
                                                "+ У папка",
                                                "+ Яңа папка",
                                            ]))
                                            .clicked()
                                    {
                                        self.folder = Some(String::new());
                                    }
                                    if !demo
                                        && !tab.failed
                                        && tab.reader.is_none()
                                        && ui
                                            .button(t([
                                                "Открыть в Проводнике",
                                                "Файл-влакыште почаш",
                                                "Файлвлӓштӹ пачаш",
                                                "Файллар аша ачу",
                                            ]))
                                            .clicked()
                                    {
                                        app_open(&tab.path);
                                    }
                                    if self.job.is_some() {
                                        ui.spinner();
                                    } else if let Some(result) = &self.status {
                                        let status = status_label(result, l);
                                        ui.label(fitted(
                                            ui.painter(),
                                            &status,
                                            14.,
                                            ui.available_width().max(65.),
                                        ))
                                        .on_hover_text(status);
                                    }
                                });
                                if writable
                                    && !tab.failed
                                    && tab.reader.is_none()
                                    && let Some(name) = &mut self.folder
                                {
                                    let mut close_input = false;
                                    ui.horizontal(|ui| {
                                        let input = ui.add(
                                            TextEdit::singleline(name)
                                                .desired_width(rw - 110.)
                                                .hint_text(t([
                                                    "Имя папки",
                                                    "Папкан лӱмжӧ",
                                                    "Папкын лӹмжӹ",
                                                    "Папка исеме",
                                                ])),
                                        );
                                        if (ui
                                            .add_enabled(
                                                safe_name(name),
                                                Button::new(t([
                                                    "Создать",
                                                    "Ышташ",
                                                    "Ышташ",
                                                    "Ясау",
                                                ])),
                                            )
                                            .clicked()
                                            || (input.lost_focus()
                                                && ctx.input(|i| i.key_pressed(Key::Enter))))
                                            && safe_name(name)
                                        {
                                            action = Some(Operation::Folder(
                                                tab.path.clone(),
                                                name.clone(),
                                            ));
                                            close_input = true;
                                        }
                                        close_input |= ui.button("×").clicked();
                                    });
                                    if close_input {
                                        self.folder = None;
                                    }
                                }
                            },
                        );
                    },
                );
                ui.small("Тиште  /  rustyfiles 1.3.4  ·  MIT")
                    .on_hover_text(include_str!("../../assets/RUSTYFILES-LICENSE.txt"));
                if let Some(p) = target {
                    tab.go(p, true, ctx);
                }
            });
        if writable && let Some(op) = action {
            let (tx, rx) = mpsc::channel();
            self.job = Some(rx);
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(op.run());
                ctx.request_repaint();
            });
        }
        if let Some(i) = close {
            self.tabs.remove(i);
            if i <= self.active {
                self.active = self.active.saturating_sub(1);
            }
        }
        if let Some(p) = new {
            self.tab(p, ctx);
        }
        self.show = show;
        if !show {
            self.tabs.clear();
            self.active = 0;
        }
    }
}
fn safe_name(n: &str) -> bool {
    let b = n.split('.').next().unwrap().trim_end().to_ascii_uppercase();
    !n.is_empty()
        && n.trim() == n
        && !n.ends_with('.')
        && n.encode_utf16().count() <= 255
        && !n.contains(|c: char| c.is_control() || r#"<>:"/\|?*"#.contains(c))
        && !matches!(
            b.as_str(),
            "AUX" | "CON" | "NUL" | "PRN" | "CONIN$" | "CONOUT$"
        )
        && !b
            .strip_prefix("COM")
            .or_else(|| b.strip_prefix("LPT"))
            .is_some_and(|x| x.chars().count() == 1 && "0123456789¹²³".contains(x))
}
enum Operation {
    Folder(PathBuf, String),
    Copy(PathBuf, PathBuf),
}
impl Operation {
    fn run(self) -> io::Result<PathBuf> {
        match self {
            Self::Folder(dir, name) => {
                if !safe_name(&name) {
                    return Err(io::ErrorKind::InvalidInput.into());
                }
                fs::create_dir(dir.join(name))?;
                Ok(dir)
            }
            Self::Copy(src, dir) => {
                use std::os::windows::ffi::OsStrExt;
                let meta = src.symlink_metadata()?;
                if !meta.is_file() || meta.file_attributes() & 0x400 != 0 {
                    return Err(io::ErrorKind::InvalidInput.into());
                }
                let name = src
                    .file_name()
                    .and_then(|s| s.to_str())
                    .filter(|s| safe_name(s))
                    .ok_or(io::ErrorKind::InvalidInput)?;
                let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
                let dest = wide(&dir.join(name));
                // NUL terminated names, TRUE prevents overwriting existing files.
                if unsafe {
                    windows_sys::Win32::Storage::FileSystem::CopyFileW(
                        wide(&src).as_ptr(),
                        dest.as_ptr(),
                        1,
                    )
                } == 0
                {
                    return Err(io::Error::last_os_error());
                }
                Ok(dir)
            }
        }
    }
}
fn draw_icon(p: &Painter, c: Pos2, entry: &Row) {
    let tile = |x, y, w, h, color| {
        p.rect_filled(Rect::from_center_size(c + vec2(x, y), vec2(w, h)), 2, color)
    };
    if entry.dir {
        tile(-5., -5., 10., 7., Color32::from_rgb(226, 146, 28));
        tile(0., 0., 20., 13., Color32::from_rgb(226, 146, 28));
        tile(0., 2., 20., 12., Color32::from_rgb(255, 205, 78));
        tile(0., -3., 16., 1., Color32::from_white_alpha(175));
    } else {
        let color = match entry.lower.rsplit('.').next().unwrap_or_default() {
            "jpg" | "jpeg" | "png" | "webp" | "gif" => Color32::from_rgb(139, 93, 219),
            "pdf" | "ppt" | "pptx" => Color32::from_rgb(221, 81, 70),
            "xls" | "xlsx" | "csv" => Color32::from_rgb(26, 157, 106),
            _ => Color32::from_rgb(53, 138, 219),
        };
        tile(0., 0., 15., 19., color);
        tile(0., -4., 9., 1.5, Color32::WHITE);
        tile(0., 0., 9., 1.5, Color32::WHITE);
        tile(-2., 4., 5., 1.5, Color32::WHITE);
    }
}
fn app_open(p: &Path) {
    desktop::open(&Target::Shortcut(p.to_owned()));
}
impl Shell {
    pub(super) fn file_button(
        &mut self,
        ui: &mut Ui,
        p: &Painter,
        a: Rect,
        ink: Color32,
        l: usize,
    ) {
        self.files.dark = self.settings.dark(self.current);
        let r = box_at(86., TOP_INSET, 50., 50.);
        self.glass(p, a, r, 21);
        let c = r.center();
        p.rect_filled(
            Rect::from_center_size(c + vec2(0., 2.), vec2(25., 16.)),
            3,
            ink,
        );
        p.rect_filled(
            Rect::from_center_size(c - vec2(6., 7.), vec2(12., 6.)),
            2,
            ink,
        );
        if hit(ui, r, "quick_files")
            .on_hover_text(format!("{}  ·  F3", TITLE[l]))
            .clicked()
            || ui.input(|i| i.key_pressed(Key::F3))
        {
            self.zen = false;
            self.files.show = !self.files.show;
            if self.files.show {
                self.menu = false;
                self.gallery = None;
                self.settings.show = false;
                self.effects.controls = false;
                self.player = false;
            } else {
                self.files = Browser::default();
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn profile_locations_follow_language_without_renaming_user_folders() {
        let home = Path::new(r"C:\Users\Demo");
        let path = home.join("Documents");
        let mut tab = Tab {
            rows: vec![Row {
                path: path.clone(),
                label: "Documents".into(),
                lower: "documents".into(),
                dir: true,
                size: 0,
                stamp: 0,
            }],
            ..Default::default()
        };
        for (lang, name) in ["Документы", "Документ-влак", "Документвлӓ", "Документлар"]
            .iter()
            .enumerate()
        {
            assert_eq!(tab_label(home, &path, lang), *name);
            assert_eq!(
                tab_label(home, &home.join(r"Projects\Documents"), lang),
                "Documents"
            );
            for query in ["documents", *name] {
                tab.query = query.into();
                tab.refresh(home, lang);
                assert_eq!(tab.shown, vec![0]);
            }
        }
        assert_eq!(tab.rows[0].path, path);
    }
    #[test]
    fn operation_messages_follow_language() {
        let error = Err(io::Error::from_raw_os_error(5));
        for (lang, expected) in [
            "Нет доступа",
            "Кучылташ ок яра",
            "Кычылташ ак яра",
            "Рөхсәт юк",
        ]
        .iter()
        .enumerate()
        {
            assert_eq!(status_label(&error, lang), format!("{expected} (5)"));
        }
        assert_eq!(size(1536), "1,5 КиБ");
    }
    #[test]
    fn copy_never_replaces_existing_file() {
        let root = std::env::temp_dir().join(format!(
            "tishte-copy-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        let src = root.join("тест.txt");
        let dst = root.join("Новая");
        Operation::Folder(root.clone(), "Новая".into())
            .run()
            .unwrap();
        fs::write(&src, b"one").unwrap();
        let copy = || Operation::Copy(src.clone(), dst.clone()).run();
        copy().unwrap();
        fs::write(&src, b"two").unwrap();
        assert_eq!(copy().unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        let target = dst.join("тест.txt");
        assert_eq!(fs::read(&target).unwrap(), b"one");
        fs::remove_file(target).unwrap();
        fs::remove_file(src).unwrap();
        fs::remove_dir(dst).unwrap();
        fs::remove_dir(root).unwrap();
    }
    #[test]
    fn safe_names() {
        for name in [
            "..", ".", "CON", "NUL.txt", "com1", "LPT²", "a/b", r"a\b", "a:b", "foo.", "a ", "",
        ] {
            assert!(!safe_name(name), "{name}");
        }
        assert!(safe_name("Йӱд 2026"));
    }
    #[test]
    fn absolute_only() {
        assert!(valid(Path::new(r"C:\Users")));
        assert!(valid(Path::new(r"\\server\share\dir")));
        for p in ["file:foo", "..", r"\\.\PhysicalDrive0", "C:foo"] {
            assert!(!valid(Path::new(p)));
        }
    }
    #[test]
    fn filtering() {
        let mut tab = Tab {
            rows: read_rows(Path::new("src")).unwrap(),
            query: "shell ext:rs".into(),
            ..Default::default()
        };
        tab.refresh(Path::new(""), 0);
        assert_eq!(tab.shown.len(), 1);
        tab.query = "-ext:rs".into();
        tab.refresh(Path::new(""), 0);
        assert!(
            tab.shown
                .iter()
                .all(|i| !tab.rows[*i].label.ends_with(".rs"))
        );
    }
}
