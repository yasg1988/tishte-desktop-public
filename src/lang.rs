#[derive(Clone, Copy)]
pub struct Words {
    pub calendar: &'static str,
    pub pins: &'static str,
    pub widgets: &'static str,
    pub bar: &'static str,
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
        pins: "Избранное",
        widgets: "Виджеты",
        bar: "Панель",
        calendar: "Календарь",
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
        pins: "Келшыше",
        widgets: "Виджет-влак",
        bar: "Панель",
        calendar: "Календарь",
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
        pins: "Келшӹшӹ",
        widgets: "Виджетвлӓ",
        bar: "Панель",
        calendar: "Календарь",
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
        pins: "Сайланган",
        widgets: "Виджетлар",
        bar: "Такта",
        calendar: "Календарь",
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

pub fn keyboard_id() -> u16 {
    use windows_sys::Win32::UI::{
        Input::KeyboardAndMouse::GetKeyboardLayout,
        WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId},
    };
    unsafe {
        let window = GetForegroundWindow();
        if window.is_null() {
            return 0;
        }
        let thread = GetWindowThreadProcessId(window, std::ptr::null_mut());
        if thread == 0 {
            return 0;
        }
        GetKeyboardLayout(thread) as usize as u16
    }
}
pub fn keyboard_code(id: u16) -> String {
    if id == 0 {
        return "–".into();
    }
    let mut name = [0u16; 85];
    let n = unsafe {
        windows_sys::Win32::Globalization::LCIDToLocaleName(id.into(), name.as_mut_ptr(), 85, 0)
    };
    if n <= 1 {
        return "–".into();
    }
    let tag = String::from_utf16_lossy(&name[..n as usize - 1]);
    tag.split('-').next().unwrap_or("–").to_ascii_uppercase()
}
#[test]
fn keyboard_locale_codes() {
    assert_eq!(keyboard_code(0x419), "RU");
    assert_eq!(keyboard_code(0x409), "EN");
    assert_eq!(keyboard_code(0x444), "TT");
    assert_eq!(keyboard_code(0), "–");
}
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

use crate::desktop::{Entry, Target};

pub fn weekday(day: u16, lang: usize) -> &'static str {
    [
        "Воскресенье Понедельник Вторник Среда Четверг Пятница Суббота",
        "Рушарня Шочмо Кушкыжмо Вӱргече Изарня Кугарня Шуматкече",
        "Рушӓрня Шачмы Кышкыжмы Вӹргечӹ Изӓрня Когарня Кукшыгечӹ",
        "Якшәмбе Дүшәмбе Сишәмбе Чәршәмбе Пәнҗешәмбе Җомга Шимбә",
    ][lang]
        .split_whitespace()
        .nth(day as usize)
        .unwrap_or("")
}

// Only translate recognised shortcut captions. Never rewrite a user's document or window title.
mod start;
pub fn folder_label(name: &str, language: usize) -> &str {
    start::label(name, language)
}
pub fn caption(e: &Entry, l: usize) -> &str {
    if matches!(e.target, Target::Window(_)) {
        return &e.title;
    }
    match e.title.as_str() {
        "Проводник" | "File Explorer" | "Windows Explorer" => {
            ["Проводник", "Файл-влак", "Файлвлӓ", "Файллар"][l]
        }
        "WindowsNotepad" | "Notepad" | "Блокнот" => {
            ["Блокнот", "Возымаш", "Сирӹмӓш", "Язмалар"][l]
        }
        "WindowsCalculator" | "Калькулятор" | "Calculator" => {
            ["Калькулятор", "Шотлымаш", "Шотлымаш", "Исәпләгеч"][l]
        }
        "Параметры" | "Настройки" | "Settings" => {
            ["Параметры", "Келыштарымаш", "Келӹштӓрӹмӓш", "Көйләүләр"][l]
        }
        "Task Manager" | "Диспетчер задач" => [
            "Диспетчер задач",
            "Задача-влак",
            "Задачавлӓ",
            "Биремнәр диспетчеры",
        ][l],
        "Command Prompt" | "Командная строка" => [
            "Командная строка",
            "Команде корно",
            "Команды корны",
            "Команда юлы",
        ][l],
        "Ножницы" | "Snipping Tool" => {
            ["Ножницы", "Экран сурет", "Экран сӱрет", "Экран рәсеме"][l]
        }
        "Календарь" | "Calendar" => LANGS[l].calendar,
        "Фотографии" | "Photos" => {
            ["Фотографии", "Сурет-влак", "Сӱретвлӓ", "Рәсемнәр"][l]
        }
        "Деинсталлировать Telegram" | "Uninstall Telegram" => [
            "Удалить Telegram",
            "Telegram кораҥдаш",
            "Telegram караҥдаш",
            "Telegram бетерү",
        ][l],
        "Skype для бизнеса" | "Skype for Business" => [
            "Skype для бизнеса",
            "Паша верч Skype",
            "Паша верц Skype",
            "Эш өчен Skype",
        ][l],
        "Диспетчер записи Skype для бизнеса" => [
            "Записи Skype",
            "Skype возымаш-влак",
            "Skype сирӹмӓшвлӓ",
            "Skype язмалары",
        ][l],
        "Журнал телеметрии Office" => [
            "Журнал телеметрии Office",
            "Office телеметрий журнал",
            "Office телеметри журнал",
            "Office телеметрия журналы",
        ][l],
        "Языковые параметры Office" => [
            "Языки Office",
            "Office йылме",
            "Office йӹлмӹ",
            "Office теле",
        ][l],
        "WinStore.App" => "Microsoft Store",
        "Microsoft Edge" => "Edge",
        "Google Chrome" => "Chrome",
        "Windows PowerShell" => "PowerShell",
        "ChatGPT-Codex" => "Codex",
        s => start::label(s, l),
    }
}
pub fn product_role(name: &str, l: usize) -> &'static str {
    match name {
        "Git" | "Git GUI" => [
            "Версии кода",
            "Код версий-влак",
            "Код версивлӓ",
            "Код версияләре",
        ][l],
        "OpenAI" | "ChatGPT" => [
            "Нейросети",
            "Нейросеть-влак",
            "Нейросетьвлӓ",
            "Нейрочелтәрләр",
        ][l],
        "Telegram Desktop" => ["Сообщения", "Каласымаш", "Увервлӓ", "Хәбәрләр"][l],
        "Visual Studio" | "Visual Studio 2026" | "VC" => [
            "Разработка",
            "Программ ыштымаш",
            "Программ ыштымаш",
            "Программа ясау",
        ][l],
        "Git CMD"
        | "Git Bash"
        | "Windows PowerShell"
        | "Windows PowerShell (x86)"
        | "PowerShell"
        | "Terminal"
        | "Терминал" => ["Команды", "Команде-влак", "Командывлӓ", "Командалар"][l],
        "Application Verifier (X64)"
        | "Application Verifier (X86)"
        | "Application Verifier (WOW)" => [
            "Проверка программ",
            "Программ тергымаш",
            "Программ тергӹмӓш",
            "Программа тикшерү",
        ][l],
        "Microsoft Store" | "WinStore.App" => ["Магазин", "Кевыт", "Кевӹт", "Кибет"][l],
        "Microsoft To Do" => ["Список дел", "Паша-влак", "Пӓшӓвлӓ", "Эшләр исемлеге"][l],
        "OneDrive" => [
            "Файлы в облаке",
            "Пылысе файл-влак",
            "Пӹлӹштӹш файлвлӓ",
            "Болыттагы файллар",
        ][l],
        "Paint" => ["Рисование", "Сурет ыштымаш", "Сӱрет ыштымаш", "Рәсем ясау"][l],
        "Intel® Graphics Software" => ["Графика", "Сурет-влак", "Сӱретвлӓ", "Графика"][l],
        "Power Automate" => [
            "Автоматизация",
            "Автоматла ыштымаш",
            "Автоматла ыштымаш",
            "Автоматлаштыру",
        ][l],
        "Тиште Desktop" => ["Рабочий стол", "Паша ӱстел", "Пӓшӓ ӹстел", "Эш өстәле"][l],
        _ => "",
    }
}
pub fn role(e: &Entry, l: usize) -> &'static str {
    if matches!(e.target, Target::Window(_)) {
        return "";
    }
    match e.title.as_str() {
        "Microsoft Edge" | "Google Chrome" | "Mozilla Firefox" => "Браузер",
        "Telegram" | "WhatsApp" => ["Сообщения", "Каласымаш", "Увервлӓ", "Хәбәрләр"][l],
        "Word" | "Microsoft Word" => {
            ["Документы", "Документ-влак", "Документвлӓ", "Документлар"][l]
        }
        "Excel" | "Microsoft Excel" => ["Таблицы", "Таблице-влак", "Таблицывлӓ", "Җәдвәлләр"][l],
        "PowerPoint" => [
            "Презентации",
            "Презентаций-влак",
            "Презентацивлӓ",
            "Презентацияләр",
        ][l],
        "OneNote" => ["Заметки", "Возымаш-влак", "Сирӹмӓшвлӓ", "Язмалар"][l],
        "Outlook" | "Outlook (classic)" => ["Почта", "Почто", "Почта", "Почта"][l],
        "ChatGPT-Codex" => ["Помощник", "Полышчо", "Палшыжы", "Ярдәмче"][l],
        "Access" => ["Базы данных", "Данный база", "Данны база", "Мәгълүматлар"][l],
        name => product_role(name, l),
    }
}
pub fn tooltip(e: &Entry, l: usize) -> String {
    let name = caption(e, l);
    let detail = role(e, l);
    if detail.is_empty() {
        name.to_owned()
    } else {
        format!("{name} · {detail}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn languages() {
        for (i, l) in LANGS.iter().enumerate() {
            assert_eq!(index(l.code), i);
            for t in [
                l.pins, l.widgets, l.bar, l.name, l.search, l.windows, l.apps, l.empty, l.open,
                l.close, l.music, l.error,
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
