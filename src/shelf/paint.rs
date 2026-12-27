use super::*;
pub(super) fn label(dc: HDC, mut rect: RECT, s: &str, height: i32, ink: u32) {
    unsafe {
        let font = CreateFontW(
            -height,
            0,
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
            w!("Segoe UI"),
        );
        let old = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, ink);
        let txt: Vec<_> = s.encode_utf16().collect();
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
pub(super) struct Face<'a> {
    pub layout: Layout,
    pub hover: i32,
    pub more: bool,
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
            let fg = GetForegroundWindow() as isize;
            let accent = if dark { 0xe9ff85 } else { 0x451592 };
            let pixels = std::slice::from_raw_parts_mut(bits.cast::<u32>(), (w * h) as usize);
            // Premultiplied tint, thin rim and reflected light over the system backdrop.
            for y in 0..h {
                for x in 0..w {
                    let dx = (h / 2 - x.min(w - 1 - x)).max(0) as f32;
                    let dy = (h / 2 - y.min(h - 1 - y)) as f32;
                    let edge = h as f32 * 0.5 - dx.hypot(dy);
                    let distance = ((x - self.hover * u - u / 2) as f32).hypot(dy);
                    let hot = if self.hover < 0 {
                        0
                    } else {
                        ((1. - distance / (u as f32 * 0.79)).max(0.) * 88.) as i32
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
                        && self
                            .items
                            .get((x / u - 1) as usize)
                            .is_some_and(|item| item.key == "chatgpt")
                    {
                        let radius = ((x % u - u / 2) as f32).hypot(dy) / u as f32;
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
            let count = w / u - 4;
            if !self.expanded {
                let line = RECT {
                    left: w / 2 - u / 2,
                    right: w / 2 + u / 2,
                    top: 4,
                    bottom: 7,
                };
                FillRect(dc, &line, dot);
            }
            for i in 0..if self.expanded { count + 4 } else { 0 } {
                let x = i * u;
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
                    }
                } else if self.more && i == count {
                    text.push('…')
                } else if i <= count {
                    continue;
                } else if i == count + 1 {
                    text = format!("{:02}", self.config.workspace + 1)
                } else if i == count + 2 {
                    text.push('◉')
                } else {
                    text.push('×')
                }
                let side = if self.hover == i {
                    u * 4 / 5
                } else {
                    u * 2 / 3
                };
                if let Some(art) = icon {
                    GdiFlush();
                    art.draw(
                        pixels,
                        w,
                        x + (u - side) / 2,
                        (h - side) / 2 - if self.hover == i { u / 16 } else { 0 },
                        side,
                    );
                } else {
                    label(
                        dc,
                        cell,
                        &text,
                        if i == count + 1 { u / 3 } else { u * 2 / 5 },
                        ink,
                    );
                }
                if let Some(item) = self.items.get((i - 1) as usize)
                    && item.windows.len() > 1
                {
                    let d = (u / 3).max(14);
                    let rect = RECT {
                        left: x + u - d - 2,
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
                    let bg = CreateSolidBrush(0x83492a);
                    FillRgn(dc, region, bg);
                    DeleteObject(bg);
                    DeleteObject(region);
                    label(
                        dc,
                        rect,
                        &item.windows.len().to_string(),
                        (d * 2 / 3).max(10),
                        0xffffff,
                    );
                }
            }
            DeleteObject(dot);
            GdiFlush();
            // GDI text and opaque brush strokes clear the alpha byte.
            for pixel in pixels.iter_mut() {
                if *pixel >> 24 == 0 {
                    *pixel |= 0xff000000
                }
            }
            // Fade the rounded edge down to transparent pixels outside the capsule.
            for y in 0..h {
                for x in 0..h / 2 {
                    let distance =
                        (h as f32 / 2. - x as f32 - 0.5).hypot(h as f32 / 2. - y as f32 - 0.5);
                    let coverage = (h as f32 / 2. + 0.5 - distance).clamp(0., 1.);
                    if coverage < 1. {
                        for col in [x, w - 1 - x] {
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
