use super::*;
use std::collections::BTreeSet;
use std::sync::mpsc::{self, Receiver, Sender};
use system::{Hotkey, Stats, Update};
pub struct Extra {
    pub hwnd: isize,
    pub compact: bool,
    pub hotkey: Option<Hotkey>,
    pub tint: Color32,
    pub pins: BTreeSet<PathBuf>,
    pub stats: Stats,
    pub track: String,
    pub weather: weather::Weather,
    pub folder: Option<bool>,
    pub home: Option<PathBuf>,
    pub timer: Option<Instant>,
    pub notice: bool,
    pub(super) tx: Sender<Update>,
    rx: Receiver<Update>,
    next_check: Instant,
}
fn pins_path() -> Option<PathBuf> {
    preference().map(|p| p.with_file_name("pins.txt"))
}
impl Extra {
    pub fn new(cc: &eframe::CreationContext<'_>, demo: bool) -> Self {
        let hwnd = if cfg!(test) { 0 } else { system::handle(cc) };
        let (tx, rx) = mpsc::channel();
        let mut stats = Stats::default();
        stats.refresh();
        let mut pins = BTreeSet::new();
        let mut home = None;
        let mut hotkey = None;
        if !demo {
            hotkey = Hotkey::start(hwnd, cc.egui_ctx.clone());
            system::worker(tx.clone());
            if let Some(path) = pins_path() {
                pins = fs::read_to_string(path)
                    .unwrap_or_default()
                    .lines()
                    .map(PathBuf::from)
                    .collect();
            }
            home = std::env::var_os("TISHTE_WORKSPACE")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute());
            if home.is_none() {
                home = preference()
                    .and_then(|p| fs::read_to_string(p.with_file_name("workspace.txt")).ok())
                    .map(|s| PathBuf::from(s.trim()))
                    .filter(|p| p.is_absolute());
            }
            if home.is_none() {
                home = std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join("Documents"));
            }
        }
        Self {
            hwnd,
            compact: false,
            hotkey,
            tint: MINT,
            pins,
            stats,
            track: if demo {
                "Йошкар-Ола  ·  Тиште".into()
            } else {
                String::new()
            },
            weather: weather::Weather::new(demo),
            folder: None,
            home,
            timer: None,
            notice: false,
            tx,
            rx,
            next_check: Instant::now(),
        }
    }
    pub fn toggle_pin(&mut self, path: &std::path::Path, demo: bool) -> bool {
        let mut next = self.pins.clone();
        if !next.remove(path) {
            next.insert(path.into());
        }
        if !demo {
            let Some(file) = pins_path() else {
                return false;
            };
            let lines = next
                .iter()
                .map(|p| p.to_string_lossy())
                .collect::<Vec<_>>()
                .join("\n");
            if fs::create_dir_all(file.parent().unwrap())
                .and_then(|_| fs::write(&file, lines))
                .is_err()
            {
                return false;
            }
        }
        self.pins = next;
        true
    }
    pub fn refresh(&mut self) {
        while let Ok(update) = self.rx.try_recv() {
            match update {
                Update::Tint(c) => self.tint = c,
                Update::Track(t) => self.track = t,
                Update::Weather(w) => self.weather.finish(w),
                Update::Folder(v) => {
                    self.folder = Some(v);
                    self.next_check = Instant::now() + Duration::from_secs(60);
                }
            }
        }
        if let Some(path) = self
            .home
            .clone()
            .filter(|_| Instant::now() >= self.next_check)
        {
            self.next_check = Instant::now() + Duration::from_secs(3600);
            let tx = self.tx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(Update::Folder(path.is_dir()));
            });
        }
        if self.timer.is_some_and(|d| d <= Instant::now()) {
            self.timer = None;
            self.notice = true;
        }
    }
    fn countdown(&self) -> String {
        if self.notice {
            return "✓ 00:00".into();
        }
        self.timer
            .map(|d| {
                let n = d.saturating_duration_since(Instant::now()).as_secs();
                format!("{:02}:{:02}", n / 60, n % 60)
            })
            .unwrap_or_else(|| "25:00".into())
    }
    fn toggle_timer(&mut self) {
        if self.timer.is_some() || self.notice {
            self.notice = false;
            self.timer = None
        } else {
            self.timer = Some(Instant::now() + Duration::from_secs(25 * 60));
        }
    }
}
impl Panel {
    pub fn change_view(&mut self, ctx: &Context, compact: bool) {
        self.extra.compact = compact;
        system::place(self.extra.hwnd, compact, ctx.pixels_per_point());
        self.focus = !compact;
        ctx.request_repaint();
    }
    pub fn dock(&mut self, ui: &mut Ui) {
        let l = LANGS[self.language];
        let p = ui.painter().clone();
        let ctx = ui.ctx().clone();
        let pos = |x: f32, w: f32| Rect::from_min_size(pos2(x, 14.), vec2(w, 48.));
        let head = ui.interact(pos(8., 53.), ui.id().with("head"), Sense::click_and_drag());
        logo(&p, pos2(35., 38.));
        if head.drag_started() {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }
        let mut expand = head.clicked();
        if expand {
            self.tab = 0;
            self.query.clear();
        }
        let active = self.extra.timer.is_some() || self.extra.notice;
        let title = if active {
            self.extra.countdown()
        } else if !self.extra.track.is_empty() {
            self.extra.track.clone()
        } else {
            format!("{}  ·  {}", l.windows, self.windows.len())
        };
        let mut x = 72.;
        for (i, e) in self
            .apps
            .iter()
            .filter(
                |e| matches!(&e.target,Target::Shortcut(path) if self.extra.pins.contains(path)),
            )
            .take(4)
            .enumerate()
        {
            let symbol = lang::caption(e, self.language)
                .chars()
                .next()
                .unwrap_or('★')
                .to_uppercase()
                .to_string();
            if tile(ui, pos(x, 40.), ("pinned", i), &symbol, false)
                .on_hover_text(lang::tooltip(e, self.language))
                .clicked()
                && !self.demo
            {
                self.error = !desktop::open(&e.target);
            }
            x += 45.;
        }
        let island = pos(x, 376. - x);
        let resp = ui.interact(island, ui.id().with("island"), Sense::click());
        let hover = ctx.animate_bool_with_time(resp.id, resp.hovered(), 0.16);
        p.rect_filled(island.expand(hover * 3.), 22, PANEL);
        label(
            &p.with_clip_rect(island.shrink(7.)),
            island.center(),
            Align2::CENTER_CENTER,
            &short_title(&title, (island.width() / 9.) as usize),
            14.,
            self.extra.tint,
        );
        if resp.on_hover_text(title).clicked() {
            if active {
                self.tab = 3;
                self.query.clear();
            }
            expand = true;
        }
        for (i, s) in ["|◀", "▶ II", "▶|"].iter().enumerate() {
            if tile(ui, pos(387. + i as f32 * 48., 43.), ("play", i), s, false).clicked()
                && !self.demo
            {
                desktop::media(i);
            }
        }
        if tile(ui, pos(536., 74.), "time", &desktop::clock(), false).clicked() {
            expand = true;
            self.query.clear();
            self.tab = 3;
        }
        if tile(ui, pos(618., 41.), "quit", "×", false)
            .on_hover_text(l.close)
            .clicked()
        {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        if expand || ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.change_view(&ctx, false);
        }
    }
    pub fn widgets(&mut self, ui: &mut Ui) {
        let p = ui.painter().clone();
        let s = &self.extra.stats;
        for (i, (title, n)) in [
            ("Процессор", format!("{}%", s.cpu)),
            (
                ["Память", "Шарнымаш", "Шӓрнӹмӓш", "Хәтер"][self.language],
                format!("{}%", s.ram),
            ),
            ("C: ↗", format!("{} ГиБ", s.disk)),
        ]
        .into_iter()
        .enumerate()
        {
            let x = 24. + i as f32 * 210.;
            let r = Rect::from_min_size(pos2(x, 234.), vec2(201., 83.));
            p.rect_filled(r, 14, PANEL);
            label(
                &p,
                pos2(x + 15., 254.),
                Align2::LEFT_CENTER,
                title,
                13.,
                MUTED,
            );
            label(
                &p,
                pos2(x + 15., 288.),
                Align2::LEFT_CENTER,
                &n,
                24.,
                self.extra.tint,
            );
        }
        let r = |x, y, w| Rect::from_min_size(pos2(x, y), vec2(w, 42.));
        if tile(
            ui,
            r(24., 328., 305.),
            "weather",
            &format!(
                "{}  ·  {}    ↻",
                shell::place(2, self.language),
                self.extra.weather.compact(self.language)
            ),
            false,
        )
        .on_hover_text("Open-Meteo · 56.63, 47.89")
        .clicked()
            && !self.demo
        {
            self.extra.weather.poll(true, &self.extra.tx, ui.ctx());
        }
        if tile(
            ui,
            r(340., 328., 305.),
            "timer",
            &format!(
                "{}   {}",
                if self.extra.timer.is_some() {
                    "■"
                } else {
                    "◷"
                },
                self.extra.countdown()
            ),
            self.extra.notice,
        )
        .clicked()
        {
            self.extra.toggle_timer();
        }
        let folder = self.extra.home.clone();
        let path = folder
            .as_ref()
            .map(|x| x.display().to_string())
            .unwrap_or_else(|| "Тиште Studio".into());
        let status = match self.extra.folder {
            Some(true) => "●",
            Some(false) => "×",
            None => "…",
        };
        let button = r(24., 380., 621.);
        if tile(ui, button, "home", "", false)
            .on_hover_text(&path)
            .clicked()
            && self.extra.folder == Some(true)
            && let Some(dir) = folder
        {
            self.error = !dir.is_dir() || !desktop::open(&Target::Shortcut(dir));
        }
        label(
            &p.with_clip_rect(button.shrink(8.)),
            button.left_center() + vec2(15., 0.),
            Align2::LEFT_CENTER,
            &format!("{status}   {path}"),
            14.,
            INK,
        );
        let hint = if self.demo {
            ["Демонстрация", "Ончыктымаш", "Анжыктымаш", "Күрсәтү"][self.language].to_owned()
        } else {
            let space = ["Пробел", "Пробел", "Пробел", "Бушлык"][self.language];
            let suffix = if self.extra.hotkey.is_some() {
                ""
            } else {
                "  ×"
            };
            format!("Ctrl + Alt + {space}{suffix}")
        };
        label(&p, pos2(25., 450.), Align2::LEFT_CENTER, &hint, 14., MUTED);
        ui.put(
            r(470., 428., 175.),
            Hyperlink::from_label_and_url("Open-Meteo ↗", "https://open-meteo.com/"),
        );
    }
}
