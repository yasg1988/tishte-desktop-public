use crate::desktop::{Entry, Target};
use eframe::egui::ColorImage;
use std::{
    ffi::OsString,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    ptr::null_mut,
};
use windows_sys::Win32::{
    Graphics::Gdi::*,
    UI::{Shell::*, WindowsAndMessaging::*},
};
pub fn display_name(path: &Path) -> Option<String> {
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut info = SHFILEINFOW::default();
    let result = unsafe {
        SHGetFileInfoW(
            wide.as_ptr(),
            0,
            &mut info,
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_DISPLAYNAME,
        )
    };
    if result == 0 {
        return None;
    }
    let len = info.szDisplayName.iter().position(|&v| v == 0)?;
    let mut label = String::from_utf16_lossy(&info.szDisplayName[..len]);
    if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
        && label
            .get(label.len().saturating_sub(4)..)
            .is_some_and(|s| s.eq_ignore_ascii_case(".lnk"))
    {
        label.truncate(label.len() - 4);
    }
    (!label.trim().is_empty()).then_some(label)
}
pub fn shortcuts() -> Vec<Entry> {
    let mut items = Vec::new();
    for id in [CSIDL_DESKTOPDIRECTORY, CSIDL_COMMON_DESKTOPDIRECTORY] {
        let mut buf = [0u16; 260];
        if unsafe { SHGetFolderPathW(null_mut(), id as i32, null_mut(), 0, buf.as_mut_ptr()) } < 0 {
            continue;
        }
        let Some(len) = buf.iter().position(|&c| c == 0) else {
            continue;
        };
        let folder = PathBuf::from(OsString::from_wide(&buf[..len]));
        if let Ok(dir) = std::fs::read_dir(folder) {
            for f in dir.flatten() {
                let path = f.path();
                if path
                    .extension()
                    .is_some_and(|s| s.eq_ignore_ascii_case("lnk"))
                    && let Some(name) = path.file_stem()
                {
                    items.push(Entry {
                        title: name.to_string_lossy().into_owned(),
                        target: Target::Shortcut(path),
                    });
                }
            }
        }
    }
    items
}
// Keep the shell's high resolution pixels until the actual monitor scale is known.
pub struct Apartment(bool);
impl Apartment {
    pub fn enter() -> Self {
        use windows::Win32::System::Com::*;
        Self(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() })
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            unsafe { windows::Win32::System::Com::CoUninitialize() }
        }
    }
}
pub type Raster = image::RgbaImage;
pub fn logo() -> Raster {
    let mut im = image::load_from_memory(include_bytes!("../assets/icon.png"))
        .unwrap()
        .into_rgba8();
    for p in im.pixels_mut() {
        let alpha = p[3] as u16;
        for c in &mut p.0[..3] {
            *c = ((*c as u16 * alpha + 127) / 255) as u8;
        }
    }
    im
}
pub fn scaled(im: &Raster, side: u32) -> Raster {
    use image::imageops::{FilterType, resize};
    if im.width() == side {
        return im.clone();
    }
    let mut result = resize(im, side, side, FilterType::Lanczos3);
    for p in result.pixels_mut() {
        let a = p[3];
        for c in &mut p.0[..3] {
            *c = (*c).min(a);
        }
    }
    result
}
// An explorer.exe shortcut to shell:AppsFolder otherwise shows the yellow folder.
fn packaged_index(path: &[u16]) -> Option<i32> {
    app_index(&link_arguments(path)?)
}
pub(crate) fn packaged_target(path: &Path) -> Option<String> {
    let wide: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    let text = link_arguments(&wide)?;
    let target = text.trim().trim_matches('"');
    target
        .to_ascii_lowercase()
        .starts_with(r"shell:appsfolder\")
        .then(|| target.to_ascii_lowercase())
}
fn link_arguments(path: &[u16]) -> Option<String> {
    use windows::{
        Win32::{
            System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile, STGM_READ},
            UI::Shell::{IShellLinkW, ShellLink},
        },
        core::{Interface, PCWSTR},
    };
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let file: IPersistFile = link.cast().ok()?;
        file.Load(PCWSTR(path.as_ptr()), STGM_READ).ok()?;
        let mut args = [0u16; 512];
        link.GetArguments(&mut args).ok()?;
        let text = String::from_utf16_lossy(&args[..args.iter().position(|&c| c == 0)?]);
        Some(text)
    }
}
pub fn app_index(text: &str) -> Option<i32> {
    app_icon_info(text).map(|(_, i)| i)
}
fn app_icon_info(text: &str) -> Option<(usize, i32)> {
    use windows::{
        Win32::{System::Com::CoTaskMemFree, UI::Shell::SHParseDisplayName},
        core::PCWSTR,
    };
    let args: Vec<u16> = text.encode_utf16().chain([0]).collect();
    unsafe {
        let id = text.strip_prefix(r"shell:AppsFolder\")?;
        if !id.contains('!')
            || !id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || ".!_-".contains(c))
        {
            return None;
        }
        let mut pidl = null_mut();
        SHParseDisplayName(PCWSTR(args.as_ptr()), None, &mut pidl, 0, None).ok()?;
        let mut info = SHFILEINFOW::default();
        let ok = SHGetFileInfoW(
            pidl.cast(),
            0,
            &mut info,
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_SYSICONINDEX | SHGFI_PIDL,
        );
        CoTaskMemFree(Some(pidl.cast()));
        (ok != 0).then_some((ok, info.iIcon))
    }
}

pub fn shell_icon(path: &Path) -> Option<Raster> {
    // Both the shelf and menu can be the first consumer of the process-wide image list.
    static FIRST: std::sync::Once = std::sync::Once::new();
    let mut initial = None;
    FIRST.call_once(|| initial = load_shell_icon(path));
    initial.or_else(|| load_shell_icon(path))
}
fn load_shell_icon(path: &Path) -> Option<Raster> {
    use windows::{Win32::UI::Controls::IImageList, core::Interface};
    let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    unsafe {
        let mut file = SHFILEINFOW::default();
        let list;
        if let Some(text) = path.to_str().filter(|s| s.starts_with("shell:AppsFolder")) {
            (list, file.iIcon) = app_icon_info(text)?;
        } else {
            list = SHGetFileInfoW(
                name.as_ptr(),
                0,
                &mut file,
                size_of::<SHFILEINFOW>() as u32,
                SHGFI_SYSICONINDEX,
            );
            if list == 0 {
                return None;
            }
            if path
                .extension()
                .is_some_and(|v| v.eq_ignore_ascii_case("lnk"))
                && let Some(id) = packaged_index(&name)
            {
                file.iIcon = id;
            }
        }
        for (kind, size) in [(SHIL_JUMBO, 256), (SHIL_EXTRALARGE, 48)] {
            let mut raw = null_mut();
            if SHGetImageList(kind as i32, &IImageList::IID as *const _ as _, &mut raw) < 0
                || raw.is_null()
            {
                continue;
            }
            let icons = IImageList::from_raw(raw);
            if let Ok(h) = icons.GetIcon(file.iIcon, 1) {
                let mut w = 0;
                let mut height = 0;
                let _ = icons.GetIconSize(&mut w, &mut height);
                let side = if w > 0 && w <= 512 { w } else { size };
                let im = render(h.0, side);
                DestroyIcon(h.0);
                if let Some(im) = im {
                    // Legacy resources can be a tiny icon in a transparent 256px tile.
                    if kind != SHIL_JUMBO
                        || im
                            .enumerate_pixels()
                            .any(|(x, y, p)| x > im.width() / 2 && y > im.height() / 2 && p[3] > 64)
                    {
                        return Some(im);
                    }
                }
            }
        }
        let h = windows_sys::Win32::UI::Controls::ImageList_GetIcon(list as _, file.iIcon, 1);
        if h.is_null() {
            return None;
        }
        let out = render(h, 32);
        DestroyIcon(h);
        out
    }
}
pub fn icon(path: &Path) -> Option<ColorImage> {
    let im = shell_icon(path)?;
    let im = scaled(&im, im.width().min(96));
    Some(ColorImage::from_rgba_premultiplied(
        [im.width() as usize; 2],
        im.as_raw(),
    ))
}
pub fn render(h: HICON, side: i32) -> Option<Raster> {
    let len = (side * side * 4) as usize;
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return None;
        }
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = side;
        info.bmiHeader.biHeight = -side;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let mut bits = null_mut();
        let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        let mut result = None;
        if !bmp.is_null() && !bits.is_null() {
            let old = SelectObject(dc, bmp);
            std::ptr::write_bytes(bits.cast::<u8>(), 0, len);
            if DrawIconEx(dc, 0, 0, h, side, side, 0, null_mut(), DI_NORMAL) != 0 {
                GdiFlush();
                let mut rgba = std::slice::from_raw_parts(bits.cast::<u8>(), len).to_vec();
                for p in rgba.chunks_exact_mut(4) {
                    p.swap(0, 2);
                }
                if rgba.chunks_exact(4).any(|p| p[3] > 0) {
                    result = Raster::from_raw(side as u32, side as u32, rgba);
                }
            }
            SelectObject(dc, old);
        }
        if !bmp.is_null() {
            DeleteObject(bmp);
        }
        DeleteDC(dc);

        result
    }
}
// DWM composites the live preview directly into our own window.
pub struct Preview {
    handle: isize,
}
impl Preview {
    pub fn register(dest: isize, src: isize) -> Option<Self> {
        use windows_sys::Win32::Graphics::Dwm::*;
        let mut handle = 0;
        if src != 0
            && dest != 0
            && unsafe { DwmRegisterThumbnail(dest as _, src as _, &mut handle) } >= 0
        {
            Some(Self { handle })
        } else {
            None
        }
    }
    pub fn show(&self, rect: eframe::egui::Rect, scale: f32) -> bool {
        use windows_sys::Win32::{
            Foundation::{RECT, SIZE},
            Graphics::Dwm::*,
        };
        let mut sz = SIZE::default();
        if unsafe { DwmQueryThumbnailSourceSize(self.handle, &mut sz) } < 0
            || sz.cx <= 0
            || sz.cy <= 0
        {
            return false;
        }
        let s = (rect.width() / sz.cx as f32).min(rect.height() / sz.cy as f32);
        let r = eframe::egui::Rect::from_center_size(
            rect.center(),
            eframe::egui::vec2(sz.cx as f32, sz.cy as f32) * s,
        );
        let props = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE,
            fVisible: 1,
            rcDestination: RECT {
                left: (r.left() * scale) as i32,
                top: (r.top() * scale) as i32,
                right: (r.right() * scale) as i32,
                bottom: (r.bottom() * scale) as i32,
            },
            ..Default::default()
        };
        unsafe { DwmUpdateThumbnailProperties(self.handle, &props) >= 0 }
    }
}
impl Drop for Preview {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::Graphics::Dwm::DwmUnregisterThumbnail(self.handle);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn extract() {
        let _apt = super::Apartment::enter();
        if let Some(crate::desktop::Entry {
            target: crate::desktop::Target::Shortcut(p),
            ..
        }) = super::shortcuts().first()
        {
            assert!(super::icon(p).is_some());
        }
    }
}
#[cfg(test)]
mod raster_tests {
    use super::*;
    #[test]
    fn explorer_icon_has_detail_and_keeps_alpha() {
        let _apt = Apartment::enter();
        let path = PathBuf::from(std::env::var_os("WINDIR").unwrap()).join("explorer.exe");
        let icon = shell_icon(&path).unwrap();
        println!("Explorer source: {}px", icon.width());
        assert!(icon.width() >= 48);
        for side in [32, 42, 51, 64, 84] {
            let out = scaled(&icon, side);
            assert_eq!(out.dimensions(), (side, side));
            assert!(out.pixels().all(|p| p.0[..3].iter().all(|&c| c <= p[3])));
            assert!(out.pixels().any(|p| p[3] > 192));
        }
    }
    #[test]
    #[ignore = "Local visual check with Windows Start menu shortcuts"]
    fn installed_icons() {
        let _apt = Apartment::enter();
        let mut sheet = Raster::from_pixel(12 * 78, 156, image::Rgba([233, 224, 216, 255]));
        let apps = crate::desktop::programs();
        for (n, name) in [
            "File Explorer",
            "Google Chrome",
            "Telegram",
            "ChatGPT-Codex",
            "Word",
            "Excel",
            "PowerPoint",
            "OneNote",
            "Microsoft Edge",
            "Git Bash",
            "Windows PowerShell",
            "Access",
        ]
        .iter()
        .enumerate()
        {
            if let Some(Entry {
                target: Target::Shortcut(path),
                ..
            }) = apps.iter().find(|e| e.title == *name)
                && let Some(im) = shell_icon(path)
            {
                println!("{name}: {}", im.width());
                for (j, side) in [42, 64].into_iter().enumerate() {
                    let pad = (78 - side) / 2;
                    for (x, y, p) in scaled(&im, side).enumerate_pixels() {
                        let [r, g, b, a] = p.0;
                        let bg =
                            |v: u8, t: u32| v.saturating_add(((255 - a as u32) * t / 255) as u8);
                        sheet.put_pixel(
                            n as u32 * 78 + x + pad,
                            j as u32 * 78 + y + pad,
                            image::Rgba([bg(r, 233), bg(g, 224), bg(b, 216), 255]),
                        );
                    }
                }
            }
        }
        sheet
            .save(std::env::temp_dir().join("tishte-icon-samples.png"))
            .unwrap();
    }
}
