#![windows_subsystem = "windows"]
mod desktop;
mod lang;
use desktop::{Entry, Target};
use eframe::egui::*;
use lang::{LANGS, fold};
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
fn preference() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(|v| PathBuf::from(v).join("TishteDesktop").join("language.txt"))
}
struct Panel {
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
        for file in ["segoeui.ttf", "arial.ttf", "seguisym.ttf"] {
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
        cc.egui_ctx.set_fonts(fonts);
        cc.egui_ctx.set_visuals(Visuals::dark());
        let arg = std::env::args().find_map(|s| s.strip_prefix("--lang=").map(str::to_owned));
        let demo = std::env::args().any(|s| s == "--demo");
        let language = lang::index(
            &arg.or_else(|| preference().and_then(|p| fs::read_to_string(p).ok()))
                .unwrap_or_default(),
        );
        let windows = if demo {
            [
                "Тиште Studio",
                "Йошкар-Ола   ·   2026",
                "Тӱҥ лаштык",
                "Кӹчӓлмӓш",
                "Татарча",
            ]
            .into_iter()
            .map(|s| Entry {
                title: s.into(),
                target: Target::Window(0),
            })
            .collect()
        } else {
            desktop::windows()
        };
        Self {
            language,
            apps: if demo { vec![] } else { desktop::programs() },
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
impl eframe::App for Panel {
    fn clear_color(&self, _: &Visuals) -> [f32; 4] {
        [0.; 4]
    }
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        ctx.request_repaint_after(Duration::from_millis(900));
        if !self.demo && self.last.elapsed() > Duration::from_millis(850) {
            self.windows = desktop::windows();
            self.last = Instant::now();
        }
        let l = LANGS[self.language];
        CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
            let a = ui.max_rect();
            let w = a.width();
            let h = a.height();
            let p = ui.painter().clone();
            let rect = |x, y, width, height| Rect::from_min_size(pos2(x, y), vec2(width, height));
            p.rect_filled(a, 18, Color32::from_rgba_unmultiplied(12, 24, 42, 237));
            p.rect_stroke(
                a.shrink(0.5),
                18,
                Stroke::new(1., Color32::from_white_alpha(55)),
                StrokeKind::Inside,
            );
            if ui
                .interact(
                    rect(6., 4., w - 170., 58.),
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
                pos2(w - 128., 35.),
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
                    if !self.demo {
                        if let Some(file) = preference() {
                            let _ = fs::create_dir_all(file.parent().unwrap())
                                .and_then(|_| fs::write(file, loc.code));
                        }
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
            let alt = fold(self.query.trim());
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
            for (i, title) in [l.windows, l.apps].iter().enumerate() {
                if tile(
                    ui,
                    rect(24. + i as f32 * 187., 186., 179., 33.),
                    ("tab", i),
                    title,
                    self.tab == i && alt.is_empty(),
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
            let mut hits: Vec<_> = self
                .windows
                .iter()
                .chain(self.apps.iter())
                .filter(|e| {
                    if alt.is_empty() {
                        matches!(e.target, Target::Window(_)) == (self.tab == 0)
                    } else {
                        fold(&e.title).contains(&alt)
                    }
                })
                .collect();
            if !alt.is_empty() {
                let q = self.query.trim().to_lowercase();
                hits.sort_by_key(|e| {
                    let t = e.title.to_lowercase();
                    (!t.contains(&q), !t.starts_with(&q))
                });
            }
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
                                    vec2(ui.available_width() - 8., 43.),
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
                                    &entry.title,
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
                                if res.on_hover_text(&entry.title).clicked() {
                                    activate = Some(entry.target.clone());
                                }
                            }
                        });
                },
            );
            p.hline(
                24.0..=w - 24.,
                h - 67.,
                Stroke::new(1., Color32::from_white_alpha(25)),
            );
            label(
                &p,
                pos2(25., h - 34.),
                Align2::LEFT_CENTER,
                if self.error { l.error } else { l.music },
                14.,
                if self.error {
                    Color32::LIGHT_RED
                } else {
                    MUTED
                },
            );
            for (i, s) in ["|◀", "▶ II", "▶|"].iter().enumerate() {
                if tile(
                    ui,
                    rect(147. + i as f32 * 54., h - 51., 47., 34.),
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
            if let Some(target) = activate {
                if !self.demo {
                    self.error = !desktop::open(&target);
                    if !self.error {
                        ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                        self.focus = true;
                    }
                }
            }
        });
    }
}
fn main() -> eframe::Result {
    let mut pixels = Vec::with_capacity(64 * 64 * 4);
    for y in 0..64 {
        for x in 0..64 {
            let v = vec2(x as f32 - 31.5, y as f32 - 31.5);
            let mut c = if v.length() < 32.0 {
                PANEL
            } else {
                Color32::TRANSPARENT
            };
            for i in 0..8 {
                let u = Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4);
                if (v.dot(u) - 16.).abs() / 11. + v.dot(u.rot90()).abs() / 5. < 1. {
                    c = if i % 2 == 0 {
                        MINT
                    } else {
                        Color32::from_rgb(114, 169, 248)
                    };
                }
            }
            pixels.extend_from_slice(&c.to_array());
        }
    }
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_icon(IconData {
                rgba: pixels,
                width: 64,
                height: 64,
            })
            .with_inner_size([670., 548.])
            .with_resizable(false)
            .with_decorations(false)
            .with_transparent(true),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "Тиште",
        options,
        Box::new(|cc| Ok(Box::new(Panel::new(cc)))),
    )
}
