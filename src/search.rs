use crate::{desktop::Entry, lang::fold};

fn flip(s: &str) -> String {
    const LAT: &str = "\u{60}qwertyuiop[]asdfghjkl;'zxcvbnm,./";
    const CYR: &str = "ёйцукенгшщзхъфывапролджэячсмитьбю.";
    let (from, to) = if s.chars().any(|c| c.is_ascii_alphabetic()) {
        (LAT, CYR)
    } else {
        (CYR, LAT)
    };
    s.chars()
        .map(|c| {
            from.chars()
                .position(|ch| ch == c)
                .and_then(|i| to.chars().nth(i))
                .unwrap_or(c)
        })
        .collect()
}
fn rank(title: &str, raw: &str, simple: &str, other: &str) -> Option<u8> {
    let t = title.to_lowercase();
    if t == raw {
        return Some(0);
    }
    if t.starts_with(raw) {
        return Some(1);
    }
    if t.contains(raw) {
        return Some(2);
    }
    let t = fold(&t);
    if t.contains(simple) {
        return Some(3);
    }
    if t.contains(other) {
        return Some(4);
    }
    None
}

pub fn results<'a>(
    language: usize,
    all: impl Iterator<Item = &'a Entry>,
    q: &str,
) -> Vec<&'a Entry> {
    let raw = q.trim().to_lowercase();
    let simple = fold(&raw);
    let other = fold(&flip(&raw));
    let mut found: Vec<_> = all
        .filter_map(|e| {
            let score = |s: &str| rank(s, &raw, &simple, &other);
            let n = if raw.is_empty() {
                Some(0)
            } else {
                [
                    &e.title[..],
                    crate::lang::caption(e, 0),
                    match &e.target {
                        Target::Shortcut(p) => p.file_stem().and_then(|s| s.to_str()).unwrap_or(""),
                        _ => "",
                    },
                    crate::lang::caption(e, language),
                    crate::lang::role(e, language),
                    crate::lang::role(e, 0),
                    if matches!(e.target, Target::Shortcut(_)) {
                        aliases(&e.title)
                    } else {
                        ""
                    },
                ]
                .into_iter()
                .filter_map(score)
                .min()
            };
            n.map(|n| (n, e))
        })
        .collect();
    found.sort_by_key(|e| e.0);
    found.into_iter().map(|(_, e)| e).collect()
}
mod index;
use crate::desktop::Target;
pub use index::{Files, validate};

fn local_meta(m: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_REPARSE_POINT,
        FILE_ATTRIBUTE_SYSTEM,
    };
    m.file_attributes()
        & (FILE_ATTRIBUTE_REPARSE_POINT
            | FILE_ATTRIBUTE_OFFLINE
            | FILE_ATTRIBUTE_HIDDEN
            | FILE_ATTRIBUTE_SYSTEM)
        == 0
}
pub fn allowed(p: &std::path::Path) -> bool {
    matches!(
        p.extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str(),
        "docx"
            | "xlsx"
            | "pptx"
            | "pdf"
            | "txt"
            | "md"
            | "odt"
            | "ods"
            | "rtf"
            | "csv"
            | "png"
            | "jpg"
            | "jpeg"
    )
}
pub fn command(q: &str, l: usize) -> Option<Entry> {
    let (title, url) = match q.trim().to_lowercase().as_str() {
        "скрин"
        | "скриншот"
        | "снимок экрана"
        | "screenshot"
        | "snip"
        | "экран сурет"
        | "экран сӱрет"
        | "экран рәсеме" => (
            [
                "Снимок экрана",
                "Экран сурет",
                "Экран сӱрет",
                "Экран рәсеме",
            ][l],
            "ms-screenclip:",
        ),
        "настройки" | "параметры" | "settings" | "келыштарымаш" | "келӹштӓрӹмӓш" | "көйләүләр" => {
            (
                [
                    "Параметры Windows",
                    "Windows келыштарымаш",
                    "Windows келӹштӓрӹмӓш",
                    "Windows көйләүләре",
                ][l],
                "ms-settings:",
            )
        }
        _ => return None,
    };
    Some(Entry {
        title: title.into(),
        target: Target::Shortcut(url.into()),
    })
}
fn aliases(name: &str) -> &'static str {
    match name {
        "Word" | "Microsoft Word" => "ворд",
        "Excel" | "Microsoft Excel" => "эксель эксэл ексель",
        "PowerPoint" | "Microsoft PowerPoint" => "пауэрпоинт поверпоинт презентации",
        "Telegram" | "Telegram Desktop" => "телеграм телега",
        "Google Chrome" | "Chrome" => "хром гугл",
        "Microsoft Edge" | "Edge" => "эдж",
        "ChatGPT-Codex" | "Codex" => "кодекс",
        "ChatGPT" => "чатгпт чат гпт",
        "Visual Studio Code" => "vscode вс код",
        "Outlook" => "аутлук",
        _ => "",
    }
}
struct Parser<'a>(&'a [u8]);
impl Parser<'_> {
    fn peek(&mut self) -> Option<u8> {
        while self.0.first().is_some_and(u8::is_ascii_whitespace) {
            self.0 = &self.0[1..];
        }
        self.0.first().copied()
    }
    fn expr(&mut self, min: u8, depth: u8) -> Option<f64> {
        if depth > 20 {
            return None;
        }
        let mut x = match self.peek()? {
            b'(' => {
                self.0 = &self.0[1..];
                let n = self.expr(0, depth + 1)?;
                if self.peek()? != b')' {
                    return None;
                }
                self.0 = &self.0[1..];
                n
            }
            sign @ (b'-' | b'+') => {
                self.0 = &self.0[1..];
                self.expr(3, depth + 1)? * if sign == b'-' { -1. } else { 1. }
            }
            _ => {
                let n = self
                    .0
                    .iter()
                    .take_while(|&&c| c.is_ascii_digit() || c == b'.')
                    .count();
                let v = std::str::from_utf8(&self.0[..n])
                    .ok()?
                    .parse::<f64>()
                    .ok()?;
                self.0 = &self.0[n..];
                v
            }
        };
        while let Some(c) = self.peek() {
            let p = match c {
                b'+' | b'-' => 1,
                b'*' | b'/' => 2,
                _ => break,
            };
            if p < min {
                break;
            }
            self.0 = &self.0[1..];
            let y = self.expr(p + 1, depth + 1)?;
            x = match c {
                b'+' => x + y,
                b'-' => x - y,
                b'*' => x * y,
                _ => x / y,
            };
            if !x.is_finite() {
                return None;
            }
        }
        Some(x)
    }
}
pub fn calculate(input: &str) -> Option<String> {
    let q = input.trim();
    if q.len() > 160 || !(q.starts_with('=') || q.chars().skip(1).any(|c| "+-*/×÷".contains(c))) {
        return None;
    }
    let s = q
        .trim_start_matches('=')
        .replace(',', ".")
        .replace('×', "*")
        .replace('÷', "/");
    let mut p = Parser(s.as_bytes());
    let n = p.expr(0, 0)?;
    if p.peek().is_some() || !n.is_finite() {
        return None;
    }
    Some(if n == 0. {
        "0".into()
    } else if !(1e-9..1e14).contains(&n.abs()) {
        format!("{n:e}")
    } else {
        format!("{n:.12}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    })
}
#[cfg(test)]
mod smart_tests {
    use super::*;
    #[test]
    fn document_allowlist() {
        for name in [
            "file.exe",
            "file.exe.lnk",
            "fake.pdf.ps1",
            "cmd.bat",
            "file.url",
            "test.hta",
            "app.scr",
            "drop.cmd",
            "unknown",
        ] {
            assert!(!allowed(std::path::Path::new(name)));
        }
        for name in ["text.DOCX", "test.PDF", "report.xlsx"] {
            assert!(allowed(std::path::Path::new(name)));
        }
    }
    #[test]
    fn expressions() {
        for (q, n) in [
            ("15400 * 1.2", "18480"),
            ("-(2+3)*4", "-20"),
            ("0,1 + 0,2", "0.3"),
            ("3+4*5", "23"),
            ("10/2/5", "1"),
        ] {
            assert_eq!(calculate(q).as_deref(), Some(n));
        }
        for q in ["1 / 0", "монитор 23", "2+", "1 + chrome", "2 + 2)", "2 2+1"] {
            assert!(calculate(q).is_none());
        }
    }
    #[test]
    fn shortcuts() {
        let app = Entry {
            title: "Word".into(),
            target: Target::Shortcut("word.lnk".into()),
        };
        assert_eq!(results(0, [&app].into_iter(), "ворд").len(), 1);
        assert!(command("настройки", 0).is_some());
        assert!(command("скрин", 0).is_some());
        assert!(command("скрин & test", 0).is_none());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn layouts() {
        assert_eq!(flip("nbint"), "тиште");
        assert_eq!(flip("сркщьу"), "chrome");
        assert_eq!(flip("qwerty 2026"), "йцукен 2026");
    }
    #[test]
    fn precedence() {
        assert_eq!(rank("тӹштӹ", "тышты", "тышты", "nsins"), Some(3));
        assert_eq!(rank("Тышты", "тышты", "тышты", "nsins"), Some(0));
    }
}
#[test]
fn language_changes_do_not_rename_targets() {
    use crate::{desktop::Target, lang};
    let e = Entry {
        title: "File Explorer".into(),
        target: Target::Shortcut("explorer.lnk".into()),
    };
    let w = Entry {
        title: "Блокнот".into(),
        target: Target::Window(42),
    };
    for (l, name) in ["Проводник", "Файл-влак", "Файлвлӓ", "Файллар"]
        .iter()
        .enumerate()
    {
        assert_eq!(lang::caption(&e, l), *name);
        assert_eq!(lang::caption(&w, l), "Блокнот");
        for q in [*name, "Explorer"] {
            let hit = results(l, std::iter::once(&e), q);
            assert_eq!(hit.len(), 1);
            assert!(hit[0].target == e.target);
        }
    }
}

#[test]
fn search_local_shell_labels_and_raw_aliases() {
    let e = Entry {
        title: "Оптимизация дисков".into(),
        target: Target::Shortcut("dfrgui.lnk".into()),
    };
    for l in 0..4 {
        for q in ["dfrgui", "Оптимизация дисков", crate::lang::caption(&e, l)] {
            assert_eq!(results(l, std::iter::once(&e), q).len(), 1);
        }
    }
}
