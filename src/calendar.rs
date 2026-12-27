use super::*;
use windows_sys::Win32::{Foundation::SYSTEMTIME, System::SystemInformation::GetLocalTime};
#[derive(Clone, Copy)]
pub struct Month {
    year: i32,
    month: i32,
}
pub fn today() -> SYSTEMTIME {
    let mut t = SYSTEMTIME::default();
    unsafe { GetLocalTime(&mut t) };
    t
}
impl Month {
    pub fn current() -> Self {
        let t = today();
        Self {
            year: t.wYear.into(),
            month: t.wMonth.into(),
        }
    }
    fn offset(&self) -> i32 {
        let y = self.year - i32::from(self.month <= 2);
        let m = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4][(self.month - 1) as usize];
        (y + y / 4 - y / 100 + y / 400 + m) % 7
    }
    fn days(&self) -> i32 {
        match self.month {
            2 if self.year % 400 == 0 || (self.year % 4 == 0 && self.year % 100 != 0) => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        }
    }
    fn step(&mut self, by: i32) {
        let n = (self.year * 12 + self.month - 1 + by).clamp(1900 * 12, 2101 * 12 - 1);
        self.year = n / 12;
        self.month = n % 12 + 1;
    }
    pub fn draw(&mut self, ui: &mut Ui, lang: usize) {
        let t = today();
        let p = ui.painter().clone();
        let r = |x, y, w, h| Rect::from_min_size(pos2(x, y), vec2(w, h));
        if tile(ui, r(24., 231., 40., 33.), "prev", "‹", false).clicked() {
            self.step(-1);
        }
        if tile(
            ui,
            r(72., 231., 256., 33.),
            "month",
            &format!("{:02}  /  {}", self.month, self.year),
            false,
        )
        .clicked()
        {
            *self = Self::current();
        }
        if tile(ui, r(336., 231., 40., 33.), "next", "›", false).clicked() {
            self.step(1);
        }
        let names = [
            "Пн Вт Ср Чт Пт Сб Вс",
            "Шч Кш Вр Из Кг Шм Рш",
            "Ша Кы Вӹ Из Ко Ку Ру",
            "Дш Сш Чш Пҗ Җм Шм Як",
        ];
        for (i, name) in names[lang].split_whitespace().enumerate() {
            label(
                &p,
                pos2(50. + i as f32 * 50., 284.),
                Align2::CENTER_CENTER,
                name,
                13.,
                MUTED,
            );
        }
        for d in 1..=self.days() {
            let n = self.offset() + d - 1;
            let center = pos2(50. + (n % 7) as f32 * 50., 312. + (n / 7) as f32 * 29.);
            let selected =
                self.year == t.wYear as i32 && self.month == t.wMonth as i32 && d == t.wDay as i32;
            if selected {
                p.circle_filled(center, 14., MINT);
            }
            label(
                &p,
                center,
                Align2::CENTER_CENTER,
                &d.to_string(),
                14.,
                if selected {
                    PANEL
                } else if n % 7 >= 5 {
                    MINT
                } else {
                    INK
                },
            );
        }
        for (i, (name, url)) in [
            ("Тиште Git", "https://git.yasg.ru/"),
            ("GitHub", "https://github.com/"),
            ("ChatGPT", "https://chatgpt.com/"),
            (
                ["Перевод", "Кусарымаш", "Кусарымаш", "Тәрҗемә"][lang],
                "https://translate.yandex.ru/",
            ),
        ]
        .iter()
        .enumerate()
        {
            if tile(
                ui,
                r(401., 231. + i as f32 * 48., 244., 40.),
                ("site", i),
                &format!("{name}  ↗"),
                false,
            )
            .on_hover_text(*url)
            .clicked()
            {
                ui.ctx().open_url(OpenUrl::new_tab(*url));
            }
        }
        let letters = ["Ё Ӓ Ӧ Ӱ Ӹ Ҥ", "Ӧ Ӱ Ҥ", "Ӓ Ӧ Ӱ Ӹ", "Ә Ө Ү Җ Ң Һ"][lang];
        for (i, c) in letters.split_whitespace().enumerate() {
            if tile(
                ui,
                r(401. + i as f32 * 41., 426., 38., 36.),
                ("letter", i),
                c,
                false,
            )
            .on_hover_text("Ctrl + V")
            .clicked()
            {
                ui.ctx().copy_text(if ui.input(|s| s.modifiers.shift) {
                    c.into()
                } else {
                    c.to_lowercase()
                });
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn date_grid() {
        let mut m = Month {
            year: 2024,
            month: 2,
        };
        assert_eq!((m.offset(), m.days()), (3, 29));
        m.step(-2);
        assert_eq!((m.year, m.month), (2023, 12));
        m.step(1);
        assert_eq!(m.offset(), 0);
        assert_eq!(
            Month {
                year: 2100,
                month: 2
            }
            .days(),
            28
        );
        assert_eq!(
            Month {
                year: 2000,
                month: 2
            }
            .days(),
            29
        );
    }
}
