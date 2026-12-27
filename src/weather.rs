//! Weather for Yoshkar-Ola. The demo never reads the cache or starts a network request.
use super::*;
use std::time::{SystemTime, UNIX_EPOCH};
const REFRESH: u64 = 15 * 60;
const MAX_AGE: u64 = 6 * 3600;
const RETRY: [u64; 5] = [10, 30, 60, 120, 300];
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn cache() -> Option<PathBuf> {
    preference().map(|p| p.with_file_name("weather-yoshkar-ola.json"))
}
fn valid(n: f64) -> bool {
    (-90.0..=65.0).contains(&n)
}
fn decode(bytes: &[u8], time: u64) -> Option<(u64, f64)> {
    let (stamp, n): (u64, f64) = serde_json::from_slice(bytes).ok()?;
    (valid(n) && time.checked_sub(stamp)? < MAX_AGE).then_some((stamp, n))
}
fn request() -> Option<f64> {
    use std::os::windows::process::CommandExt;
    let curl = PathBuf::from(std::env::var_os("SystemRoot")?).join(r"System32\curl.exe");
    let out=std::process::Command::new(curl)
 .creation_flags(0x08000000)
 .args(["-q","-fsS","--connect-timeout","5","--max-time","10","--max-filesize","65536",
 "https://api.open-meteo.com/v1/forecast?latitude=56.63&longitude=47.89&current=temperature_2m"]).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let n = v["current"]["temperature_2m"].as_f64()?;
    valid(n).then_some(n)
}
pub struct Weather {
    reading: Option<(u64, f64)>,
    next: u64,
    attempts: usize,
    pending: bool,
    demo: bool,
}
impl Weather {
    pub fn new(demo: bool) -> Self {
        let reading = if demo {
            Some((now(), -7.))
        } else {
            cache()
                .and_then(|p| fs::read(p).ok())
                .and_then(|bytes| decode(&bytes, now()))
        };
        Self {
            reading,
            next: 0,
            attempts: 0,
            pending: false,
            demo,
        }
    }
    fn begin(&mut self, time: u64, force: bool) -> bool {
        if self.demo || self.pending || (!force && self.next > time && self.next - time <= REFRESH)
        {
            return false;
        }
        self.pending = true;
        true
    }
    pub fn poll(
        &mut self,
        force: bool,
        tx: &std::sync::mpsc::Sender<system::Update>,
        ctx: &Context,
    ) {
        if !self.begin(now(), force) {
            return;
        }
        let tx = tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let value = request().map(|n| (now(), n));
            if let Some(pair) = value
                && let Some(path) = cache()
                && let Some(dir) = path.parent()
                && fs::create_dir_all(dir).is_ok()
                && let Ok(data) = serde_json::to_vec(&pair)
            {
                let temp = path.with_extension(format!("{}.tmp", std::process::id()));
                if fs::write(&temp, data).is_ok() {
                    let _ = fs::rename(temp, path);
                }
            }
            let _ = tx.send(system::Update::Weather(value));
            ctx.request_repaint();
        });
    }
    pub fn finish(&mut self, result: Option<(u64, f64)>) {
        self.complete(result, now());
    }
    fn complete(&mut self, result: Option<(u64, f64)>, time: u64) {
        self.pending = false;
        if let Some(pair) = result {
            self.reading = Some(pair);
            self.attempts = 0;
            self.next = pair.0 + REFRESH;
        } else {
            self.next = time + RETRY[self.attempts.min(RETRY.len() - 1)];
            self.attempts = self.attempts.saturating_add(1);
        }
    }
    fn recent(&self, time: u64) -> Option<(u64, f64)> {
        let (stamp, n) = self.reading?;
        let age = if self.demo {
            0
        } else {
            time.checked_sub(stamp)?
        };
        (age < MAX_AGE).then_some((age, n))
    }
    pub fn temperature(&self, l: usize) -> String {
        if let Some((_, n)) = self.recent(now()) {
            if n.round() == 0. {
                "0 °C".into()
            } else {
                format!("{n:+.0} °C")
            }
        } else if self.pending || self.attempts == 0 {
            "…".into()
        } else {
            ["Нет данных", "Увер уке", "Увер уке", "Мәгълүмат юк"][l].into()
        }
    }
    pub fn status(&self) -> String {
        if let Some((age, _)) = self.recent(now())
            && (age >= REFRESH || self.attempts > 0 || self.next == 0 && !self.demo)
        {
            return format!("Open-Meteo · {} мин  ↻", (age / 60).max(1));
        }
        if self.pending {
            "Open-Meteo   …".into()
        } else if self.attempts > 0 {
            format!("Open-Meteo   ↻ {} с", self.next.saturating_sub(now()))
        } else {
            "Open-Meteo   ↻".into()
        }
    }
    pub fn compact(&self, l: usize) -> String {
        let value = self.temperature(l);
        if let Some((age, _)) = self.recent(now())
            && (age >= REFRESH || self.attempts > 0)
        {
            format!("{value} · {} мин", (age / 60).max(1))
        } else {
            value
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retries_are_single_flight_and_keep_temperature() {
        let mut w = Weather {
            reading: None,
            next: 0,
            attempts: 0,
            pending: false,
            demo: false,
        };
        assert!(w.begin(1, false));
        assert!(!w.begin(2, true));
        w.complete(Some((5, -2.4)), 5);
        assert!(!w.begin(904, false));
        assert!(w.begin(905, false));
        w.complete(None, 906);
        assert_eq!(w.recent(907), Some((902, -2.4)));
        assert!(!w.begin(915, false));
        assert!(w.begin(916, false));
        w.complete(None, 920);
        assert_eq!(w.next, 950);
        assert!(w.begin(925, true));
        w.complete(Some((926, 3.)), 926);
        assert_eq!(w.attempts, 0);
        assert_eq!(w.recent(926 + MAX_AGE), None);
        assert!(!Weather::new(true).begin(1, true));
    }
    #[test]
    fn localized_age_and_retry() {
        let mut w = Weather::new(true);
        w.pending = false;
        w.attempts = 1;
        w.reading = None;
        w.next = now() + 60;
        assert!(w.status().ends_with(" с"));
        w.reading = Some((now() - REFRESH, 3.));
        assert!(w.status().contains(" мин"));
        for l in 0..4 {
            assert!(w.compact(l).ends_with(" мин"));
        }
    }
    #[test]
    fn rejects_bad_cache() {
        assert_eq!(decode(b"[100,-4.5]", 101), Some((100, -4.5)));
        for bytes in [b"[100,999]".as_slice(), b"[200,1]", b"broken"] {
            assert!(decode(bytes, 101).is_none());
        }
        assert!(decode(b"[0,1]", MAX_AGE).is_none());
    }
    #[test]
    #[ignore = "Explicit network check for Yoshkar-Ola"]
    fn live_weather() {
        assert!(request().is_some());
    }
}
