#[derive(Clone, Copy)]
pub struct Words {
    pub code: &'static str,
    pub name: &'static str,
    pub search: &'static str,
    pub windows: &'static str,
    pub apps: &'static str,
    pub empty: &'static str,
    pub open: &'static str,
    pub close: &'static str,
    pub music: &'static str,
    pub error: &'static str,
}
pub const LANGS: [Words; 4] = [
    Words {
        code: "ru",
        name: "Русский",
        search: "Поиск окон и программ",
        windows: "Окна",
        apps: "Программы",
        empty: "Ничего не найдено",
        open: "Открыть",
        close: "Закрыть",
        music: "Музыка",
        error: "Не удалось открыть",
    },
    Words {
        code: "mhr",
        name: "Олык марий",
        search: "Кычалмаш",
        windows: "Окна-влак",
        apps: "Программе-влак",
        empty: "Нимат мумо огыл",
        open: "Почаш",
        close: "Петыраш",
        music: "Муро",
        error: "Почын кертме огыл",
    },
    Words {
        code: "mrj",
        name: "Кырык мары",
        search: "Кӹчӓлмӓш",
        windows: "Окнавлӓ",
        apps: "Программӹвлӓ",
        empty: "Нимат мӱлдӹ",
        open: "Пачаш",
        close: "Питӹрӓш",
        music: "Мыры",
        error: "Пачаш ӹш ли",
    },
    Words {
        code: "tt",
        name: "Татарча",
        search: "Тәрәзәләр һәм кушымталар эзләү",
        windows: "Тәрәзәләр",
        apps: "Кушымталар",
        empty: "Берни дә табылмады",
        open: "Ачу",
        close: "Ябу",
        music: "Музыка",
        error: "Ачып булмады",
    },
];

pub fn index(code: &str) -> usize {
    LANGS
        .iter()
        .position(|l| l.code == code.trim())
        .unwrap_or(0)
}

// An alternative search key only. Always display the original spelling.
pub fn fold(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'ӓ' => 'а',
            'ӹ' => 'ы',
            'ӧ' => 'о',
            'ӱ' => 'у',
            'ҥ' => 'н',
            'ё' => 'е',
            'ә' => 'а',
            'ө' => 'о',
            'ү' => 'у',
            'ң' => 'н',
            'җ' => 'ж',
            'һ' => 'х',
            _ => c,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn languages() {
        for (i, l) in LANGS.iter().enumerate() {
            assert_eq!(index(l.code), i);
            for t in [
                l.name, l.search, l.windows, l.apps, l.empty, l.open, l.close, l.music, l.error,
            ] {
                assert!(!t.is_empty());
            }
        }
        assert_eq!(index("other"), 0);
    }
    #[test]
    fn national_letters() {
        assert_eq!(fold("Кӹчӓлмӓш"), "кычалмаш");
        assert_eq!(fold("Тӱҥ"), "тун");
        assert_eq!(fold("Тәрәзә"), "тараза");
    }
}
