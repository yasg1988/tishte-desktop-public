use super::*;
pub(super) fn load_fonts() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let data = include_bytes!("../../assets/TishteSans-Bold-v1100.ttf");
        let mut count = 0;
        unsafe {
            AddFontMemResourceEx(
                data.as_ptr().cast(),
                data.len() as u32,
                std::ptr::null(),
                &raw mut count,
            );
        }
    });
}
pub(super) fn label(dc: HDC, mut rect: RECT, s: &str, height: i32, ink: u32) {
    unsafe {
        let create = |font_width| {
            CreateFontW(
                -height,
                font_width,
                0,
                0,
                600,
                0,
                0,
                0,
                1,
                0,
                0,
                4,
                0,
                w!("Tishte Sans"),
            )
        };
        let mut font = create(0);
        let old = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, ink);
        let txt: Vec<_> = s.encode_utf16().collect();
        // Fit actual glyph advances rather than truncating a three-letter locale.
        let mut size = SIZE::default();
        let available = rect.right - rect.left;
        if GetTextExtentPoint32W(dc, txt.as_ptr(), txt.len() as _, &mut size) != 0
            && size.cx > available
            && available > 0
        {
            let mut metrics = TEXTMETRICW::default();
            if GetTextMetricsW(dc, &mut metrics) != 0 {
                let narrow = create((metrics.tmAveCharWidth * available / size.cx).max(1));
                if !narrow.is_null() {
                    SelectObject(dc, narrow);
                    DeleteObject(font);
                    font = narrow;
                }
            }
        }
        DrawTextW(
            dc,
            txt.as_ptr(),
            txt.len() as _,
            &mut rect,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
        );
        SelectObject(dc, old);
        DeleteObject(font);
    }
}

// Draw directly into the premultiplied DIB. Coordinates use a 24×24 grid,
// with fractional stroke coverage so small glyphs stay crisp at all DPIs.
struct Glyph<'a> {
    pixels: &'a mut [u32],
    stride: usize,
    center: (f32, f32),
    scale: f32,
    ink: [u8; 4],
}
impl Glyph<'_> {
    fn stroke(&mut self, a: (f32, f32), b: (f32, f32), radius: f32, width: f32) {
        let map = |(x, y): (f32, f32)| {
            (
                self.center.0 + (x - 12.) * self.scale,
                self.center.1 + (y - 12.) * self.scale,
            )
        };
        let (x, y) = map(a);
        let (x1, y1) = map(b);
        let (dx, dy) = (x1 - x, y1 - y);
        let len = (dx * dx + dy * dy).max(0.0001);
        let r = radius * self.scale;
        let half = (width * self.scale).max(1.05) * 0.5;
        let pad = r + half + 1.;
        let rows = self.pixels.len() / self.stride;
        for j in (y.min(y1) - pad) as usize..((y.max(y1) + pad) as usize).min(rows) {
            for i in (x.min(x1) - pad) as usize..((x.max(x1) + pad) as usize).min(self.stride) {
                let px = i as f32 + 0.5 - x;
                let py = j as f32 + 0.5 - y;
                let t = ((px * dx + py * dy) / len).clamp(0., 1.);
                let d = ((px - t * dx).hypot(py - t * dy) - r).abs();
                let coverage = (half + 0.5 - d).clamp(0., 1.);
                if coverage == 0. {
                    continue;
                }
                let pixel = &mut self.pixels[j * self.stride + i];
                let mut channels = pixel.to_le_bytes();
                for (c, ink) in channels.iter_mut().zip(self.ink) {
                    *c = (*c as f32 * (1. - coverage) + ink as f32 * coverage).round() as u8;
                }
                *pixel = u32::from_le_bytes(channels);
            }
        }
    }
    fn path(&mut self, points: &[(f32, f32)]) {
        for p in points.windows(2) {
            self.stroke(p[0], p[1], 0., 2.);
        }
    }
    fn circle(&mut self, x: f32, y: f32, r: f32) {
        self.stroke((x, y), (x, y), r, 2.);
    }
    fn draw(&mut self, index: i32) {
        match index {
            0 => {
                self.path(&[(3., 14.), (3., 5.), (16., 5.)]);
                self.path(&[(7., 9.), (21., 9.), (21., 19.), (7., 19.), (7., 9.)]);
            }
            1 => {
                for x in [3., 21.] {
                    for y in [3., 21.] {
                        self.path(&[(x, (y + 12.) * 0.5), (x, y), ((x + 12.) * 0.5, y)]);
                    }
                }
                self.circle(12., 12., 3.);
            }
            2 => {
                self.circle(12., 12., 3.);
                self.circle(12., 12., 7.4);
                for i in 0..8 {
                    let (s, c) = (std::f32::consts::FRAC_PI_4 * i as f32).sin_cos();
                    self.stroke(
                        (12. + 7.6 * c, 12. + 7.6 * s),
                        (12. + 9.6 * c, 12. + 9.6 * s),
                        0.,
                        3.3,
                    );
                }
            }
            3 => {
                for (x, y) in [(8., 7.), (16., 17.)] {
                    self.path(&[(3., y), (x - 2.7, y)]);
                    self.circle(x, y, 2.7);
                    self.path(&[(x + 2.7, y), (21., y)]);
                }
            }
            4 => {
                self.circle(12., 12., 9.5);
                self.path(&[(3., 12.), (21., 12.)]);
                for x in [8., 16.] {
                    self.path(&[(12., 3.), (x, 8.), (x, 16.), (12., 21.)]);
                }
            }
            5 => {
                self.path(&[(1., 5.), (23., 5.), (23., 19.), (1., 19.), (1., 5.)]);
                for x in [6., 12., 18.] {
                    self.stroke((x, 10.), (x, 10.), 0., 2.6);
                }
                self.path(&[(8., 15.), (16., 15.)]);
            }
            7 => {
                self.path(&[
                    (4., 17.),
                    (6., 13.),
                    (6., 9.),
                    (7., 6.),
                    (10., 4.),
                    (14., 4.),
                    (17., 6.),
                    (18., 9.),
                    (18., 13.),
                    (20., 17.),
                    (4., 17.),
                ]);
                self.path(&[(10., 20.), (12., 21.), (14., 20.)]);
                self.path(&[(12., 2.), (12., 4.)]);
            }
            8 => self.path(&[(5., 10.), (12., 17.), (19., 10.)]),
            9 => {
                self.path(&[(6., 6.), (18., 18.)]);
                self.path(&[(18., 6.), (6., 18.)]);
            }
            _ => {}
        }
    }
}

// Some applications expose progress and unread counts directly in their
// window titles. Never infer transfers from an arbitrary percentage in a page.
fn progress(title: &str) -> Option<i32> {
    let (prefix, tail) = title.trim().split_once('%')?;
    let s = tail.trim_start().to_lowercase();
    if ![
        "download",
        "complete",
        "загруж",
        "скачан",
        "выполн",
        "заверш",
        "копиров",
    ]
    .iter()
    .any(|word| s.starts_with(word))
    {
        return None;
    }
    let n = prefix.trim().parse::<i32>().ok()?;
    (0..=100).contains(&n).then_some(n)
}
fn unread(key: &str, title: &str) -> Option<u32> {
    if !matches!(
        key,
        "telegram" | "discord" | "whatsapp" | "slack" | "teams" | "ms-teams"
    ) {
        return None;
    }
    let (count, _) = title.strip_prefix('(')?.split_once(')')?;
    count.parse().ok().filter(|n: &u32| *n > 0)
}
pub(super) struct Face<'a> {
    pub keyboard: u16,
    pub layout: Layout,
    pub hover: i32,
    pub more: bool,
    pub phase: i32,
    pub items: &'a [Item],
    pub logo: &'a items::Art,
    pub config: &'a Config,
    pub expanded: bool,
}
impl Face<'_> {
    pub fn paint(&self, bar: HWND) -> bool {
        unsafe {
            let Layout {
                unit: u,
                width: w,
                height: h,
                ..
            } = self.layout;
            let dc = CreateCompatibleDC(null_mut());
            let mut info = BITMAPINFO::default();
            let header = &mut info.bmiHeader;
            header.biSize = size_of::<BITMAPINFOHEADER>() as _;
            header.biWidth = w;
            header.biHeight = -h;
            header.biPlanes = 1;
            header.biBitCount = 32;
            let mut bits = null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bitmap.is_null() || bits.is_null() || dc.is_null() {
                DeleteObject(bitmap);
                DeleteDC(dc);
                return false;
            }
            let old = SelectObject(dc, bitmap);
            let [r, g, b] = crate::shell::glass_tint(self.config.theme);
            let dark = r < 128;
            let ink = if dark { 0xffffff } else { 0x402510 };
            let stride = self.layout.stride;
            let apps = self.layout.apps_width;
            let count = apps / stride - 1;
            let tray = self.layout.tray_start;
            let tray_width = w - tray;
            let hover_x = if self.expanded && self.hover > count {
                let (l, r) = super::tray_bounds(self.hover - count - 1, tray_width);
                tray + (l + r) / 2
            } else {
                self.hover * stride + stride / 2
            };
            let fg = GetForegroundWindow() as isize;
            let accent = if dark { 0xe9ff85 } else { 0x451592 };
            let pixels = std::slice::from_raw_parts_mut(bits.cast::<u32>(), (w * h) as usize);
            // Premultiplied tint, thin rim and reflected light over the system backdrop.
            for y in 0..h {
                for x in 0..w {
                    let boundary = if x < apps {
                        x.min(apps - 1 - x)
                    } else if x >= tray {
                        (x - tray).min(w - 1 - x)
                    } else {
                        continue;
                    };
                    let dx = (h / 2 - boundary).max(0) as f32;
                    let dy = (h / 2 - y.min(h - 1 - y)) as f32;
                    let edge = h as f32 * 0.5 - dx.hypot(dy);
                    let distance = ((x - hover_x) as f32).hypot(dy);
                    let hot = if self.hover < 0 {
                        0
                    } else {
                        ((1. - distance
                            / (u as f32 * if self.hover > count { 0.49 } else { 0.79 }))
                        .max(0.)
                            * 88.) as i32
                    };
                    let gleam = if edge < 1.6 {
                        if y < h / 2 { 180 } else { 110 }
                    } else if edge < 4. {
                        46
                    } else {
                        0
                    };
                    // Keep the monochrome app mark readable on night themes.
                    let halo = if dark
                        && self.expanded
                        && x < apps
                        && self
                            .items
                            .get((x / stride - 1) as usize)
                            .is_some_and(|item| item.key == "chatgpt")
                    {
                        let radius = ((x % stride - stride / 2) as f32).hypot(dy) / u as f32;
                        ((0.51 - radius) * 1100.).clamp(0., 165.) as i32
                    } else {
                        0
                    };
                    let light = (gleam + (h - y) * 32 / h + hot + halo).min(235);
                    let alpha = ((if self.config.clear {
                        if dark { 143 } else { 155 }
                    } else {
                        216
                    }) + light / 2)
                        .min(255);
                    let mix = |c: u8| {
                        ((c as i32 * (255 - light) + 255 * light) / 255 * alpha / 255) as u32
                    };
                    pixels[(y * w + x) as usize] =
                        (alpha as u32) << 24 | mix(r) << 16 | mix(g) << 8 | mix(b);
                }
            }
            let dot = CreateSolidBrush(accent);
            if !self.expanded {
                let line = RECT {
                    left: w / 2 - u / 2,
                    right: w / 2 + u / 2,
                    top: 4,
                    bottom: 7,
                };
                FillRect(dc, &line, dot);
            }
            for i in 0..if self.expanded { count + 1 } else { 0 } {
                let x = i * stride + (stride - u) / 2;
                let cell = RECT {
                    left: x,
                    top: 0,
                    right: x + u,
                    bottom: h,
                };
                let mut icon = None;
                let mut text = String::new();
                if i == 0 {
                    icon = Some(self.logo);
                    text.push('✦')
                } else if let Some(item) = self.items.get((i - 1) as usize) {
                    if let Some(ic) = &item.icon {
                        icon = Some(ic)
                    }
                    text.push(item.entry.title.chars().next().unwrap_or('•'));
                    if self.hover == i && matches!(item.entry.target, Target::Shortcut(_)) {
                        let mut pin = cell;
                        pin.right = x + u / 3;
                        pin.bottom = u / 3;
                        label(dc, pin, "★", (u / 4).max(10), accent);
                    }
                    if !item.windows.is_empty() {
                        let half = if item.windows.iter().any(|e| e.target == Target::Window(fg)) {
                            u / 6
                        } else {
                            u / 22
                        };
                        let center = x + u / 2;
                        let mark = RECT {
                            left: center - half,
                            right: center + half,
                            top: h - u / 8,
                            bottom: h - u / 8 + (u / 16).max(2),
                        };
                        FillRect(dc, &mark, dot);
                        if let Some(n) = item.windows.iter().find_map(|e| progress(&e.title)) {
                            let mut track = mark;
                            track.left = x + u / 8;
                            track.right = track.left + (u * 3 / 4) * n / 100;
                            let fill = CreateSolidBrush(0x68bc32);
                            FillRect(dc, &track, fill);
                            DeleteObject(fill);
                        }
                    }
                } else if self.more && i == count {
                    text.push('…')
                } else {
                    continue;
                }
                let progress = if self.hover == i { self.phase } else { 0 };
                let side = u * (30 + progress * 2) / 45;
                if let Some(art) = icon {
                    GdiFlush();
                    art.draw(
                        pixels,
                        w,
                        x + (u - side) / 2,
                        (h - side) / 2 - progress * u / 48,
                        side,
                    );
                } else {
                    label(dc, cell, &text, u * 2 / 5, ink);
                }
                if let Some(item) = self.items.get((i - 1) as usize) {
                    let unread = item
                        .windows
                        .iter()
                        .filter_map(|w| unread(&item.key, &w.title))
                        .max();
                    if item.windows.len() <= 1 && unread.is_none() {
                        continue;
                    }
                    let badge = match unread {
                        Some(n) if n > 99 => "99+".to_owned(),
                        Some(n) => n.to_string(),
                        None => item.windows.len().to_string(),
                    };
                    let d = (u / 3).max(14);
                    let rect = RECT {
                        left: x + u
                            - if badge.len() > 2 {
                                (d * 3 / 2).min(u - 4)
                            } else {
                                d
                            }
                            - 2,
                        top: 3,
                        right: x + u - 2,
                        bottom: 3 + d,
                    };
                    let region = CreateRoundRectRgn(
                        rect.left,
                        rect.top,
                        rect.right + 1,
                        rect.bottom + 1,
                        d,
                        d,
                    );
                    let bg = CreateSolidBrush(if unread.is_some() { 0x3724ce } else { 0x83492a });
                    FillRgn(dc, region, bg);
                    DeleteObject(bg);
                    DeleteObject(region);
                    label(dc, rect, &badge, (d * 2 / 3).max(10), 0xffffff);
                }
            }
            DeleteObject(dot);
            GdiFlush();
            if self.expanded {
                let [red, green, blue, _] = ink.to_le_bytes();
                for index in 0..10 {
                    let (l, r) = super::tray_bounds(index, tray_width);
                    let cell = RECT {
                        left: tray + l,
                        top: 0,
                        right: tray + r,
                        bottom: h,
                    };
                    let width = r - l;
                    let stacked = matches!(index, 4 | 5);
                    if index != 6 {
                        let side = if stacked {
                            (width * 3 / 5).max(12).min(width - 2)
                        } else {
                            (width * 2 / 3).max(14).min(width - 2)
                        };
                        Glyph {
                            pixels,
                            stride: w as usize,
                            center: (
                                (cell.left + cell.right) as f32 * 0.5,
                                h as f32 * if stacked { 0.32 } else { 0.5 },
                            ),
                            scale: side.max(1) as f32 / 24.,
                            ink: [blue, green, red, 255],
                        }
                        .draw(index);
                    }
                }
                // Batch GDI labels after direct pixel writes.
                for index in [4, 5, 6] {
                    let (l, r) = super::tray_bounds(index, tray_width);
                    let text = match index {
                        4 => ["RU", "MHR", "MRJ", "TT"]
                            .get(self.config.language)
                            .unwrap_or(&"RU")
                            .to_string(),
                        5 => crate::lang::keyboard_code(self.keyboard),
                        _ => desktop::clock(),
                    };
                    let clock = index == 6;
                    let cell = RECT {
                        left: tray + l,
                        top: if clock { 0 } else { h * 2 / 5 },
                        right: tray + r,
                        bottom: h,
                    };
                    let height = if clock {
                        (u * 30 / 100).max(11)
                    } else {
                        (u * 23 / 100).max(10)
                    };
                    label(dc, cell, &text, height, ink);
                }
                GdiFlush();
            }
            // GDI text and opaque brush strokes clear the alpha byte.
            for pixel in pixels.iter_mut() {
                if *pixel >> 24 == 0 {
                    *pixel |= 0xff000000
                }
            }
            // Fade the rounded edge down to transparent pixels outside the capsule.
            for y in 0..h {
                pixels[(y * w + apps) as usize..(y * w + tray) as usize].fill(0);
                for x in 0..h / 2 {
                    let distance =
                        (h as f32 / 2. - x as f32 - 0.5).hypot(h as f32 / 2. - y as f32 - 0.5);
                    let coverage = (h as f32 / 2. + 0.5 - distance).clamp(0., 1.);
                    if coverage < 1. {
                        let cols = [x, apps - 1 - x, tray + x, w - 1 - x];
                        for &col in &cols[..if self.expanded { 4 } else { 2 }] {
                            let px = &mut pixels[(y * w + col) as usize];
                            *px = u32::from_le_bytes(
                                px.to_le_bytes().map(|c| (c as f32 * coverage) as u8),
                            );
                        }
                    }
                }
            }
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let ok = UpdateLayeredWindow(
                bar,
                null_mut(),
                &POINT {
                    x: self.layout.x,
                    y: self.layout.y,
                },
                &SIZE { cx: w, cy: h },
                dc,
                &POINT::default(),
                0,
                &blend,
                ULW_ALPHA,
            ) != 0;
            SelectObject(dc, old);
            DeleteObject(bitmap);
            DeleteDC(dc);
            ok
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compact_glyphs_are_visible_and_stay_inside_the_cell() {
        for index in [0, 1, 2, 3, 4, 5, 7, 8, 9] {
            let mut pixels = [0u32; 18 * 18];
            Glyph {
                pixels: &mut pixels,
                stride: 18,
                center: (9., 9.),
                scale: 14. / 24.,
                ink: [255; 4],
            }
            .draw(index);
            assert!(pixels.iter().any(|p| *p >> 24 > 160));
            for (i, p) in pixels.iter().enumerate() {
                if matches!(i % 18, 0 | 17) || matches!(i / 18, 0 | 17) {
                    assert_eq!(*p, 0);
                }
            }
        }
    }
    #[test]
    fn title_signals_are_conservative() {
        assert_eq!(progress("45% complete"), Some(45));
        assert_eq!(progress("57% выполнено"), Some(57));
        assert_eq!(progress("101% complete"), None);
        assert_eq!(progress("100% скидка"), None);
        assert_eq!(unread("chrome", "(10) test"), None);
        assert_eq!(unread("telegram", "(10) Telegram"), Some(10));
        assert_eq!(unread("telegram", "(0) Telegram"), None);
    }
}
