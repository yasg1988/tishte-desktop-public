use super::*;
use std::{io, path::Path};
use updates::{State, Updater};
const KEYS: &[&str] = &[
    "language.txt",
    "pins.txt",
    "places.txt",
    "theme.txt",
    "theme-1.txt",
    "theme-2.txt",
    "theme-3.txt",
    "workspace.txt",
    "folders.json",
    "dock.json",
    "hide.txt",
    "motion.txt",
    "glass.txt",
    "density.txt",
    "mode.txt",
    "zoom.txt",
    "alt.txt",
    "updates.txt",
];
fn snapshot(dir: &Path) -> io::Result<serde_json::Value> {
    let mut v = serde_json::json!({});
    for &k in KEYS {
        match fs::read_to_string(dir.join(k)) {
            Ok(s) => v[k] = s.into(),
            Err(e) if e.kind() == io::ErrorKind::NotFound => v[k] = serde_json::Value::Null,
            Err(e) => return Err(e),
        }
    }
    Ok(v)
}
fn store(dir: &Path, name: &str, bytes: &[u8]) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let tmp = dir.join(format!("{name}.tmp"));
    fs::write(&tmp, bytes)?;
    fs::rename(tmp, dir.join(name))
}
fn backup(dir: &Path) -> io::Result<()> {
    store(dir, "backup.json", &serde_json::to_vec(&snapshot(dir)?)?)
}
fn apply(dir: &Path, v: &serde_json::Value) -> io::Result<()> {
    for &name in KEYS {
        let path = dir.join(name);
        if let Some(text) = v[name].as_str() {
            store(dir, name, text.as_bytes())?;
        } else if path.is_file() {
            fs::remove_file(path)?;
        }
    }
    Ok(())
}
fn restore_files(dir: &Path) -> io::Result<()> {
    let data: serde_json::Value = serde_json::from_slice(&fs::read(dir.join("backup.json"))?)?;
    for &name in KEYS {
        let val = data.get(name).ok_or(io::ErrorKind::InvalidData)?;
        if val.is_null() {
            continue;
        }
        let text = val.as_str().ok_or(io::ErrorKind::InvalidData)?;
        if name.ends_with(".json") && !serde_json::from_str::<serde_json::Value>(text)?.is_object()
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
    }
    let before = snapshot(dir)?;
    store(dir, "before-restore.json", &serde_json::to_vec(&before)?)?;
    if let Err(err) = apply(dir, &data) {
        apply(dir, &before)?;
        return Err(err);
    }
    Ok(())
}
pub(super) struct Settings {
    pub show: bool,
    mode: usize,
    density: usize,
    zoom: u32,
    alt: bool,
    autorun: bool,
    status: usize,
    confirm: bool,
    up: Updater,
}
fn index(name: &str, options: &[&str]) -> usize {
    let value = read(name);
    options.iter().position(|s| *s == value).unwrap_or(0)
}
const MODES: [&str; 3] = ["auto", "light", "dark"];
const DENSITY: [&str; 3] = ["standard", "compact", "large"];
impl Settings {
    pub fn new(ctx: &Context, demo: bool) -> Self {
        let mut up = Updater::default();
        up.auto = !demo && read("updates.txt") == "1";
        let zoom = if demo {
            100
        } else {
            read("zoom.txt")
                .parse::<u32>()
                .unwrap_or(100)
                .clamp(80, 125)
        };
        if !demo {
            ctx.set_zoom_factor(zoom as f32 / 100.);
        }
        Self {
            show: !cfg!(test) && std::env::args().any(|a| a == "--settings"),
            mode: if demo { 0 } else { index("mode.txt", &MODES) },
            density: index("density.txt", &DENSITY),
            zoom,
            alt: read("alt.txt") == "1",
            autorun: !demo && startup::enabled().unwrap_or(false),
            status: 0,
            confirm: false,
            up,
        }
    }
    // Preserve the saved preference when moving between displays. Only cap the
    // effective zoom if the Start panel or the lower controls would be clipped.
    fn fitted_zoom(preference: u32, available: Vec2) -> f32 {
        (preference as f32 / 100.)
            .min(available.x / 900.)
            .min(available.y / 650.)
            .max(0.25)
    }
    pub(super) fn fit_screen(&self, ctx: &Context, rect: Rect) {
        if !rect.is_positive() || ctx.input(|i| i.viewport().minimized.unwrap_or(false)) {
            return;
        }
        let current = ctx.zoom_factor();
        let effective = Self::fitted_zoom(self.zoom, rect.size() * current);
        if (effective - current).abs() > 0.002 {
            ctx.set_zoom_factor(effective);
        }
    }
    pub fn dark(&self, k: usize) -> bool {
        match self.mode {
            1 => false,
            2 => true,
            _ => matches!(PALETTE[k], 2 | 5 | 6 | 7),
        }
    }
    pub fn tint(&self, k: usize) -> [u8; 3] {
        match self.mode {
            1 => [236, 246, 255],
            2 => [10, 23, 47],
            _ => glass_tint(k),
        }
    }
}
const TITLE: [&str; 4] = ["Настройки", "Келыштарымаш", "Келӹштӓрӹмӓш", "Көйләүләр"];
impl Shell {
    pub(super) fn settings_button(
        &mut self,
        ui: &mut Ui,
        app: &Panel,
        p: &Painter,
        a: Rect,
        ink: Color32,
        ty: f32,
    ) {
        let r = box_at(a.width() - 400., ty + 3., 46., 44.);
        if self.settings.show || ui.rect_contains_pointer(r) {
            p.rect_filled(r.shrink(2.), 20, ink.gamma_multiply(0.14));
        }
        text(p, r.center(), "⚙", 24., ink);
        if self.settings.up.notify {
            p.circle_filled(r.right_top() + vec2(-5., 5.), 5., MINT);
        }
        if hit(ui, r, "preferences")
            .on_hover_text(format!("{}  ·  F2", TITLE[app.language]))
            .clicked()
        {
            self.settings.show = !self.settings.show;
        }
    }
    pub(super) fn preferences(&mut self, app: &mut Panel, ctx: &Context) {
        let demo = self.tour || app.demo;
        let s = &mut self.settings;
        if !demo {
            s.up.poll(ctx);
        }
        if !self.tour && ctx.input(|i| i.key_pressed(Key::F2)) {
            s.show = !s.show;
            self.zen = false;
        }
        if !s.show {
            return;
        }
        self.menu = false;
        self.gallery = None;
        s.up.notify = false;
        let l = app.language;
        let t = |w: [&'static str; 4]| w[l];
        let mut show = true;
        let mut reload = false;
        let mut install = None;
        let dark = s.dark(self.current);
        let title = format!("{}    ·    {}", TITLE[l], env!("CARGO_PKG_VERSION"));
        let window = Window::new(title.as_str())
            .id(Id::new("tishte-settings"))
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .default_width(466.)
            .default_height(510.)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .max_height((ctx.screen_rect().height() - 195.).max(270.))
            .vscroll(true)
            .frame(glass_frame(19, 21))
            .show(ctx, |ui| {
                *ui.visuals_mut() = glass_visuals(
                    dark,
                    if dark {
                        Color32::from_rgb(231, 242, 255)
                    } else {
                        Color32::from_rgb(17, 36, 50)
                    },
                );
                ui.spacing_mut().item_spacing = vec2(8., 9.);
                ui.spacing_mut().button_padding = vec2(10., 6.);
                glass_heading(ui, &title, &mut show);
                ui.horizontal_wrapped(|ui| {
                    for (i, lang) in LANGS.iter().enumerate() {
                        if ui.selectable_label(i == l, lang.name).clicked() {
                            app.language = i;
                            if !demo {
                                pref("language.txt", lang.code);
                            }
                        }
                    }
                });
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    ui.strong(t(["Тема", "Теме", "Тема", "Тема"]));
                    for (i, name) in [
                        t(["Авто", "Автоматла", "Автоматла", "Автоматик"]),
                        t(["Светлая", "Волгыдо", "Валгыды", "Якты"]),
                        t(["Тёмная", "Пычкемыш", "Пычкемӹш", "Караңгы"]),
                    ]
                    .iter()
                    .enumerate()
                    {
                        if ui.selectable_value(&mut s.mode, i, *name).clicked() && !demo {
                            pref("mode.txt", MODES[i]);
                        }
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.strong(LANGS[l].bar);
                    for (i, name) in [
                        t(["Обычная", "Тыглай", "Тыглай", "Гадәти"]),
                        t(["Компактная", "Изирак", "Изирӓк", "Җыйнак"]),
                        t(["Крупная", "Кугурак", "Кугурак", "Эре"]),
                    ]
                    .iter()
                    .enumerate()
                    {
                        if ui.selectable_value(&mut s.density, i, *name).clicked() && !demo {
                            pref("density.txt", DENSITY[i]);
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(t(["Масштаб", "Масштаб", "Масштаб", "Масштаб"]));
                    if ui
                        .add(Slider::new(&mut s.zoom, 80..=125).step_by(5.).suffix("%"))
                        .changed()
                    {
                        ctx.set_zoom_factor(s.zoom as f32 / 100.);
                        if !demo {
                            pref("zoom.txt", &s.zoom.to_string());
                        }
                    }
                });
                if ui
                    .checkbox(
                        &mut self.clear,
                        t([
                            "Прозрачное стекло",
                            "Вашталтше стекло",
                            "Вашталтшы стекло",
                            "Үтә күренмәле пыяла",
                        ]),
                    )
                    .changed()
                    && !demo
                {
                    pref("glass.txt", if self.clear { "clear" } else { "dense" });
                }
                if ui
                    .checkbox(
                        &mut self.animate,
                        t([
                            "Анимация фона",
                            "Фон анимаций",
                            "Фон анимаци",
                            "Фон анимациясе",
                        ]),
                    )
                    .changed()
                    && !demo
                {
                    pref("motion.txt", if self.animate { "1" } else { "0" });
                }
                if ui
                    .checkbox(
                        &mut self.autohide,
                        t([
                            "Скрывать панель автоматически",
                            "Панельым автоматла шылташ",
                            "Панельӹм автоматла шылташ",
                            "Панельне автоматик яшерү",
                        ]),
                    )
                    .changed()
                    && !demo
                {
                    pref("hide.txt", if self.autohide { "1" } else { "0" });
                }
                ui.add_enabled_ui(!demo, |ui| {
                    if ui
                        .checkbox(
                            &mut s.autorun,
                            t([
                                "Запускать при входе в Windows",
                                "Windows дене колташ",
                                "Windows доно колташ",
                                "Windows белән эшләтү",
                            ]),
                        )
                        .changed()
                        && (if s.autorun {
                            startup::install()
                        } else {
                            startup::uninstall()
                        })
                        .is_err()
                    {
                        s.autorun = !s.autorun;
                        s.status = 2;
                    }
                    if ui
                        .checkbox(&mut s.alt, format!("{}  ·  Alt + Space", LANGS[l].search))
                        .changed()
                    {
                        pref("alt.txt", if s.alt { "1" } else { "0" });
                        s.status = 3;
                    }
                    if s.alt && s.status != 3 && !app.extra.hotkey.as_ref().is_some_and(|k| k.alt) {
                        ui.label(t([
                            "Alt + Space занято",
                            "Alt + Space эрыкан огыл",
                            "Alt + Space эрӹкӓн агыл",
                            "Alt + Space буш түгел",
                        ]));
                    }
                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .button(t([
                                "Сохранить копию",
                                "Копийым аралаш",
                                "Копи аралаш",
                                "Күчермәне саклау",
                            ]))
                            .clicked()
                        {
                            s.status = if preference()
                                .and_then(|p| backup(p.parent()?).ok())
                                .is_some()
                            {
                                1
                            } else {
                                2
                            };
                            s.confirm = false;
                        }
                        if ui
                            .button(t(["Восстановить", "Угыч ышташ", "Угыч ышташ", "Торгызу"]))
                            .clicked()
                        {
                            s.confirm = !s.confirm;
                        }
                        if ui
                            .button(t([
                                "Папка настроек",
                                "Келыштарымаш папке",
                                "Келӹштӓрӹмӓш папка",
                                "Көйләүләр папкасы",
                            ]))
                            .clicked()
                            && let Some(p) =
                                preference().and_then(|p| p.parent().map(PathBuf::from))
                        {
                            let _ = fs::create_dir_all(&p);
                            desktop::open(&Target::Shortcut(p));
                        }
                    });
                    if s.confirm
                        && ui
                            .button(t([
                                "Заменить настройки из копии",
                                "Копий гыч алмашташ",
                                "Копи гӹц алмашташ",
                                "Күчермәдән алыштыру",
                            ]))
                            .clicked()
                    {
                        s.confirm = false;
                        reload = preference()
                            .and_then(|p| restore_files(p.parent()?).ok())
                            .is_some();
                        if !reload {
                            s.status = 2;
                        }
                    }
                    match s.status {
                        1 => {
                            ui.label(t([
                                "✓ Копия сохранена",
                                "✓ Копий аралалтеш",
                                "✓ Копи аралалтеш",
                                "✓ Күчермә сакланды",
                            ]));
                        }
                        2 => {
                            ui.label(LANGS[l].error);
                        }
                        3 => {
                            ui.label(t([
                                "После перезапуска Тиште",
                                "Тиштем угыч колташ",
                                "Тиштем угыч колташ",
                                "Тиштене яңадан эшләтегез",
                            ]));
                        }
                        _ => {}
                    }
                    ui.separator();
                    if ui
                        .checkbox(
                            &mut s.up.auto,
                            t([
                                "Проверять обновления на GitHub",
                                "GitHub гыч у версийым тергаш",
                                "GitHub гӹц у версим тергӓш",
                                "GitHub аша яңартуларны тикшерү",
                            ]),
                        )
                        .changed()
                    {
                        pref("updates.txt", if s.up.auto { "1" } else { "0" });
                    }
                    ui.horizontal_wrapped(|ui| {
                        if !matches!(s.up.state, State::Downloading | State::Checking)
                            && ui
                                .button(t(["Проверить сейчас", "Тергаш", "Тергӓш", "Тикшерү"]))
                                .clicked()
                        {
                            s.up.start(None, ctx);
                        }
                        match &s.up.state {
                            State::Idle => {}
                            State::Current => {
                                ui.label(t([
                                    "Новых выпусков нет",
                                    "У версий уке",
                                    "У верси уке",
                                    "Яңа чыгарылыш юк",
                                ]));
                            }
                            State::Error => {
                                ui.label(LANGS[l].error);
                            }
                            State::Checking | State::Downloading => {
                                ui.spinner();
                                ui.label(if matches!(s.up.state, State::Checking) {
                                    t([
                                        "Проверка обновлений",
                                        "У версийым тергымаш",
                                        "У версим тергӹмӓш",
                                        "Яңартулар тикшерелә",
                                    ])
                                } else {
                                    t(["Загрузка", "Тултарымаш", "Тылтарымаш", "Йөкләү"])
                                });
                            }
                            State::Available(r) => {
                                if ui
                                    .button(format!(
                                        "↓  {}  ·  {}",
                                        t(["Скачать", "Тултараш", "Тылтараш", "Йөкләргә"]),
                                        r.tag
                                    ))
                                    .clicked()
                                {
                                    s.up.start(Some(r.clone()), ctx);
                                }
                            }
                            State::Ready(p) => {
                                if ui
                                    .button(t([
                                        "Закрыть Тиште и открыть установщик",
                                        "Тиштем петырен шындыше программым почаш",
                                        "Тиштем питӹрен шындышы программым пачаш",
                                        "Тиштене ябып урнаштыруны башлау",
                                    ]))
                                    .clicked()
                                {
                                    install = Some(p.clone());
                                }
                            }
                        }
                    });
                });
            });
        s.show = show;
        if let Some(p) = install {
            if desktop::open(&Target::Shortcut(p)) {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            } else {
                s.status = 2;
            }
        }
        if let Some(win) = window {
            self.window_glass(ctx, win.response.rect, 21);
        }
        if reload {
            app.language = lang::index(&read("language.txt"));
            app.extra.pins = read("pins.txt").lines().map(PathBuf::from).collect();
            self.folders = folders::Folders::new(false);
            self.choice = restore(&read(&theme_file(self.workspace)), AUTO);
            self.clear = read("glass.txt") != "dense";
            self.animate = read("motion.txt") != "0";
            self.autohide = read("hide.txt") == "1";
            self.settings = Settings::new(ctx, false);
            self.settings.show = true;
            self.settings.status = 3;
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn changing_language_updates_settings_and_transient_messages() {
        let ctx = Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = Panel::new(&cc);
        let mut shell = app.shell.take().unwrap();
        shell.settings.show = true;
        shell.settings.alt = true;
        shell.settings.up.state = State::Checking;
        app.extra.hotkey = None;
        for (language, expected) in [
            [
                "Авто",
                "Обычная",
                "Alt + Space занято",
                "Проверка обновлений",
            ],
            [
                "Автоматла",
                "Тыглай",
                "Alt + Space эрыкан огыл",
                "У версийым тергымаш",
            ],
            [
                "Автоматла",
                "Тыглай",
                "Alt + Space эрӹкӓн агыл",
                "У версим тергӹмӓш",
            ],
            [
                "Автоматик",
                "Гадәти",
                "Alt + Space буш түгел",
                "Яңартулар тикшерелә",
            ],
        ]
        .into_iter()
        .enumerate()
        {
            app.language = language;
            let mut render = || {
                ctx.run(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920., 1440.))),
                        ..Default::default()
                    },
                    |ctx| shell.preferences(&mut app, ctx),
                )
            };
            render();
            let frame = render();
            for text in expected {
                assert!(
                    frame
                        .shapes
                        .iter()
                        .any(|s| matches!(&s.shape, Shape::Text(t) if t.galley.text() == text)),
                    "missing settings label {text}"
                );
            }
        }
    }

    #[test]
    fn zoom_keeps_start_and_controls_on_screen() {
        for (w, h) in [
            (1024., 768.),
            (1280., 720.),
            (1366., 768.),
            (1920., 1080.),
            (2560., 1440.),
            (3840., 2160.),
        ] {
            for dpi in [1., 1.25, 1.5, 1.75, 2.] {
                for pref in [80, 100, 110, 125] {
                    let area = vec2(w, h) / dpi;
                    let z = Settings::fitted_zoom(pref, area);
                    assert!(z <= pref as f32 / 100.);
                    assert!(area.x / z >= 899.9 && area.y / z >= 649.9);
                    assert!((Settings::fitted_zoom(pref, (area / z) * z) - z).abs() < 0.001);
                }
            }
        }
    }
    #[test]
    fn backup_restore() {
        let d = std::env::temp_dir().join(format!("tishte-{}-prefs", std::process::id()));
        fs::create_dir(&d).unwrap();
        fs::write(d.join("folders.json"), "{}").unwrap();
        backup(&d).unwrap();
        fs::write(d.join("folders.json"), "{\"changed\":1}").unwrap();
        fs::write(d.join("pins.txt"), "test").unwrap();
        restore_files(&d).unwrap();
        assert!(!d.join("pins.txt").exists());
        assert_eq!(fs::read_to_string(d.join("folders.json")).unwrap(), "{}");
        fs::write(d.join("backup.json"), "{}").unwrap();
        assert!(restore_files(&d).is_err());
        fs::remove_dir_all(d).unwrap();
    }
}
