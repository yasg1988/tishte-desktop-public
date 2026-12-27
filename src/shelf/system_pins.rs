//! Read-only view of Explorer's taskbar pins. Taskband is undocumented;
//! never treat the binary payload as a path or a command line.
use super::*;
use std::{
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    path::PathBuf,
};
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RegGetValueW};

fn folder() -> Option<PathBuf> {
    let base = PathBuf::from(std::env::var_os("APPDATA")?);
    base.is_absolute()
        .then(|| base.join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar"))
}

fn favorites() -> Option<Vec<u8>> {
    let read = |buffer, bytes: &mut u32| unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Taskband"),
            w!("Favorites"),
            RRF_RT_REG_BINARY,
            null_mut(),
            buffer,
            bytes,
        )
    };
    let mut bytes = 0;
    if read(null_mut(), &mut bytes) != ERROR_SUCCESS || bytes > 4 * 1024 * 1024 {
        return None;
    }
    let mut data = vec![0u8; bytes as usize];
    if read(data.as_mut_ptr().cast(), &mut bytes) != ERROR_SUCCESS {
        return None;
    }
    data.truncate(bytes as usize);
    Some(data)
}

pub(super) fn fingerprint() -> u64 {
    let mut hash = DefaultHasher::new();
    favorites().hash(&mut hash);
    folder()
        .and_then(|p| fs::metadata(p).ok()?.modified().ok())
        .hash(&mut hash);
    hash.finish()
}

fn shortcuts() -> Vec<Entry> {
    let Some(dir) = folder().and_then(|p| fs::read_dir(p).ok()) else {
        return vec![];
    };
    let mut links: Vec<_> = dir
        .flatten()
        .filter_map(|f| {
            let path = f.path();
            if !f.file_type().ok()?.is_file() || !path.extension()?.eq_ignore_ascii_case("lnk") {
                return None;
            }
            Some(Entry {
                title: path.file_stem()?.to_str()?.to_owned(),
                target: Target::Shortcut(path),
            })
        })
        .collect();
    links.sort_by_key(|e| e.title.to_lowercase());
    links
}

fn records(mut data: &[u8]) -> Option<Vec<&[u8]>> {
    let mut out = Vec::new();
    while !data.is_empty() && data != [0xff] {
        if data.first() != Some(&0) || out.len() >= 1024 {
            return None;
        }
        let len = u32::from_le_bytes(data.get(1..5)?.try_into().ok()?) as usize;
        if len == 0 {
            return None;
        }
        let (payload, tail) = data[5..].split_at_checked(len)?;
        out.push(payload);
        data = tail;
    }
    (!out.is_empty() || data == [0xff]).then_some(out)
}

fn valid_id(s: &str) -> bool {
    let Some((family, app)) = s.split_once('!') else {
        return false;
    };
    let Some((name, publisher)) = family.split_once('_') else {
        return false;
    };
    let safe = |t: &str| {
        t.split('.').all(|part| {
            !part.is_empty() && part.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
    };
    s.len() <= 128
        && (3..=50).contains(&name.len())
        && safe(name)
        && publisher.len() == 13
        && publisher
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        && app.starts_with(|c: char| c.is_ascii_alphabetic())
        && app.len() <= 64
        && safe(app)
}

fn packaged(id: &str) -> Option<Entry> {
    if !valid_id(id) {
        return None;
    }
    let uri = format!(r"shell:AppsFolder\{id}");
    crate::native::app_index(&uri)?;
    let (family, app) = id.split_once('!')?;
    let name = family.split_once('_')?.0.rsplit('.').next()?;
    let title = match family {
        "OpenAI.Codex_2p2nqsd0c76g0" => "Codex",
        "Microsoft.WindowsStore_8wekyb3d8bbwe" => "Microsoft Store",
        _ if app != "App" && app.len() > 3 => app,
        _ => name,
    };
    Some(Entry {
        title: title.to_owned(),
        target: Target::Shortcut(PathBuf::from(uri)),
    })
}

fn resolve(payload: &[u8], links: &[Entry]) -> Option<Entry> {
    // Shell items contain variable-length fields, including odd-byte offsets.
    let mut found = None;
    for skip in 0..=1 {
        let wide: Vec<_> = payload[skip..]
            .chunks_exact(2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .collect();
        for field in wide.split_inclusive(|&c| c == 0) {
            let Some(field) = field.strip_suffix(&[0]) else {
                continue;
            };
            if field.contains(&(b'!' as u16))
                && field.len() <= 128
                && let Ok(id) = String::from_utf16(field)
                && let Some(entry) = packaged(&id)
            {
                return Some(entry);
            }
            if field.len() < 5 || field.len() > 300 || field[field.len() - 4] != b'.' as u16 {
                continue;
            }
            // Some PIDLs prefix the leaf with binary metadata (e.g. Telegram).
            // Compare only against existing local leaf names, longest match first.
            let leaf = String::from_utf16_lossy(field).to_lowercase();
            if !leaf.ends_with(".lnk") {
                continue;
            }
            for link in links {
                let name = format!("{}.lnk", link.title.to_lowercase());
                if leaf.strip_suffix(&name).is_some_and(|prefix| {
                    prefix.is_empty() || (prefix.encode_utf16().count() <= 2 && !prefix.is_ascii())
                }) && found.is_none_or(|prev: &Entry| prev.title.len() < link.title.len())
                {
                    found = Some(link);
                }
            }
        }
    }
    found.cloned()
}

pub(super) fn load() -> Vec<Entry> {
    let links = shortcuts();
    let data = favorites().unwrap_or_default();
    let Some(fields) = records(&data) else {
        return links;
    };
    let mut result = Vec::new();
    for field in fields {
        if let Some(entry) = resolve(field, &links)
            && !result.contains(&entry)
        {
            result.push(entry);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn taskband_lengths_and_order() {
        let bytes = [0, 1, 0, 0, 0, 6, 0, 2, 0, 0, 0, 1, 2, 255];
        assert_eq!(records(&bytes), Some(vec![&bytes[5..6], &bytes[11..13]]));
        assert!(records(&bytes[..12]).is_none());
        assert!(records(&[1, 0, 0, 0, 0]).is_none());
        assert!(records(&[0, 255, 255, 255, 255]).is_none());
    }
    #[test]
    fn only_app_identifiers_and_known_shortcuts() {
        assert!(valid_id("OpenAI.Codex_2p2nqsd0c76g0!App"));
        assert!(valid_id("Microsoft.WindowsStore_8wekyb3d8bbwe!App"));
        for bad in [
            "../Codex_2p2nqsd0c76g0!App",
            "Codex_2p2nqsd0c76g0!App!X",
            "Codex_2p2nqsd0c76g0!App -arg",
            "Codex!App",
        ] {
            assert!(!valid_id(bad));
        }
        let mut bytes = vec![9];
        bytes.extend("Telegram.lnk\0".encode_utf16().flat_map(u16::to_le_bytes));
        assert!(resolve(&bytes, &[]).is_none());
        let link = Entry {
            title: "Telegram".into(),
            target: Target::Shortcut("Telegram.lnk".into()),
        };
        assert!(resolve(&bytes, std::slice::from_ref(&link)) == Some(link));
    }
    #[test]
    #[ignore = "Requires the interactive user's Explorer taskbar"]
    fn live_system_pins() {
        use windows::Win32::System::Com::{
            COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize,
        };
        let initialized = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
        let pins = load();
        if initialized {
            unsafe { CoUninitialize() };
        }
        eprintln!(
            "Taskbar: {:?}",
            pins.iter().map(|p| &p.title).collect::<Vec<_>>()
        );
        assert!(!pins.is_empty());
    }
}
