//! GitHub stable releases only. Download after consent, preserve Windows origin marking.
use super::*;
use std::{
    io::Read,
    os::windows::process::CommandExt,
    path::Path,
    process::Command,
    sync::mpsc::{self, Receiver},
};
use windows_sys::Win32::Security::Cryptography::*;
const API: &str = "https://api.github.com/repos/yasg1988/tishte-desktop-public/releases/latest";
const REPO: &str = "https://github.com/yasg1988/tishte-desktop-public/releases/download";
#[derive(Debug, Clone)]
pub struct Release {
    pub tag: String,
    hash: String,
    len: u64,
}
#[derive(Default)]
pub enum State {
    #[default]
    Idle,
    Checking,
    Current,
    Available(Release),
    Downloading,
    Ready(PathBuf),
    Error,
}
fn version(v: &str) -> Option<[u32; 3]> {
    let fields = v
        .trim_start_matches('v')
        .split('.')
        .map(|n| {
            if n.bytes().all(|x| x.is_ascii_digit()) {
                n.parse().ok()
            } else {
                None
            }
        })
        .collect::<Option<Vec<_>>>()?;
    fields.try_into().ok()
}
fn parse(bytes: &[u8]) -> Option<State> {
    let v: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    if v["draft"] != false || v["prerelease"] != false {
        return None;
    }
    let tag = v["tag_name"].as_str()?;
    let parsed = version(tag)?;
    if tag != format!("v{}.{}.{}", parsed[0], parsed[1], parsed[2]) {
        return None;
    }
    let current = version(env!("CARGO_PKG_VERSION").split('-').next()?)?;
    if parsed < current || (parsed == current && !env!("CARGO_PKG_VERSION").contains('-')) {
        return Some(State::Current);
    }
    let asset = v["assets"]
        .as_array()?
        .iter()
        .find(|a| a["name"] == "Tishte-Setup.exe")?;
    let hash = asset["digest"].as_str()?.strip_prefix("sha256:")?;
    let len = asset["size"].as_u64()?;
    if hash.len() != 64
        || !hash.bytes().all(|c| c.is_ascii_hexdigit())
        || !(1..=300_000_000).contains(&len)
    {
        return None;
    }
    Some(State::Available(Release {
        tag: tag.into(),
        hash: hash.to_ascii_lowercase(),
        len,
    }))
}
fn curl() -> Option<Command> {
    let mut cmd =
        Command::new(PathBuf::from(std::env::var_os("SystemRoot")?).join(r"System32\curl.exe"));
    cmd.creation_flags(0x08000000).args([
        "-q",
        "-fsS",
        "--proto",
        "=https",
        "--connect-timeout",
        "8",
        "-A",
        "Tishte-Desktop",
    ]);
    Some(cmd)
}
fn check() -> Option<State> {
    let out = curl()?
        .args(["--max-time", "16", "--max-filesize", "1048576", API])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    parse(&out.stdout)
}
fn digest(path: &Path) -> Option<String> {
    struct Hash(BCRYPT_HASH_HANDLE);
    impl Drop for Hash {
        fn drop(&mut self) {
            unsafe {
                BCryptDestroyHash(self.0);
            }
        }
    }
    let mut input = fs::File::open(path).ok()?;
    let mut h = std::ptr::null_mut();
    let mut out = [0u8; 32];
    let mut buf = [0; 32768];
    unsafe {
        if BCryptCreateHash(
            BCRYPT_SHA256_ALG_HANDLE,
            &mut h,
            std::ptr::null_mut(),
            0,
            std::ptr::null(),
            0,
            0,
        ) != 0
        {
            return None;
        }
        let hash = Hash(h);
        loop {
            let n = input.read(&mut buf).ok()?;
            if n == 0 {
                break;
            }
            if BCryptHashData(hash.0, buf.as_ptr(), n as u32, 0) != 0 {
                return None;
            }
        }
        if BCryptFinishHash(hash.0, out.as_mut_ptr(), 32, 0) != 0 {
            return None;
        }
    }
    Some(out.iter().map(|b| format!("{b:02x}")).collect())
}
fn download(r: Release) -> Option<State> {
    let dir = preference()?.with_file_name("updates");
    fs::create_dir_all(&dir).ok()?;
    let tmp = dir.join(format!("{}-{}.part", r.tag, std::process::id()));
    let path = dir.join(format!("Tishte-Setup-{}.exe", r.tag));
    let url = format!("{REPO}/{}/Tishte-Setup.exe", r.tag);
    let result = curl()?
        .args([
            "-L",
            "--proto-redir",
            "=https",
            "--max-time",
            "600",
            "--max-filesize",
            "300000000",
            "-o",
        ])
        .arg(&tmp)
        .arg(&url)
        .output()
        .ok()?;
    if !result.status.success()
        || fs::metadata(&tmp).ok()?.len() != r.len
        || digest(&tmp)? != r.hash
    {
        let _ = fs::remove_file(tmp);
        return None;
    }
    let mut mark = tmp.as_os_str().to_owned();
    mark.push(":Zone.Identifier");
    fs::write(
        mark,
        format!("[ZoneTransfer]\r\nZoneId=3\r\nHostUrl={url}\r\n"),
    )
    .ok()?;
    fs::rename(tmp, &path).ok()?;
    Some(State::Ready(path))
}
#[derive(Default)]
pub struct Updater {
    pub state: State,
    rx: Option<Receiver<State>>,
    pub auto: bool,
    next: Option<Instant>,
    pub notify: bool,
}
impl Updater {
    pub fn start(&mut self, r: Option<Release>, ctx: &Context) {
        if self.rx.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let ctx = ctx.clone();
        self.state = if r.is_some() {
            State::Downloading
        } else {
            State::Checking
        };
        self.next = Some(Instant::now() + Duration::from_secs(86400));
        std::thread::spawn(move || {
            let result = match r {
                Some(r) => download(r),
                None => check(),
            };
            let _ = tx.send(result.unwrap_or(State::Error));
            ctx.request_repaint();
        });
    }
    pub fn poll(&mut self, ctx: &Context) {
        if let Some(rx) = &self.rx
            && let Ok(state) = rx.try_recv()
        {
            self.notify = matches!(state, State::Available(_) | State::Ready(_));
            self.state = state;
            self.rx = None;
        }
        if self.auto
            && self.next.is_none_or(|t| Instant::now() >= t)
            && !matches!(self.state, State::Ready(_))
        {
            self.start(None, ctx);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn releases() {
        let mut data = serde_json::json!({"draft":false,"prerelease":false,"tag_name":"v0.6.2"});
        assert!(matches!(
            parse(data.to_string().as_bytes()),
            Some(State::Current)
        ));
        data["tag_name"] = format!("v{}", env!("CARGO_PKG_VERSION")).into();
        if !env!("CARGO_PKG_VERSION").contains('-') {
            assert!(matches!(
                parse(data.to_string().as_bytes()),
                Some(State::Current)
            ));
        }
        data["tag_name"] = "v99.0.1".into();
        assert!(parse(data.to_string().as_bytes()).is_none());
        data["assets"] = serde_json::json!([{"name":"Tishte-Setup.exe","size":2048,"digest":format!("sha256:{}","a".repeat(64))}]);
        assert!(matches!(
            parse(data.to_string().as_bytes()),
            Some(State::Available(_))
        ));
        data["tag_name"] = "v99.0.1/../".into();
        assert!(parse(data.to_string().as_bytes()).is_none());
    }
    #[test]
    fn sha() {
        let p = std::env::temp_dir().join(format!("tishte-{}-test.sha", std::process::id()));
        fs::write(&p, b"abc").unwrap();
        assert_eq!(
            digest(&p).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        fs::remove_file(p).unwrap();
    }
}
