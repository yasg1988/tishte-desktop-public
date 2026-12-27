mod effects;
mod files;
mod folders;
mod settings;
mod tasks;
mod updates;
use super::*;
use std::collections::HashMap;
pub fn classic() -> bool {
    std::env::args().any(|s| s == "--classic")
}
pub fn tour() -> bool {
    std::env::args().any(|s| s == "--tour")
}
pub fn fonts(f: &mut FontDefinitions) {
    for (name, data) in [
        (
            "sans",
            include_bytes!("../assets/TishteSans-Regular-v1100.ttf").as_slice(),
        ),
        (
            "serif",
            include_bytes!("../assets/TishteSerif-Bold-v1100.ttf").as_slice(),
        ),
        (
            "bold",
            include_bytes!("../assets/TishteSans-Bold-v1100.ttf").as_slice(),
        ),
    ] {
        f.font_data
            .insert(name.into(), FontData::from_static(data).into());
        let mut family = f.families[&FontFamily::Proportional].clone();
        family.insert(0, name.into());
        f.families.insert(
            if name == "sans" {
                FontFamily::Proportional
            } else {
                FontFamily::Name(name.into())
            },
            family,
        );
    }
}
macro_rules! theme {
    ($i:literal) => {
        (
            include_bytes!(concat!("../assets/themes/", $i, ".jpg")).as_slice(),
            include_bytes!(concat!("../assets/themes/b", $i, ".jpg")).as_slice(),
        )
    };
}
type Images = (&'static [u8], &'static [u8]);
include!("gallery.rs");
const AUTO: usize = THEMES.len();
fn saved(choice: usize) -> String {
    if choice == AUTO {
        "8".into()
    } else if choice >= 8 {
        format!("photo-{choice}")
    } else {
        choice.to_string()
    }
}
fn restore(s: &str, default: usize) -> usize {
    let s = s.trim();
    if let Some(num) = s.strip_prefix("photo-") {
        num.parse::<usize>()
            .ok()
            .filter(|n| *n < AUTO)
            .unwrap_or(default)
    } else {
        match s.parse::<usize>() {
            Ok(8) => AUTO,
            Ok(i) if i < 8 => i,
            _ => default,
        }
    }
}
// Gallery positions are independent of the IDs saved in workspace preferences.
const WINTER_YOSHKAR_OLA: usize = 5;
fn gallery_id(slot: usize) -> usize {
    match slot {
        0 => WINTER_YOSHKAR_OLA,
        1..=WINTER_YOSHKAR_OLA => slot - 1,
        _ => slot,
    }
}
fn gallery_slot(id: usize) -> usize {
    if id == WINTER_YOSHKAR_OLA {
        0
    } else if id < WINTER_YOSHKAR_OLA {
        id + 1
    } else {
        id
    }
}
fn cycle(choice: usize, back: bool) -> usize {
    gallery_id((gallery_slot(choice) + if back { AUTO } else { 1 }) % (AUTO + 1))
}
fn load(ctx: &Context, data: &[u8]) -> TextureHandle {
    let pixels = {
        let im = image::load_from_memory(data).unwrap();
        let size = [im.width() as usize, im.height() as usize];
        if let Some(rgb) = im.as_rgb8() {
            ColorImage::from_rgb(size, rgb)
        } else {
            ColorImage::from_rgba_unmultiplied(size, &im.into_rgba8())
        }
    };
    ctx.load_texture("texture", pixels, TextureOptions::LINEAR)
}
fn daily(month: u16, hour: u16, day: u16) -> usize {
    if day == 0 {
        return 0;
    }
    let pool: &[usize] = match (month, hour) {
        (12 | 1 | 2, 6..=16) => &[3, 4, 17, 22, 28, 36, 40, 45],
        (12 | 1 | 2, _) => &[5, 6, 7],
        (_, 0..=5 | 21..=23) => &[2, 11, 29, 33, 47],
        (_, 17..=20) => &[1, 8, 23, 27, 30, 39, 43, 46],
        (3..=5, _) => &[13, 20, 24, 35, 41, 42, 44, 46],
        (9..=11, _) => &[9, 14, 23, 25, 31, 38, 49],
        _ => &[0, 10, 12, 15, 16, 18, 19, 21, 26, 32, 34, 37, 48],
    };
    pool[(day as usize - 1) % pool.len()]
}
fn text(p: &Painter, pt: Pos2, s: &str, sz: f32, col: Color32) {
    let family = if s == "Тиште" {
        FontFamily::Name("serif".into())
    } else if sz >= 17. {
        FontFamily::Name("bold".into())
    } else {
        FontFamily::Proportional
    };
    let font = FontId::new(sz, family);
    let shadow = if col == Color32::WHITE {
        Color32::from_black_alpha(120)
    } else {
        Color32::from_white_alpha(120)
    };
    p.text(
        pt + vec2(0., 1.),
        Align2::CENTER_CENTER,
        s,
        font.clone(),
        shadow,
    );
    p.text(pt, Align2::CENTER_CENTER, s, font, col);
}
fn fitted(p: &Painter, s: &str, size: f32, width: f32) -> String {
    let mut job = eframe::egui::text::LayoutJob::simple_singleline(
        s.to_owned(),
        FontId::proportional(size),
        Color32::WHITE,
    );
    job.wrap.max_width = width;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = p.layout_job(job);
    if !galley.elided {
        return s.to_owned();
    }
    galley.rows.first().map(|r| r.text()).unwrap_or_default()
}
// Egui draws floating windows above the desktop. Paint the glass in the
// desktop layer using the actual window bounds, never a previous-frame estimate.
fn glass_frame(margin: i8, radius: u8) -> Frame {
    Frame::new()
        .inner_margin(margin)
        .corner_radius(radius)
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::new(1., Color32::from_white_alpha(100)))
}
fn glass_heading(ui: &mut Ui, title: &str, show: &mut bool) {
    glass_heading_with_icon(ui, title, show, None);
}
fn glass_heading_with_icon(ui: &mut Ui, title: &str, show: &mut bool, icon: Option<TextureId>) {
    ui.horizontal(|ui| {
        if let Some(id) = icon {
            ui.image((id, vec2(26., 26.)));
        }
        ui.heading(
            RichText::new(title)
                .strong()
                .color(ui.visuals().text_color()),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui
                .add_sized([28., 26.], Button::new(RichText::new("×").size(18.)))
                .clicked()
            {
                *show = false;
            }
        });
    });
    ui.separator();
}
fn glass_visuals(dark: bool, ink: Color32) -> Visuals {
    let mut v = if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    v.override_text_color = Some(ink);
    let white = Color32::from_white_alpha;
    let black = Color32::from_black_alpha;
    v.extreme_bg_color = if dark { black(85) } else { white(138) };
    v.faint_bg_color = if dark { white(16) } else { black(12) };
    v.widgets.inactive.weak_bg_fill = if dark { white(32) } else { white(105) };
    v.widgets.inactive.bg_stroke = Stroke::new(1., white(110));
    v.widgets.hovered.weak_bg_fill = if dark { white(60) } else { white(178) };
    for state in [
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
    ] {
        state.corner_radius = 8.into();
    }
    v
}
// Keep a readable minimum width on smaller displays and at high UI zoom.
fn menu_columns(width: f32, list: bool) -> usize {
    if list {
        (((width - 32.) / 292.).floor() as usize).clamp(1, 3)
    } else {
        (((width - 32.) / 146.).floor() as usize).clamp(2, 6)
    }
}

struct AppCaption {
    name: std::sync::Arc<Galley>,
    detail: Option<std::sync::Arc<Galley>>,
}
impl AppCaption {
    fn height(&self) -> f32 {
        self.name.size().y + self.detail.as_ref().map_or(0., |g| g.size().y + 1.)
    }
    fn new(p: &Painter, e: &Entry, language: usize, width: f32, list: bool, ink: Color32) -> Self {
        let name = lang::caption(e, language);
        let role = lang::role(e, language);
        let window = matches!(e.target, Target::Window(_));
        let rows: usize = if window {
            2
        } else if list {
            3
        } else {
            5
        };
        let available = if window {
            32.
        } else if list {
            50.
        } else {
            66.
        };
        let sizes: [f32; 4] = if list {
            [14., 13., 12., 11.5]
        } else {
            [13., 12.5, 12., 11.5]
        };
        for size in sizes {
            let layout = |s: &str, sz: f32, color: Color32, limit: usize| {
                let mut job = eframe::egui::text::LayoutJob::simple(
                    s.to_owned(),
                    FontId::proportional(sz),
                    color,
                    width,
                );
                job.halign = if list { Align::Min } else { Align::Center };
                job.wrap.break_anywhere = false;
                job.wrap.max_rows = limit;
                p.layout_job(job)
            };
            let detail = (!role.is_empty())
                .then(|| layout(role, size.min(12.), ink.gamma_multiply(0.88), 2));
            let lines = rows
                .saturating_sub(detail.as_ref().map_or(0, |g| g.rows.len()))
                .max(1);
            let caption = Self {
                name: layout(name, size, ink, lines),
                detail,
            };
            if size == 11.5
                || (caption.height() <= available
                    && !caption.name.elided
                    && caption.detail.as_ref().is_none_or(|g| !g.elided))
            {
                return caption;
            }
        }
        unreachable!()
    }
    fn paint(self, p: &Painter, r: Rect, list: bool, ink: Color32) {
        let p = p.with_clip_rect(r);
        let pos = if list {
            pos2(r.left() + 50., r.center().y - self.height() / 2.)
        } else {
            pos2(
                r.center().x,
                r.bottom() - self.height().max(33.) + (33. - self.height()).max(0.) / 2. - 3.,
            )
        };
        let dy = self.name.size().y + 1.;
        p.galley(pos, self.name, ink);
        if let Some(detail) = self.detail {
            p.galley(pos + vec2(0., dy), detail, ink);
        }
    }
}
fn uv() -> Rect {
    Rect::from_min_max(Pos2::ZERO, pos2(1., 1.))
}
const MEMORY: [&str; 4] = ["Память", "Шарнымаш", "Шӓрнӹмӓш", "Хәтер"];
const TOP_INSET: f32 = 22.;
fn box_at(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}
fn hit(ui: &mut Ui, r: Rect, id: impl std::hash::Hash) -> Response {
    ui.interact(r, ui.id().with(id), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
}
fn theme_file(index: usize) -> String {
    if index == 0 {
        "theme.txt".into()
    } else {
        format!("theme-{index}.txt")
    }
}
fn pref(name: &str, v: &str) {
    if let Some(path) = preference().map(|p| p.with_file_name(name)) {
        let _ = fs::create_dir_all(path.parent().unwrap()).and_then(|_| fs::write(path, v));
    }
}
fn read(name: &str) -> String {
    preference()
        .and_then(|p| fs::read_to_string(p.with_file_name(name)).ok())
        .unwrap_or_default()
}
pub struct Shell {
    tasks: tasks::Tasks,
    last_input: Instant,
    wallpaper_time: f32,
    file_icon: TextureHandle,
    files: files::Browser,
    effects: effects::Effects,
    settings: settings::Settings,
    pub menu: bool,
    pub zen: bool,
    player: bool,
    autohide: bool,
    only_pins: bool,
    folders: folders::Folders,
    previews: HashMap<isize, native::Preview>,
    choice: usize,
    gallery: Option<usize>,
    thumbs: HashMap<usize, TextureHandle>,
    current: usize,
    bg: TextureHandle,
    blur: TextureHandle,
    logo: TextureHandle,
    icons: HashMap<PathBuf, Option<TextureHandle>>,
    desk: Vec<Entry>,
    page: usize,
    workspace: usize,
    win: bool,
    clear: bool,
    animate: bool,
    started: Instant,
    film: Option<Film>,
    tour: bool,
}
struct Film {
    dir: PathBuf,
    frame: usize,
    pending: bool,
}
impl Film {
    fn new() -> Option<Self> {
        let dir = std::env::args().find_map(|s| s.strip_prefix("--frames=").map(PathBuf::from))?;
        if !dir.is_absolute() {
            return None;
        }
        fs::create_dir(&dir).ok()?;
        Some(Self {
            dir,
            frame: 0,
            pending: false,
        })
    }
    fn step(&mut self, ctx: &Context) {
        if let Some(img) = ctx.input(|i| {
            i.events.iter().find_map(|e| {
                if let Event::Screenshot { image, .. } = e {
                    Some(image.clone())
                } else {
                    None
                }
            })
        }) {
            let bytes: Vec<u8> = img
                .pixels
                .iter()
                .flat_map(|p| [p.r(), p.g(), p.b()])
                .collect();
            let path = self.dir.join(format!("{:04}.jpg", self.frame));
            let out =
                std::io::BufWriter::with_capacity(1024 * 1024, fs::File::create(path).unwrap());
            image::codecs::jpeg::JpegEncoder::new_with_quality(out, 94)
                .encode(
                    &bytes,
                    img.width() as u32,
                    img.height() as u32,
                    image::ExtendedColorType::Rgb8,
                )
                .unwrap();
            self.frame += 1;
            self.pending = false;
        }
        if self.frame >= AUTO * 80 {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        } else if !self.pending {
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
            self.pending = true;
        }
        ctx.request_repaint()
    }
}
impl Shell {
    pub fn apply_start(&mut self, action: crate::shelf::StartAction) {
        if action.opens(self.menu) {
            self.start_menu();
        } else {
            self.menu = false;
        }
    }
    pub fn start_menu(&mut self) {
        self.effects.controls = false;
        self.gallery = None;
        self.tasks = tasks::Tasks::default();
        self.files = files::Browser::default();
        self.settings.show = false;
        self.menu = true;
        self.zen = false;
        self.page = 0;
        self.win = false;
        self.only_pins = false;
        self.folders.active = None;
    }
    pub fn new(ctx: &Context, demo: bool) -> Self {
        let tour = tour();
        let film = if tour { Film::new() } else { None };
        let choice = restore(&read("theme.txt"), AUTO);
        let current = if tour {
            0
        } else if choice == AUTO {
            let now = calendar::today();
            daily(now.wMonth, now.wHour, now.wDay)
        } else {
            choice
        };
        Self {
            file_icon: load(ctx, include_bytes!("../assets/quick-files.png")),
            files: files::Browser::new(!cfg!(test) && std::env::args().any(|s| s == "--files")),
            tasks: {
                let mut monitor = tasks::Tasks::default();
                if !cfg!(test) && std::env::args().any(|s| s == "--tasks") {
                    monitor.show = true;
                }
                monitor
            },
            last_input: Instant::now(),
            wallpaper_time: 0.,
            effects: effects::Effects::default(),
            settings: settings::Settings::new(ctx, demo || tour),
            menu: false,
            zen: false,
            player: false,
            autohide: !tour && read("hide.txt") == "1",
            only_pins: false,
            folders: folders::Folders::new(demo || tour),
            previews: HashMap::new(),
            choice,
            gallery: None,
            thumbs: HashMap::new(),
            current,
            bg: load(ctx, THEMES[current].0),
            blur: load(ctx, THEMES[current].1),
            logo: load(ctx, include_bytes!("../assets/icon.png")),
            icons: HashMap::new(),
            desk: if demo {
                Vec::new()
            } else {
                native::shortcuts()
            },
            page: 0,
            workspace: 0,
            win: false,
            clear: read("glass.txt") != "dense",
            animate: tour || read("motion.txt") != "0",
            started: Instant::now(),
            tour,
            film,
        }
    }
    fn icon(&mut self, p: &Painter, e: &Entry, r: Rect) {
        if let Target::Shortcut(path) = &e.target
            && let Some(tex) = self.icons.entry(path.clone()).or_insert_with(|| {
                if desktop::store_id(path).is_some() {
                    self.folders.request_icon(p.ctx(), path.clone());
                    return None;
                }
                native::icon(path).map(|im| p.ctx().load_texture("app", im, TextureOptions::LINEAR))
            })
        {
            let scale = p.ctx().pixels_per_point();
            let snap = |pt: Pos2| {
                pos2(
                    (pt.x * scale).round() / scale,
                    (pt.y * scale).round() / scale,
                )
            };
            p.image(
                tex.id(),
                Rect::from_min_max(snap(r.min), snap(r.max)),
                uv(),
                Color32::WHITE,
            );
            return;
        }
        p.rect_filled(r, 10, Color32::from_rgb(55, 115, 194));
        text(
            p,
            r.center(),
            &e.title.chars().next().unwrap_or('•').to_string(),
            18.,
            Color32::WHITE,
        )
    }
    fn glass(&self, p: &Painter, a: Rect, r: Rect, radius: u8) {
        self.glass_surface(p, a, r, radius, false);
    }
    fn window_glass(&self, ctx: &Context, rect: Rect, radius: u8) {
        if !rect.is_positive() || !rect.is_finite() {
            return;
        }
        let p = ctx.layer_painter(LayerId::background());
        self.glass_surface(&p, ctx.screen_rect(), rect, radius, true);
        let [r, g, b] = self.settings.tint(self.current);
        let alpha = if self.clear { 71 } else { 92 };
        p.rect_filled(
            rect.shrink(3.),
            radius.saturating_sub(3),
            Color32::from_rgba_unmultiplied(r, g, b, alpha),
        );
    }
    fn glass_surface(&self, p: &Painter, a: Rect, r: Rect, radius: u8, menu: bool) {
        let dark = self.settings.dark(self.current);
        let size = self.bg.size_vec2();
        let scaled = size * (a.width() / size.x).max(a.height() / size.y);
        let uv = |pt: Pos2| pos2(0.5, 0.5) + (pt - a.center()) / scaled;
        let tint = self.settings.tint(self.current);
        let widget = r.height() <= 140. && r.width() <= 430.;
        let alpha = if menu {
            match (self.clear, dark) {
                (true, true) => 78,
                (true, false) => 85,
                (false, true) => 153,
                (false, false) => 162,
            }
        } else if widget && self.clear {
            if dark { 76 } else { 84 }
        } else if widget {
            if dark { 128 } else { 139 }
        } else if self.clear {
            if dark { 103 } else { 110 }
        } else if dark {
            174
        } else {
            182
        };
        let cap = (r.width().min(r.height()) * 0.5).min(radius as f32);
        for i in [3., 6., 10., 14.] {
            p.rect_filled(
                r.translate(vec2(0., i * 0.5)).expand(i * 0.32),
                radius,
                Color32::from_black_alpha(9),
            );
        }
        let area = Rect::from_min_max(uv(r.min), uv(r.max));
        p.add(
            eframe::epaint::RectShape::filled(r, radius, Color32::WHITE)
                .with_texture(self.blur.id(), area),
        );
        if menu || widget {
            // The large Start lens needs less magnification to keep scenery
            // continuous across its rim. Reuse the resident wallpaper texture.
            let (detail, scale) = match (menu, self.clear) {
                (true, true) => (160, 0.985),
                (true, false) => (56, 0.985),
                (false, true) => (116, 0.96),
                (false, false) => (73, 0.96),
            };
            let lens = Rect::from_center_size(area.center(), area.size() * scale);
            p.add(
                eframe::epaint::RectShape::filled(r, radius, Color32::from_white_alpha(detail))
                    .with_texture(self.bg.id(), lens),
            );
        }
        // Eight concentric rings sample the wallpaper along each surface normal.
        // The curve becomes steeper near the outer edge of the lens.
        let mut mesh = eframe::epaint::Mesh::with_texture(self.bg.id());
        let light = if self.animate && !self.tour {
            p.ctx().pointer_hover_pos().unwrap_or(a.left_top())
        } else {
            a.left_top()
        };
        let steps = if cap < 20. { 6usize } else { 10usize };
        let stride = 4 * (steps + 1);
        mesh.vertices.reserve(9 * stride);
        mesh.indices.reserve(48 * stride);
        for layer in 0..=8 {
            let q = layer as f32 / 8.;
            let inset = q * cap.min(10.);
            for (j, corner) in [
                r.right_top(),
                r.right_bottom(),
                r.left_bottom(),
                r.left_top(),
            ]
            .iter()
            .enumerate()
            {
                let d = *corner - r.center();
                let s = vec2(d.x.signum(), d.y.signum());
                let center = *corner - s * cap;
                for i in 0..=steps {
                    let normal = Vec2::angled(
                        (j as f32 - 1. + i as f32 / steps as f32) * std::f32::consts::FRAC_PI_2,
                    );
                    let pt = center + normal * (cap - inset);
                    let bend = normal * ((1. - q).powi(3) * cap.min(22.) * 0.85);
                    let shine = normal.dot((light - pt).normalized()).max(0.).powi(4);
                    let opacity = ((1. - q).powi(2) * (125. + shine * 115.)) as u8;
                    mesh.vertices.push(eframe::epaint::Vertex {
                        pos: pt,
                        uv: uv(pt - bend),
                        color: Color32::from_white_alpha(opacity),
                    });
                }
            }
        }
        for layer in 0..8 {
            for i in 0..stride {
                let left = (layer * stride + i) as u32;
                let right = (layer * stride + (i + 1) % stride) as u32;
                mesh.add_triangle(left, right, left + stride as u32);
                mesh.add_triangle(right, right + stride as u32, left + stride as u32);
            }
        }
        p.add(Shape::mesh(mesh));
        p.rect_filled(
            r,
            radius,
            Color32::from_rgba_unmultiplied(tint[0], tint[1], tint[2], alpha),
        );
        if menu {
            // Taper the reflection off towards the centre, then strengthen the
            // tint behind the lower labels. Keep the rounded corners clear.
            let mut glaze = eframe::epaint::Mesh::default();
            let stops = [
                (0., 74u8),
                (0.003, 72),
                (0.012, 67),
                (0.03, 60),
                (0.055, 49),
                (0.08, 38),
                (0.095, 32),
                (0.32, 0),
                (0.60, 14),
                (0.81, 44),
                (0.92, 35),
                (0.95, 32),
                (0.98, 30),
                (0.995, 29),
                (1., 28),
            ];
            for (i, (fraction, alpha)) in stops.into_iter().enumerate() {
                let y = r.top() + fraction * r.height();
                let dy = (cap - (y - r.top()).min(r.bottom() - y)).max(0.);
                let dx = cap - (cap * cap - dy * dy).max(0.).sqrt();
                let color = if fraction < 0.32 {
                    Color32::from_white_alpha(if dark { alpha / 2 } else { alpha })
                } else {
                    Color32::from_rgba_unmultiplied(tint[0], tint[1], tint[2], alpha)
                };
                glaze.colored_vertex(pos2(r.left() + dx, y), color);
                glaze.colored_vertex(pos2(r.right() - dx, y), color);
                if i > 0 {
                    let j = 2 * i as u32;
                    glaze.add_triangle(j - 2, j - 1, j);
                    glaze.add_triangle(j, j - 1, j + 1);
                }
            }
            p.add(Shape::mesh(glaze));
        }
        let shine = if menu {
            85
        } else if widget {
            68
        } else if dark {
            27
        } else {
            53
        };
        if widget || menu {
            p.rect_stroke(
                r.shrink(3.7),
                radius.saturating_sub(4),
                Stroke::new(1., Color32::from_black_alpha(24)),
                StrokeKind::Inside,
            );
        }
        p.rect_stroke(
            r,
            radius,
            Stroke::new(1.2, Color32::from_white_alpha(if menu { 210 } else { 168 })),
            StrokeKind::Inside,
        );
        p.rect_stroke(
            r.shrink(1.8),
            radius.saturating_sub(2),
            Stroke::new(2., Color32::from_white_alpha(shine)),
            StrokeKind::Inside,
        );
        let x = light.x.clamp(r.left() + cap, r.right() - cap);
        let width = r.width() - cap * 2.;
        if width > 0. {
            for i in 0..24 {
                let start = r.left() + cap + width * i as f32 / 24.;
                let alpha = 55. + 180. * (-((start - x) / 65.).powi(2)).exp();
                p.hline(
                    start..=start + width / 24.,
                    r.top() + 0.8,
                    Stroke::new(1.5, Color32::from_white_alpha(alpha as u8)),
                );
            }
        }
    }
    pub fn draw(&mut self, app: &mut Panel, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let a = ui.max_rect();
        if !self.tour {
            self.settings.fit_screen(&ctx, a);
        }
        let w = a.width();
        let h = a.height();
        let mid = w / 2.;
        let p = ui.painter().clone();
        let now = calendar::today();
        let mut l = LANGS[app.language];
        if self.gallery.is_none() {
            self.thumbs.clear();
        }
        if let Some(f) = &mut self.film {
            f.step(&ctx)
        }
        let t = self.film.as_ref().map_or_else(
            || self.started.elapsed().as_secs_f32(),
            |f| f.frame as f32 / 20.,
        );
        if self.tour {
            self.choice = (t / 4.) as usize % AUTO;
            self.menu = (1.05..3.25).contains(&(t % 4.));
            self.player = t % 4. > 3.3;
        }
        let k = if self.choice == AUTO {
            daily(now.wMonth, now.wHour, now.wDay)
        } else {
            self.choice
        };
        if k != self.current {
            self.current = k;
            self.bg = load(&ctx, THEMES[k].0);
            self.blur = load(&ctx, THEMES[k].1)
        }
        let dark = self.settings.dark(k);
        if ctx.style().visuals.dark_mode != dark {
            ctx.set_theme(if dark { Theme::Dark } else { Theme::Light });
        }
        let ink = if dark {
            Color32::WHITE
        } else {
            Color32::from_rgb(17, 36, 50)
        };
        let accent = if dark {
            MINT
        } else {
            Color32::from_rgb(121, 21, 61)
        };
        let pointer = ctx.pointer_hover_pos().unwrap_or(Pos2::ZERO);
        if let Some(bar) = &app.session.shelf {
            for path in bar.take_pins() {
                if !app.extra.toggle_pin(&path, app.demo || self.tour) {
                    app.error = true;
                }
            }
        }
        let actions = app.session.shelf.as_ref().map_or(0, |s| s.take_actions());
        if actions != 0 {
            if actions & 2 != 0 {
                self.zen = !self.zen;
            } else {
                self.zen = false;
            }
            if actions & 16 != 0 {
                app.language = (app.language + 1) % LANGS.len();
                l = LANGS[app.language];
                self.page = 0;
                if !app.demo && !self.tour {
                    pref("language.txt", l.code);
                }
            }
            if actions & 15 != 0 {
                self.settings.show = actions & 4 != 0 && !self.settings.show;
                self.effects.controls = actions & 8 != 0 && !self.effects.controls;
                self.menu = false;
                self.player = false;
                self.gallery = None;
                self.tasks = tasks::Tasks::default();
                self.files = files::Browser::default();
            }
        }
        let pressed = |key| ctx.input(|i| i.key_pressed(key));
        let mut tasks_requested =
            !self.tour && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F11));
        if !self.tour
            && !app.demo
            && ctx.input(|i| {
                i.modifiers.ctrl && i.modifiers.shift && !i.modifiers.alt && i.key_pressed(Key::F12)
            })
        {
            if startup::uninstall().is_ok() {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            } else {
                app.error = true;
            }
        }
        if pressed(Key::Escape) && self.tasks.show {
            self.tasks = tasks::Tasks::default();
        } else if pressed(Key::Escape) && self.files.show {
            self.files = files::Browser::default();
        } else if pressed(Key::Escape) && self.effects.controls {
            self.effects.controls = false;
        } else if pressed(Key::Escape) && self.settings.show {
            self.settings.show = false;
        } else if pressed(Key::Escape) && self.gallery.is_some() {
            self.gallery = None;
        } else if pressed(Key::Escape) && self.menu && self.folders.active.is_some() {
            self.page = self.folders.back();
            app.query.clear();
        } else if pressed(Key::Escape) {
            if self.menu || self.player || self.zen {
                self.menu = false;
                self.zen = false;
                self.player = false
            } else {
                ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
            }
        }
        if pressed(Key::F10) {
            self.clear = !self.clear;
            if !self.tour && !app.demo {
                pref("glass.txt", if self.clear { "clear" } else { "dense" });
            }
        }
        if pressed(Key::F9) {
            self.zen = !self.zen;
            self.menu = false
        }
        if pressed(Key::F7) {
            self.autohide = !self.autohide;
            if !app.demo && !self.tour {
                pref("hide.txt", if self.autohide { "1" } else { "0" });
            }
        }
        if pressed(Key::F8) {
            self.animate = !self.animate;
            if !app.demo && !self.tour {
                pref("motion.txt", if self.animate { "1" } else { "0" })
            }
        }
        if pressed(Key::F6) {
            self.choice = cycle(self.choice, ctx.input(|i| i.modifiers.shift));
            if !self.tour && !app.demo {
                pref(&theme_file(self.workspace), &saved(self.choice))
            }
        }
        let size = self.bg.size_vec2();
        let ratio = (a.width() / size.x).max(a.height() / size.y);
        let crop = Rect::from_center_size(pos2(0.5, 0.5), a.size() / size / ratio);
        p.image(self.bg.id(), a, crop, Color32::WHITE);
        if ctx.input(|i| !i.events.is_empty()) {
            self.last_input = Instant::now();
        }
        if self.animate && !self.zen {
            let active =
                ctx.input(|i| i.focused && !i.viewport().minimized.unwrap_or(false)) || self.tour;
            if active {
                ctx.request_repaint_after(Duration::from_millis(
                    if !self.tour && self.last_input.elapsed() > Duration::from_secs(6) {
                        500
                    } else if self.menu || self.settings.show || self.files.show || self.tasks.show
                    {
                        165
                    } else {
                        75
                    },
                ));
            }
            if active && self.last_input.elapsed() < Duration::from_secs(6) {
                self.wallpaper_time += ctx.input(|i| i.unstable_dt.clamp(0., 0.15));
            }
            effects::wallpaper(
                &p,
                a,
                k,
                if self.tour || self.film.is_some() {
                    t
                } else {
                    self.wallpaper_time
                },
                now.wHour,
            );
        }
        if !self.tour && pressed(Key::F5) {
            self.desk = if app.demo {
                Vec::new()
            } else {
                native::shortcuts()
            };
            self.icons.clear();
        }
        if !app.demo && !self.tour && (self.menu || pressed(Key::F5)) {
            self.folders
                .update_store(&ctx, &mut app.apps, &mut self.icons, pressed(Key::F5));
        }
        if !self.menu && self.icons.len() > 80 {
            self.icons.retain(|path, _| {
                self.desk
                    .iter()
                    .any(|e| matches!(&e.target,Target::Shortcut(p) if p==path))
            });
        }
        let button = box_at(24., TOP_INSET, 50., 50.);
        self.glass(&p, a, button, 18);
        if !self.tour {
            self.file_button(ui, &p, a, app.language);
        }
        let head =
            hit(ui, button, "star").on_hover_text(format!("{}   ·   Ctrl + Alt + Space", l.apps));
        let glow = ctx.animate_bool_with_time(head.id, head.hovered() || self.menu, 0.14);
        p.image(
            self.logo.id(),
            button.shrink(8. - glow * 3.),
            uv(),
            Color32::WHITE,
        );
        if head.clicked() {
            self.apply_start(crate::shelf::StartAction::Toggle);
            app.query.clear();
            app.focus = self.menu;
        }
        let mut open = None;
        let mut visible = Vec::new();
        if let Some(bar) = &app.session.shelf {
            bar.set_zen(self.zen);
        }
        if !self.zen {
            for i in 0..self.desk.len().min(((h - 190.) / 94.).max(0.) as usize) {
                let e = self.desk[i].clone();
                let r = box_at(6., 98. + i as f32 * 94., 106., 86.);
                let b = hit(ui, r, ("desk", i)).on_hover_text(lang::tooltip(&e, app.language));
                if b.hovered() {
                    p.rect_filled(r, 13, Color32::from_white_alpha(60));
                }
                self.icon(
                    &p,
                    &e,
                    Rect::from_center_size(r.center() - vec2(0., 12.), vec2(42., 42.)),
                );
                let role = lang::role(&e, app.language);
                let cap_height = if role.is_empty() { 23. } else { 32. };
                let cap = box_at(r.left(), r.bottom() - cap_height, r.width(), cap_height);
                let offset = if role.is_empty() { 0. } else { 7. };
                p.rect_filled(cap, 10, Color32::from_black_alpha(120));
                text(
                    &p,
                    cap.center() - vec2(0., offset),
                    &fitted(&p, lang::caption(&e, app.language), 12., cap.width() - 6.),
                    12.,
                    Color32::WHITE,
                );
                if !role.is_empty() {
                    text(
                        &p.with_clip_rect(cap),
                        cap.center() + vec2(0., 7.),
                        &fitted(&p, role, 11., cap.width() - 6.),
                        11.,
                        Color32::WHITE,
                    );
                }
                if b.double_clicked() {
                    open = Some(e.target)
                }
            }
            let is_pin = |app: &Panel, e: &Entry| matches!(&e.target,Target::Shortcut(path) if app.extra.pins.contains(path));

            let base: Vec<_> = app
                .apps
                .iter()
                .filter(|e| is_pin(app, e))
                .cloned()
                .collect();
            let count = base.len().min(9).min(((w - 750.) / 64.).max(1.) as usize);
            let native_bar = app.session.shelf.is_some();
            let hide = ctx.animate_bool_with_time(
                ui.id().with("hide"),
                !native_bar && self.autohide && !self.menu && pointer.y < h - 117.,
                0.24,
            );
            let ty = h - 87. + hide * 96.;
            let dock = box_at(
                w - 530. - count as f32 * 64.,
                ty - 15.,
                506. + count as f32 * 64.,
                80.,
            );
            let lang = if native_bar {
                Rect::NOTHING
            } else {
                box_at(w - 304., ty + 1., 60., 48.)
            };
            if !native_bar {
                self.glass(&p, a, dock, 36);
                let zen = box_at(w - 444., ty + 3., 44., 44.);
                text(&p, zen.center(), "F9", 15., ink);
                if hit(ui, zen, "zen").clicked() {
                    self.zen = true;
                    self.menu = false;
                }
                self.settings_button(ui, app, &p, a, ink, ty);

                for x in [w - 305., w - 243., w - 175., w - 106.] {
                    p.vline(
                        x,
                        ty + 14. ..=ty + 36.,
                        Stroke::new(1., ink.gamma_multiply(0.27)),
                    );
                }

                text(&p, lang.center(), &l.code.to_ascii_uppercase(), 15., ink);
                let kb = box_at(w - 242., ty + 1., 66., 48.);
                let c = kb.center() - vec2(16., 0.);
                p.rect_stroke(
                    Rect::from_center_size(c, vec2(18., 13.)),
                    3,
                    Stroke::new(1.3, ink),
                    StrokeKind::Inside,
                );
                for dx in [-5., 0., 5.] {
                    for dy in [-3., 0.] {
                        p.circle_filled(c + vec2(dx, dy), 0.9, ink);
                    }
                }
                p.hline(c.x - 4. ..=c.x + 4., c.y + 3., Stroke::new(1., ink));
                text(
                    &p,
                    kb.center() + vec2(11., 0.),
                    &lang::keyboard_code(lang::keyboard_id()),
                    14.,
                    ink,
                );
                ui.interact(kb, ui.id().with("keyboard-layout"), Sense::hover())
                    .on_hover_text(
                        [
                            "Раскладка клавиатуры",
                            "Клавиатуре",
                            "Клавиатура",
                            "Клавиатура",
                        ][app.language],
                    );
                ctx.request_repaint_after(Duration::from_millis(250));
                if hit(ui, lang, "language")
                    .on_hover_text(
                        [
                            "Язык интерфейса Тиште",
                            "Тиште йылме",
                            "Тиште йӹлмӹ",
                            "Тиште интерфейсы теле",
                        ][app.language],
                    )
                    .clicked()
                {
                    app.language = (app.language + 1) % LANGS.len();
                    l = LANGS[app.language];
                    self.page = 0;
                    ctx.request_repaint();
                    if !app.demo && !self.tour {
                        pref("language.txt", LANGS[app.language].code)
                    }
                }
                text(&p, pos2(w - 142., ty + 25.), &desktop::clock(), 16., ink);
                for (i, label) in ["–", "×"].iter().enumerate() {
                    let r = box_at(w - 102. + i as f32 * 36., ty + 4., 36., 41.);
                    text(&p, r.center(), label, 21., ink);
                    let response = hit(ui, r, ("frame", i));
                    let response = if i == 1 && app.session.guard.is_some() {
                        response.on_hover_text(format!(
                            "{} · Windows\nCtrl + Shift + F12 · {}",
                            l.close,
                            [
                                "Отключить автозапуск",
                                "Автозапускым чарнаш",
                                "Автозапускым чарнаш",
                                "Автоэшләтүне сүндерү"
                            ][app.language]
                        ))
                    } else {
                        response
                    };
                    if response.clicked() {
                        ctx.send_viewport_cmd(if i == 0 {
                            ViewportCommand::Minimized(true)
                        } else {
                            ViewportCommand::Close
                        })
                    }
                }
            }
            if self.menu || self.settings.show || self.gallery.is_some() {
                self.effects.controls = false;
                if !self.tour {
                    self.player = false;
                }
            }
            self.island(app, ui, a, ink, accent, t);
            if !self.effects.controls && (w > 1320. || !self.menu) {
                let card = box_at(w - 263., TOP_INSET, 239., 134.);
                self.glass(&p, a, card, 28);
                text(
                    &p,
                    card.center_top() + vec2(0., 29.),
                    place(2, app.language),
                    18.,
                    ink,
                );
                text(
                    &p,
                    card.center() + vec2(0., 2.),
                    &app.extra.weather.temperature(app.language),
                    30.,
                    ink,
                );
                text(
                    &p,
                    card.center_bottom() - vec2(0., 23.),
                    &app.extra.weather.status(),
                    13.,
                    ink,
                );
                if hit(ui, card, "weather-card").clicked() && !app.demo && !self.tour {
                    app.extra.weather.poll(true, &app.extra.tx, &ctx)
                }
                let stats = box_at(w - 263., card.bottom() + 12., 239., 82.);
                self.glass(&p, a, stats, 23);
                tasks_requested |= !self.tour && hit(ui, stats, "system-tasks").clicked();
                let date = format!(
                    "{}   ·   {:02}.{:02}.{}",
                    lang::weekday(now.wDayOfWeek, app.language),
                    now.wDay,
                    now.wMonth,
                    now.wYear
                );
                text(&p, stats.center_top() + vec2(0., 20.), &date, 15., ink);
                p.hline(
                    stats.left() + 18. ..=stats.right() - 18.,
                    stats.top() + 36.,
                    Stroke::new(1., ink.gamma_multiply(0.22)),
                );
                for (dx, label, val) in [
                    (-54., "ЦП", app.extra.stats.cpu),
                    (54., MEMORY[app.language], u64::from(app.extra.stats.ram)),
                ] {
                    let center = stats.center() + vec2(dx, 10.);
                    text(&p, center, &format!("{label}  {val}%"), 14., ink);
                    let track = Rect::from_center_size(center + vec2(0., 14.), vec2(86., 3.));
                    p.rect_filled(track, 2, ink.gamma_multiply(0.22));
                    if val > 0 {
                        p.rect_filled(
                            Rect::from_min_size(
                                track.min,
                                vec2((track.width() * val.min(100) as f32 / 100.).max(3.), 3.),
                            ),
                            2,
                            accent,
                        );
                    }
                }
            }
            let change_workspace = if let Some(bar) = &app.session.shelf {
                bar.update(crate::shelf::Config {
                    pins: base.clone(),
                    language: app.language,
                    theme: k,
                    clear: self.clear,
                    hide: self.autohide,
                    menu: self.menu,
                });
                actions & 1 != 0
            } else {
                for (i, e) in base.iter().take(count).enumerate() {
                    let r = box_at(
                        dock.left() + 10. + i as f32 * 64.,
                        dock.top() + 10.,
                        60.,
                        60.,
                    );
                    let b = hit(ui, r, ("quick", i));
                    let over = !self.tour && b.hovered();
                    let amt = if self.tour {
                        (1. - ((t % 4. - 0.11 * i as f32) / 0.22).abs()).max(0.)
                    } else {
                        ctx.animate_bool_with_time(b.id, over, 0.15)
                    };
                    let ir = r.shrink(9. - amt * 7.).translate(vec2(0., -amt * 10.));
                    self.icon(&p, e, ir);
                    if b.on_hover_text(lang::tooltip(e, app.language)).clicked() {
                        open = Some(e.target.clone())
                    }
                }
                let ws = box_at(w - 518., dock.top() + 10., 58., 60.);
                for offset in [-3., 3.] {
                    let r =
                        Rect::from_center_size(ws.center() + vec2(offset, offset), vec2(20., 15.));
                    p.rect_stroke(r, 3, Stroke::new(1.8, ink), StrokeKind::Inside);
                }
                hit(ui, ws, "workspace").clicked()
            };
            if change_workspace {
                if !self.tour && !app.demo {
                    pref(&theme_file(self.workspace), &saved(self.choice));
                }
                self.workspace = (self.workspace + 1) % 4;
                self.choice = restore(
                    &read(&theme_file(self.workspace)),
                    [0, 2, 1, 6][self.workspace],
                );
            }
            let lift = if app.session.shelf.as_ref().is_some_and(|s| s.wide()) {
                86.
            } else {
                0.
            };

            let theme = box_at(23., h - 87. - lift, 182., 50.);
            self.glass(&p, a, theme, 24);
            let title = if self.choice == AUTO {
                format!("◷  {}   ›", place(k, app.language))
            } else {
                format!("{}   ›", place(k, app.language))
            };
            text(
                &p,
                theme.center(),
                &title,
                if title.chars().count() > 20 { 12. } else { 15. },
                ink,
            );
            let chooser =
                hit(ui, theme, "theme").on_hover_text("F4  ·  50    /    Shift + F6    /    F6");
            if chooser.secondary_clicked() || pressed(Key::F4) {
                self.gallery = if self.gallery.is_some() {
                    None
                } else {
                    Some(gallery_slot(k) / 10)
                };
                self.menu = false;
            }
            if chooser.clicked() {
                self.choice = cycle(self.choice, ctx.input(|i| i.modifiers.shift));
                if !self.tour && !app.demo {
                    pref(&theme_file(self.workspace), &saved(self.choice))
                }
            }
            if !self.menu {
                ctx.animate_bool_with_time(ui.id().with("menu-up"), false, 0.22);
            }
            if self.menu {
                let width = 960f32.min(w - 20.);
                let left = ((w - width) * 0.5 - if w > 1060. { 36. } else { 0. }).max(0.);
                let motion = if self.tour {
                    ((t % 4. - 1.05) * 4.).clamp(0., 1.)
                } else {
                    ctx.animate_bool_with_time(ui.id().with("menu-up"), self.menu, 0.22)
                };
                let y =
                    ((h - 550.).max(90.) + 32. * (1. - motion).powi(2)).min((ty - 434.).max(80.));
                let panel = box_at(left, y, width, 425.);
                let focus = ctx.animate_bool_with_time(
                    ui.id().with("folder-blur"),
                    self.folders.active.is_some() && app.query.is_empty(),
                    0.18,
                );
                if focus > 0. {
                    p.image(
                        self.blur.id(),
                        a,
                        crop,
                        Color32::from_white_alpha((92. * focus) as u8),
                    );
                    p.rect_filled(a, 0, Color32::from_black_alpha((35. * focus) as u8));
                }
                self.glass_surface(&p, a, panel, 34, true);
                if let Some(id) = self.folders.active {
                    let back = box_at(left + 16., y + 16., width - 390., 44.);
                    let heading = self.folders.heading(id, app.language);
                    let label = folders::folder_label(
                        &p,
                        back.width() - 12.,
                        &format!("‹   {heading}"),
                        "",
                        ink,
                        true,
                    );
                    p.with_clip_rect(back.expand(2.)).galley(
                        pos2(back.center().x, back.center().y - label.size().y / 2.),
                        label,
                        ink,
                    );
                    if hit(ui, back, "back-folder")
                        .on_hover_text(heading)
                        .clicked()
                    {
                        self.page = self.folders.back();
                        app.query.clear();
                    }
                } else {
                    text(&p, pos2(left + 82., y + 39.), "Тиште", 32., ink);
                }
                for (i, tab) in [l.apps, l.windows].iter().enumerate() {
                    let r = box_at(panel.right() - 367. + 174. * i as f32, y + 18., 169., 42.);
                    if self.win == (i == 1) {
                        p.rect_filled(r, 20, Color32::from_white_alpha(58));
                    }
                    text(&p, r.center(), tab, 16., ink);
                    if hit(ui, r, ("tab", i)).clicked() {
                        self.win = i == 1;
                        self.only_pins = false;
                        self.folders.active = None;
                        self.page = 0;
                        app.query.clear();
                        app.focus = true;
                    }
                }
                let find = box_at(left + 25., y + 78., width - 50., 44.);
                p.rect_filled(
                    find,
                    22,
                    if dark {
                        Color32::from_black_alpha(78)
                    } else {
                        Color32::from_white_alpha(if self.clear { 91 } else { 140 })
                    },
                );
                p.rect_stroke(
                    find,
                    22,
                    Stroke::new(1., Color32::from_white_alpha(115)),
                    StrokeKind::Inside,
                );
                let edit = ui.put(
                    find.shrink2(vec2(18., 9.)),
                    TextEdit::singleline(&mut app.query)
                        .frame(false)
                        .text_color(ink)
                        .font(FontId::proportional(17.))
                        .hint_text(RichText::new(l.search).color(ink)),
                );
                if app.focus && !self.tour {
                    edit.request_focus();
                    app.focus = false
                }
                if edit.changed() {
                    self.folders.active = None;
                    self.page = 0
                }
                let global =
                    !self.win && !self.only_pins && !self.tour && !app.query.trim().is_empty();
                let calculated = if global {
                    search::calculate(&app.query)
                } else {
                    None
                };
                let action = if global {
                    search::command(&app.query, app.language)
                } else {
                    None
                };
                let demo = app.demo || self.tour;
                self.folders.files.update(
                    if global && calculated.is_none() && action.is_none() && !demo {
                        &app.query
                    } else {
                        ""
                    },
                    &ctx,
                );
                let documents = self.folders.files.hits.clone();
                let normal =
                    !self.win && !self.only_pins && app.query.trim().is_empty() && !self.tour;
                let tiles = normal && self.folders.view == 0;
                let mut items = if tiles {
                    app.apps.iter().collect()
                } else if self.win {
                    search::results(app.language, app.windows.iter(), &app.query)
                } else if self.only_pins {
                    search::results(
                        app.language,
                        app.apps.iter().filter(|e| is_pin(app, e)),
                        &app.query,
                    )
                } else {
                    search::results(
                        app.language,
                        base.iter().chain(
                            app.apps
                                .iter()
                                .filter(|e| !base.iter().any(|b| b.title == e.title)),
                        ),
                        &app.query,
                    )
                };

                let list = normal && self.folders.view == 2;
                let expand = ctx.animate_bool_with_time(
                    ui.id().with("folder-open"),
                    normal && self.folders.active.is_some(),
                    0.18,
                );
                let slide = if normal && self.folders.active.is_some() {
                    12. * (1. - expand)
                } else {
                    0.
                };
                if !tiles && !self.win {
                    folders::unique(&mut items);
                }
                if calculated.is_some() {
                    items.clear();
                }
                if let Some(ref entry) = action {
                    items.insert(0, entry);
                }
                let app_count = items.len();
                items.extend(documents.iter());
                if list {
                    items.sort_by_cached_key(|e| lang::caption(e, app.language).to_lowercase());
                }
                let groups = if tiles {
                    self.folders.groups(&mut items)
                } else {
                    vec![]
                };
                let cols = menu_columns(width, list);
                let per_page = cols * if list { 4 } else { 2 };
                let pages = (groups.len() + items.len()).div_ceil(per_page).max(1);
                self.page = self.page.min(pages - 1);
                if let Some(value) = calculated {
                    let answer = box_at(left + 28., y + 154., width - 56., 146.);
                    p.rect_filled(answer, 22, Color32::from_white_alpha(42));
                    text(
                        &p,
                        answer.center(),
                        &fitted(&p, &format!("= {value}"), 36., answer.width() - 24.),
                        36.,
                        ink,
                    );
                    if hit(ui, answer, "answer").clicked() || pressed(Key::Enter) {
                        ctx.copy_text(value);
                    }
                } else if items.is_empty() && groups.is_empty() {
                    text(&p, panel.center(), l.empty, 18., ink)
                }
                if (!tiles || self.folders.active.is_some())
                    && groups.is_empty()
                    && !Popup::is_any_open(&ctx)
                    && pressed(Key::Enter)
                    && self.page * per_page < app_count
                    && !items.is_empty()
                {
                    open = Some(items[self.page * per_page].target.clone());
                }
                let mut pin = None;
                let first = self.page * per_page;
                for (i, (id, apps)) in groups.iter().skip(first).take(per_page).enumerate() {
                    let rw = (width - 32.) / cols as f32;
                    let r = box_at(
                        left + 16. + rw * (i % cols) as f32,
                        y + 133. + slide + 112. * (i / cols) as f32,
                        rw,
                        108.,
                    );
                    self.tile(ui, &p, r, *id, apps, app.language, ink, demo, &mut open);
                }
                let offset = groups.len().saturating_sub(first).min(per_page);
                for (n, e) in items
                    .drain(..)
                    .skip(first.saturating_sub(groups.len()))
                    .take(per_page - offset)
                    .enumerate()
                {
                    let i = n + offset;
                    let r = if list {
                        let rw = (width - 32.) / cols as f32;
                        box_at(
                            left + 16. + rw * (i / 4) as f32,
                            y + 132. + 55. * (i % 4) as f32,
                            rw,
                            52.,
                        )
                    } else {
                        let rw = (width - 32.) / cols as f32;
                        box_at(
                            left + 16. + rw * (i % cols) as f32,
                            y + 133. + slide + 112. * (i / cols) as f32,
                            rw,
                            108.,
                        )
                    };
                    let doc = !tiles && self.page * per_page + i >= app_count;
                    let cmd = self.page == 0 && i == 0 && action.is_some();
                    if doc || cmd {
                        let b = hit(ui, r, ("local", i));
                        if b.hovered() {
                            p.rect_filled(r, 16, Color32::from_white_alpha(64));
                        }
                        let badge = if cmd {
                            "↗".into()
                        } else if let Target::Shortcut(path) = &e.target {
                            if e.title.ends_with(" /") {
                                "[  ]".into()
                            } else {
                                path.extension()
                                    .unwrap_or_default()
                                    .to_string_lossy()
                                    .to_uppercase()
                            }
                        } else {
                            String::new()
                        };
                        let card =
                            Rect::from_center_size(r.center() - vec2(0., 14.), vec2(57., 41.));
                        p.rect_filled(card, 9, Color32::from_white_alpha(90));
                        text(&p, card.center(), &badge, 14., ink);
                        text(
                            &p,
                            r.center() + vec2(0., 22.),
                            &fitted(&p, &e.title, 14., r.width() - 8.),
                            14.,
                            ink,
                        );
                        if let Target::Shortcut(path) = &e.target
                            && b.on_hover_text(path.to_string_lossy()).clicked()
                        {
                            if cmd || search::validate(e) {
                                open = Some(e.target.clone())
                            } else {
                                app.error = true
                            }
                        }
                        continue;
                    }
                    let b = if self.win {
                        hit(ui, r, ("item", i))
                    } else {
                        folders::draggable(ui, r, ("item", i), folders::app_drag(e))
                    };
                    if !self.win
                        && let Some(source) = b.dnd_release_payload::<folders::Drag>()
                    {
                        self.folders.pair(&source, e);
                        self.folders.save(demo);
                        self.page = 0;
                        self.only_pins = false;
                        app.query.clear();
                    }
                    if b.hovered() {
                        p.rect_filled(r, 16, Color32::from_white_alpha(53));
                    }
                    let caption = AppCaption::new(
                        &p,
                        e,
                        app.language,
                        r.width() - if list { 70. } else { 10. },
                        list,
                        ink,
                    );
                    if list {
                        self.icon(
                            &p,
                            e,
                            Rect::from_center_size(
                                r.left_center() + vec2(24., 0.),
                                Vec2::splat(34.),
                            ),
                        );
                    } else {
                        let mut live = false;
                        if let Target::Window(id) = e.target
                            && !app.demo
                            && !self.tour
                        {
                            visible.push(id);
                            if let std::collections::hash_map::Entry::Vacant(slot) =
                                self.previews.entry(id)
                                && let Some(thumb) = native::Preview::register(app.extra.hwnd, id)
                            {
                                slot.insert(thumb);
                            }
                            if let Some(thumb) = self.previews.get(&id) {
                                live = thumb.show(
                                    Rect::from_center_size(
                                        r.center() - vec2(0., 14.),
                                        vec2(84., 60.),
                                    ),
                                    ctx.pixels_per_point(),
                                );
                            }
                        }
                        if !live {
                            let room = r.height() - caption.height().max(33.) - 10.;
                            let side = room.clamp(26., 44.);
                            self.icon(
                                &p,
                                e,
                                Rect::from_center_size(
                                    pos2(r.center().x, r.top() + 3. + room / 2.),
                                    Vec2::splat(side),
                                ),
                            );
                        }
                    }
                    caption.paint(&p, r, list, ink);
                    if is_pin(app, e) {
                        text(&p, r.right_top() + vec2(-11., 13.), "★", 13., accent);
                    }
                    if b.secondary_clicked()
                        && let Target::Shortcut(path) = &e.target
                    {
                        pin = Some(path.clone());
                    }
                    if b.on_hover_text(lang::tooltip(e, app.language)).clicked() {
                        open = Some(e.target.clone())
                    }
                }
                if let Some(path) = pin {
                    app.extra.toggle_pin(&path, app.demo || self.tour);
                }
                let fav = box_at(left + 14., y + 369., 165., 40.);
                if self.only_pins {
                    p.rect_filled(fav, 18, Color32::from_white_alpha(60));
                }
                if hit(ui, fav, "fav").clicked() {
                    self.only_pins = !self.only_pins;
                    self.folders.active = None;
                    self.win = false;
                    self.page = 0;
                    app.query.clear();
                }
                text(
                    &p,
                    pos2(left + 98., y + 389.),
                    &format!("★   {}", l.pins),
                    15.,
                    ink,
                );
                if !self.win {
                    for (i, label) in ["▣", "▦", "☰"].iter().enumerate() {
                        let r = box_at(panel.center().x - 78. + i as f32 * 46., y + 369., 42., 40.);
                        if i == self.folders.view && normal {
                            p.rect_filled(r, 15, Color32::from_white_alpha(60));
                        }
                        let n = if i == 2 { 3 } else { 2 };
                        let m = if i == 1 { 3 } else { n };
                        for j in 0..n {
                            for k in 0..if i == 2 { 1 } else { m } {
                                let x = r.center().x
                                    + if i == 2 {
                                        0.
                                    } else {
                                        (k as f32 - (m - 1) as f32 / 2.) * 9.
                                    };
                                let pt =
                                    pos2(x, r.center().y + (j as f32 - (n - 1) as f32 / 2.) * 8.);
                                p.rect_filled(
                                    Rect::from_center_size(
                                        pt,
                                        if i == 2 {
                                            vec2(21., 2.)
                                        } else if i == 0 {
                                            Vec2::splat(7.)
                                        } else {
                                            Vec2::splat(4.)
                                        },
                                    ),
                                    2,
                                    ink,
                                );
                            }
                        }
                        if hit(ui, r, ("view", label)).clicked() {
                            self.folders.active = None;
                            self.folders.view = i;
                            self.folders.save(demo);
                            self.only_pins = false;
                            app.query.clear();
                            self.page = 0;
                        }
                    }
                }
                text(
                    &p,
                    pos2(panel.right() - 108., y + 389.),
                    &format!("{} / {}", self.page + 1, pages),
                    15.,
                    ink,
                );
                for (i, s) in ["‹", "›"].iter().enumerate() {
                    let r = box_at(panel.right() - 194. + 130. * i as f32, y + 368., 42., 40.);
                    text(&p, r.center(), s, 27., ink);
                    let turn = hit(ui, r, ("page", i));
                    if tiles
                        && pages > 1
                        && turn.contains_pointer()
                        && DragAndDrop::has_payload_of_type::<folders::Drag>(&ctx)
                        && ctx.input(|i| i.pointer.is_decidedly_dragging())
                    {
                        let id = turn.id.with("dwell");
                        let now = ctx.input(|i| i.time);
                        let due =
                            ctx.data_mut(|d| *d.get_temp_mut_or_insert_with(id, || now + 0.65));
                        if now > due {
                            self.page = (self.page + if i == 0 { pages - 1 } else { 1 }) % pages;
                            ctx.data_mut(|d| d.insert_temp(id, now + 0.85));
                        }
                        ctx.request_repaint();
                    } else {
                        ctx.data_mut(|d| d.remove::<f64>(turn.id.with("dwell")));
                    }
                    if turn.clicked() {
                        self.page = (self.page + if i == 0 { pages - 1 } else { 1 }) % pages
                    }
                }
                if ctx.input(|i| i.pointer.primary_clicked())
                    && !Popup::is_any_open(&ctx)
                    && !panel.contains(pointer)
                    && !button.contains(pointer)
                    && !lang.contains(pointer)
                {
                    self.menu = false;
                }
            }
            if self.menu {
                self.gallery = None;
            }
            if let Some(mut page) = self.gallery {
                let mut picked = None;
                let gallery_window = eframe::egui::Window::new("Марий Эл   /   50")
                    .id(Id::new("theme-picker"))
                    .title_bar(false)
                    .frame(glass_frame(22, 26))
                    .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                    .resizable(false)
                    .collapsible(false)
                    .show(&ctx, |ui| {
                        *ui.visuals_mut() = glass_visuals(dark, ink);
                        ui.spacing_mut().button_padding = vec2(14., 5.);
                        ui.spacing_mut().interact_size.y = 32.;
                        ui.spacing_mut().item_spacing = vec2(9., 10.);
                        let width = ((w - 110.) / 5.).clamp(76., 195.);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(
                                    [
                                        "Фоны Марий Эл",
                                        "Марий Эл фон-влак",
                                        "Марий Эл фонвлӓ",
                                        "Мари Эл фоннары",
                                    ][app.language],
                                )
                                .family(FontFamily::Name("serif".into()))
                                .size(24.),
                            );
                            ui.add_space(20.);
                            if ui.button(RichText::new("‹").size(21.)).clicked() {
                                page = (page + 4) % 5
                            }
                            ui.label(format!("{} / 5", page + 1));
                            if ui.button(RichText::new("›").size(21.)).clicked() {
                                page = (page + 1) % 5
                            }
                            if ui
                                .selectable_label(
                                    self.choice == AUTO,
                                    ["◷  Авто", "◷  Автоматла", "◷  Автоматла", "◷  Автоматик"]
                                        [app.language],
                                )
                                .clicked()
                            {
                                picked = Some(AUTO);
                            }
                            ui.add_space((width * 5. - 455.).max(0.));
                            if ui.button("×  Esc").clicked() {
                                self.gallery = None;
                            }
                        });
                        self.thumbs.retain(|i, _| gallery_slot(*i) / 10 == page);
                        for row in 0..2 {
                            ui.horizontal(|ui| {
                                for col in 0..5 {
                                    let slot = page * 10 + row * 5 + col;
                                    let i = gallery_id(slot);
                                    let tex = self
                                        .thumbs
                                        .entry(i)
                                        .or_insert_with(|| load(&ctx, THUMBS[i]));
                                    let (r, res) = ui.allocate_exact_size(
                                        vec2(width, width * 0.5625 + 27.),
                                        Sense::click(),
                                    );
                                    let img =
                                        Rect::from_min_size(r.min, vec2(width, width * 0.5625));
                                    ui.painter().image(tex.id(), img, uv(), Color32::WHITE);
                                    if res.hovered() || self.choice == i {
                                        ui.painter().rect_stroke(
                                            img,
                                            3,
                                            Stroke::new(2., MINT),
                                            StrokeKind::Inside,
                                        );
                                    }
                                    ui.painter().text(
                                        pos2(r.center().x, r.bottom() - 14.),
                                        Align2::CENTER_CENTER,
                                        format!("{:02}  {}", slot + 1, place(i, app.language)),
                                        FontId::proportional((width / 10.).min(15.)),
                                        ui.visuals().text_color(),
                                    );
                                    if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                        picked = Some(i);
                                    }
                                }
                            });
                        }
                    });
                if let Some(win) = gallery_window {
                    self.window_glass(&ctx, win.response.rect, 26);
                }
                if let Some(i) = picked {
                    self.choice = i;
                    self.gallery = None;
                    if !self.tour && !app.demo {
                        pref(&theme_file(self.workspace), &saved(i));
                    }
                } else if self.gallery.is_some() {
                    self.gallery = Some(page);
                }
            }
            if app.session.failed {
                text(&p, pos2(mid, 95.), "Windows   ·   ⚠", 17., ink);
            }
            if app.error {
                text(&p, pos2(mid, h - 119.), l.error, 15., ink)
            }
            if let Some(target) = open
                && !app.demo
                && !self.tour
            {
                app.error = !desktop::open(&target);
                if !app.error {
                    self.folders.record(&target, &app.apps);
                    self.menu = false;
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                }
            }
        }
        self.preferences(app, &ctx);
        if tasks_requested {
            if self.tasks.show {
                self.tasks = tasks::Tasks::default();
            } else {
                self.files = files::Browser::default();
                self.settings.show = false;
                self.effects.controls = false;
                self.player = false;
                self.zen = false;
                self.gallery = None;
                self.menu = false;
                self.tasks.show = true;
            }
        }
        if self.tasks.show {
            if self.menu
                || self.effects.controls
                || self.gallery.is_some()
                || self.settings.show
                || self.files.show
                || self.zen
            {
                self.tasks = tasks::Tasks::default();
            } else {
                self.tasks.dark = dark;
                if let Some(rect) = self.tasks.draw(&ctx, app.language, app.demo || self.tour) {
                    self.window_glass(&ctx, rect, 20);
                }
                if !self.tasks.show {
                    self.tasks = tasks::Tasks::default();
                }
            }
        }

        if self.files.show {
            if self.settings.show
                || self.effects.controls
                || self.menu
                || self.gallery.is_some()
                || self.zen
            {
                self.files = files::Browser::default();
            } else if let Some(rect) = self.files.draw(
                &ctx,
                app.language,
                app.demo || self.tour,
                self.file_icon.id(),
            ) {
                self.window_glass(&ctx, rect, 22);
            }
        }
        self.previews
            .retain(|id, _| visible.contains(id) && self.menu && self.win && !self.zen);
    }
}
pub fn glass_tint(theme: usize) -> [u8; 3] {
    match PALETTE[theme] {
        1 | 4 => [255, 235, 221],
        2 | 5 => [11, 23, 58],
        6 => [3, 28, 37],
        7 => [34, 10, 30],
        3 => [233, 250, 255],
        _ => [232, 255, 249],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn player_closes_only_on_outside_click() {
        let ctx = Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = Panel::new(&cc);
        app.demo = true;
        let mut shell = app.shell.take().unwrap();
        shell.animate = false;
        shell.player = true;
        for (pt, expected) in [(pos2(640., 90.), true), (pos2(600., 415.), false)] {
            for pressed in [true, false] {
                let _ = ctx.run(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.))),
                        events: vec![
                            Event::PointerMoved(pt),
                            Event::PointerButton {
                                pos: pt,
                                button: PointerButton::Primary,
                                pressed,
                                modifiers: Modifiers::NONE,
                            },
                        ],
                        ..Default::default()
                    },
                    |ctx| {
                        CentralPanel::default()
                            .frame(Frame::NONE)
                            .show(ctx, |ui| shell.draw(&mut app, ui));
                    },
                );
            }
            assert_eq!(shell.player, expected);
        }
    }
    #[test]
    fn start_buttons_and_desktop_click_close_the_menu() {
        let ctx = Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = Panel::new(&cc);
        let mut shell = app.shell.take().unwrap();
        let mut render = |sh: &mut Shell, events: Vec<Event>| {
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440., 900.))),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default()
                        .frame(Frame::NONE)
                        .show(ctx, |ui| sh.draw(&mut app, ui));
                },
            );
        };
        render(&mut shell, vec![]);
        for (pos, open) in [
            (pos2(49., 47.), true),
            (pos2(49., 47.), false),
            (pos2(49., 47.), true),
            (pos2(220., 215.), false),
        ] {
            for pressed in [true, false] {
                render(
                    &mut shell,
                    vec![
                        Event::PointerMoved(pos),
                        Event::PointerButton {
                            pos,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Modifiers::NONE,
                        },
                    ],
                );
            }
            assert_eq!(shell.menu, open);
        }
        shell.apply_start(crate::shelf::StartAction::Toggle);
        assert!(shell.menu);
        shell.folders.active = Some(7);
        shell.apply_start(crate::shelf::StartAction::Toggle);
        assert!(!shell.menu);
        shell.apply_start(crate::shelf::StartAction::Toggle);
        assert!(shell.menu && shell.folders.active.is_none());
    }
    #[test]
    fn task_monitor_shortcuts_switch_views() {
        let ctx = Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = Panel::new(&cc);
        let mut shell = app.shell.take().unwrap();
        shell.start_menu();
        for (key, show) in [
            (Key::F11, true),
            (Key::Escape, false),
            (Key::F11, true),
            (Key::F11, false),
        ] {
            for pressed in [true, false] {
                let _ = ctx.run(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.))),
                        events: vec![Event::Key {
                            key,
                            physical_key: None,
                            pressed,
                            repeat: false,
                            modifiers: Modifiers::NONE,
                        }],
                        ..Default::default()
                    },
                    |ctx| {
                        CentralPanel::default().show(ctx, |ui| shell.draw(&mut app, ui));
                    },
                );
            }
            assert_eq!(shell.tasks.show, show);
            assert!(!shell.menu);
        }
    }
    #[test]
    fn language_button_updates_open_menu_in_place() {
        let ctx = Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = Panel::new(&cc);
        app.language = 0;
        let mut shell = app.shell.take().unwrap();
        shell.start_menu();
        shell.folders.view = 1;
        let pos = pos2(1006., 658.);
        let render = |app: &mut Panel, shell: &mut Shell, events: Vec<Event>| {
            ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.))),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default()
                        .frame(Frame::NONE)
                        .show(ctx, |ui| shell.draw(app, ui));
                },
            )
        };
        render(&mut app, &mut shell, vec![]);
        for next in [1, 2, 3, 0] {
            for pressed in [true, false] {
                render(
                    &mut app,
                    &mut shell,
                    vec![
                        Event::PointerMoved(pos),
                        Event::PointerButton {
                            pos,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Modifiers::NONE,
                        },
                    ],
                );
            }
            assert_eq!(app.language, next);
            assert!(shell.menu);
            let frame = render(&mut app, &mut shell, vec![]);
            for expected in [
                LANGS[next].apps,
                LANGS[next].windows,
                &LANGS[next].code.to_ascii_uppercase(),
                lang::caption(&app.apps[2], next),
            ] {
                assert!(
                    frame.shapes.iter().any(
                        |shape| matches!(&shape.shape,Shape::Text(t) if t.galley.text()==expected)
                    ),
                    "missing {expected}"
                );
            }
        }
    }
    #[test]
    fn start_glass_preserves_wallpaper_detail_in_both_modes() {
        let ctx = Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = Panel::new(&cc);
        let mut shell = app.shell.take().unwrap();
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1920., 1080.));
        let panel = Rect::from_center_size(screen.center(), vec2(960., 425.));
        let mut opacity = vec![];
        for clear in [false, true] {
            shell.clear = clear;
            let frame = ctx.run(
                RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ctx| {
                    shell.glass_surface(&ctx.debug_painter(), screen, panel, 34, true);
                },
            );
            let mut layers = frame.shapes.iter().filter_map(|s| match &s.shape {
                Shape::Rect(rect) if rect.rect == panel && rect.brush.is_some() => Some(rect),
                _ => None,
            });
            let blur = layers.next().unwrap();
            let detail = layers.next().unwrap();
            assert_eq!(
                blur.brush.as_ref().unwrap().fill_texture_id,
                shell.blur.id()
            );
            assert_eq!(
                detail.brush.as_ref().unwrap().fill_texture_id,
                shell.bg.id()
            );
            opacity.push(detail.fill.a());
        }
        assert!(opacity[0] > 0 && opacity[1] > opacity[0]);
    }
    #[test]
    fn start_menu_render_stress() {
        // Exercise actual egui paint + tessellation and texture disposal over repeated opens.
        let ctx = Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = Panel::new(&cc);
        let mut shell = app.shell.take().unwrap();
        shell.animate = false;
        shell.autohide = false;
        let mut peak = 0;
        for (w, h) in [
            (900., 650.),
            (1024., 768.),
            (1280., 720.),
            (1366., 768.),
            (1920., 1080.),
            (2560., 1440.),
            (3840., 2160.),
        ] {
            let screen = Rect::from_min_size(Pos2::ZERO, vec2(w, h));
            for (lang, labels) in LANGS.iter().enumerate() {
                app.language = lang;
                for n in 0..60 {
                    if n % 4 == 0 {
                        shell.start_menu();
                        shell.folders.view = (n / 4) % 3;
                    }
                    if n % 4 == 3 {
                        shell.menu = false;
                    }
                    app.query = if n % 4 == 2 {
                        "блок".into()
                    } else {
                        String::new()
                    };
                    let frame = ctx.run(
                        RawInput {
                            screen_rect: Some(screen),
                            ..Default::default()
                        },
                        |ctx| {
                            CentralPanel::default()
                                .frame(Frame::NONE)
                                .show(ctx, |ui| shell.draw(&mut app, ui));
                        },
                    );
                    if shell.menu {
                        for title in [labels.apps, labels.windows] {
                            assert!(frame.shapes.iter().any(|s|matches!(&s.shape,Shape::Text(t) if t.galley.text()==title && screen.contains(t.pos))),"{title} at {w} x {h}");
                        }
                    }
                    let jobs = ctx.tessellate(frame.shapes, frame.pixels_per_point);
                    assert!(!jobs.is_empty());
                    peak = peak.max(jobs.len());
                    assert!(shell.icons.len() < 80);
                }
            }
        }
        assert!(peak < 1000, "{peak} drawing jobs");
    }
    #[test]
    fn file_and_task_windows_follow_language() {
        let ctx = Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = Panel::new(&cc);
        let mut shell = app.shell.take().unwrap();
        for tasks in [false, true] {
            shell.tasks.show = tasks;
            shell.files.show = !tasks;
            for l in [0, 1, 2, 3, 0] {
                let mut labels = Vec::new();
                for _ in 0..3 {
                    let frame = ctx.run(
                        RawInput {
                            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440., 900.))),
                            ..Default::default()
                        },
                        |ctx| {
                            if tasks {
                                shell.tasks.draw(ctx, l, true);
                            } else {
                                shell.files.draw(ctx, l, true, shell.file_icon.id());
                            }
                        },
                    );
                    labels = frame
                        .shapes
                        .into_iter()
                        .filter_map(|s| match s.shape {
                            Shape::Text(t) => Some(t.galley.text().to_owned()),
                            _ => None,
                        })
                        .collect();
                }
                let expected = if tasks {
                    [
                        "Диспетчер задач",
                        "Задача-влак",
                        "Задачавлӓ",
                        "Биремнәр диспетчеры",
                    ][l]
                } else {
                    ["Быстрый проводник", "Файл-влак", "Файлвлӓ", "Файллар"][l]
                };
                assert!(
                    labels.iter().any(|s| s.contains(expected)),
                    "missing {expected} in {:?}",
                    labels.iter().take(6).collect::<Vec<_>>()
                );
            }
        }
    }
    #[test]
    fn folder_view_and_search() {
        let ctx = Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = Panel::new(&cc);
        let mut shell = app.shell.take().unwrap();
        shell.start_menu();
        shell.folders = folders::Folders::new(true);
        let root = &desktop::program_roots()[0];
        app.apps = ["Word", "Excel", "Chrome"]
            .into_iter()
            .map(|n| Entry {
                title: n.into(),
                target: Target::Shortcut(if n == "Chrome" {
                    root.join("Chrome.lnk")
                } else {
                    root.join("Office").join(format!("{n}.lnk"))
                }),
            })
            .collect();
        let id = shell.folders.groups(&mut app.apps.iter().collect())[0].0;
        let render = |app: &mut Panel, shell: &mut Shell| {
            let f = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.))),
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default()
                        .frame(Frame::NONE)
                        .show(ctx, |ui| shell.draw(app, ui));
                },
            );
            f.shapes
                .into_iter()
                .filter_map(|s| {
                    if let Shape::Text(t) = s.shape {
                        Some(t.galley.text().to_owned())
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
        };
        for i in 0..4 {
            app.language = i;
            let labels = render(&mut app, &mut shell);
            assert!(
                labels.contains(&shell.folders.name(id, i)) && labels.contains(&"2".to_string()),
                "{labels:?}"
            );
        }
        app.language = 0;
        shell.folders.active = Some(id);
        let names = render(&mut app, &mut shell);
        assert!(names.contains(&"Word".to_owned()));
        assert!(!names.contains(&"Chrome".to_owned()));
        app.query = "chrome".into();
        assert!(render(&mut app, &mut shell).contains(&"Chrome".to_owned()));
    }
    #[test]
    fn seasons() {
        for month in 1..=12 {
            for hour in 0..24 {
                for day in 1..=31 {
                    assert!(daily(month, hour, day) < AUTO)
                }
            }
        }
        assert!(SNOW[daily(12, 22, 1)]);
        assert_eq!(daily(6, 10, 1), 0)
    }
    #[test]
    fn winter_first() {
        let first = gallery_id(0);
        assert_eq!(place(first, 0), "Йошкар-Ола");
        assert!(SNOW[first]);
        assert_eq!(restore("5", AUTO), first);
        assert_eq!(gallery_id(1), 0);
        assert_eq!(gallery_id(AUTO), AUTO);
    }
    #[test]
    fn gallery_cycle() {
        let mut value = AUTO;
        for i in 0..=AUTO {
            value = cycle(value, false);
            assert_eq!(value, gallery_id(i));
            assert_eq!(gallery_slot(value), i);
            assert_eq!(restore(&saved(i), 999), i);
            assert_eq!(cycle(cycle(i, true), false), i);
        }
        assert_eq!(restore("8", 0), AUTO);
        assert_eq!(AUTO, 50);
    }
    #[test]
    fn assets() {
        for data in THUMBS {
            assert!(image::load_from_memory(data).is_ok());
        }
        for (bg, blur) in THEMES {
            assert!(image::load_from_memory(bg).is_ok());
            assert!(image::load_from_memory(blur).is_ok());
        }
    }
}
