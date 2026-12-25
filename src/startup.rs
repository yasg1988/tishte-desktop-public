//! Per-user opt-in startup and one interactive shell per Windows session.
use std::{
    ffi::OsStr,
    io,
    os::windows::ffi::OsStrExt,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        System::{Registry::*, Threading::*},
        UI::WindowsAndMessaging::*,
    },
    core::{PCWSTR, w},
};

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const NAME: PCWSTR = w!("TishteDesktop");
const MUTEX: PCWSTR = w!(r"Local\TishteDesktop.Main.45AA779F");
const MARKER: PCWSTR = w!("TishteDesktop.MainWindow.45AA779F");
const MAX_COMMAND: usize = 260;

fn command(exe: &OsStr) -> io::Result<Vec<u16>> {
    let words: Vec<u16> = "\""
        .encode_utf16()
        .chain(exe.encode_wide())
        .chain("\" --startup\0".encode_utf16())
        .collect();
    if words.len() > MAX_COMMAND {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Слишком длинный путь для автозапуска Windows",
        ));
    }
    Ok(words)
}

fn registered() -> io::Result<Option<Vec<u16>>> {
    let mut words = vec![0_u16; MAX_COMMAND + 1];
    let mut bytes = size_of_val(words.as_slice()) as u32;
    // RegGetValueW reports byte counts, including the terminating NUL.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            NAME,
            RRF_RT_REG_SZ,
            null_mut(),
            words.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    match status {
        ERROR_FILE_NOT_FOUND => Ok(None),
        ERROR_SUCCESS if bytes.is_multiple_of(2) => {
            words.truncate(bytes as usize / 2);
            Ok(Some(words))
        }
        ERROR_SUCCESS => Err(io::Error::from(io::ErrorKind::InvalidData)),
        _ => Err(io::Error::from_raw_os_error(status as i32)),
    }
}

/// Checks the registration for this executable. Windows policy may still block sign-in apps.
pub fn enabled() -> io::Result<bool> {
    let expected = command(std::env::current_exe()?.as_os_str())?;
    Ok(registered()?.as_ref() == Some(&expected))
}

fn set_enabled(on: bool) -> io::Result<()> {
    let expected = command(std::env::current_exe()?.as_os_str())?;
    let before = registered()?;
    if let Some(value) = &before
        && value != &expected
    {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "Запись TishteDesktop уже занята другой командой автозапуска",
        ));
    }
    if before.is_some() == on {
        return Ok(());
    }
    let status = unsafe {
        if on {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN,
                NAME,
                REG_SZ,
                expected.as_ptr().cast(),
                size_of_val(expected.as_slice()) as u32,
            )
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME)
        }
    };
    if status != ERROR_SUCCESS && (on || status != ERROR_FILE_NOT_FOUND) {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    if registered()?.as_ref() != on.then_some(&expected) {
        return Err(io::Error::other(
            "Не удалось подтвердить изменение автозапуска",
        ));
    }
    Ok(())
}

pub fn install() -> io::Result<()> {
    set_enabled(true)
}

pub fn uninstall() -> io::Result<()> {
    set_enabled(false)
}

/// The HWND belongs to the shell. No object or pointer is allocated for this property.
pub fn mark_window(hwnd: isize) {
    if hwnd != 0 {
        unsafe {
            SetPropW(hwnd as HWND, MARKER, hwnd as HANDLE);
        }
    }
}

fn bring_forward() -> bool {
    unsafe extern "system" fn visit(hwnd: HWND, out: LPARAM) -> i32 {
        unsafe {
            if GetPropW(hwnd, MARKER) == hwnd {
                *(out as *mut HWND) = hwnd;
                return 0;
            }
        }
        1
    }
    let mut hwnd: HWND = null_mut();
    // EnumWindows invokes the callback synchronously, so the stack slot is valid.
    unsafe {
        EnumWindows(Some(visit), (&mut hwnd as *mut HWND) as LPARAM);
        if hwnd.is_null() {
            return false;
        }
        if IsIconic(hwnd) != 0 {
            ShowWindowAsync(hwnd, SW_RESTORE);
        } else if IsWindowVisible(hwnd) == 0 {
            ShowWindowAsync(hwnd, SW_SHOW);
        }
        if SetForegroundWindow(hwnd) == 0 {
            FlashWindow(hwnd, 1);
        }
    }
    true
}

/// Keep this guard alive on the UI thread for the lifetime of the event loop.
pub struct Instance(HANDLE);

impl Drop for Instance {
    fn drop(&mut self) {
        unsafe {
            ReleaseMutex(self.0);
            CloseHandle(self.0);
        }
    }
}

pub fn claim() -> io::Result<Option<Instance>> {
    let handle = unsafe { CreateMutexW(null(), 0, MUTEX) };
    if handle.is_null() {
        return Err(io::Error::last_os_error());
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    // Another copy may be between mutex acquisition and window creation.
    loop {
        match unsafe { WaitForSingleObject(handle, 60) } {
            WAIT_OBJECT_0 | WAIT_ABANDONED => return Ok(Some(Instance(handle))),
            WAIT_TIMEOUT => {
                if bring_forward() || Instant::now() >= deadline {
                    unsafe {
                        CloseHandle(handle);
                    }
                    return Ok(None);
                }
            }
            _ => {
                let err = io::Error::last_os_error();
                unsafe {
                    CloseHandle(handle);
                }
                return Err(err);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoted_startup_command() {
        let path = OsStr::new(r"C:\Новый ПК\Тиште.exe");
        let cmd = command(path).unwrap();
        assert_eq!(
            String::from_utf16(&cmd).unwrap(),
            "\"C:\\Новый ПК\\Тиште.exe\" --startup\0"
        );
    }

    #[test]
    fn run_never_truncates_a_long_path() {
        assert!(command(OsStr::new(&"я".repeat(MAX_COMMAND))).is_err());
    }
}
