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
pub fn shell_icon(path: &Path) -> Option<HICON> {
    let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // Shell owns the shortcut resolution. The returned HICON belongs to us.
    unsafe {
        let mut file = SHFILEINFOW::default();
        let list = SHGetFileInfoW(
            name.as_ptr(),
            0,
            &mut file,
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_SYSICONINDEX | SHGFI_LARGEICON,
        );
        if list == 0 {
            return None;
        }
        let h = windows_sys::Win32::UI::Controls::ImageList_GetIcon(list as _, file.iIcon, 1);
        if h.is_null() {
            return None;
        }
        Some(h)
    }
}
pub fn icon(path: &Path) -> Option<ColorImage> {
    let h = shell_icon(path)?;
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            DestroyIcon(h);
            return None;
        }
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = 32;
        info.bmiHeader.biHeight = -32;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let mut bits = null_mut();
        let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        let mut result = None;
        if !bmp.is_null() && !bits.is_null() {
            let old = SelectObject(dc, bmp);
            std::ptr::write_bytes(bits.cast::<u8>(), 0, 4096);
            if DrawIconEx(dc, 0, 0, h, 32, 32, 0, null_mut(), DI_NORMAL) != 0 {
                GdiFlush();
                let mut rgba = std::slice::from_raw_parts(bits.cast::<u8>(), 4096).to_vec();
                for p in rgba.chunks_exact_mut(4) {
                    p.swap(0, 2);
                }
                if rgba.chunks_exact(4).any(|p| p[3] > 0) {
                    result = Some(ColorImage::from_rgba_premultiplied([32, 32], &rgba));
                }
            }
            SelectObject(dc, old);
        }
        if !bmp.is_null() {
            DeleteObject(bmp);
        }
        DeleteDC(dc);
        DestroyIcon(h);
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
        if let Some(crate::desktop::Entry {
            target: crate::desktop::Target::Shortcut(p),
            ..
        }) = super::shortcuts().first()
        {
            assert!(super::icon(p).is_some());
        }
    }
}
