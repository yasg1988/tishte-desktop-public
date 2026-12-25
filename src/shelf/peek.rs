use super::*;
pub(super) struct Peek {
    pub hwnd: HWND,
    pub index: i32,
    pub rect: RECT,
    title: String,
    thumb: Option<native::Preview>,
}
impl Peek {
    pub fn new(hwnd: HWND) -> Self {
        Self {
            hwnd,
            index: -1,
            rect: RECT::default(),
            title: String::new(),
            thumb: None,
        }
    }
    pub fn hide(&mut self) {
        if self.index != -1 {
            unsafe {
                ShowWindow(self.hwnd, SW_HIDE);
            }
            self.thumb = None;
            self.index = -1;
        }
    }
    pub fn show(&mut self, l: Layout, i: i32, e: &Item, sw: i32) {
        let u = l.unit;
        let w = (u * 5).min(sw);
        let x = (l.x + i * u + u / 2 - w / 2).clamp(0, sw - w);
        let mut h = u * 3 + u / 3;
        self.title = e.entry.title.clone();
        self.thumb = e
            .window()
            .and_then(|src| native::Preview::register(self.hwnd as isize, src))
            .filter(|p| {
                p.show(
                    eframe::egui::Rect::from_min_max(
                        eframe::egui::pos2(10., (u * 2 / 3) as f32),
                        eframe::egui::pos2((w - 10) as f32, (h - 10) as f32),
                    ),
                    1.,
                )
            });
        if self.thumb.is_none() {
            h = u * 2 / 3
        }
        let y = l.y - h - 6;
        self.rect = RECT {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        };
        self.index = i;
        unsafe {
            SetWindowRgn(
                self.hwnd,
                CreateRoundRectRgn(0, 0, w + 1, h + 1, u / 2, u / 2),
                0,
            );
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                x,
                y,
                w,
                h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            InvalidateRect(self.hwnd, null_mut(), 0);
        }
    }
    pub fn paint(&self, u: i32) {
        unsafe {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(self.hwnd, &mut ps);
            let mut rect = RECT::default();
            GetClientRect(self.hwnd, &mut rect);
            let bg = CreateSolidBrush(0x352417);
            FillRect(dc, &rect, bg);
            DeleteObject(bg);
            rect.left += 12;
            rect.right -= 12;
            rect.bottom = u * 2 / 3;
            paint::label(dc, rect, &self.title, u / 4, 0xffffff);
            EndPaint(self.hwnd, &ps);
        }
    }
}
