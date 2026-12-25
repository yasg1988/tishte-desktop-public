//! Independent, non-activating edge switcher. No window contents leave this process.
use crate::desktop::{self, Entry, Target};
use std::{
    ptr::null_mut,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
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

pub struct Shelf {
    hwnd: isize,
    request: Arc<AtomicBool>,
}
impl Shelf {
    pub fn new(root: isize, ctx: eframe::egui::Context) -> Option<Self> {
        let (tx, rx) = mpsc::sync_channel(1);
        let request = Arc::new(AtomicBool::new(false));
        let trigger = request.clone();
        thread::Builder::new()
            .name("Tishte shelf".into())
            .spawn(move || {
                // The popup and its message loop both belong to this thread.
                unsafe {
                    let instance = GetModuleHandleW(null_mut());
                    let class = w!("Tishte.Desktop.Switcher.v1");
                    let wc = WNDCLASSW {
                        lpfnWndProc: Some(DefWindowProcW),
                        hInstance: instance,
                        lpszClassName: class,
                        hCursor: LoadCursorW(null_mut(), IDC_HAND),
                        ..Default::default()
                    };
                    RegisterClassW(&wc);
                    let bar = CreateWindowExW(
                        WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
                        class,
                        w!("Тиште · Панель"),
                        WS_POPUP,
                        0,
                        0,
                        1,
                        1,
                        null_mut(),
                        null_mut(),
                        instance,
                        null_mut(),
                    );
                    if bar.is_null() {
                        return;
                    }
                    if SetLayeredWindowAttributes(bar, 0, 234, LWA_ALPHA) == 0
                        || SetTimer(bar, 1, 160, None) == 0
                        || tx.send(bar as isize).is_err()
                    {
                        DestroyWindow(bar);
                        return;
                    }
                    let mut msg = MSG::default();
                    let mut entries = Vec::new();
                    let mut width = 0;
                    let mut unit = 48;
                    let mut ticks = 0u32;
                    let root = root as HWND;
                    let mut hover = -1;
                    let mut expanded = false;
                    let logo = LoadImageW(
                        instance,
                        std::ptr::without_provenance(1),
                        IMAGE_ICON,
                        32,
                        32,
                        LR_SHARED,
                    );
                    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                        if msg.hwnd == bar {
                            match msg.message {
                                WM_CLOSE => break,
                                WM_TIMER => {
                                    if IsWindow(root) == 0 {
                                        break;
                                    }
                                    let fg = GetForegroundWindow();
                                    let sw = GetSystemMetrics(SM_CXSCREEN);
                                    let sh = GetSystemMetrics(SM_CYSCREEN);
                                    let mut pos = POINT::default();
                                    GetCursorPos(&mut pos);
                                    let mut bounds = RECT::default();
                                    GetWindowRect(bar, &mut bounds);
                                    let over = pos.x >= bounds.left
                                        && pos.x < bounds.right
                                        && pos.y >= bounds.top
                                        && pos.y < bounds.bottom;
                                    let mut fg_rect = RECT::default();
                                    GetWindowRect(fg, &mut fg_rect);
                                    let full = fg_rect.left <= 0
                                        && fg_rect.top <= 0
                                        && fg_rect.right >= sw
                                        && fg_rect.bottom >= sh
                                        && IsZoomed(fg) == 0;
                                    let reveal = pos.y >= sh - 7
                                        && pos.y < sh
                                        && pos.x > sw / 2 - 300
                                        && pos.x < sw / 2 + 300;
                                    if fg == root || fg.is_null() || (!reveal && !over && full) {
                                        if IsWindowVisible(bar) != 0 {
                                            ShowWindow(bar, SW_HIDE);
                                        }
                                        continue;
                                    }
                                    let dpi = GetDpiForWindow(root).max(96) as i32;
                                    unit = (dpi * 48 / 96).min(sw / 5).max(24);
                                    if ticks.is_multiple_of(5) || width == 0 {
                                        entries = desktop::windows();
                                        entries.truncate(((sw / unit - 4).max(1) as usize).min(14));
                                    }
                                    ticks = ticks.wrapping_add(1);
                                    let wanted = (entries.len() as i32 + 3) * unit;
                                    let x = (sw - wanted) / 2;
                                    let visible = over || reveal;
                                    let y = if visible {
                                        sh - unit - 6
                                    } else {
                                        sh - unit.min(14)
                                    };
                                    if width != wanted
                                        || bounds.top != y
                                        || bounds.left != x
                                        || IsWindowVisible(bar) == 0
                                    {
                                        width = wanted;
                                        SetWindowRgn(
                                            bar,
                                            CreateRoundRectRgn(
                                                0,
                                                0,
                                                width + 1,
                                                unit + 1,
                                                unit,
                                                unit,
                                            ),
                                            1,
                                        );
                                        SetWindowPos(
                                            bar,
                                            HWND_TOPMOST,
                                            x,
                                            y,
                                            width,
                                            unit,
                                            SWP_NOACTIVATE | SWP_SHOWWINDOW,
                                        );
                                    }
                                    let next = if over { (pos.x - x) / unit } else { -1 };
                                    if hover != next
                                        || ticks.is_multiple_of(5)
                                        || expanded != visible
                                    {
                                        expanded = visible;
                                        hover = next;
                                        InvalidateRect(bar, null_mut(), 0);
                                    }
                                    continue;
                                }
                                WM_LBUTTONUP => {
                                    if !expanded {
                                        continue;
                                    }
                                    let i = (msg.lParam as u16 as i32) / unit;
                                    if i == 0 {
                                        trigger.store(true, Ordering::Release);
                                        if IsIconic(root) != 0 {
                                            ShowWindowAsync(root, SW_RESTORE);
                                        }
                                        SetForegroundWindow(root);
                                        ctx.request_repaint();
                                    } else if let Some(e) = entries.get(i as usize - 1) {
                                        desktop::open(&e.target);
                                    } else if i == entries.len() as i32 + 1 {
                                        desktop::notifications();
                                    } else {
                                        PostMessageW(root, WM_CLOSE, 0, 0);
                                    }
                                    continue;
                                }
                                WM_PAINT => {
                                    paint(
                                        bar,
                                        unit,
                                        width,
                                        hover,
                                        logo,
                                        if expanded { &entries } else { &[] },
                                    );
                                    continue;
                                }
                                _ => {}
                            }
                        }
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                    DestroyWindow(bar);
                }
            })
            .ok()?;
        let hwnd = rx.recv_timeout(Duration::from_secs(3)).ok()?;
        Some(Self { hwnd, request })
    }
    pub fn requested(&self) -> bool {
        self.request.swap(false, Ordering::AcqRel)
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
fn paint(bar: HWND, unit: i32, width: i32, hover: i32, logo: HICON, entries: &[Entry]) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(bar, &mut ps);
        let bg = CreateSolidBrush(0x00382a1d);
        let selected = CreateSolidBrush(0x00846433);
        let rect = RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: unit,
        };
        FillRect(dc, &rect, bg);
        let line = RECT {
            left: width / 2 - 25,
            top: 4,
            right: width / 2 + 25,
            bottom: 7,
        };
        FillRect(dc, &line, GetSysColorBrush(COLOR_HIGHLIGHTTEXT));
        let font = CreateFontW(
            -unit / 2,
            0,
            0,
            0,
            500,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            w!("Segoe UI"),
        );
        let old = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, 0x00fff7ef);
        for i in 0..entries.len() as i32 + 3 {
            let x = i * unit;
            let mut cell = RECT {
                left: x,
                top: 0,
                right: x + unit,
                bottom: unit,
            };
            if i == hover {
                FillRect(dc, &cell, selected);
            }
            let mut icon = null_mut();
            let mut letter = '×';
            if i == 0 {
                icon = logo;
                letter = '✦'
            } else if let Some(Entry {
                title,
                target: Target::Window(id),
            }) = entries.get(i as usize - 1)
            {
                let hwnd = *id as HWND;
                icon = GetClassLongPtrW(hwnd, GCLP_HICON) as HICON;
                if icon.is_null() {
                    let mut result = 0;
                    SendMessageTimeoutW(
                        hwnd,
                        WM_GETICON,
                        ICON_BIG as usize,
                        0,
                        SMTO_ABORTIFHUNG | SMTO_BLOCK,
                        35,
                        &mut result,
                    );
                    icon = result as HICON;
                }
                letter = title.chars().next().unwrap_or('•');
                if hwnd == GetForegroundWindow() {
                    let line = RECT {
                        left: x + unit / 3,
                        right: x + unit * 2 / 3,
                        top: unit - 5,
                        bottom: unit - 2,
                    };
                    FillRect(dc, &line, GetSysColorBrush(COLOR_HIGHLIGHTTEXT));
                }
            } else if i == entries.len() as i32 + 1 {
                letter = '◉';
            }
            let side = unit * 2 / 3;
            let pad = (unit - side) / 2;
            if icon.is_null()
                || DrawIconEx(dc, x + pad, pad, icon, side, side, 0, null_mut(), DI_NORMAL) == 0
            {
                let mut utf16 = [0; 2];
                let buf = letter.encode_utf16(&mut utf16);
                DrawTextW(
                    dc,
                    buf.as_ptr(),
                    buf.len() as i32,
                    &mut cell,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                );
            }
        }
        SelectObject(dc, old);
        DeleteObject(font);
        DeleteObject(bg);
        DeleteObject(selected);
        EndPaint(bar, &ps);
    }
}
