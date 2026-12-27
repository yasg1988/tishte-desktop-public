use super::*;

#[derive(Default, Clone, Copy)]
struct Grid {
    cols: i32,
    rows: i32,
    w: i32,
    h: i32,
    footer: i32,
}
impl Grid {
    fn new(unit: i32, sw: i32, available: i32, count: usize) -> Self {
        let cols = (sw / (unit * 4)).clamp(1, 4).min(count as i32);
        let rows = if count > cols as usize && available >= unit * 5 {
            2
        } else {
            1
        };
        let footer = if count > (rows * cols) as usize {
            unit * 2 / 3
        } else {
            0
        };
        Self {
            cols,
            rows,
            w: (unit * 5).min(sw / cols),
            h: (unit * 3 + unit / 3).min((available - footer).max(rows) / rows),
            footer,
        }
    }
    fn width(self) -> i32 {
        self.cols * self.w
    }
    fn height(self) -> i32 {
        self.rows * self.h + self.footer
    }
    fn capacity(self) -> usize {
        (self.cols * self.rows) as usize
    }
    fn cell(self, n: usize) -> RECT {
        let left = n as i32 % self.cols * self.w;
        let top = n as i32 / self.cols * self.h;
        RECT {
            left,
            top,
            right: left + self.w,
            bottom: top + self.h,
        }
    }
    fn position(self, l: Layout, index: i32) -> RECT {
        let left = (l.x + l.center(index) - self.width() / 2)
            .clamp(l.screen.left, l.screen.left + l.screen.width - self.width());
        let bottom = l.y - 6;
        RECT {
            left,
            top: bottom - self.height(),
            right: left + self.width(),
            bottom,
        }
    }
    fn hit(self, x: i32, y: i32) -> Option<usize> {
        if x < 0 || y < 0 || x >= self.width() || y >= self.rows * self.h {
            return None;
        }
        Some((x / self.w + y / self.h * self.cols) as usize)
    }
}

// Keep the taskbar identifier for grouping and launching. Only the visible string
// should come from the Windows shell (a package ID can end in a generic "App").
fn pin_label(entry: &Entry, language: usize) -> Option<String> {
    use windows::{
        Win32::{
            System::Com::CoTaskMemFree,
            UI::Shell::{IShellItem, SHCreateItemFromParsingName, SIGDN_NORMALDISPLAY},
        },
        core::PCWSTR,
    };
    let Target::Shortcut(path) = &entry.target else {
        return None;
    };
    let title = if desktop::store_id(path).is_some() {
        let wide: Vec<u16> = path.to_str()?.encode_utf16().chain([0]).collect();
        unsafe {
            let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None).ok()?;
            let raw = item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?;
            let name = raw.to_string();
            CoTaskMemFree(Some(raw.0.cast()));
            name.ok()?
        }
    } else if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
    {
        native::display_name(path)?
    } else {
        return None;
    };
    if title.trim().is_empty() {
        return None;
    }
    Some(crate::lang::tooltip(
        &Entry {
            title,
            target: entry.target.clone(),
        },
        language,
    ))
}

pub(super) struct Peek {
    pub hwnd: HWND,
    pub index: i32,
    pub rect: RECT,
    grid: Grid,
    cards: Vec<Entry>,
    thumbs: Vec<Option<native::Preview>>,
    page: usize,
    active: Option<usize>,
    language: usize,
    pin_label: Option<String>,
    pressed: Option<(usize, isize, u32)>,
}
impl Peek {
    pub fn new(hwnd: HWND) -> Self {
        Self {
            hwnd,
            index: -1,
            rect: RECT::default(),
            grid: Grid::default(),
            cards: vec![],
            thumbs: vec![],
            page: 0,
            active: None,
            language: 0,
            pin_label: None,
            pressed: None,
        }
    }
    pub fn hide(&mut self) {
        if self.index != -1 {
            unsafe {
                ShowWindow(self.hwnd, SW_HIDE);
            }
            self.thumbs.clear();
            self.cards.clear();
            self.index = -1;
            self.active = None;
            self.pressed = None;
        }
    }
    pub fn sync(&mut self, item: &Item) {
        if self.index < 0 {
            return;
        }
        let latest = item.targets();
        if self.cards.len() != latest.len()
            || self
                .cards
                .iter()
                .zip(latest)
                .any(|(a, b)| a.target != b.target)
        {
            self.hide();
        } else if self.cards != latest {
            self.cards.clone_from_slice(latest);
            unsafe {
                InvalidateRect(self.hwnd, null_mut(), 0);
            }
        }
    }
    pub fn show(&mut self, l: Layout, i: i32, e: &Item, sw: i32, language: usize) {
        self.index = i;
        self.language = language;
        self.cards = e.targets().to_vec();
        self.pin_label = self
            .cards
            .first()
            .and_then(|entry| pin_label(entry, language));
        self.page = 0;
        self.position(l, sw);
    }
    fn position(&mut self, l: Layout, sw: i32) {
        let u = l.unit.max(48);
        let mut grid = Grid::new(u, sw, l.y - l.screen.top - 12, self.cards.len());
        self.active = None;
        self.thumbs.clear();
        let count = grid.capacity();
        for (n, e) in self
            .cards
            .iter()
            .skip(self.page * count)
            .take(count)
            .enumerate()
        {
            let cell = grid.cell(n);
            let thumb = match e.target {
                Target::Window(src) => {
                    native::Preview::register(self.hwnd as isize, src).filter(|p| {
                        let area = eframe::egui::Rect::from_min_max(
                            eframe::egui::pos2(
                                (cell.left + 10) as f32,
                                (cell.top + u * 2 / 3) as f32,
                            ),
                            eframe::egui::pos2((cell.right - 10) as f32, (cell.bottom - 10) as f32),
                        );
                        area.is_positive() && p.show(area, 1.)
                    })
                }
                _ => None,
            };
            self.thumbs.push(thumb);
        }
        if self.thumbs.iter().all(Option::is_none) {
            grid.h = grid.h.min((u * 2 / 3).max(1))
        }
        self.grid = grid;
        let (w, h) = (grid.width(), grid.height());
        self.rect = grid.position(l, self.index);
        let (x, y) = (self.rect.left, self.rect.top);
        unsafe {
            let region = CreateRoundRectRgn(0, 0, w + 1, h + 1, u / 2, u / 2);
            if SetWindowRgn(self.hwnd, region, 0) == 0 {
                DeleteObject(region);
            }
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                x,
                y,
                w,
                h,
                SWP_NOACTIVATE | if cfg!(test) { 0 } else { SWP_SHOWWINDOW },
            );
            InvalidateRect(self.hwnd, null_mut(), 0);
        }
    }
    pub fn hover(&mut self, pos: POINT) {
        if self.index < 0 {
            return;
        }
        let cell = self.grid.hit(pos.x - self.rect.left, pos.y - self.rect.top);
        if cell != self.active {
            self.active = cell;
            unsafe {
                InvalidateRect(self.hwnd, null_mut(), 0);
            }
        }
    }
    fn close_button(&self, n: usize) -> RECT {
        let mut cell = self.grid.cell(n);
        let side = (self.grid.w * 2 / 15).clamp(23, self.grid.h.max(23));
        cell.left = cell.right - side;
        cell.bottom = cell.top + side;
        cell
    }
    fn close_target(&self, x: i32, y: i32) -> Option<(usize, isize, u32)> {
        if self.index < 0 {
            return None;
        }
        let n = self.grid.hit(x, y)?;
        let r = self.close_button(n);
        if x < r.left || y >= r.bottom {
            return None;
        }
        let index = self.page * self.grid.capacity() + n;
        let Target::Window(id) = self.cards.get(index)?.target else {
            return None;
        };
        let mut pid = 0;
        unsafe {
            GetWindowThreadProcessId(id as HWND, &mut pid);
        }
        (pid != 0 && pid != std::process::id()).then_some((index, id, pid))
    }
    pub fn press(&mut self, x: i32, y: i32) {
        self.pressed = self.close_target(x, y);
    }
    pub fn release_close(&mut self, x: i32, y: i32) -> bool {
        let pressed = self.pressed.take();
        let hit = self.close_target(x, y);
        if let Some((_, id, _)) = hit
            && hit == pressed
        {
            // Normal OS close: the application can ask to save or veto.
            unsafe {
                PostMessageW(id as HWND, WM_CLOSE, 0, 0);
            }
        }
        pressed.is_some() || hit.is_some()
    }
    pub fn choose(&mut self, x: i32, y: i32, l: Layout, sw: i32) -> Option<Target> {
        if self.index < 0 {
            return None;
        }
        let grid = self.grid;
        if let Some(n) = grid.hit(x, y) {
            return self
                .cards
                .get(self.page * grid.capacity() + n)
                .map(|e| e.target.clone());
        }
        if grid.footer > 0 && y >= grid.height() - grid.footer && y < grid.height() {
            let pages = self.cards.len().div_ceil(grid.capacity());
            self.page = (self.page + if x < grid.width() / 2 { pages - 1 } else { 1 }) % pages;
            self.position(l, sw);
        }
        None
    }
    pub fn paint(&self, u: i32) {
        let u = u.max(48);
        unsafe {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(self.hwnd, &mut ps);
            let mut rect = RECT::default();
            GetClientRect(self.hwnd, &mut rect);
            let bg = CreateSolidBrush(0x352417);
            FillRect(dc, &rect, bg);
            DeleteObject(bg);
            let grid = self.grid;
            let capacity = grid.capacity();
            for (n, e) in self
                .cards
                .iter()
                .skip(self.page * capacity)
                .take(capacity)
                .enumerate()
            {
                let mut cell = grid.cell(n);
                if self.active == Some(n) {
                    let highlight = CreateSolidBrush(0x674b34);
                    FillRect(dc, &cell, highlight);
                    DeleteObject(highlight);
                }
                cell.left += 10;
                if matches!(e.target, Target::Window(_)) {
                    let close = self.close_button(n);
                    if self.active == Some(n) {
                        let red = CreateSolidBrush(0x4938b3);
                        FillRect(dc, &close, red);
                        DeleteObject(red);
                    }
                    paint::label(dc, close, "×", u / 3, 0xffffff);
                    cell.right = close.left;
                }
                cell.right -= 10;
                if self.thumbs[n].is_some() {
                    cell.bottom = cell.top + u * 2 / 3
                }
                let title = self
                    .pin_label
                    .clone()
                    .unwrap_or_else(|| crate::lang::tooltip(e, self.language));
                paint::label(dc, cell, &title, u / 4, 0xffffff);
            }
            if grid.footer > 0 {
                rect.top = grid.rows * grid.h;
                let pages = self.cards.len().div_ceil(capacity);
                paint::label(
                    dc,
                    rect,
                    &format!("‹       {} / {}       ›", self.page + 1, pages),
                    u / 4,
                    0xffffff,
                );
            }
            EndPaint(self.hwnd, &ps);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "Requires two Codex windows and Windows DWM"]
    fn live_group_thumbnails() {
        let _apt = native::Apartment::enter();
        let mut items = vec![];
        items::refresh(&mut items, &[]);
        let group = items.iter().find(|g| g.key == "chatgpt").unwrap();
        assert!(group.windows.len() >= 2);
        let layout = Layout::new(1920, 1080, 96, 9, true);
        // Off-screen test surface. No input is sent to the source windows.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("STATIC"),
                w!("Tishte preview test"),
                WS_POPUP,
                0,
                0,
                640,
                220,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null_mut()),
                null_mut(),
            )
        };
        assert!(!hwnd.is_null());
        let mut preview = Peek::new(hwnd);
        preview.show(layout, 1, group, 1920, 0);
        let live = preview.thumbs.iter().flatten().count();
        let mut matches = 0;
        for (n, e) in group
            .windows
            .iter()
            .take(preview.grid.capacity())
            .enumerate()
        {
            let cell = preview.grid.cell(n);
            let target = preview.choose(
                (cell.left + cell.right) / 2,
                (cell.top + cell.bottom) / 2,
                layout,
                1920,
            );
            if target.as_ref() == Some(&e.target) {
                matches += 1
            }
        }
        let expected = preview.thumbs.len();
        preview.hide();
        unsafe {
            DestroyWindow(hwnd);
        }
        println!("Live DWM cards {live}, matching window targets {matches}");
        assert_eq!(live, expected);
        assert_eq!(matches, expected);
    }
    #[test]
    fn close_areas_stay_inside_each_card() {
        let mut peek = Peek::new(null_mut());
        for u in [48, 64, 76, 128] {
            peek.grid = Grid::new(u, 1280, 710, 9);
            for n in 0..peek.grid.capacity() {
                let btn = peek.close_button(n);
                let card = peek.grid.cell(n);
                assert_eq!(peek.grid.hit(btn.left, btn.top), Some(n));
                assert_eq!(peek.grid.hit(btn.right - 1, btn.bottom - 1), Some(n));
                assert!(
                    btn.left > (card.left + card.right) / 2
                        && btn.bottom <= (card.top + card.bottom) / 2
                );
            }
        }
    }
    #[test]
    fn preview_rect_tracks_actual_icon_positions() {
        for (left, top, sw, sh, dpi) in [
            (-1920, -140, 1920, 1080, 96),
            (0, 0, 1366, 768, 120),
            (2560, -2160, 3840, 2160, 192),
            (0, 0, 600, 900, 240),
        ] {
            let screen = Screen {
                left,
                top,
                width: sw,
                height: sh,
            };
            for count in [1, 7, 23, 98] {
                let page = Page::new(sw, dpi, count, 0);
                let layout = screen.place(Layout::new(sw, sh, dpi, page.slots, true));
                for i in 1..=page.slots {
                    let x = layout.x + i * layout.stride + layout.stride / 2;
                    for n in [1, 2, 10, 100] {
                        let grid = Grid::new(layout.unit.max(48), sw, layout.y - top - 12, n);
                        let rect = grid.position(layout, i);
                        assert!(rect.left >= left && rect.right <= left + sw);
                        assert!(rect.top >= top && rect.bottom < layout.y);
                        assert!(rect.left <= x && x < rect.right);
                        assert_eq!(layout.hit(x, layout.y + layout.height / 2), i);
                    }
                }
            }
        }
    }
    #[test]
    fn every_thumbnail_has_a_unique_click_target() {
        for (sw, height, u) in [(1920, 930, 64), (900, 480, 80), (3840, 1910, 128)] {
            for count in 1..31 {
                let grid = Grid::new(u, sw, height, count);
                assert!(grid.width() <= sw && grid.height() <= height);
                for n in 0..grid.capacity() {
                    let cell = grid.cell(n);
                    assert_eq!(grid.hit(cell.left + 1, cell.top + 1), Some(n));
                    assert_eq!(grid.hit(cell.right - 1, cell.bottom - 1), Some(n));
                }
                assert!(grid.hit(0, grid.rows * grid.h).is_none());
                assert_eq!(grid.footer > 0, count > grid.capacity());
            }
        }
    }
}
