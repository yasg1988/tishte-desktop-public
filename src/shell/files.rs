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
        format!("{n} B")
    } else if n < 1048576 {
        format!("{:.1} KiB", n as f64 / 1024.)
    } else if n < 1073741824 {
        format!("{:.1} MiB", n as f64 / 1048576.)
    } else {
        format!("{:.2} GiB", n as f64 / 1073741824.)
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
    fn refresh(&mut self) {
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
            .filter(|(_, r)| r.lower.contains(&term) && filter.ext_ok(&r.label))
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
    fn poll(&mut self) {
        if let Some(rx) = &self.reader {
            match rx.try_recv() {
                Ok(Ok(rows)) => {
                    self.rows = rows;
                    self.refresh();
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
        let width = (ctx.screen_rect().width() - 64.).clamp(520., 960.);
        let height = (ctx.screen_rect().height() - 365.).clamp(145., 510.);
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
                    .fill(Color32::from_rgba_unmultiplied(18, 33, 51, 246))
                    .stroke(Stroke::new(1., Color32::from_white_alpha(110))),
            )
            .show(ctx, |ui| {
                *ui.visuals_mut() = Visuals::dark();
                ui.visuals_mut().override_text_color = Some(Color32::from_rgb(231, 242, 255));
                ui.set_width(width);
                ui.spacing_mut().button_padding = vec2(7., 5.);
                ui.horizontal_wrapped(|ui| {
                    for (i, tab) in self.tabs.iter().enumerate() {
                        let title = tab
                            .path
                            .file_name()
                            .unwrap_or(tab.path.as_os_str())
                            .to_string_lossy();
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
                let tab = &mut self.tabs[self.active];
                tab.poll();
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
                                    place(
                                        ui,
                                        home.clone(),
                                        t(["Главная", "Тӱҥ", "Тӹнг", "Баш бит"]),
                                    );
                                    for (folder, label) in [
                                        (
                                            "Desktop",
                                            t([
                                                "Рабочий стол",
                                                "Паша ӱстел",
                                                "Пӓшӓ ӹстел",
                                                "Эш өстәле",
                                            ]),
                                        ),
                                        (
                                            "Documents",
                                            t([
                                                "Документы",
                                                "Документ-влак",
                                                "Документвлӓ",
                                                "Документлар",
                                            ]),
                                        ),
                                        (
                                            "Downloads",
                                            t(["Загрузки", "Пуртымо", "Пуртымы", "Йөкләүләр"]),
                                        ),
                                        (
                                            "Pictures",
                                            t([
                                                "Изображения",
                                                "Сӱрет-влак",
                                                "Сӹретвлӓ",
                                                "Рәсемнәр",
                                            ]),
                                        ),
                                    ] {
                                        place(ui, home.join(folder), label);
                                    }
                                    ui.separator();
                                    for p in &self.pins {
                                        place(
                                            ui,
                                            p.clone(),
                                            &p.file_name()
                                                .unwrap_or(p.as_os_str())
                                                .to_string_lossy(),
                                        );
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
                        let rw = ui.available_width();
                        ui.allocate_ui_with_layout(
                            vec2(rw, height),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.horizontal(|ui| {
                                    if ui
                                        .add(
                                            TextEdit::singleline(&mut tab.query)
                                                .hint_text("ext:pdf,docx    ·    -ext:lnk")
                                                .desired_width(rw - 44.),
                                        )
                                        .changed()
                                    {
                                        tab.refresh();
                                    }
                                    if ui.button("×").clicked() {
                                        tab.query.clear();
                                        tab.refresh();
                                    }
                                });
                                ui.horizontal(|ui| {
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
                                            tab.refresh();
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
                                scroll.show_rows(ui, 26., tab.shown.len(), |ui, range| {
                                    for n in range {
                                        let entry = &tab.rows[tab.shown[n]];
                                        let (rect, b) = ui.allocate_exact_size(
                                            vec2(rw - 16., 26.),
                                            Sense::click(),
                                        );
                                        if b.hovered() {
                                            ui.painter().rect_filled(
                                                rect,
                                                6,
                                                Color32::from_white_alpha(30),
                                            );
                                        }
                                        let p = ui.painter();
                                        let c = rect.left_center() + vec2(12., 0.);
                                        if entry.dir {
                                            p.rect_filled(
                                                Rect::from_center_size(c, vec2(18., 12.)),
                                                2,
                                                Color32::GOLD,
                                            );
                                            p.rect_filled(
                                                Rect::from_center_size(
                                                    c - vec2(5., 6.),
                                                    vec2(8., 5.),
                                                ),
                                                1,
                                                Color32::GOLD,
                                            );
                                        } else {
                                            p.rect_filled(
                                                Rect::from_center_size(c, vec2(12., 16.)),
                                                2,
                                                Color32::LIGHT_BLUE,
                                            );
                                        }
                                        p.text(
                                            rect.left_center() + vec2(30., 0.),
                                            Align2::LEFT_CENTER,
                                            fitted(p, &entry.label, 15., rect.width() - 129.),
                                            FontId::proportional(15.),
                                            Color32::WHITE,
                                        );
                                        if !entry.dir {
                                            p.text(
                                                rect.right_center() - vec2(5., 0.),
                                                Align2::RIGHT_CENTER,
                                                size(entry.size),
                                                FontId::proportional(13.),
                                                Color32::LIGHT_GRAY,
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
                                        b.context_menu(|ui| {
                                            if entry.dir && ui.button("+").clicked() {
                                                new = Some(entry.path.clone());
                                                ui.close();
                                            }
                                            if ui
                                                .button(t([
                                                    "Копировать путь",
                                                    "Корным копияш",
                                                    "Корным копиäш",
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
                                if !demo
                                    && !tab.failed
                                    && tab.reader.is_none()
                                    && ui
                                        .button(t([
                                            "Открыть в Проводнике",
                                            "Проводникышто почаш",
                                            "Проводникышты пачаш",
                                            "Windows аша ачу",
                                        ]))
                                        .clicked()
                                {
                                    app_open(&tab.path);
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
        let r = box_at(92., 22., 50., 50.);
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
        tab.refresh();
        assert_eq!(tab.shown.len(), 1);
        tab.query = "-ext:rs".into();
        tab.refresh();
        assert!(
            tab.shown
                .iter()
                .all(|i| !tab.rows[*i].label.ends_with(".rs"))
        );
    }
}
