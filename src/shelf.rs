//! One non-activating dock for the desktop and foreground applications.
mod dock;
use dock::{Density, Dock, Screen};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetCapture, ReleaseCapture, SetCapture};
mod items;
mod paint;
mod peek;
mod system_pins;
use crate::{
    desktop::{self, Entry, Target},
    native,
};
use items::Item;
use std::{
    ptr::null_mut,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::*},
    },
    core::w,
};

#[derive(Default, Clone, PartialEq)]
pub struct Config {
    pub pins: Vec<Entry>,
    pub language: usize,

    pub clear: bool,
    pub theme: usize,
    pub hide: bool,
    pub menu: bool,
}
#[derive(Clone, Copy)]
pub enum StartAction {
    Toggle,
    Set(bool),
}
impl StartAction {
    // Fold even rapid clicks received between two UI frames. A press over
    // another program always brings Start up, even if it was open behind it.
    fn press(pending: Option<Self>, desktop: bool) -> Option<Self> {
        if !desktop {
            return Some(Self::Set(true));
        }
        match pending {
            None => Some(Self::Toggle),
            Some(Self::Toggle) => None,
            Some(Self::Set(open)) => Some(Self::Set(!open)),
        }
    }
    pub fn opens(self, open: bool) -> bool {
        match self {
            Self::Toggle => !open,
            Self::Set(next) => next,
        }
    }
}
#[derive(Default)]
struct Shared {
    start: Mutex<Option<StartAction>>,
    pin_requests: Mutex<Vec<std::path::PathBuf>>,
    actions: std::sync::atomic::AtomicU32,
    zen: AtomicBool,
    wide: AtomicBool,
    config: Mutex<Config>,
}
pub struct Shelf {
    hwnd: isize,
    shared: Arc<Shared>,
}
impl Shelf {
    pub fn new(root: isize, ctx: eframe::egui::Context) -> Option<Self> {
        let (tx, rx) = mpsc::sync_channel(1);
        let shared = Arc::new(Shared::default());
        let state = shared.clone();
        thread::Builder::new()
            .name("Tishte shelf".into())
            .spawn(move || run(root as HWND, ctx, state, tx))
            .ok()?;
        Some(Self {
            hwnd: rx.recv_timeout(Duration::from_secs(3)).ok()?,
            shared,
        })
    }
    pub fn wide(&self) -> bool {
        self.shared.wide.load(Ordering::Acquire)
    }
    pub fn update(&self, c: Config) {
        let mut last = self.shared.config.lock().unwrap();
        if *last != c {
            *last = c
        }
    }
    pub fn set_zen(&self, v: bool) {
        self.shared.zen.store(v, Ordering::Release)
    }
    pub fn take_start(&self) -> Option<StartAction> {
        self.shared.start.lock().unwrap().take()
    }
    pub fn take_pins(&self) -> Vec<std::path::PathBuf> {
        std::mem::take(&mut *self.shared.pin_requests.lock().unwrap())
    }
    pub fn take_actions(&self) -> u32 {
        self.shared.actions.swap(0, Ordering::AcqRel)
    }
    pub fn alive(&self) -> bool {
        unsafe { IsWindow(self.hwnd as HWND) != 0 }
    }
}
impl Drop for Shelf {
    fn drop(&mut self) {
        unsafe {
            PostMessageW(self.hwnd as HWND, WM_CLOSE, 0, 0);
        }
    }
}

// Lay out app icons and controls independently. Preserve a click-through gap.
fn spacing(sw: i32, dpi: i32) -> (i32, i32, i32) {
    let dpi = dpi.max(96);
    let margin = (24 * dpi / 96).min(sw / 40).max(12);
    let gap = (24 * dpi / 96).min(sw / 36).max(12);
    let tray = (492 * dpi / 96).min(sw * 43 / 100);
    (margin, gap, tray)
}
fn tray_bounds(index: i32, width: i32) -> (i32, i32) {
    let start = index + i32::from(index > 6);
    let edge = |part: i32| part * width / 11;
    (edge(start), edge(start + 1 + i32::from(index == 6)))
}
#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Layout {
    screen: Screen,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    unit: i32,
    stride: i32,
    apps_width: i32,
    tray_start: i32,
}
#[derive(Default, Clone, Copy, PartialEq, Debug)]
struct Page {
    start: usize,
    end: usize,
    more: bool,
    slots: i32,
}
impl Page {
    #[cfg(test)]
    fn new(sw: i32, dpi: i32, len: usize, index: usize) -> Self {
        Self::for_density(sw, dpi, len, index, Density::Standard)
    }
    fn for_density(sw: i32, dpi: i32, len: usize, index: usize, density: Density) -> Self {
        let (margin, gap, tray) = spacing(sw, dpi);
        let capacity = ((sw - 2 * margin - gap - tray) / density.min(dpi) - 1).max(2) as usize;
        let more = len > capacity;
        let size = capacity - usize::from(more);
        let start = (index % len.div_ceil(size).max(1)) * size;
        Self {
            start,
            slots: capacity.min(len) as i32,
            end: (start + size).min(len),
            more,
        }
    }
    fn item(self, i: i32) -> Option<usize> {
        (i > 0 && i as usize <= self.end - self.start).then(|| self.start + (i - 1) as usize)
    }
}
impl Layout {
    #[cfg(test)]
    fn new(sw: i32, sh: i32, dpi: i32, count: i32, expanded: bool) -> Self {
        Self::for_density(sw, sh, dpi, count, expanded, Density::Standard)
    }
    fn for_density(
        sw: i32,
        sh: i32,
        dpi: i32,
        count: i32,
        expanded: bool,
        density: Density,
    ) -> Self {
        let scale = dpi.max(96).min((sw / 13).max(48));
        let (margin, gap, tray) = spacing(sw, dpi);
        let max_stride = ((sw - 2 * margin - gap - tray) / (count + 1)).max(1);
        // On a portrait/high-DPI monitor the controls have less horizontal
        // space than their nominal scale. Keep the two capsules in proportion.
        let unit = density
            .unit(scale)
            .min(max_stride)
            .min((2 * tray / 11).max(1))
            .min((sh / 4).max(1));
        let stride = if expanded {
            (unit * 3 / 2).min(max_stride)
        } else {
            unit
        };
        let height = if expanded { unit * 5 / 4 } else { 10 };
        let apps_width = if expanded {
            (count + 1) * stride
        } else {
            3 * unit
        };
        let x = if expanded {
            ((sw - apps_width) / 2).min(sw - margin - tray - gap - apps_width)
        } else {
            (sw - apps_width) / 2
        };
        let width = if expanded {
            sw - margin - x
        } else {
            apps_width
        };
        let tray_start = if expanded { width - tray } else { width };
        Self {
            screen: Screen {
                width: sw,
                height: sh,
                ..Default::default()
            },
            x,
            stride,
            apps_width,
            tray_start,
            y: if expanded {
                sh - height - unit / 3
            } else {
                sh - 10
            },
            width,
            height,
            unit,
        }
    }
    fn center(self, slot: i32) -> i32 {
        let apps = self.apps_width / self.stride;
        if slot < apps {
            return slot * self.stride + self.stride / 2;
        }
        let (left, right) = tray_bounds(slot - apps, self.width - self.tray_start);
        self.tray_start + (left + right) / 2
    }
    fn holds_open(self, pos: POINT) -> bool {
        let x = pos.x - self.x;
        pos.y >= self.y
            && pos.y < self.screen.top + self.screen.height
            && ((0..self.apps_width).contains(&x) || (self.tray_start..self.width).contains(&x))
    }
    fn hit(self, x: i32, y: i32) -> i32 {
        if x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height {
            let local = x - self.x;
            let edge = if local < self.apps_width {
                local.min(self.apps_width - 1 - local)
            } else {
                (local - self.tray_start).min(self.width - 1 - local)
            };
            if edge < 0 || rim_alpha(self.height, edge, y - self.y) < 0.5 {
                return -1;
            }
            if local < self.apps_width {
                return local / self.stride;
            }
            let base = self.apps_width / self.stride;
            let offset = local - self.tray_start;
            (0..10)
                .find(|&j| offset < tray_bounds(j, self.width - self.tray_start).1)
                .map_or(-1, |j| base + j)
        } else {
            -1
        }
    }
}

// Same pixel centres for anti-aliasing and pointer hit-testing.
fn rim_alpha(height: i32, edge: i32, y: i32) -> f32 {
    let r = height as f32 * 0.5;
    let dx = (r - edge as f32 - 0.5).max(0.);
    let dy = r - y as f32 - 0.5;
    (r + 0.5 - dx.hypot(dy)).clamp(0., 1.)
}

// Tool windows have no visible caption, but Windows accessibility exposes their titles.
fn window_titles(language: usize) -> [Vec<u16>; 2] {
    let preview = ["Просмотр", "Ончымаш", "Анжымаш", "Алдан карау"];
    [crate::lang::LANGS[language].bar, preview[language]]
        .map(|s| format!("Тиште · {s}").encode_utf16().chain([0]).collect())
}

fn run(root: HWND, ctx: eframe::egui::Context, state: Arc<Shared>, tx: mpsc::SyncSender<isize>) {
    unsafe {
        let instance = GetModuleHandleW(null_mut());
        let class = w!("Tishte.Desktop.Switcher.v1");
        let create = |name, title, style| {
            let wc = WNDCLASSW {
                lpfnWndProc: Some(DefWindowProcW),
                hInstance: instance,
                lpszClassName: name,
                hCursor: LoadCursorW(null_mut(), IDC_HAND),
                ..Default::default()
            };
            RegisterClassW(&wc);
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | style,
                name,
                title,
                WS_POPUP,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                instance,
                null_mut(),
            )
        };
        let mut config = state.config.lock().unwrap().clone();
        let titles = window_titles(config.language);
        let bar = create(class, titles[0].as_ptr(), WS_EX_LAYERED);
        let mut peek = peek::Peek::new(create(w!("Tishte.Desktop.Peek"), titles[1].as_ptr(), 0));
        if bar.is_null()
            || peek.hwnd.is_null()
            || SetTimer(bar, 1, 40, None) == 0
            || tx.send(bar as isize).is_err()
        {
            DestroyWindow(bar);
            DestroyWindow(peek.hwnd);
            return;
        }

        let _com = native::Apartment::enter();
        let logo = items::Art::new(native::logo());
        let mut dock = Dock::load();
        let mut system_version = system_pins::fingerprint();
        let mut system = system_pins::load();
        let mut system_check = Instant::now();
        let mut dock_version = Dock::version();
        let mut density = Density::read();
        let mut screen = Screen::at(POINT::default());
        let mut down: Option<(i32, String)> = None;
        let mut phase = 0;
        let mut msg = MSG::default();
        let mut items: Vec<Item> = vec![];
        let mut layout = Layout::default();
        let mut page = Page::default();
        let mut page_no = 0;
        let mut pressed_control = None;
        let mut hover = -1;
        let mut since = Instant::now();
        let mut last = None;
        let mut expanded = false;
        let mut foreground = null_mut();
        let mut keyboard = 0;
        let mut minute = String::new();
        let mut keyboard_check = Instant::now();
        paint::load_fonts();
        let mut clicked = None;
        let mut bridge: Option<Instant> = None;
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.hwnd == bar && msg.message == WM_CLOSE {
                break;
            }
            if msg.hwnd == bar && msg.message == WM_TIMER {
                if IsWindow(root) == 0 {
                    break;
                }
                let fg = GetForegroundWindow();
                let desktop = fg == root;
                let mut pos = POINT::default();
                GetCursorPos(&mut pos);
                if down.is_some() && GetCapture() != bar {
                    down = None;
                }
                let under = Screen::at(pos);
                let reveal = under.trigger(pos);
                let next_screen = if reveal && down.is_none() {
                    under
                } else {
                    Screen::at(POINT {
                        x: screen.left + screen.width / 2,
                        y: screen.top + screen.height / 2,
                    })
                };
                if next_screen != screen {
                    screen = next_screen;
                    bridge = None;
                    peek.hide();
                    hover = -1;
                    page_no = 0;
                }
                let sw = screen.width;
                let sh = screen.height;
                let mut rect = RECT::default();
                GetWindowRect(fg, &mut rect);
                let full = !desktop
                    && rect.left <= screen.left
                    && rect.top <= screen.top
                    && rect.right >= screen.left + sw
                    && rect.bottom >= screen.top + sh
                    && IsZoomed(fg) == 0;
                let on_card = peek.index >= 0
                    && pos.x >= peek.rect.left
                    && pos.x < peek.rect.right
                    && pos.y >= peek.rect.top
                    && pos.y < layout.y;
                // Allow crossing the transparent gap, but never leave the
                // panels up indefinitely over an unrelated application.
                let visible = IsWindowVisible(bar) != 0;
                let over_panel = visible && layout.holds_open(pos);
                if over_panel || reveal {
                    bridge = Some(Instant::now());
                }
                let over = over_panel
                    || (visible
                        && expanded
                        && pos.y >= layout.y
                        && pos.y < screen.top + sh
                        && pos.x >= layout.x
                        && pos.x < layout.x + layout.width
                        && bridge.is_some_and(|last| last.elapsed() < Duration::from_millis(350)));
                if fg.is_null()
                    || (desktop && state.zen.load(Ordering::Acquire))
                    || (full && !reveal && !over && !on_card)
                {
                    peek.hide();
                    hover = -1;
                    if IsWindowVisible(bar) != 0 {
                        ShowWindow(bar, SW_HIDE);
                    }
                    continue;
                }
                let mut dirty = foreground != fg || last.is_none();
                if foreground != fg
                    || keyboard == 0
                    || keyboard_check.elapsed() >= Duration::from_millis(160)
                {
                    let now = desktop::clock();
                    dirty |= minute != now;
                    minute = now;
                    let next = crate::lang::keyboard_id();
                    dirty |= keyboard != next;
                    keyboard = next;
                    keyboard_check = Instant::now();
                }
                foreground = fg;
                let mut refresh =
                    last.is_none_or(|t: Instant| t.elapsed() >= Duration::from_millis(800));
                {
                    let next = state.config.lock().unwrap();
                    if *next != config {
                        if next.language != config.language {
                            peek.hide();
                            let titles = window_titles(next.language);
                            SetWindowTextW(bar, titles[0].as_ptr());
                            SetWindowTextW(peek.hwnd, titles[1].as_ptr());
                        }
                        refresh |= next.pins != config.pins;
                        config = next.clone();
                        dirty = true;
                    }
                }
                if refresh && down.is_none() {
                    density = Density::read();
                    if system_check.elapsed() >= Duration::from_secs(3) {
                        let fingerprint = system_pins::fingerprint();
                        if fingerprint != system_version {
                            system = system_pins::load();
                            system_version = fingerprint;
                        }
                        system_check = Instant::now();
                    }
                    let loaded = Dock::version();
                    if loaded != dock_version {
                        dock = Dock::load();
                        dock_version = loaded;
                    }
                    let old_signature = items::signature(&items);
                    let old = page
                        .item(hover)
                        .and_then(|idx| items.get(idx))
                        .map(|v| v.key.clone());
                    items::refresh(&mut items, &dock.merged(&system, &config.pins));
                    dock.arrange(&mut items);
                    if old.as_ref()
                        != page
                            .item(hover)
                            .and_then(|idx| items.get(idx))
                            .map(|v| &v.key)
                    {
                        peek.hide();
                        hover = -1;
                    }
                    if let Some(item) = page.item(peek.index).and_then(|idx| items.get(idx)) {
                        peek.sync(item);
                    }
                    dirty |= old_signature != items::signature(&items);
                    last = Some(Instant::now());
                }
                expanded = (desktop && (!config.hide || config.menu))
                    || over
                    || reveal
                    || on_card
                    || down.is_some();
                let dpi = (GetDpiForWindow(bar) as i32).max(96);
                let current = Page::for_density(sw, dpi, items.len(), page_no, density);
                if current != page {
                    pressed_control = None;
                    page = current;
                    if page.start == 0 {
                        page_no = 0
                    }
                    peek.hide();
                    hover = -1;
                    clicked = None;
                    dirty = true;
                }
                let count = (page.end - page.start) as i32;
                let slots = page.slots;
                let next = screen.place(Layout::for_density(sw, sh, dpi, slots, expanded, density));
                let wide = screen.left == 0
                    && screen.top == 0
                    && Layout::for_density(sw, sh, dpi, slots, true, density).x < 220 * dpi / 96;
                if state.wide.swap(wide, Ordering::AcqRel) != wide {
                    ctx.request_repaint();
                }
                if layout != next || IsWindowVisible(bar) == 0 {
                    clicked = None;
                    peek.hide();
                    hover = -1;
                    layout = next;
                    let Layout {
                        x,
                        y,
                        width,
                        height,
                        ..
                    } = layout;
                    SetWindowPos(
                        bar,
                        HWND_TOPMOST,
                        x,
                        y,
                        width,
                        height,
                        SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                    dirty = true;
                }
                let i = if !expanded {
                    -1
                } else if on_card {
                    peek.index
                } else {
                    layout.hit(pos.x, pos.y)
                };
                if i != hover {
                    clicked = None;
                    peek.hide();
                    hover = i;
                    since = Instant::now();
                    dirty = true;
                }
                let next_phase = if hover >= 0 {
                    (since.elapsed().as_millis() / 40).min(3) as i32
                } else {
                    0
                };
                dirty |= phase != next_phase;
                phase = next_phase;
                if expanded
                    && down.is_none()
                    && clicked != Some(hover)
                    && peek.index < 0
                    && hover > 0
                    && hover <= count
                    && since.elapsed() >= Duration::from_millis(275)
                {
                    peek.show(
                        layout,
                        hover,
                        &items[page.start + (hover - 1) as usize],
                        sw,
                        config.language,
                    );
                }
                peek.hover(pos);
                if dirty
                    && !(paint::Face {
                        keyboard,
                        layout,
                        hover,
                        items: &items[page.start..page.end],
                        more: page.more,
                        phase,
                        logo: &logo,
                        config: &config,
                        expanded,
                    })
                    .paint(bar)
                {
                    break;
                }
                continue;
            }
            let x = msg.lParam as i16 as i32;
            let y = (msg.lParam >> 16) as i16 as i32;
            if msg.hwnd == peek.hwnd && msg.message == WM_LBUTTONDOWN {
                peek.press(x, y);
                continue;
            }
            if expanded && msg.hwnd == bar && matches!(msg.message, WM_LBUTTONDOWN | WM_RBUTTONUP) {
                let i = layout.hit(layout.x + x, layout.y + y);
                // A release alone must never trigger a different control if
                // Windows changed the layout between press and release.
                pressed_control =
                    if msg.message == WM_LBUTTONDOWN && i >= 0 && page.item(i).is_none() {
                        Some((layout, i))
                    } else {
                        None
                    };
                if let Some(it) = page.item(i).and_then(|index| items.get(index)) {
                    peek.hide();
                    since = Instant::now();
                    if msg.message == WM_LBUTTONDOWN {
                        SetCapture(bar);
                        down = Some((i, it.key.clone()));
                    } else {
                        if system.iter().any(|e| items::alias(&e.title) == it.key) {
                            dock.toggle_system(&it.key);
                        } else if let Some(path) = dock.toggle(it, &config.pins) {
                            state.pin_requests.lock().unwrap().push(path);
                            ctx.request_repaint();
                        }
                        dock_version = Dock::version();
                        last = None;
                        hover = -1;
                    }
                }
                continue;
            }
            if msg.message == WM_LBUTTONUP && (msg.hwnd == bar || msg.hwnd == peek.hwnd) {
                if !expanded {
                    continue;
                }
                if msg.hwnd == peek.hwnd {
                    if peek.release_close(x, y) {
                        clicked = Some(peek.index);
                        peek.hide();
                        last = None;
                        continue;
                    }
                    if let Some(target) = peek.choose(
                        msg.lParam as i16 as i32,
                        (msg.lParam >> 16) as i16 as i32,
                        layout,
                        screen.width,
                    ) {
                        clicked = Some(peek.index);
                        peek.hide();
                        desktop::open(&target);
                    }
                    continue;
                }
                let i = layout.hit(
                    layout.x + msg.lParam as i16 as i32,
                    layout.y + (msg.lParam >> 16) as i16 as i32,
                );
                let control = pressed_control.take();
                if let Some((source, key)) = down.take() {
                    if GetCapture() == bar {
                        ReleaseCapture();
                    }
                    if source != i {
                        if let Some(idx) = page.item(i) {
                            dock.reorder(&mut items, &key, idx);
                            dock_version = Dock::version();
                        }
                        peek.hide();
                        last = None;
                        hover = -1;
                        continue;
                    }
                    if page.item(i).is_none_or(|idx| items[idx].key != key) {
                        continue;
                    }
                } else if control != Some((layout, i)) {
                    continue;
                }
                if page.more && i == page.slots {
                    page_no = if page.end == items.len() {
                        0
                    } else {
                        page_no + 1
                    };
                    peek.hide();
                    hover = -1;
                    clicked = None;
                    continue;
                }
                if let Some(item) = page.item(i).and_then(|idx| items.get(idx))
                    && item.windows.len() > 1
                    && i <= page.slots
                {
                    hover = i;
                    clicked = None;
                    if peek.index != i {
                        peek.show(layout, i, item, screen.width, config.language);
                    }
                    continue;
                }
                peek.hide();
                since = Instant::now();
                clicked = Some(i);
                let button = i - page.slots - 1;
                if i == 0 || (0..=4).contains(&button) {
                    if i == 0 {
                        let mut pending = state.start.lock().unwrap();
                        *pending = StartAction::press(
                            *pending,
                            GetForegroundWindow() == root && IsIconic(root) == 0,
                        );
                    } else {
                        state.actions.fetch_or(1 << button, Ordering::AcqRel);
                    }
                    if button != 4 {
                        if IsIconic(root) != 0 {
                            ShowWindowAsync(root, SW_RESTORE);
                        }
                        SetForegroundWindow(root);
                    }
                    ctx.request_repaint();
                } else if matches!(button, 6 | 7) {
                    desktop::notifications()
                } else if button == 8 {
                    ShowWindowAsync(root, SW_MINIMIZE);
                } else if button == 9 {
                    PostMessageW(root, WM_CLOSE, 0, 0);
                } else if page.item(i).is_some() {
                    desktop::open(&items[page.start + (i - 1) as usize].targets()[0].target);
                }
                continue;
            }
            if msg.message == WM_PAINT && msg.hwnd == peek.hwnd {
                peek.paint(layout.unit);
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        peek.hide();
        DestroyWindow(peek.hwnd);
        DestroyWindow(bar);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shelf_geometry() {
        for (sw, sh, dpi) in [
            (1280, 720, 96),
            (1920, 1080, 96),
            (2560, 1440, 144),
            (3840, 2160, 192),
        ] {
            for count in [1, 9, 15, 25] {
                let l = Layout::new(sw, sh, dpi, count, true);
                assert!(l.x >= 12 && l.y + l.height < sh);
                assert_eq!(l.hit(l.x - 1, l.y), -1);
                assert_eq!(l.hit(l.x + l.width, l.y), -1);
                assert_eq!(l.hit(l.x, l.y + l.height), -1);
                let left = l.x + l.tray_start;
                assert!(l.tray_start > l.apps_width);
                assert_eq!(l.hit(l.x + l.apps_width, l.y + l.height / 2), -1);
                assert_eq!(l.hit(left - 1, l.y + l.height / 2), -1);
                for j in 0..10 {
                    let (start, end) = tray_bounds(j, l.width - l.tray_start);
                    for x in [start, end - 1] {
                        assert_eq!(l.hit(left + x, l.y + l.height / 2), count + 1 + j);
                    }
                }
                for i in 0..=count {
                    assert_eq!(
                        l.hit(l.x + i * l.stride + l.stride / 2, l.y + l.height / 2),
                        i
                    );
                }
            }
        }
    }
    #[test]
    fn paging() {
        for (sw, dpi) in [(800, 96), (1280, 96), (1920, 96), (2560, 144), (3840, 192)] {
            for n in 0..150 {
                let mut seen = vec![];
                for j in 0..=n {
                    let p = Page::new(sw, dpi, n, j);
                    let size = (p.end - p.start) as i32;
                    let l = Layout::new(sw, 1080, dpi, p.slots, true);
                    assert!(l.x >= 12 && l.unit >= dpi * 3 / 8);
                    assert_eq!(p.item(0), None);
                    assert_eq!(p.item(size + 1), None);
                    seen.extend((1..=size).map(|i| p.item(i).unwrap()));
                    if p.end == n {
                        assert_eq!(Page::new(sw, dpi, n, j + 1).start, 0);
                        break;
                    }
                }
                assert_eq!(seen, (0..n).collect::<Vec<_>>());
            }
        }
    }
    #[test]
    fn start_button_toggles_but_restores_from_other_apps() {
        let toggle = StartAction::press(None, true).unwrap();
        assert!(toggle.opens(false));
        assert!(!toggle.opens(true));
        assert!(StartAction::press(Some(toggle), true).is_none());
        let restore = StartAction::press(None, false).unwrap();
        assert!(restore.opens(false) && restore.opens(true));
        assert!(
            !StartAction::press(Some(restore), true)
                .unwrap()
                .opens(false)
        );
    }
    #[test]
    fn stress_split_panels() {
        for (left, top, sw, sh) in [
            (0, 0, 640, 480),
            (0, -1200, 800, 1200),
            (-1366, 90, 1366, 768),
            (0, 0, 1920, 1080),
            (1920, -500, 2560, 1440),
            (-3840, -2160, 3840, 2160),
            (0, 0, 5120, 1440),
            (0, 0, 7680, 4320),
        ] {
            let screen = Screen {
                left,
                top,
                width: sw,
                height: sh,
            };
            for dpi in [96, 120, 144, 168, 192, 240, 288, 384] {
                for density in [Density::Compact, Density::Standard, Density::Large] {
                    for len in [0, 1, 6, 15, 30, 100, 511] {
                        let page = Page::for_density(sw, dpi, len, 0, density);
                        let l = screen
                            .place(Layout::for_density(sw, sh, dpi, page.slots, true, density));
                        assert!(l.x >= left + 12 && l.x + l.width <= left + sw - 12);
                        assert!(l.y >= top && l.y + l.height < top + sh);
                        assert!(l.unit >= 32 && l.unit <= l.stride);
                        let y = l.y + l.height / 2;
                        assert_eq!(l.hit(l.x, l.y), -1);
                        assert_eq!(l.hit(l.x + l.width - 1, l.y), -1);
                        assert!(!l.holds_open(POINT {
                            x: l.x + (l.apps_width + l.tray_start) / 2,
                            y
                        }));
                        assert!(l.tray_start >= l.apps_width + 12);
                        for i in 0..=page.slots + 10 {
                            let x = l.x + l.center(i);
                            assert_eq!(l.hit(x, y), i);
                            assert!(l.holds_open(POINT { x, y }));
                        }
                        for j in 0..10 {
                            let (a, b) = tray_bounds(j, l.width - l.tray_start);
                            assert!(b - a >= 24);
                            for x in [a, b - 1] {
                                assert_eq!(l.hit(l.x + l.tray_start + x, y), page.slots + 1 + j);
                            }
                        }
                        let collapsed = screen
                            .place(Layout::for_density(sw, sh, dpi, page.slots, false, density));
                        assert!(collapsed.x >= left && collapsed.x + collapsed.width <= left + sw);
                        assert_eq!(collapsed.y + collapsed.height, top + sh);
                    }
                }
            }
        }
    }
    #[test]
    fn wide_desktop_separates_apps_and_tray() {
        let l = Layout::new(1920, 1080, 96, 7, true);
        assert_eq!(l.apps_width, 768);
        assert_eq!(l.x + l.apps_width / 2, 960);
        assert_eq!(l.x + l.width, 1896);
        assert_eq!(l.width - l.tray_start, 492);
        assert!(l.tray_start - l.apps_width >= 24);
    }
    #[test]
    fn minimized_handle() {
        let l = Layout::new(1920, 1080, 96, 14, false);
        assert_eq!(l.width, 192);
        assert_eq!(l.y + l.height, 1080);
        assert_eq!(l.hit(960, 1069), -1);
        assert!(l.hit(960, 1079) >= 0);
    }
}
