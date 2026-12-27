#![windows_subsystem = "windows"]
mod calendar;
mod desktop;
mod lang;
mod native;
mod panel;
mod search;
mod shelf;
mod shell;
mod startup;
mod system;
mod taskbar;
mod weather;
use desktop::{Entry, Target};
use eframe::egui::*;
use lang::LANGS;
use std::{
    fs,
    path::PathBuf,
    time::{Duration, Instant},
};

const INK: Color32 = Color32::from_rgb(236, 245, 255);
const MUTED: Color32 = Color32::from_rgb(170, 191, 210);
const MINT: Color32 = Color32::from_rgb(109, 237, 202);
const PANEL: Color32 = Color32::from_rgb(27, 45, 65);
fn label(p: &Painter, pos: Pos2, align: Align2, s: &str, size: f32, c: Color32) {
    p.text(pos, align, s, FontId::proportional(size), c);
}
fn tile(ui: &mut Ui, r: Rect, id: impl std::hash::Hash, s: &str, active: bool) -> Response {
    let res = ui
        .interact(r, ui.id().with(id), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let p = ui.painter();
    let lift = ui.ctx().animate_bool_with_time(res.id, res.hovered(), 0.13);
    let r = r.translate(vec2(0., -1.6 * lift));
    p.rect_filled(
        r,
        10,
        if active {
            MINT
        } else if res.hovered() || res.has_focus() {
            Color32::from_rgb(51, 77, 97)
        } else {
            PANEL
        },
    );
    label(
        p,
        r.center(),
        Align2::CENTER_CENTER,
        s,
        14.,
        if active {
            Color32::from_rgb(9, 36, 42)
        } else {
            INK
        },
    );
    res
}
fn logo(p: &Painter, center: Pos2) {
    for i in 0..8 {
        let u = Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4);
        let v = u.rot90();
        p.add(Shape::convex_polygon(
            vec![
                center + u * 4.,
                center + u * 11. + v * 3.8,
                center + u * 19.,
                center + u * 11. - v * 3.8,
            ],
            if i % 2 == 0 {
                MINT
            } else {
                Color32::from_rgb(114, 169, 248)
            },
            Stroke::NONE,
        ));
    }
}
fn short_title(s: &str, limit: usize) -> String {
    if s.chars().count() <= limit {
        s.to_owned()
    } else {
        s.chars()
            .take(limit.saturating_sub(1))
            .chain(['…'])
            .collect()
    }
}
fn preference() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(|v| PathBuf::from(v).join("TishteDesktop").join("language.txt"))
}
#[derive(Default)]
struct Session {
    requested: bool,
    guard: Option<taskbar::Guard>,
    shelf: Option<shelf::Shelf>,
    failed: bool,
}
impl Session {
    fn poll(&mut self, ctx: &Context, hwnd: isize) -> Option<shelf::StartAction> {
        if self.requested && ctx.cumulative_frame_nr() >= 2 {
            self.requested = false;
            if let Some(shelf) = shelf::Shelf::new(hwnd, ctx.clone())
                && let Ok(guard) = taskbar::Guard::start(hwnd)
            {
                self.shelf = Some(shelf);
                self.guard = Some(guard);
            } else {
                self.failed = true;
            }
        }
        if self.guard.as_ref().is_some_and(|guard| !guard.is_alive())
            || self.shelf.as_ref().is_some_and(|s| !s.alive())
        {
            self.guard.take();
            self.shelf.take();
            self.failed = true;
        }
        self.shelf.as_ref().and_then(|s| s.take_start())
    }
}
struct Panel {
    session: Session,
    shell: Option<shell::Shell>,
    month: calendar::Month,
    extra: panel::Extra,
    language: usize,
    apps: Vec<Entry>,
    windows: Vec<Entry>,
    query: String,
    tab: usize,
    selected: usize,
    last: Instant,
    focus: bool,
    error: bool,
    demo: bool,
}
impl Panel {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        desktop::backdrop(cc);
        let mut fonts = FontDefinitions::default();
        let dir = PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into()))
            .join("Fonts");
        for file in ["segoeui.ttf", "seguisym.ttf"] {
            if let Ok(bytes) = fs::read(dir.join(file)) {
                fonts
                    .font_data
                    .insert(file.into(), FontData::from_owned(bytes).into());
                let family = fonts.families.entry(FontFamily::Proportional).or_default();
                if file == "segoeui.ttf" {
                    family.insert(0, file.into())
                } else {
                    family.push(file.into())
                }
            }
        }
        shell::fonts(&mut fonts);
        cc.egui_ctx.set_fonts(fonts);
        cc.egui_ctx.set_theme(Theme::Dark);
        cc.egui_ctx.set_visuals(Visuals::dark());
        let arg = std::env::args().find_map(|s| s.strip_prefix("--lang=").map(str::to_owned));
        let demo = cfg!(test) || std::env::args().any(|s| s == "--demo");
        let language = lang::index(
            &arg.or_else(|| preference().and_then(|p| fs::read_to_string(p).ok()))
                .unwrap_or_default(),
        );
        let windows = if shell::tour() {
            Vec::new()
        } else if demo {
            demo_windows(language)
        } else {
            desktop::windows()
        };
        Self {
            session: Session::default(),
            shell: (!shell::classic()).then(|| shell::Shell::new(&cc.egui_ctx, demo)),
            language,
            month: calendar::Month::current(),
            extra: panel::Extra::new(cc, demo || shell::tour()),
            apps: if demo {
                ["Тиште Studio", "Календарь", "Блокнот"]
                    .into_iter()
                    .map(|s| Entry {
                        title: s.into(),
                        target: Target::Shortcut(s.into()),
                    })
                    .collect()
            } else {
                desktop::programs()
            },
            windows,
            tab: 0,
            query: String::new(),
            selected: 0,
            last: Instant::now(),
            focus: true,
            error: false,
            demo,
        }
    }
}
fn demo_windows(language: usize) -> Vec<Entry> {
    let l = LANGS[language];
    [
        "Тиште Studio",
        shell::place(2, language),
        l.apps,
        l.search,
        l.music,
    ]
    .into_iter()
    .map(|title| Entry {
        title: title.into(),
        target: Target::Window(0),
    })
    .collect()
}
impl eframe::App for Panel {
    fn raw_input_hook(&mut self, _: &Context, input: &mut RawInput) {
        // egui sizes the font atlas from the GL limit (often 16K).
        // A narrower atlas grows vertically as new glyphs are requested.
        if let Some(limit) = &mut input.max_texture_side {
            *limit = (*limit).min(2048);
        }
    }

    fn clear_color(&self, _: &Visuals) -> [f32; 4] {
        [0.; 4]
    }
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        ctx.request_repaint_after(Duration::from_millis(900));
        self.extra.refresh();
        self.extra.weather.poll(false, &self.extra.tx, ctx);
        if self.session.requested {
            ctx.request_repaint();
        }
        let start = self.session.poll(ctx, self.extra.hwnd);
        let shortcut = self.extra.hotkey.as_ref().is_some_and(|k| k.pressed());
        if start.is_some() || shortcut {
            self.query.clear();
            self.selected = 0;
            self.tab = 0;
            if let Some(sh) = self.shell.as_mut() {
                sh.apply_start(start.unwrap_or(shelf::StartAction::Set(true)));
                self.focus = sh.menu;
                if sh.menu {
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                }
            } else {
                self.change_view(ctx, false);
            }
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
        if self.last.elapsed() > Duration::from_millis(850) {
            if !self.demo && !shell::tour() {
                self.windows = desktop::windows();
            }
            self.extra.stats.refresh();
            self.last = Instant::now();
        }
        let previous_language = self.language;
        CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
            if let Some(mut sh) = self.shell.take() {
                sh.draw(self, ui);
                self.shell = Some(sh);
            } else {
                self.draw_panel(ctx, ui)
            }
        });
        if self.language != previous_language {
            if self.demo && !shell::tour() {
                self.windows = demo_windows(self.language);
            }
            ctx.request_repaint();
        }
    }
}
impl Panel {
    fn draw_panel(&mut self, ctx: &Context, ui: &mut Ui) {
        let l = LANGS[self.language];
        let a = ui.max_rect();
        let w = a.width();
        let h = a.height();
        let p = ui.painter().clone();
        let rect = |x, y, width, height| Rect::from_min_size(pos2(x, y), vec2(width, height));
        let accent = self.extra.tint;
        p.rect_filled(
            a,
            18,
            Color32::from_rgba_unmultiplied(
                5 + accent.r() / 12,
                10 + accent.g() / 14,
                26 + accent.b() / 13,
                222,
            ),
        );
        p.rect_stroke(
            a.shrink(0.5),
            18,
            Stroke::new(1., Color32::from_white_alpha(55)),
            StrokeKind::Inside,
        );
        if self.extra.compact {
            self.dock(ui);
            return;
        }
        if tile(
            ui,
            rect(w - 151., 18., 35., 35.),
            "bell",
            "◉",
            self.extra.notice,
        )
        .on_hover_text("Windows · Win + N")
        .clicked()
            && !self.demo
        {
            if self.extra.notice {
                self.extra.notice = false;
                self.tab = 3;
                self.query.clear();
            } else {
                desktop::notifications();
            }
        }
        if tile(ui, rect(w - 208., 18., 50., 35.), "dock", "▰", false)
            .on_hover_text(l.bar)
            .clicked()
        {
            self.change_view(ctx, true);
            return;
        }
        if ui
            .interact(
                rect(6., 4., w - 280., 58.),
                ui.id().with("move"),
                Sense::drag(),
            )
            .drag_started()
        {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }
        logo(&p, pos2(42., 36.));
        label(&p, pos2(74., 34.), Align2::LEFT_CENTER, "Тиште", 26., INK);
        label(
            &p,
            pos2(w - 229., 35.),
            Align2::RIGHT_CENTER,
            &desktop::clock(),
            19.,
            MINT,
        );
        if tile(ui, rect(w - 108., 18., 37., 35.), "min", "—", false).clicked() {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
        }
        if tile(ui, rect(w - 60., 18., 37., 35.), "close", "×", false)
            .on_hover_text(l.close)
            .clicked()
        {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        let step = (w - 40.) / 4.;
        for (i, loc) in LANGS.iter().enumerate() {
            if tile(
                ui,
                rect(24. + step * i as f32, 72., step - 8., 34.),
                ("lang", i),
                loc.name,
                self.language == i,
            )
            .clicked()
            {
                self.language = i;
                if !self.demo
                    && let Some(file) = preference()
                {
                    let _ = fs::create_dir_all(file.parent().unwrap())
                        .and_then(|_| fs::write(file, loc.code));
                }
            }
        }
        let field = rect(24., 122., w - 48., 48.);
        p.rect_filled(field, 12, Color32::from_white_alpha(15));
        p.circle_stroke(pos2(48., 144.), 7., Stroke::new(2., MUTED));
        p.line_segment([pos2(53., 149.), pos2(59., 155.)], Stroke::new(2., MUTED));
        let edit = ui.put(
            rect(72., 134., w - 130., 26.),
            TextEdit::singleline(&mut self.query)
                .font(FontId::proportional(17.))
                .hint_text(RichText::new(l.search).color(MUTED))
                .frame(false)
                .text_color(INK),
        );
        if self.focus {
            edit.request_focus();
            self.focus = false;
        }
        if edit.changed() {
            self.selected = 0;
            self.error = false;
        }
        if !self.query.is_empty()
            && tile(ui, rect(w - 66., 130., 32., 32.), "clear", "×", false).clicked()
        {
            self.query.clear();
            self.focus = true;
            self.selected = 0;
        }
        let searching = !self.query.trim().is_empty();
        let mut activate = None;
        let mut moved = edit.changed() || self.focus;
        let esc = ctx.input(|i| i.key_pressed(Key::Escape));
        if esc {
            if self.query.is_empty() {
                ctx.send_viewport_cmd(ViewportCommand::Close)
            } else {
                self.query.clear();
                self.focus = true;
                self.selected = 0;
            }
        }
        for (i, title) in [l.windows, l.apps, l.pins, l.widgets, l.calendar]
            .iter()
            .enumerate()
        {
            if tile(
                ui,
                rect(24. + i as f32 * 119., 186., 113., 33.),
                ("tab", i),
                title,
                self.tab == i && !searching,
            )
            .clicked()
            {
                self.tab = i;
                moved = true;
                self.query.clear();
                self.selected = 0;
                self.focus = true;
                self.error = false;
                if i == 1 && !self.demo {
                    self.apps = desktop::programs()
                }
            }
        }
        let hits: Vec<_> = if !self.query.trim().is_empty() {
            search::results(
                self.language,
                self.windows.iter().chain(self.apps.iter()),
                &self.query,
            )
        } else {
            match self.tab{
            0=>self.windows.iter().collect(),1=>self.apps.iter().collect(),
            2=>self.apps.iter().filter(|e|matches!(&e.target,Target::Shortcut(path) if self.extra.pins.contains(path))).collect(),
            _=>vec![]}
        };
        if self.tab == 4 && self.query.trim().is_empty() {
            self.month.draw(ui, self.language);
        } else if self.tab == 3 && self.query.trim().is_empty() {
            self.widgets(ui);
        } else {
            label(
                &p,
                pos2(w - 27., 202.),
                Align2::RIGHT_CENTER,
                &hits.len().to_string(),
                15.,
                MUTED,
            );
            let end = hits.len().saturating_sub(1);
            self.selected = self.selected.min(end);
            ctx.input(|i| {
                if i.key_pressed(Key::ArrowDown) {
                    self.selected = (self.selected + 1).min(end);
                    moved = true
                }
                if i.key_pressed(Key::ArrowUp) {
                    self.selected = self.selected.saturating_sub(1);
                    moved = true
                }
                if i.key_pressed(Key::Enter) && (edit.has_focus() || edit.lost_focus()) {
                    activate = hits.get(self.selected).map(|e| e.target.clone());
                }
            });
            if hits.is_empty() {
                label(
                    &p,
                    pos2(w / 2., h * 0.62),
                    Align2::CENTER_CENTER,
                    l.empty,
                    17.,
                    MUTED,
                );
            }
            ui.scope_builder(
                UiBuilder::new().max_rect(rect(24., 232., w - 48., h - 310.)),
                |ui| {
                    ui.spacing_mut().item_spacing.y = 4.;
                    ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            for (j, &entry) in hits.iter().enumerate() {
                                let (r, res) = ui.allocate_exact_size(
                                    vec2(ui.available_width() - 48., 43.),
                                    Sense::click(),
                                );
                                let p = ui.painter();
                                let active = self.selected == j;
                                if active || res.hovered() {
                                    p.rect_filled(r, 9, Color32::from_rgb(31, 57, 76));
                                }
                                if moved && active {
                                    res.scroll_to_me(None);
                                }
                                if !ui.is_rect_visible(r) {
                                    continue;
                                }
                                let icon = Rect::from_center_size(
                                    r.left_center() + vec2(21., 0.),
                                    vec2(17., 14.),
                                );
                                if matches!(entry.target, Target::Window(_)) {
                                    p.rect_stroke(
                                        icon,
                                        3,
                                        Stroke::new(1.5, MINT),
                                        StrokeKind::Inside,
                                    );
                                    p.hline(icon.x_range(), icon.top() + 4., Stroke::new(1., MINT));
                                } else {
                                    for x in [0., 9.] {
                                        for y in [0., 9.] {
                                            p.rect_filled(
                                                Rect::from_min_size(
                                                    icon.min + vec2(x, y),
                                                    Vec2::splat(7.),
                                                ),
                                                2,
                                                Color32::from_rgb(125, 181, 255),
                                            );
                                        }
                                    }
                                }
                                label(
                                    &p.with_clip_rect(
                                        p.clip_rect().intersect(r.shrink2(vec2(42., 0.))),
                                    ),
                                    r.left_center() + vec2(43., 0.),
                                    Align2::LEFT_CENTER,
                                    lang::caption(entry, self.language),
                                    15.,
                                    INK,
                                );
                                if active {
                                    label(
                                        p,
                                        r.right_center() - vec2(18., 0.),
                                        Align2::CENTER_CENTER,
                                        "↵",
                                        17.,
                                        MINT,
                                    );
                                }
                                if let Target::Shortcut(path) = &entry.target {
                                    let pinned = self.extra.pins.contains(path);
                                    let btn = Rect::from_center_size(
                                        r.right_center() + vec2(21., 0.),
                                        vec2(32., 32.),
                                    );
                                    if tile(
                                        ui,
                                        btn,
                                        ("pin", j),
                                        if pinned { "★" } else { "☆" },
                                        pinned,
                                    )
                                    .on_hover_text(l.pins)
                                    .clicked()
                                    {
                                        self.error = !self.extra.toggle_pin(path, self.demo);
                                    }
                                }
                                if res
                                    .on_hover_text(lang::tooltip(entry, self.language))
                                    .clicked()
                                {
                                    activate = Some(entry.target.clone());
                                }
                            }
                        });
                },
            );
        }
        p.hline(
            24.0..=w - 24.,
            h - 67.,
            Stroke::new(1., Color32::from_white_alpha(25)),
        );
        let track = short_title(&self.extra.track, 22);
        label(
            &p.with_clip_rect(rect(24., h - 59., 195., 48.)),
            pos2(25., h - 34.),
            Align2::LEFT_CENTER,
            if self.error {
                l.error
            } else if !self.extra.track.is_empty() {
                &track
            } else {
                l.music
            },
            14.,
            if self.error {
                Color32::LIGHT_RED
            } else {
                MUTED
            },
        );
        if !self.extra.track.is_empty() {
            ui.interact(
                rect(24., h - 59., 195., 48.),
                ui.id().with("track"),
                Sense::hover(),
            )
            .on_hover_text(&self.extra.track);
        }
        for (i, s) in ["|◀", "▶ II", "▶|"].iter().enumerate() {
            if tile(
                ui,
                rect(222. + i as f32 * 54., h - 51., 47., 34.),
                ("media", i),
                s,
                false,
            )
            .clicked()
                && !self.demo
            {
                desktop::media(i);
            }
        }
        label(
            &p,
            pos2(w - 25., h - 34.),
            Align2::RIGHT_CENTER,
            &format!("Enter  {}     Esc  {}", l.open, l.close),
            13.,
            MUTED,
        );
        if let Some(target) = activate
            && !self.demo
        {
            self.error = !desktop::open(&target);
            if !self.error {
                ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                self.focus = true;
            }
        }
    }
}
fn main() -> eframe::Result {
    let _com = native::Apartment::enter();
    if taskbar::run_watchdog() {
        return Ok(());
    }
    let flag = |s: &str| std::env::args().any(|v| v == s);
    for (arg, cmd) in [
        (
            "--install-startup",
            startup::install as fn() -> std::io::Result<()>,
        ),
        ("--disable-startup", startup::uninstall),
    ] {
        if flag(arg) {
            std::process::exit(if cmd().is_ok() { 0 } else { 1 })
        }
    }
    if flag("--startup-status") {
        std::process::exit(match startup::enabled() {
            Ok(true) => 0,
            Ok(false) => 2,
            Err(_) => 1,
        })
    }
    let standard = !shell::classic() && !shell::tour() && !flag("--demo") && !flag("--windowed");
    let _instance = if standard {
        match startup::claim() {
            Ok(Some(v)) => Some(v),
            Ok(None) => return Ok(()),
            Err(_) => std::process::exit(1),
        }
    } else {
        None
    };
    let integrated = standard && (flag("--integrated") || startup::enabled().unwrap_or(false));

    let pixels = image::load_from_memory(include_bytes!("../assets/icon.png"))
        .expect("embedded icon")
        .into_rgba8()
        .into_raw();
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_icon(IconData {
                rgba: pixels,
                width: 64,
                height: 64,
            })
            .with_inner_size(if shell::classic() {
                [670., 548.]
            } else {
                [1280., 720.]
            })
            .with_maximized(
                !shell::classic() && !std::env::args().any(|s| s == "--tour" || s == "--windowed"),
            )
            .with_min_inner_size(if shell::classic() {
                [670., 76.]
            } else {
                [900., 630.]
            })
            .with_resizable(!shell::classic())
            .with_decorations(false)
            .with_transparent(shell::classic()),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "Тиште",
        options,
        Box::new(move |cc| {
            let mut panel = Panel::new(cc);
            if standard {
                startup::mark_window(panel.extra.hwnd);
            }
            panel.session.requested = integrated;
            Ok(Box::new(panel))
        }),
    )
}
