use super::*;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use windows_sys::Win32::{
    Foundation::{CloseHandle, FILETIME, HANDLE, HWND, INVALID_HANDLE_VALUE},
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
        ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
        Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
    },
    UI::WindowsAndMessaging::GetWindowThreadProcessId,
};

#[derive(Default)]
pub(super) struct Tasks {
    pub show: bool,
    pub dark: bool,
    rows: Vec<Row>,
    pending: Option<Receiver<Option<Vec<Row>>>>,
    last: Option<Instant>,
    failed: bool,
    query: String,
    apps: bool,
    memory: bool,
}

#[derive(Default)]
struct Row {
    pid: u32,
    name: String,
    window: Option<(isize, String)>,
    sample: Option<(u64, u64)>,
    cpu: Option<u16>,
    bytes: Option<usize>,
}

struct OwnedHandle(HANDLE);
impl Drop for OwnedHandle {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}

fn ticks(t: FILETIME) -> u64 {
    ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64
}
fn owner(h: isize) -> u32 {
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(h as HWND, &mut pid);
    }
    pid
}

fn snapshot() -> Option<Vec<Row>> {
    let mut windows = HashMap::new();
    for entry in crate::desktop::windows() {
        if let Target::Window(h) = entry.target {
            windows.entry(owner(h)).or_insert((h, entry.title));
        }
    }
    let mut rows = Vec::new();
    // ToolHelp and process handles have different invalid sentinels.
    unsafe {
        let raw = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if raw == INVALID_HANDLE_VALUE {
            return None;
        }
        let list = OwnedHandle(raw);
        let mut info = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(list.0, &mut info) == 0 {
            return None;
        }
        loop {
            let pid = info.th32ProcessID;
            if pid != 0 {
                let exe = info.szExeFile.split(|c| *c == 0).next().unwrap_or_default();
                let mut row = Row {
                    pid,
                    name: String::from_utf16_lossy(exe),
                    window: windows.remove(&pid),
                    ..Default::default()
                };
                let raw = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                if !raw.is_null() {
                    let process = OwnedHandle(raw);
                    let mut birth = FILETIME::default();
                    let mut end = FILETIME::default();
                    let mut kernel = FILETIME::default();
                    let mut user = FILETIME::default();
                    if GetProcessTimes(process.0, &mut birth, &mut end, &mut kernel, &mut user) != 0
                    {
                        row.sample = Some((ticks(birth), ticks(kernel) + ticks(user)));
                    }
                    let size = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
                    let mut mem = PROCESS_MEMORY_COUNTERS {
                        cb: size,
                        ..Default::default()
                    };
                    if K32GetProcessMemoryInfo(process.0, &mut mem, size) != 0 {
                        row.bytes = Some(mem.WorkingSetSize);
                    }
                }
                rows.push(row);
            }
            if Process32NextW(list.0, &mut info) == 0 {
                break;
            }
        }
    }
    Some(rows)
}

// Tenths of a percent of the whole machine. A PID may have been recycled.
fn usage(old: (u64, u64), new: (u64, u64), elapsed: Duration, cores: usize) -> Option<u16> {
    if old.0 != new.0 || elapsed.is_zero() || cores == 0 {
        return None;
    }
    let delta = new.1.checked_sub(old.1)?;
    Some(
        (delta as f64 / (elapsed.as_secs_f64() * 10_000.0 * cores as f64))
            .round()
            .min(1000.) as u16,
    )
}

impl Tasks {
    fn poll(&mut self, ctx: &Context) {
        if !self.show {
            return;
        }
        if let Some(rx) = &self.pending {
            let data = match rx.try_recv() {
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => None,
                Ok(data) => data,
            };
            self.pending = None;
            self.failed = data.is_none();
            if let Some(mut rows) = data {
                if let Some(last) = self.last {
                    let elapsed = last.elapsed();
                    let cores = std::thread::available_parallelism().map_or(1, usize::from);
                    let old: HashMap<_, _> = self
                        .rows
                        .iter()
                        .filter_map(|r| Some((r.pid, r.sample?)))
                        .collect();
                    for row in &mut rows {
                        if let (Some(&prev), Some(now)) = (old.get(&row.pid), row.sample) {
                            row.cpu = usage(prev, now, elapsed, cores);
                        }
                    }
                }
                self.rows = rows;
            } else {
                self.rows.clear();
            }
            self.last = Some(Instant::now());
        }
        let delay = Duration::from_millis(1500);
        if let Some(left) = self.last.and_then(|last| delay.checked_sub(last.elapsed())) {
            ctx.request_repaint_after(left);
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        let wake = ctx.clone();
        // Single scan only. Closing the panel drops the receiver and stops polling.
        let _ = std::thread::Builder::new()
            .name("tasks".into())
            .spawn(move || {
                if tx.send(snapshot()).is_ok() {
                    wake.request_repaint();
                }
            });
        ctx.request_repaint_after(delay);
    }

    fn visible(&self) -> Vec<&Row> {
        let q = self.query.trim().to_lowercase();
        let mut rows: Vec<_> = self
            .rows
            .iter()
            .filter(|r| {
                (!self.apps || r.window.is_some())
                    && (q.is_empty()
                        || r.name.to_lowercase().contains(&q)
                        || r.pid.to_string().contains(&q)
                        || r.window
                            .as_ref()
                            .is_some_and(|(_, title)| title.to_lowercase().contains(&q)))
            })
            .collect();
        rows.sort_unstable_by(|a, b| {
            let order = if self.memory {
                b.bytes.cmp(&a.bytes)
            } else {
                b.cpu.cmp(&a.cpu)
            };
            order
                .then_with(|| a.name.cmp(&b.name))
                .then_with(|| a.pid.cmp(&b.pid))
        });
        rows
    }

    pub(super) fn draw(&mut self, ctx: &Context, lang: usize, demo: bool) {
        if !self.show {
            return;
        }
        self.poll(ctx);
        let t = |words: [&'static str; 4]| words[lang];
        let screen = ctx.screen_rect();
        let width = (screen.width() - 60.).clamp(260., 760.);
        let height = (screen.height() - 288.).clamp(68., 470.);
        let mut show = true;
        let mut activated = false;
        let dark = self.dark;
        let bg = if dark {
            Color32::from_rgba_unmultiplied(18, 33, 51, 248)
        } else {
            Color32::from_rgba_unmultiplied(243, 248, 255, 248)
        };
        let ink = if dark {
            INK
        } else {
            Color32::from_rgb(20, 42, 62)
        };
        let accent = if dark {
            MINT
        } else {
            Color32::from_rgb(0, 103, 94)
        };
        let title = format!(
            "{}    ·    F11",
            t([
                "Диспетчер задач",
                "Задача-влак",
                "Задачавлӓ",
                "Биремнәр диспетчеры"
            ])
        );
        Window::new("tishte-tasks")
            .title_bar(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .collapsible(false)
            .resizable(false)
            .frame(
                Frame::window(&ctx.style())
                    .inner_margin(14)
                    .corner_radius(20)
                    .fill(bg)
                    .stroke(Stroke::new(1., ink.gamma_multiply(0.32))),
            )
            .show(ctx, |ui| {
                *ui.visuals_mut() = if dark {
                    Visuals::dark()
                } else {
                    Visuals::light()
                };
                ui.visuals_mut().override_text_color = Some(ink);
                ui.set_width(width);
                ui.spacing_mut().button_padding = vec2(7., 5.);
                ui.horizontal(|ui| {
                    ui.heading(title);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button(" × ").clicked() {
                            show = false;
                        }
                    });
                });
                ui.horizontal_wrapped(|ui| {
                    ui.add(
                        TextEdit::singleline(&mut self.query)
                            .desired_width((width * 0.48).min(320.))
                            .hint_text(t([
                                "Поиск · PID",
                                "Кычалмаш · PID",
                                "Кычалмаш · PID",
                                "Эзләү · PID",
                            ])),
                    );
                    ui.checkbox(
                        &mut self.apps,
                        t([
                            "Только с окнами",
                            "Окнан гына",
                            "Окна доно веле",
                            "Тәрәзәлеләр генә",
                        ]),
                    );
                });
                ui.horizontal_wrapped(|ui| {
                    ui.selectable_value(&mut self.memory, false, "CPU % ↓");
                    ui.selectable_value(
                        &mut self.memory,
                        true,
                        t([
                            "Память · МиБ ↓",
                            "Шарнымаш · МиБ ↓",
                            "Шӓрнӹмӓш · МиБ ↓",
                            "Хәтер · МиБ ↓",
                        ]),
                    );
                    ui.label(format!(
                        "{}  {}",
                        t(["Всего", "Чыла", "Цилӓ", "Барлыгы"]),
                        self.rows.len()
                    ));
                });
                ui.separator();
                let rows = self.visible();
                if rows.is_empty() {
                    ui.label(if self.failed {
                        t([
                            "Ошибка чтения",
                            "Лудмо йоҥылыш",
                            "Лыдмы ялгыш",
                            "Уку хатасы",
                        ])
                    } else if self.last.is_none() {
                        "…"
                    } else {
                        t([
                            "Ничего не найдено",
                            "Нимо ок муныл",
                            "Нимат агыл",
                            "Берни табылмады",
                        ])
                    });
                    return;
                }
                let peak = rows
                    .iter()
                    .filter_map(|r| r.bytes)
                    .max()
                    .unwrap_or(1)
                    .max(1) as f32;
                ScrollArea::vertical()
                    .max_height(height)
                    .auto_shrink([false, false])
                    .show_rows(ui, 30., rows.len(), |ui, range| {
                        for i in range {
                            let row = rows[i];
                            let (rect, _) =
                                ui.allocate_exact_size(vec2(width - 16., 30.), Sense::hover());
                            let response = ui.interact(
                                rect,
                                ui.id().with(("process", row.pid)),
                                if !demo && row.window.is_some() {
                                    Sense::click()
                                } else {
                                    Sense::hover()
                                },
                            );
                            let p = ui.painter();
                            if response.hovered() || i % 2 == 0 {
                                p.rect_filled(
                                    rect,
                                    6.,
                                    ink.gamma_multiply(if response.hovered() {
                                        0.10
                                    } else {
                                        0.035
                                    }),
                                );
                            }
                            let col = (rect.width() * 0.19).clamp(61., 110.);
                            let y = rect.center().y;
                            let x = rect.right() - 2. * col;
                            let pid = if width > 425. { 65. } else { 0. };
                            let title = if let Some((_, s)) = &row.window {
                                format!("↗  {s}")
                            } else {
                                row.name.clone()
                            };
                            let name = fitted(p, &title, 14., x - rect.left() - pid - 12.);
                            label(
                                p,
                                pos2(rect.left() + 6., y),
                                Align2::LEFT_CENTER,
                                &name,
                                14.,
                                if row.window.is_some() { accent } else { ink },
                            );
                            if pid > 0. {
                                label(
                                    p,
                                    pos2(x - 6., y),
                                    Align2::RIGHT_CENTER,
                                    &row.pid.to_string(),
                                    12.,
                                    ink.gamma_multiply(0.72),
                                );
                            }
                            let metric =
                                |left: f32, value: Option<(f32, String)>, color: Color32| {
                                    let mut text = "—".to_string();
                                    if let Some((fraction, s)) = value {
                                        p.rect_filled(
                                            Rect::from_min_size(
                                                pos2(left, y - 11.),
                                                vec2((col - 4.) * fraction, 22.),
                                            ),
                                            4.,
                                            color.gamma_multiply(0.2),
                                        );
                                        text = s;
                                    }
                                    label(
                                        p,
                                        pos2(left + col - 6., y),
                                        Align2::RIGHT_CENTER,
                                        &text,
                                        12.,
                                        ink,
                                    );
                                };
                            metric(
                                x,
                                row.cpu
                                    .map(|v| (v as f32 / 1000., format!("{:.1}%", v as f32 / 10.))),
                                accent,
                            );
                            metric(
                                x + col,
                                row.bytes.map(|v| {
                                    (v as f32 / peak, format!("{:.0} MiB", v as f64 / 1048576.))
                                }),
                                Color32::from_rgb(69, 148, 238),
                            );
                            if !demo
                                && response.clicked()
                                && let Some((h, _)) = &row.window
                                && owner(*h) == row.pid
                            {
                                activated = crate::desktop::open(&Target::Window(*h));
                            }
                            response.on_hover_text(format!("{}   ·   PID {}", row.name, row.pid));
                        }
                    });
            });
        if !show || activated {
            *self = Self::default();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn normalizes_cpu_and_rejects_reused_pids() {
        let dt = Duration::from_secs(1);
        assert_eq!(usage((7, 1), (7, 10_000_001), dt, 4), Some(250));
        assert_eq!(usage((7, 1), (8, 10_000_001), dt, 4), None);
        assert_eq!(usage((7, 2), (7, 1), dt, 4), None);
    }
    #[test]
    fn filter_by_title_pid_and_order_missing_samples_last() {
        let mut tasks = Tasks {
            rows: vec![
                Row {
                    pid: 31,
                    name: "app".into(),
                    window: Some((1, "Тиште".into())),
                    bytes: Some(10),
                    ..Default::default()
                },
                Row {
                    pid: 42,
                    name: "host".into(),
                    cpu: Some(0),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        assert_eq!(tasks.visible()[0].pid, 42);
        tasks.memory = true;
        assert_eq!(tasks.visible()[0].pid, 31);
        tasks.query = "ТИШ".into();
        assert_eq!(tasks.visible().len(), 1);
        tasks.query = "42".into();
        assert_eq!(tasks.visible()[0].pid, 42);
        tasks.apps = true;
        assert!(tasks.visible().is_empty());
    }
    #[test]
    fn current_process_has_readable_metrics() {
        let rows = snapshot().unwrap();
        let me = rows.iter().find(|r| r.pid == std::process::id()).unwrap();
        assert!(me.sample.is_some() && me.bytes.is_some());
    }
}
