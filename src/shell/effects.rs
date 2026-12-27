use super::*;
use std::sync::mpsc::{self, Receiver, Sender};
use windows::{
    Media::Control::GlobalSystemMediaTransportControlsSessionManager as Manager,
    Storage::Streams::DataReader,
    Win32::{
        Media::Audio::{
            Endpoints::IAudioEndpointVolume, IMMDeviceEnumerator, MMDeviceEnumerator, eConsole,
            eRender,
        },
        System::{
            Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree},
            WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
        },
    },
};
use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

#[derive(Default)]
pub(super) struct Effects {
    pub(super) controls: bool,
    started: bool,
    info: Option<Receiver<Status>>,
    actions: Option<Sender<Action>>,
    status: Option<Snapshot>,
    cover: Option<TextureHandle>,
    track: String,
    flash: Option<(Instant, String)>,
    stopwatch: Option<Instant>,
    elapsed: Duration,
}
#[derive(Default)]
struct Snapshot {
    power: Option<(u8, bool)>,
    volume: Option<u8>,
    endpoint: Option<String>,
    downloads: usize,
}
enum Status {
    Data(Snapshot),
    Cover(String, Option<ColorImage>),
}
enum Action {
    Volume(f32),
    Cover(String),
}
fn audio(change: Option<f32>) -> Option<(String, u8)> {
    unsafe {
        let list: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let device = list.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
        let endpoint: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None).ok()?;
        if let Some(v) = change {
            endpoint
                .SetMasterVolumeLevelScalar(v.clamp(0., 1.), std::ptr::null())
                .ok()?;
        }
        let level = endpoint.GetMasterVolumeLevelScalar().ok()?;
        let id = device.GetId().ok()?;
        let name = id.to_string().ok();
        CoTaskMemFree(Some(id.0.cast()));
        Some((name?, (level * 100.).round() as u8))
    }
}
fn power() -> Option<(u8, bool)> {
    let mut status = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut status) } == 0
        || status.BatteryFlag & 128 != 0
        || status.BatteryLifePercent > 100
    {
        return None;
    }
    Some((status.BatteryLifePercent, status.ACLineStatus == 1))
}
fn partial_count() -> usize {
    let Some(dir) = std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join("Downloads"))
    else {
        return 0;
    };
    if !dir.is_absolute() || dir.to_string_lossy().starts_with(r"\\") {
        return 0;
    }
    let Ok(list) = fs::read_dir(dir) else {
        return 0;
    };
    list.flatten()
        .take(4096)
        .filter(|f| {
            let name = f.file_name();
            let ext = std::path::Path::new(&name)
                .extension()
                .and_then(|x| x.to_str())
                .unwrap_or("");
            matches!(ext, "part" | "crdownload" | "download")
                && f.metadata()
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .and_then(|m| m.elapsed().ok())
                    .is_some_and(|elapsed| elapsed.as_secs() < 45)
        })
        .count()
}
fn cover() -> Option<ColorImage> {
    let manager = Manager::RequestAsync().ok()?.join().ok()?;
    let media = manager
        .GetCurrentSession()
        .ok()?
        .TryGetMediaPropertiesAsync()
        .ok()?
        .join()
        .ok()?;
    let stream = media.Thumbnail().ok()?.OpenReadAsync().ok()?.join().ok()?;
    let size = stream.Size().ok()?;
    if !(1..=2_000_000).contains(&size) {
        return None;
    }
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).ok()?).ok()?;
    if reader.LoadAsync(size as u32).ok()?.join().ok()? != size as u32 {
        return None;
    }
    let mut bytes = vec![0; size as usize];
    reader.ReadBytes(&mut bytes).ok()?;
    let mut decoder = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limit = image::Limits::default();
    limit.max_image_width = Some(1920);
    limit.max_image_height = Some(1920);
    limit.max_alloc = Some(20_000_000);
    decoder.limits(limit);
    let thumb = decoder.decode().ok()?.thumbnail(96, 96).to_rgba8();
    Some(ColorImage::from_rgba_unmultiplied(
        [thumb.width() as usize, thumb.height() as usize],
        thumb.as_raw(),
    ))
}
fn worker(rx: Receiver<Action>, tx: mpsc::SyncSender<Status>) {
    let com = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok();
    let mut last_check = None;
    let mut downloads = 0;
    let mut volume = None;
    loop {
        if last_check.is_none_or(|t: Instant| t.elapsed() >= Duration::from_secs(10)) {
            downloads = partial_count();
            last_check = Some(Instant::now());
        }
        let (endpoint, volume_read) = if com {
            audio(volume.take()).unzip()
        } else {
            (None, None)
        };
        if tx
            .send(Status::Data(Snapshot {
                power: power(),
                volume: volume_read,
                endpoint,
                downloads,
            }))
            .is_err()
        {
            break;
        }
        match rx.recv_timeout(Duration::from_secs(2)) {
            Ok(Action::Cover(track)) => {
                if com && tx.send(Status::Cover(track, cover())).is_err() {
                    break;
                }
            }
            Ok(Action::Volume(v)) => volume = Some(v),
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
    }
    if com {
        unsafe { RoUninitialize() }
    }
}
fn duration(elapsed: Duration) -> String {
    let seconds = elapsed.as_secs();
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}
impl Effects {
    fn poll(&mut self, ctx: &Context, app: &Panel) {
        if !self.started {
            let (send, rx) = mpsc::channel();
            let (tx, info) = mpsc::sync_channel(3);
            self.info = Some(info);
            self.actions = Some(send);
            self.started = true;
            let _ = std::thread::Builder::new()
                .name("Tishte island".into())
                .spawn(move || worker(rx, tx));
        }
        if self.track != app.extra.track {
            self.track.clone_from(&app.extra.track);
            self.cover = None;
            if !self.track.is_empty()
                && let Some(send) = &self.actions
            {
                let _ = send.send(Action::Cover(self.track.clone()));
            }
        }
        if let Some(rx) = &self.info {
            while let Ok(event) = rx.try_recv() {
                match event {
                    Status::Cover(track, image) => {
                        if track == self.track {
                            self.cover =
                                image.map(|i| ctx.load_texture("cover", i, TextureOptions::LINEAR))
                        }
                    }
                    Status::Data(new) => {
                        if let Some(old) = self.status.as_ref() {
                            let note = if new.endpoint != old.endpoint {
                                Some(
                                    [
                                        "Аудиовыход изменён",
                                        "Аудиовыход вашталтын",
                                        "Аудиовыход вашталтын",
                                        "Аудиочыгыш үзгәрде",
                                    ][app.language]
                                        .to_string(),
                                )
                            } else if new.volume != old.volume {
                                new.volume.map(|n| format!("♪   {n}%"))
                            } else if new.power != old.power {
                                new.power.map(|(n, on)| {
                                    format!("{}   {n}%", if on { "⚡" } else { "▰" })
                                })
                            } else if new.downloads != old.downloads && new.downloads > 0 {
                                Some(format!("↓   {}", new.downloads))
                            } else {
                                None
                            };
                            if let Some(s) = note {
                                self.flash = Some((Instant::now(), s));
                            }
                        }
                        self.status = Some(new);
                    }
                }
            }
        }
        if self
            .flash
            .as_ref()
            .is_some_and(|(t, _)| t.elapsed().as_secs() >= 3)
        {
            self.flash = None
        }
    }
}
impl Shell {
    pub(super) fn island(
        &mut self,
        app: &mut Panel,
        ui: &mut Ui,
        a: Rect,
        ink: Color32,
        accent: Color32,
        t: f32,
    ) {
        let ctx = ui.ctx().clone();
        let p = ui.painter().clone();
        let w = a.width();
        let demo = self.tour || app.demo;
        if !demo {
            self.effects.poll(&ctx, app)
        }
        let l = app.language;
        let cx = (w / 2.).min(w - 415.);
        let title = ["Управление", "Виктарымаш", "Виктӓрӹмӓш", "Идарә итү"][l];
        let ty = a.height() - 87.
            + ctx.animate_bool_with_time(
                ui.id().with("hide"),
                app.session.shelf.is_none()
                    && self.autohide
                    && !self.menu
                    && ctx.pointer_hover_pos().unwrap_or_default().y < a.height() - 117.,
                0.24,
            ) * 96.;
        let controls = if app.session.shelf.is_none() {
            box_at(w - 354., ty + 3., 46., 44.)
        } else {
            Rect::NOTHING
        };
        if app.session.shelf.is_none() {
            if self.effects.controls || ui.rect_contains_pointer(controls) {
                p.rect_filled(controls.shrink(2.), 20, ink.gamma_multiply(0.14));
            }
            for (i, offset) in [-4., 5., -2.].iter().enumerate() {
                let y = controls.center().y + (i as f32 - 1.) * 7.;
                p.hline(
                    controls.center().x - 10. ..=controls.center().x + 10.,
                    y,
                    Stroke::new(1.3, ink),
                );
                p.circle_filled(pos2(controls.center().x + offset, y), 2.8, ink);
            }
            if hit(ui, controls, "control-toggle")
                .on_hover_text(title)
                .clicked()
            {
                self.effects.controls = !self.effects.controls;
                self.menu = false;
                self.gallery = None;
                self.player = false;
                self.settings.show = false;
            }
        }
        if cx >= 294. {
            let active = app.extra.timer.is_some() || app.extra.notice;
            let song = if app.extra.notice {
                ["Время вышло", "Жап эртен", "Жеп эртен", "Вакыт чыкты"][l].to_owned()
            } else if let Some(end) = app.extra.timer {
                format!(
                    "◷   {}",
                    duration(
                        end.saturating_duration_since(Instant::now()) + Duration::from_millis(999)
                    )
                )
            } else if let Some((_, s)) = &self.effects.flash {
                s.clone()
            } else if self.tour || app.extra.track.is_empty() {
                LANGS[l].music.to_owned()
            } else {
                app.extra.track.clone()
            };
            let anim = if self.animate {
                ctx.animate_bool_with_time(ui.id().with("island"), self.player, 0.2)
            } else {
                f32::from(self.player)
            };
            let wide = (244. + anim * 36.).min(2. * (cx - 92.));
            let r = box_at(cx - wide / 2., TOP_INSET, wide, 50. + anim * 112.);
            self.glass(&p, a, r, 25);
            let center = pos2(cx, 47.);
            if let Some(cover) = &self.effects.cover
                && !active
            {
                p.add(
                    eframe::epaint::RectShape::filled(
                        box_at(r.left() + 11., 31., 32., 32.),
                        8,
                        Color32::WHITE,
                    )
                    .with_texture(cover.id(), uv()),
                );
            }
            text(&p, center, &fitted(&p, &song, 15., wide - 95.), 15., ink);
            for i in 0..5 {
                let n = i as f32;
                let u = if self.animate && !app.extra.track.is_empty() && ctx.input(|i| i.focused) {
                    3. + 7. * (t * 4. + n).sin().abs()
                } else {
                    [4., 7., 9., 5., 3.][i]
                };
                p.rect_filled(
                    box_at(r.right() - 38. + n * 5., 47. - u, 3., 2. * u),
                    2,
                    accent,
                );
            }
            if hit(ui, box_at(r.left(), TOP_INSET, wide, 50.), "music")
                .on_hover_text(&song)
                .clicked()
            {
                self.player = !self.player;
                self.effects.controls = false;
                self.menu = false;
                self.settings.show = false;
                if app.extra.notice {
                    app.extra.notice = false;
                }
            }
            if self.player
                && !self.tour
                && ctx.input(|i| {
                    i.pointer.primary_clicked()
                        && i.pointer.interact_pos().is_some_and(|pos| !r.contains(pos))
                })
            {
                self.player = false;
            }
            if self.player && anim > 0.9 {
                for (i, label) in ["|◀", "▶ II", "▶|"].iter().enumerate() {
                    let b = box_at(cx - 99. + 66. * i as f32, 72., 66., 35.);
                    if hit(ui, b, ("media", i)).clicked() && !demo {
                        desktop::media(i)
                    }
                    text(&p, b.center(), label, 16., ink);
                }
                let timer = box_at(cx - 112., 109., 105., 29.);
                p.rect_filled(timer, 14, Color32::from_white_alpha(43));
                text(
                    &p,
                    timer.center(),
                    if active { "■   25:00" } else { "◷   25:00" },
                    14.,
                    ink,
                );
                if hit(ui, timer, "island-timer").clicked() {
                    app.extra.timer = (!active).then(|| Instant::now() + Duration::from_secs(1500));
                    app.extra.notice = false;
                }
                let sw = box_at(cx + 7., 109., 105., 29.);
                p.rect_filled(sw, 14, Color32::from_white_alpha(43));
                let run = self.effects.stopwatch;
                let elapsed = self.effects.elapsed + run.map_or(Duration::ZERO, |s| s.elapsed());
                text(
                    &p,
                    sw.center(),
                    &format!(
                        "{}   {}",
                        if run.is_some() { "II" } else { "▶" },
                        duration(elapsed)
                    ),
                    14.,
                    ink,
                );
                let b = hit(ui, sw, "stopwatch").on_hover_text(
                    [
                        "Секундомер · правая кнопка сбрасывает",
                        "Секундомер · пурла полдыш дене нӧллаш",
                        "Секундомер · пура полдыш дӓнӓ нӧллӓш",
                        "Секундомер · уң төймә белән нульгә кайтару",
                    ][l],
                );
                if b.clicked() {
                    self.effects.elapsed = elapsed;
                    self.effects.stopwatch = run.is_none().then(Instant::now);
                }
                if b.secondary_clicked() {
                    self.effects.elapsed = Duration::ZERO;
                    self.effects.stopwatch = None;
                }
                let info = self.effects.status.as_ref();
                let power = info
                    .and_then(|s| s.power)
                    .map(|(v, on)| format!("{} {v}%     ", if on { "⚡" } else { "▰" }))
                    .unwrap_or_default();
                let dl = info.map_or(0, |s| s.downloads);
                let volume = info
                    .and_then(|s| s.volume)
                    .map(|n| format!("♪   {n}%"))
                    .unwrap_or_default();
                text(
                    &p,
                    pos2(cx, 157.),
                    &format!("{power}{volume}     ↓  {dl}"),
                    13.,
                    ink,
                );
            }
        }
        if self.effects.controls {
            let dy = a.height() - 564.;
            let card = box_at(w - 293., 90. + dy, 269., 336.);
            self.glass_surface(&p, a, card, 26, true);
            text(&p, pos2(card.center().x, 117. + dy), title, 18., ink);
            let rows = [
                ("Wi-Fi", "network-wifi"),
                ("Bluetooth", "bluetooth"),
                ("VPN", "network-vpn"),
                (["Дисплей", "Дисплей", "Дисплей", "Экран"][l], "display"),
                (
                    ["Ночной свет", "Йӱд", "Йӱд", "Төнге яктылык"][l],
                    "nightlight",
                ),
                (["Звук", "Йӱк", "Йӱк", "Тавыш"][l], "sound"),
            ];
            for (i, (label, link)) in rows.into_iter().enumerate() {
                let tile = box_at(
                    card.left() + 13. + (i % 2) as f32 * 125.,
                    143. + dy + (i / 2) as f32 * 52.,
                    117.,
                    44.,
                );
                let b = hit(ui, tile, ("control", i));
                p.rect_filled(
                    tile,
                    17,
                    Color32::from_white_alpha(if b.hovered() { 94 } else { 44 }),
                );
                text(&p, tile.center(), label, 14., ink);
                if b.clicked() && !demo {
                    app.error =
                        !desktop::open(&Target::Shortcut(format!("ms-settings:{link}").into()));
                }
            }
            let track = box_at(card.left() + 20., 304. + dy, card.width() - 40., 28.);
            if let Some(level) = self.effects.status.as_ref().and_then(|s| s.volume) {
                let b = ui.interact(track, ui.id().with("volume"), Sense::click_and_drag());
                let level = if (b.dragged() || b.drag_stopped() || b.clicked())
                    && let Some(pos) = b.interact_pointer_pos()
                {
                    (100. * ((pos.x - track.left()) / track.width()).clamp(0., 1.)).round() as u8
                } else {
                    level
                };
                let rail = track.shrink2(vec2(0., 11.));
                p.rect_filled(rail, 3, Color32::from_white_alpha(110));
                let x = rail.left() + level as f32 * rail.width() / 100.;
                p.rect_filled(
                    Rect::from_min_max(rail.min, pos2(x, rail.bottom())),
                    3,
                    accent,
                );
                p.circle_filled(pos2(x, rail.center().y), 7., ink);
                if (b.clicked() || b.drag_stopped())
                    && let Some(pos) = b.interact_pointer_pos()
                    && let Some(sender) = &self.effects.actions
                {
                    let _ = sender.send(Action::Volume((pos.x - track.left()) / track.width()));
                }
                text(
                    &p,
                    pos2(card.center().x, 349. + dy),
                    &format!("♪   {level}%"),
                    14.,
                    ink,
                );
            }
            text(
                &p,
                pos2(card.center().x, 381. + dy),
                &format!(
                    "ЦП  {}%    {}  {}%",
                    app.extra.stats.cpu, MEMORY[l], app.extra.stats.ram
                ),
                15.,
                ink,
            );
            text(
                &p,
                pos2(card.center().x, 404. + dy),
                &format!("C:   {} ГиБ", app.extra.stats.disk),
                13.,
                ink,
            );
            if ctx.input(|i| i.pointer.primary_clicked())
                && let Some(pos) = ctx.pointer_hover_pos()
                && !controls.contains(pos)
                && !card.contains(pos)
            {
                self.effects.controls = false;
            }
        }
    }
}

pub(super) fn wallpaper(p: &Painter, a: Rect, k: usize, t: f32, hour: u16) {
    let w = a.width().max(1.);
    let h = a.height().max(1.);
    let tint = match hour {
        6..=8 | 17..=19 => Color32::from_rgba_unmultiplied(250, 138, 58, 12),
        20..=23 | 0..=5 => Color32::from_rgba_unmultiplied(12, 23, 66, 22),
        _ => Color32::TRANSPARENT,
    };
    p.rect_filled(a, 0, tint);
    if matches!(k, 1 | 4 | 15 | 19 | 20 | 27 | 32 | 36 | 43 | 49) {
        // Thin, advected banks of mist on open sky only. Feather the edges to zero.
        let mut mesh = eframe::epaint::Mesh::default();
        for i in 0..4 {
            let n = i as f32;
            let x = (0.39 * n * w + t * (2.0 + n * 0.35)).rem_euclid(1.5 * w) - 0.25 * w;
            for (dx, dy, rx, ry) in [
                (0., 0., 0.19, 0.035),
                (0.07, -0.012, 0.12, 0.042),
                (-0.06, 0.01, 0.11, 0.024),
            ] {
                let center = pos2(x + dx * w, h * (0.07 + n * 0.042 + dy));
                let first = mesh.vertices.len() as u32;
                mesh.colored_vertex(center, Color32::from_white_alpha(14));
                for j in 0..20 {
                    let dir = Vec2::angled(j as f32 * std::f32::consts::TAU / 20.);
                    mesh.colored_vertex(center + dir * vec2(w * rx, h * ry), Color32::TRANSPARENT);
                }
                for j in 0..20 {
                    mesh.add_triangle(first, first + j + 1, first + (j + 1) % 20 + 1);
                }
            }
        }
        p.add(Shape::mesh(mesh));
    }
    if SNOW[k] {
        for i in 0..90 {
            let n = i as f32;
            let x = (n * 137.31 + 13. * (n + t * 0.62).sin()).rem_euclid(w);
            let y = (n * 87.19 + (12. + n % 20.) * t).rem_euclid(h);
            p.circle_filled(
                pos2(x, y),
                0.7 + n % 3. * 0.5,
                Color32::from_white_alpha(165),
            );
        }
        return;
    }
    if matches!(k, 9 | 14 | 23 | 25 | 31 | 38) {
        for i in 0..22 {
            let n = i as f32;
            let pos = pos2(
                (n * 137.67 + 32. * (n + t * 0.52).sin() + t * 6.).rem_euclid(w),
                (n * 93.23 + t * (15. + n % 13.)).rem_euclid(h),
            );
            let axis = Vec2::angled(t * 1.35 + n) * 4.5;
            let cross = axis.rot90() * (0.45 * (n + t).sin());
            p.add(Shape::convex_polygon(
                vec![pos + axis, pos + cross, pos - axis, pos - cross],
                Color32::from_rgba_unmultiplied(224, 126 + (i * 5) as u8, 31, 165),
                Stroke::NONE,
            ));
        }
    }
    if matches!(k, 29 | 33 | 39 | 47) {
        for i in 0..84 {
            let n = i as f32;
            let pt = pos2((n * 159.13) % w, h * (0.02 + (n * 0.1581) % 0.27));
            p.circle_filled(
                pt,
                0.6 + n % 4. * 0.2,
                Color32::from_white_alpha((84. + 76. * (n + t * 1.25).sin()) as u8),
            );
        }
    }
    if !matches!(k, 1 | 14 | 20 | 28 | 31 | 32 | 36 | 49) {
        for i in 0..62 {
            let n = i as f32;
            let x = (n * 177.48 + 4. * (t * 0.5 + n).sin()).rem_euclid(w);
            let y = h * (0.64 + (n * 0.1381) % 0.34) + 2. * (t + n).sin();
            let alpha = ((t * 1.25 + n * 16.).sin().max(0.) * 74.) as u8;
            if alpha > 0 {
                p.hline(
                    x..=x + 3. + n % 12.,
                    y,
                    Stroke::new(1., Color32::from_white_alpha(alpha)),
                );
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn elapsed_format() {
        assert_eq!(duration(Duration::from_secs(1499)), "24:59");
        assert_eq!(duration(Duration::from_secs(6012)), "100:12");
    }
}
