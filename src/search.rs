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

pub fn results<'a>(all: impl Iterator<Item = &'a Entry>, q: &str) -> Vec<&'a Entry> {
    let raw = q.trim().to_lowercase();
    let simple = fold(&raw);
    let other = fold(&flip(&raw));
    let mut found: Vec<_> = all
        .filter_map(|e| rank(&e.title, &raw, &simple, &other).map(|n| (n, e)))
        .collect();
    found.sort_by_key(|e| e.0);
    found.into_iter().map(|(_, e)| e).collect()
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
