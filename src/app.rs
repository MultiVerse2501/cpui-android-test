//! The test shell: status strip, manual screens, and the case runner.

use std::panic::AssertUnwindSafe;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use cpui::{Appearance, App, Color, Context, Font, Offscreen, Options, Rect, Sizing, Theme, Ui};

use crate::bridge;
use crate::cases::{self, Kind, Outcome};
use crate::manual::{self, Manual};
use crate::mem;
use crate::report::{MemSample, Record, Report};

static POKE: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Home,
    Running,
    Controls,
    List,
    Popups,
    Text,
    Theme,
    Gestures,
}

enum Live {
    Clipboard { phase: u8, started: Instant },
    Safe { phase: u8, started: Instant, creates: i32, mark: u32, w: f32, h: f32, error: String },
    Touch { phase: u8, started: Instant, row_mark: usize, stable: u8 },
    UiMode {
        phase: u8,
        started: Instant,
        creates: i32,
        mark: u32,
        night: bool,
        height: f32,
        scaled: f32,
        hold: u8,
        error: String,
    },
    Frame { warm: u8, samples: Vec<f64>, last: Option<Instant>, rate: f32 },
    ColdFrame {
        phase: u8,
        started: Instant,
        warm: u8,
        samples: Vec<f64>,
        last: Option<Instant>,
        rate: f32,
        set_rate: bool,
        small: bool,
        rate_rc: String,
    },
    BarAppearance {
        phase: u8,
        started: Instant,
        light_bits: i32,
        dark_bits: i32,
    },
    ImeKeys {
        phase: u8,
        started: Instant,
        del_ok: bool,
        enter_ok: bool,
        text_after_del: String,
    },
    FlingCatch {
        phase: u8,
        started: Instant,
        row_mark: usize,
        immediate_menu: bool,
        settled_menu: bool,
    },
    Overrun {
        warm: u8,
        idx: u32,
        after_heavy: Vec<f64>,
        after_light: Vec<f64>,
        last: Option<Instant>,
        rate: f32,
    },
    AnimOccluded { phase: u8, ticks: u32, started: Instant },
    AnimSuspend {
        phase: u8,
        ticks: u32,
        started: Instant,
        creates: i32,
        bg_drawn: u32,
        warm: u8,
        samples: Vec<f64>,
        last: Option<Instant>,
        rate: f32,
    },
    Surface { phase: u8, started: Instant, creates: i32, mark: u32 },
    Ime { phase: u8, started: Instant },
    Keyboard { phase: u8, started: Instant, bottom0: i32, prev: i32, stable: u8 },
    Rotate { started: Instant, creates: i32, w: f32, h: f32 },
    Background { started: Instant, creates: i32, pauses: i32, resumes: i32, mark: u32 },
    Mem { phase: u8, started: Instant, idle_rss: u64 },
    Stress { left: u32, open: bool, baseline: u64 },
    Idle { phase: u8, started: Instant },
}

struct Runner {
    order: Vec<usize>,
    index: usize,
    started: Instant,
}

pub struct Shell {
    page: Page,
    manual: Manual,
    last_cmd: String,
    mem_text: String,
    ready: bool,
    motion_set: bool,
    watch: bool,
    watched_at: Option<Instant>,
    scroll_end: bool,
    stress_open: bool,
    mark: u32,
    idle_rss: Option<u64>,
    runner: Option<Runner>,
    live: Option<Live>,
    results: Vec<String>,
    report: Report,
    progress: String,
    content: Rect,
    hits: manual::GestureHits,
    taps: u32,
    volume: f64,
    word: String,
    menu_seen: bool,
    probe_h: f32,
    canvas_h: f32,
    frame_tick: u32,
    ime_field: Rect,
    ime_submitted: bool,
    ime_focus: bool,
    waiting: String,
    /// Last geometry seen while waiting for a gesture or the keyboard to sit still.
    anchor: Rect,
}

impl Shell {
    pub fn new() -> Shell {
        Shell {
            page: Page::Home,
            manual: Manual::default(),
            last_cmd: "none".into(),
            mem_text: "memory not sampled".into(),
            ready: false,
            motion_set: false,
            watch: false,
            watched_at: None,
            scroll_end: false,
            stress_open: false,
            mark: 0,
            idle_rss: None,
            runner: None,
            live: None,
            results: Vec::new(),
            report: Report::new(),
            progress: String::new(),
            content: Rect::default(),
            hits: manual::GestureHits::empty(),
            taps: 0,
            volume: 0.0,
            word: "word".into(),
            menu_seen: false,
            probe_h: 0.0,
            canvas_h: 0.0,
            frame_tick: 0,
            ime_field: Rect::default(),
            ime_submitted: false,
            ime_focus: false,
            waiting: String::new(),
            anchor: Rect::default(),
        }
    }
}

impl App for Shell {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if !self.ready {
            self.ready = true;
            bridge::set_waker(ui.waker());
            self.log_ready(ui);
        }
        if !self.motion_set {
            let mut light = Theme::light();
            let mut dark = Theme::dark();
            light.motion = 0.0;
            dark.motion = 0.0;
            ui.set_themes(light, dark);
            ui.set_appearance(Appearance::System);
            self.motion_set = true;
        }
        self.handle_commands(ui);
        self.step(ui);
        if self.watch && self.watched_at.is_none_or(|at| at.elapsed() >= Duration::from_secs(1)) {
            self.watched_at = Some(Instant::now());
            self.note_sample("watch");
            poke_later(1000);
        }
        self.draw(ui);
        let frame_probe = matches!(
            self.live,
            Some(
                Live::Frame { .. }
                    | Live::ColdFrame { phase: 1, .. }
                    | Live::Overrun { .. }
                    | Live::AnimOccluded { .. }
                    | Live::AnimSuspend { .. }
            )
        );
        let idle_quiet = matches!(
            self.live,
            Some(Live::Idle { phase: 1, .. } | Live::ColdFrame { phase: 0, .. })
        );
        if frame_probe || (self.runner.is_some() && self.live.is_none()) {
            ui.request_repaint();
        } else if self.live.is_some() && !idle_quiet {
            poke_later(200);
        }
    }
}

impl Shell {
    fn log_ready(&self, ui: &Ui<'_>) {
        let (w, h) = ui.window_size();
        let scale = ui.scale_factor();
        let pw = (w * scale).round() as i32;
        let ph = (h * scale).round() as i32;
        let density = (scale * 160.0).round() as i32;
        bridge::log_line(&format!(
            "READY pid={} api={} size={pw}x{ph} density={density}",
            std::process::id(),
            bridge::sdk_int()
        ));
    }

    fn handle_commands(&mut self, ui: &mut Ui<'_>) {
        for (cmd, arg) in bridge::drain() {
            self.last_cmd = if arg.is_empty() { cmd.clone() } else { format!("{cmd} {arg}") };
            match cmd.as_str() {
                "list" => {
                    for case in cases::catalog() {
                        let kind = match case.kind {
                            Kind::Live => "live",
                            Kind::Offscreen(_) => "offscreen",
                        };
                        bridge::log_line(&format!("LIST {kind} {}.{}", case.suite, case.name));
                    }
                }
                "run" => self.begin_run(&arg),
                "screen" => {
                    self.cancel_run();
                    if self.set_screen(&arg) {
                        bridge::log_line(&format!("READY screen={arg}"));
                    } else {
                        bridge::log_line(&format!("FAIL unknown screen {arg}"));
                    }
                }
                "mem" => {
                    self.note_sample(if arg.is_empty() { "now" } else { &arg });
                }
                "mem-watch" => match arg.as_str() {
                    "on" => {
                        self.watch = true;
                        self.note_sample("watch-on");
                        poke_later(1000);
                    }
                    "off" => self.watch = false,
                    "dump" => {
                        self.note_sample("dump");
                    }
                    _ => bridge::log_line("FAIL mem-watch expects on, off, or dump"),
                },
                "insets" => match bridge::insets() {
                    Some(sides) => bridge::log_line(&format!(
                        "INSETS left={} top={} right={} bottom={}",
                        sides[0], sides[1], sides[2], sides[3]
                    )),
                    None => bridge::log_line("INSETS none"),
                },
                "snapshot" => match save_snapshot() {
                    Ok(path) => bridge::log_line(&format!("SNAPSHOT {path}")),
                    Err(error) => bridge::log_line(&format!("FAIL snapshot {error}")),
                },
                "ready" => self.log_ready(ui),
                "result" => self.results.push(arg),
                _ => bridge::log_line(&format!("FAIL unknown command {cmd}")),
            }
        }
    }

    fn begin_run(&mut self, filter: &str) {
        let order: Vec<usize> = cases::catalog()
            .iter()
            .enumerate()
            .filter(|(_, case)| match filter.split_once('.') {
                _ if filter.is_empty() => true,
                Some((suite, name)) => case.suite == suite && case.name == name,
                None => case.suite == filter,
            })
            .map(|(index, _)| index)
            .collect();
        if order.is_empty() {
            bridge::log_line(&format!("FAIL no cases match {filter}"));
            return;
        }
        bridge::log_line(&format!("RUN {} cases", order.len()));
        self.live = None;
        self.results.clear();
        self.waiting.clear();
        self.ime_focus = false;
        self.page = Page::Running;
        self.runner = Some(Runner {
            order,
            index: 0,
            started: Instant::now(),
        });
    }

    fn cancel_run(&mut self) {
        self.runner = None;
        self.live = None;
        self.stress_open = false;
        self.scroll_end = false;
        self.results.clear();
        self.waiting.clear();
        self.ime_focus = false;
    }

    fn set_screen(&mut self, name: &str) -> bool {
        self.page = match name {
            "home" => Page::Home,
            "controls" => Page::Controls,
            "list" => Page::List,
            "popups" => Page::Popups,
            "text" => Page::Text,
            "theme" => Page::Theme,
            "gestures" => Page::Gestures,
            _ => return false,
        };
        self.scroll_end = false;
        true
    }

    fn step(&mut self, ui: &mut Ui<'_>) {
        if self.live.is_some() {
            self.poll_live(ui);
            return;
        }
        let Some(runner) = self.runner.as_mut() else {
            return;
        };
        if runner.index >= runner.order.len() {
            self.finish_run();
            return;
        }
        let case_index = runner.order[runner.index];
        let case = &cases::catalog()[case_index];
        self.progress = format!("{}.{} ({}/{})", case.suite, case.name, runner.index + 1, runner.order.len());
        runner.started = Instant::now();
        match case.kind {
            Kind::Live => self.start_live(ui),
            Kind::Offscreen(run) => {
                let started = Instant::now();
                let outcome = std::panic::catch_unwind(AssertUnwindSafe(run));
                let outcome = match outcome {
                    Ok(outcome) => outcome,
                    Err(payload) => Outcome::fail(panic_message(payload)),
                };
                let ms = started.elapsed().as_secs_f64() * 1000.0;
                self.record(outcome, ms);
            }
        }
    }

    fn start_live(&mut self, ui: &mut Ui<'_>) {
        let name = self.current_name();
        let now = Instant::now();
        self.live = Some(match name.as_str() {
            "startup.window" => {
                let (w, h) = ui.window_size();
                let outcome = if w > 0.0 && h > 0.0 {
                    Outcome::detail(format!("{w:.0}x{h:.0}"))
                } else {
                    Outcome::fail("window size is 0")
                };
                self.finish_live(outcome);
                return;
            }
            "platform.insets" => {
                let outcome = match bridge::insets() {
                    Some(sides) if sides[1] > 0 => {
                        Outcome::detail(format!("left={} top={} right={} bottom={}", sides[0], sides[1], sides[2], sides[3]))
                    }
                    Some(sides) => Outcome::fail(format!("top inset is {}", sides[1])),
                    None => Outcome::fail("insets unavailable"),
                };
                self.finish_live(outcome);
                return;
            }
            "platform.night" => {
                let dark = ui.theme().is_dark();
                let outcome = match bridge::night() {
                    Some(night) if night == dark => Outcome::detail(format!("night={night} theme_dark={dark}")),
                    Some(night) => Outcome::fail(format!("night={night} theme_dark={dark}")),
                    None => Outcome::fail("night mode unreadable"),
                };
                self.finish_live(outcome);
                return;
            }
            "platform.clipboard" => Live::Clipboard { phase: 0, started: now },
            "platform.safe_area" => {
                let counts = bridge::counts();
                let (w, h) = ui.window_size();
                self.page = Page::Running;
                Live::Safe {
                    phase: 0,
                    started: now,
                    creates: counts.creates,
                    mark: self.mark,
                    w,
                    h,
                    error: String::new(),
                }
            }
            "platform.touch" => {
                self.taps = 0;
                self.volume = 0.0;
                self.word = "word".into();
                self.menu_seen = false;
                self.page = Page::Gestures;
                self.anchor = Rect::default();
                Live::Touch { phase: 0, started: now, row_mark: 0, stable: 0 }
            }
            "platform.ui_mode" => {
                let counts = bridge::counts();
                let night = bridge::night().unwrap_or_else(|| ui.theme().is_dark());
                self.page = Page::Running;
                Live::UiMode {
                    phase: 0,
                    started: now,
                    creates: counts.creates,
                    mark: self.mark,
                    night,
                    height: self.probe_h,
                    scaled: -1.0,
                    hold: 0,
                    error: String::new(),
                }
            }
            "probes.live_frame" => Live::Frame {
                warm: 0,
                samples: Vec::new(),
                last: None,
                rate: bridge::refresh_rate(),
            },
            "platform.surface" => {
                let counts = bridge::counts();
                self.page = Page::Running;
                Live::Surface { phase: 0, started: now, creates: counts.creates, mark: self.mark }
            }
            "platform.ime" => {
                self.manual.name.clear();
                self.ime_submitted = false;
                // Focus before the first Text draw. Autofocus only runs while the field has no rect.
                self.ime_focus = true;
                self.page = Page::Text;
                Live::Ime { phase: 0, started: now }
            }
            "platform.keyboard" => {
                self.ime_focus = false;
                self.page = Page::Home;
                self.anchor = Rect::default();
                Live::Keyboard { phase: 0, started: now, bottom0: -1, prev: -1, stable: 0 }
            }
            "platform.rotation" => {
                let counts = bridge::counts();
                let (w, h) = ui.window_size();
                bridge::log_line("WAIT rotate");
                Live::Rotate { started: now, creates: counts.creates, w, h }
            }
            "platform.background" => {
                let counts = bridge::counts();
                bridge::log_line("WAIT background");
                Live::Background {
                    started: now,
                    creates: counts.creates,
                    pauses: counts.pauses,
                    resumes: counts.resumes,
                    mark: self.mark,
                }
            }
            "probes.mem" => {
                let sample = self.note_sample("idle");
                self.idle_rss = Some(sample.rss_kb);
                self.page = Page::List;
                self.scroll_end = false;
                Live::Mem { phase: 0, started: now, idle_rss: sample.rss_kb }
            }
            "probes.stress" => {
                let sample = self.note_sample("stress-before");
                self.stress_open = false;
                Live::Stress { left: 50, open: false, baseline: sample.rss_kb }
            }
            "probes.idle" => {
                self.page = Page::Home;
                self.stress_open = false;
                self.scroll_end = false;
                Live::Idle { phase: 0, started: now }
            }
            "audit.cold_frame"
            | "audit.cold_frame_rate"
            | "audit.small_frame"
            | "audit.small_frame_rate" => {
                let set_rate = name.ends_with("_rate");
                let small = name.starts_with("audit.small_");
                self.page = Page::Home;
                self.stress_open = false;
                self.scroll_end = false;
                poke_once(3000);
                Live::ColdFrame {
                    phase: 0,
                    started: now,
                    warm: 0,
                    samples: Vec::new(),
                    last: None,
                    rate: bridge::refresh_rate(),
                    set_rate,
                    small,
                    rate_rc: String::new(),
                }
            }
            "audit.bar_appearance" => {
                self.page = Page::Home;
                Live::BarAppearance { phase: 0, started: now, light_bits: -1, dark_bits: -1 }
            }
            "audit.ime_keys" => {
                self.manual.name.clear();
                self.ime_submitted = false;
                self.ime_focus = true;
                self.page = Page::Text;
                let _ = bridge::ime("reset");
                Live::ImeKeys {
                    phase: 0,
                    started: now,
                    del_ok: false,
                    enter_ok: false,
                    text_after_del: String::new(),
                }
            }
            "audit.fling_catch" => {
                self.taps = 0;
                self.volume = 0.0;
                self.word = "word".into();
                self.menu_seen = false;
                self.page = Page::Gestures;
                self.anchor = Rect::default();
                Live::FlingCatch {
                    phase: 0,
                    started: now,
                    row_mark: 0,
                    immediate_menu: false,
                    settled_menu: false,
                }
            }
            "audit.frame_overrun" => Live::Overrun {
                warm: 0,
                idx: 0,
                after_heavy: Vec::new(),
                after_light: Vec::new(),
                last: None,
                rate: bridge::refresh_rate(),
            },
            "audit.anim_occluded" => {
                self.page = Page::Running;
                Live::AnimOccluded { phase: 0, ticks: 0, started: now }
            }
            "audit.anim_suspend" => {
                let counts = bridge::counts();
                self.page = Page::Running;
                Live::AnimSuspend {
                    phase: 0,
                    ticks: 0,
                    started: now,
                    creates: counts.creates,
                    bg_drawn: 0,
                    warm: 0,
                    samples: Vec::new(),
                    last: None,
                    rate: bridge::refresh_rate(),
                }
            }
            other => {
                self.finish_live(Outcome::fail(format!("no live handler for {other}")));
                return;
            }
        });
    }

    fn poll_live(&mut self, ui: &mut Ui<'_>) {
        let Some(live) = self.live.take() else {
            return;
        };
        let next = match live {
            Live::Clipboard { phase: 0, started } => {
                ui.copy_text("cpui-clip-test");
                Some(Live::Clipboard { phase: 1, started })
            }
            Live::Clipboard { phase: _, started } => {
                let got = ui.clipboard_text();
                let outcome = if got.as_deref() == Some("cpui-clip-test") {
                    Outcome::pass()
                } else if started.elapsed() > Duration::from_secs(2) {
                    Outcome::fail(format!("clipboard {:?}", got))
                } else {
                    self.live = Some(Live::Clipboard { phase: 1, started });
                    return;
                };
                self.finish_live(outcome);
                None
            }
            Live::Safe { phase, started, creates, mark, w, h, error } => {
                self.poll_safe(ui, phase, started, creates, mark, w, h, error)
            }
            Live::Touch { phase, started, row_mark, stable } => {
                self.poll_touch(ui, phase, started, row_mark, stable)
            }
            Live::UiMode { phase, started, creates, mark, night, height, scaled, hold, error } => {
                self.poll_ui_mode(ui, phase, started, creates, mark, night, height, scaled, hold, error)
            }
            Live::Frame { warm, samples, last, rate } => self.poll_frame(ui, warm, samples, last, rate),
            Live::ColdFrame { phase, started, warm, samples, last, rate, set_rate, small, rate_rc } => {
                self.poll_cold_frame(phase, started, warm, samples, last, rate, set_rate, small, rate_rc)
            }
            Live::BarAppearance { phase, started, light_bits, dark_bits } => {
                self.poll_bar_appearance(ui, phase, started, light_bits, dark_bits)
            }
            Live::ImeKeys { phase, started, del_ok, enter_ok, text_after_del } => {
                self.poll_ime_keys(phase, started, del_ok, enter_ok, text_after_del)
            }
            Live::FlingCatch { phase, started, row_mark, immediate_menu, settled_menu } => {
                self.poll_fling_catch(ui, phase, started, row_mark, immediate_menu, settled_menu)
            }
            Live::Overrun { warm, idx, after_heavy, after_light, last, rate } => {
                self.poll_overrun(warm, idx, after_heavy, after_light, last, rate)
            }
            Live::AnimOccluded { phase, ticks, started } => {
                self.poll_anim_occluded(phase, ticks, started)
            }
            Live::AnimSuspend { phase, ticks, started, creates, bg_drawn, warm, samples, last, rate } => {
                self.poll_anim_suspend(phase, ticks, started, creates, bg_drawn, warm, samples, last, rate)
            }
            Live::Surface { phase, started, creates, mark } => self.poll_surface(phase, started, creates, mark),
            Live::Ime { phase, started } => self.poll_ime(ui, phase, started),
            Live::Keyboard { phase, started, bottom0, prev, stable } => {
                self.poll_keyboard(ui, phase, started, bottom0, prev, stable)
            }
            Live::Rotate { started, creates, w, h } => {
                let counts = bridge::counts();
                let (width, height) = ui.window_size();
                if counts.creates != creates {
                    self.finish_live(Outcome::fail(format!(
                        "activity recreated {} -> {}",
                        creates, counts.creates
                    )));
                    None
                } else if (h > w && width > height) || (w > h && height > width) {
                    self.finish_live(Outcome::detail(format!(
                        "{w:.0}x{h:.0} -> {width:.0}x{height:.0} creates={creates}"
                    )));
                    None
                } else if started.elapsed() > Duration::from_secs(8) {
                    self.finish_live(Outcome::fail(format!(
                        "size stayed {width:.0}x{height:.0}"
                    )));
                    None
                } else {
                    Some(Live::Rotate { started, creates, w, h })
                }
            }
            Live::Background { started, creates, pauses, resumes, mark } => {
                let counts = bridge::counts();
                if counts.creates != creates {
                    self.finish_live(Outcome::fail("activity recreated while backgrounded"));
                    None
                } else if self.mark != mark {
                    self.finish_live(Outcome::fail("app state was reset"));
                    None
                } else if counts.pauses > pauses && counts.resumes > resumes {
                    self.finish_live(Outcome::detail(format!(
                        "resumed pauses {}->{} resumes {}->{} mark={mark}",
                        pauses, counts.pauses, resumes, counts.resumes
                    )));
                    None
                } else if started.elapsed() > Duration::from_secs(8) {
                    self.finish_live(Outcome::fail(format!(
                        "pauses {} resumes {}",
                        counts.pauses, counts.resumes
                    )));
                    None
                } else {
                    Some(Live::Background { started, creates, pauses, resumes, mark })
                }
            }
            Live::Mem { phase: 0, started, idle_rss } => {
                self.scroll_end = true;
                Some(Live::Mem { phase: 1, started, idle_rss })
            }
            Live::Mem { phase: 1, started: _, idle_rss } => {
                self.note_sample("peak");
                self.page = Page::Home;
                self.scroll_end = false;
                Some(Live::Mem { phase: 2, started: Instant::now(), idle_rss })
            }
            Live::Mem { phase: _, started, idle_rss } => {
                if started.elapsed() < Duration::from_secs(2) {
                    Some(Live::Mem { phase: 2, started, idle_rss })
                } else {
                    let after = self.note_sample("after");
                    let outcome = if mem::leaked(idle_rss, after.rss_kb) {
                        Outcome::fail(format!("rss {idle_rss} -> {} kB", after.rss_kb))
                    } else {
                        Outcome::detail(format!("rss {idle_rss} -> {} kB", after.rss_kb))
                    };
                    self.finish_live(outcome);
                    None
                }
            }
            Live::Stress { left, open, baseline } => {
                if left == 0 && !open {
                    let after = self.note_sample("stress-after");
                    let outcome = if mem::leaked(baseline, after.rss_kb) {
                        Outcome::fail(format!("rss {} -> {} kB", baseline, after.rss_kb))
                    } else {
                        Outcome::detail(format!("rss {} -> {} kB", baseline, after.rss_kb))
                    };
                    self.stress_open = false;
                    self.finish_live(outcome);
                    None
                } else {
                    let open = !open;
                    self.stress_open = open;
                    let left = if open { left } else { left - 1 };
                    Some(Live::Stress { left, open, baseline })
                }
            }
            Live::Idle { phase: 0, .. } => {
                self.page = Page::Home;
                self.stress_open = false;
                self.scroll_end = false;
                bridge::log_line("WAIT idle-redraw");
                poke_once(10_000);
                Some(Live::Idle { phase: 1, started: Instant::now() })
            }
            Live::Idle { phase: _, started } => {
                if let Some(result) = self.take_result() {
                    let outcome = if result.starts_with("pass") {
                        Outcome::detail(result)
                    } else {
                        Outcome::fail(result)
                    };
                    self.finish_live(outcome);
                    None
                } else if started.elapsed() > Duration::from_secs(12) {
                    self.finish_live(Outcome::fail("host did not report idle frame count"));
                    None
                } else {
                    if self.page != Page::Home {
                        self.page = Page::Home;
                    }
                    Some(Live::Idle { phase: 1, started })
                }
            }
        };
        if let Some(live) = next {
            self.live = Some(live);
        }
    }

    fn fail_live(&mut self, detail: impl Into<String>) -> Option<Live> {
        self.waiting.clear();
        self.finish_live(Outcome::fail(detail));
        None
    }

    fn pass_live(&mut self, detail: impl Into<String>) -> Option<Live> {
        self.waiting.clear();
        self.finish_live(Outcome::detail(detail));
        None
    }

    fn poll_safe(
        &mut self,
        ui: &mut Ui<'_>,
        phase: u8,
        started: Instant,
        creates: i32,
        mark: u32,
        w: f32,
        h: f32,
        error: String,
    ) -> Option<Live> {
        let counts = bridge::counts();
        if counts.creates != creates || self.mark != mark {
            self.page = Page::Home;
            return self.fail_live(format!(
                "activity reset creates {creates}->{} mark {mark}->{}",
                counts.creates, self.mark
            ));
        }
        let (width, height) = ui.window_size();
        let back = (width - w).abs() < 30.0 && (height - h).abs() < 30.0;
        let turned = (h > w && width > height) || (w > h && height > width);
        let ready = self.content.h >= 50.0;
        let fits = ready && self.area_fits(ui);
        let overdue = started.elapsed() > Duration::from_secs(8);
        match phase {
            0 if fits => {
                self.wait_for("safe-rotate");
                Some(Live::Safe { phase: 1, started: Instant::now(), creates, mark, w, h, error })
            }
            0 if overdue => self.fail_live(if ready {
                format!("content {} does not track insets", self.rect_text(self.content))
            } else {
                "content not laid out".into()
            }),
            1 if turned && fits => {
                self.wait_for("safe-portrait");
                Some(Live::Safe { phase: 2, started: Instant::now(), creates, mark, w, h, error })
            }
            1 if turned && overdue => {
                let error = format!("landscape content {} leaves the safe area", self.rect_text(self.content));
                self.wait_for("safe-portrait");
                Some(Live::Safe { phase: 2, started: Instant::now(), creates, mark, w, h, error })
            }
            1 if overdue => {
                let error = format!("size stayed {width:.0}x{height:.0}");
                self.wait_for("safe-portrait");
                Some(Live::Safe { phase: 2, started: Instant::now(), creates, mark, w, h, error })
            }
            2 if back && overdue && !error.is_empty() => self.fail_live(error),
            2 if back && fits && error.is_empty() => {
                self.pass_live(format!("content {} tracks insets after rotation", self.rect_text(self.content)))
            }
            2 if back && fits => self.fail_live(error),
            2 if back && overdue => self.fail_live(if error.is_empty() {
                format!("portrait content {} leaves the safe area", self.rect_text(self.content))
            } else {
                error
            }),
            2 if overdue => self.fail_live(format!("portrait not restored, now {width:.0}x{height:.0}; {error}")),
            _ => Some(Live::Safe { phase, started, creates, mark, w, h, error }),
        }
    }

    fn poll_touch(
        &mut self,
        ui: &mut Ui<'_>,
        phase: u8,
        started: Instant,
        row_mark: usize,
        stable: u8,
    ) -> Option<Live> {
        let overdue = started.elapsed() > Duration::from_secs(8);
        let scale = ui.scale_factor();
        let next = |phase, row_mark| Live::Touch { phase, started: Instant::now(), row_mark, stable: 0 };
        let stay = |stable| Live::Touch { phase, started, row_mark, stable };
        match phase {
            0 => Some(next(1, 0)),
            1 if self.hits.tap.w > 20.0 => {
                let (x, y) = self.center(self.hits.tap, scale);
                self.wait_for(&format!("touch-tap {x} {y}"));
                Some(next(2, 0))
            }
            2 if self.taps >= 1 => {
                let slider = self.hits.slider;
                let y = slider.y + slider.h / 2.0;
                let (x1, y1) = self.phys(slider.x + slider.w * 0.15, y, scale);
                let (x2, y2) = self.phys(slider.x + slider.w * 0.85, y, scale);
                self.wait_for(&format!("touch-slider {x1} {y1} {x2} {y2}"));
                Some(next(3, 0))
            }
            3 if self.volume > 70.0 => Some(next(4, 0)),
            3 if overdue => self.fail_live(format!("slider volume {:.1}", self.volume)),
            4 if self.hits.list.h > 20.0 => {
                let list = self.hits.list;
                let x = list.x + list.w / 2.0;
                let y1 = list.bottom() - 12.0;
                let y2 = (y1 - 150.0).max(list.y + 8.0);
                let (x1, py1) = self.phys(x, y1, scale);
                let (x2, py2) = self.phys(x, y2, scale);
                self.wait_for(&format!("touch-swipe {x1} {py1} {x2} {py2}"));
                Some(next(5, self.hits.row))
            }
            5 if self.hits.row > row_mark => match self.peek_result() {
                Some("drag-end") => {
                    self.take_result();
                    Some(next(6, self.hits.row))
                }
                Some(other) => self.fail_live(format!("expected drag-end, got {other}")),
                None if overdue => self.fail_live(format!("no drag-end, row {} -> {}", row_mark, self.hits.row)),
                None => Some(stay(stable)),
            },
            5 if overdue => self.fail_live(format!("list did not scroll, first row {row_mark}")),
            6 => match self.peek_result() {
                Some("fling-end") => {
                    self.take_result();
                    if self.hits.row > row_mark {
                        Some(next(7, row_mark))
                    } else {
                        self.fail_live(format!("no fling, first row {row_mark}"))
                    }
                }
                Some(other) => self.fail_live(format!("expected fling-end, got {other}")),
                None if overdue => self.fail_live("no fling-end"),
                None => Some(stay(stable)),
            },
            // Context menu before the word hold. Focusing the field opens the keyboard over Hold.
            7 if self.hits.hold.w > 20.0 => {
                let (x, y) = self.center(self.hits.hold, scale);
                self.wait_for(&format!("touch-hold {x} {y}"));
                Some(next(8, row_mark))
            }
            8 if self.menu_seen => Some(next(9, row_mark)),
            8 if overdue => self.fail_live(format!(
                "context menu did not open at {}",
                self.waiting
            )),
            9 if self.hits.field.w > 20.0 => {
                let (x, y) = self.word_point(ui);
                self.wait_for(&format!("touch-word {x} {y}"));
                Some(next(10, row_mark))
            }
            10 => match self.peek_result() {
                Some("word-held") => {
                    self.take_result();
                    ui.copy_text("none");
                    // The hold focuses the field and the keyboard moves it. Tap Copy once it sits still.
                    self.anchor = Rect::default();
                    Some(Live::Touch { phase: 12, started: Instant::now(), row_mark, stable: 0 })
                }
                Some(other) => self.fail_live(format!("expected word-held, got {other}")),
                None if overdue => self.fail_live("word long-press was not reported"),
                None => Some(stay(stable)),
            },
            11 if ui.clipboard_text().as_deref() == Some("word") => self.pass_live(format!(
                "tap {} slider {:.0} fling row {row_mark} copy word menu",
                self.taps, self.volume
            )),
            11 if overdue => self.fail_live(format!(
                "clipboard {:?} after {} field {}",
                ui.clipboard_text(),
                self.waiting,
                self.rect_text(self.hits.field)
            )),
            12 if overdue => self.fail_live(format!(
                "field did not settle {}",
                self.rect_text(self.hits.field)
            )),
            12 if self.hits.field.w > 20.0 => {
                let (stable, ready) = self.settled(self.hits.field, stable);
                if ready {
                    let (x, y) = self.copy_point(ui);
                    self.wait_for(&format!("touch-copy {x} {y}"));
                    Some(next(11, row_mark))
                } else {
                    Some(stay(stable))
                }
            }
            12 => Some(stay(0)),
            _ if overdue => self.fail_live(format!("touch phase {phase} timed out")),
            _ => Some(stay(stable)),
        }
    }

    fn poll_ui_mode(
        &mut self,
        ui: &mut Ui<'_>,
        phase: u8,
        started: Instant,
        creates: i32,
        mark: u32,
        night: bool,
        height: f32,
        scaled: f32,
        hold: u8,
        error: String,
    ) -> Option<Live> {
        let counts = bridge::counts();
        let alive = counts.creates == creates && self.mark == mark;
        let overdue = started.elapsed() > Duration::from_secs(8);
        let again = |phase, started, height, scaled, hold, error| Live::UiMode {
            phase,
            started,
            creates,
            mark,
            night,
            height,
            scaled,
            hold,
            error,
        };
        if !alive && phase < 3 {
            let error = format!("activity reset creates {creates}->{} mark {mark}->{}", counts.creates, self.mark);
            self.wait_for("ui-font 1");
            return Some(again(3, Instant::now(), height, scaled, 0, error));
        }
        let dark = ui.theme().is_dark();
        let system = bridge::night();
        match phase {
            0 if self.probe_h > 1.0 => {
                let line = if night { "ui-night no" } else { "ui-night yes" };
                self.wait_for(line);
                Some(again(1, Instant::now(), self.probe_h, scaled, 0, error))
            }
            0 if overdue => self.fail_live(format!("text probe height {:.1}", self.probe_h)),
            1 if system == Some(!night) && dark == !night => {
                self.wait_for("ui-font 1.3");
                Some(again(2, Instant::now(), self.probe_h, -1.0, 0, error))
            }
            1 if overdue => {
                let error = format!("night stayed system={system:?} theme_dark={dark}");
                self.wait_for("ui-font 1");
                Some(again(3, Instant::now(), height, scaled, 0, error))
            }
            2 if bridge::font_scale().is_some_and(|scale| scale > 1.15) => {
                Some(again(6, Instant::now(), height, scaled, 3, error))
            }
            2 if overdue => {
                let error = format!("font_scale {:?}", bridge::font_scale());
                self.wait_for("ui-font 1");
                Some(again(3, Instant::now(), height, scaled, 0, error))
            }
            6 if hold > 0 => Some(again(6, started, height, scaled, hold - 1, error)),
            6 if self.probe_h > 1.0 || overdue => {
                self.wait_for("ui-font 1");
                Some(again(3, Instant::now(), height, self.probe_h, 0, error))
            }
            3 if bridge::font_scale().is_some_and(|scale| scale < 1.05) => {
                let line = if night { "ui-night yes" } else { "ui-night no" };
                self.wait_for(line);
                Some(again(4, Instant::now(), height, scaled, 0, error))
            }
            3 if overdue => {
                let error = if error.is_empty() {
                    format!("font_scale stayed {:?}", bridge::font_scale())
                } else {
                    error
                };
                let line = if night { "ui-night yes" } else { "ui-night no" };
                self.wait_for(line);
                Some(again(4, Instant::now(), height, scaled, 0, error))
            }
            4 if system == Some(night) && dark == night => {
                if error.is_empty() {
                    let delta = if scaled < 0.0 { 0.0 } else { scaled - height };
                    self.pass_live(format!(
                        "night flipped, font scale survived, text height {height:.1} -> {scaled:.1} (delta {delta:.1})"
                    ))
                } else {
                    self.fail_live(error)
                }
            }
            4 if overdue => self.fail_live(format!("night not restored system={system:?} theme_dark={dark}; {error}")),
            _ => Some(again(phase, started, height, scaled, hold, error)),
        }
    }

    fn poll_frame(
        &mut self,
        ui: &mut Ui<'_>,
        mut warm: u8,
        mut samples: Vec<f64>,
        last: Option<Instant>,
        rate: f32,
    ) -> Option<Live> {
        let now = Instant::now();
        // A second ui() pass inside one frame is a near-zero gap. Leave the previous
        // timestamp so the next sample is the time until the following frame.
        let mut marked = last;
        if let Some(prev) = last {
            let gap = now.saturating_duration_since(prev).as_secs_f64() * 1000.0;
            if gap >= 1.0 {
                if warm < 5 {
                    warm += 1;
                } else if samples.len() < 24 {
                    samples.push(gap);
                }
                marked = Some(now);
            }
        } else {
            marked = Some(now);
        }
        if samples.len() < 24 {
            return Some(Live::Frame { warm, samples, last: marked, rate });
        }
        let (width, height) = ui.window_size();
        let scale = ui.scale_factor();
        let physical = format!("{}x{}", (width * scale).round() as i32, (height * scale).round() as i32);
        if self.canvas_h < height * 0.7 {
            return self.fail_live(format!("canvas height {:.0} of window {:.0}", self.canvas_h, height));
        }
        let mut walls = samples.clone();
        walls.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let index = (walls.len() * 95 / 100).min(walls.len() - 1);
        let wall_p95 = walls[index];
        let wall_min = walls[0];
        // The choreographer asks for one redraw per display refresh while request_repaint
        // is set. `rate` is Display.getRefreshRate, in Hz; a missing read is 60.
        let period = refresh_period_ms(rate);
        let detail = format!(
            "physical={physical} panel={rate:.0} period_ms={period:.3} wall_min={wall_min:.2} wall_p95={wall_p95:.2}"
        );
        match frame_pace(period, wall_min, wall_p95) {
            Pace::OnTime => self.pass_live(detail),
            Pace::Late => self.pass_live(format!("{detail} warn")),
            Pace::Slow => self.fail_live(format!("{detail} slower than the display refresh")),
        }
    }

    fn poll_cold_frame(
        &mut self,
        phase: u8,
        started: Instant,
        mut warm: u8,
        mut samples: Vec<f64>,
        last: Option<Instant>,
        rate: f32,
        set_rate: bool,
        small: bool,
        rate_rc: String,
    ) -> Option<Live> {
        if phase == 0 {
            if started.elapsed() < Duration::from_secs(3) {
                return Some(Live::ColdFrame {
                    phase: 0,
                    started,
                    warm,
                    samples,
                    last,
                    rate,
                    set_rate,
                    small,
                    rate_rc,
                });
            }
            let rate_rc = if set_rate {
                match bridge::set_frame_rate(rate, 0, Some(1)) {
                    Ok(rc) => format!("ok({rc})"),
                    Err(err) => format!("err({err})"),
                }
            } else {
                String::new()
            };
            return Some(Live::ColdFrame {
                phase: 1,
                started: Instant::now(),
                warm: 0,
                samples: Vec::new(),
                last: None,
                rate,
                set_rate,
                small,
                rate_rc,
            });
        }
        let (marked, gap) = next_frame_gap(last);
        if let Some(gap) = gap {
            if warm < 10 {
                warm += 1;
            } else if samples.len() < 360 {
                samples.push(gap);
            }
        }
        if samples.len() < 360 {
            if started.elapsed() > Duration::from_secs(20) {
                if set_rate {
                    let _ = bridge::set_frame_rate(0.0, 0, Some(0));
                }
                return self.fail_live(format!("cold_frame timed out at {}/360", samples.len()));
            }
            return Some(Live::ColdFrame {
                phase: 1,
                started,
                warm,
                samples,
                last: marked,
                rate,
                set_rate,
                small,
                rate_rc,
            });
        }
        if set_rate {
            let _ = bridge::set_frame_rate(0.0, 0, Some(0));
        }
        let mut sorted = samples.clone();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let min = sorted[0];
        let p50 = percentile(&sorted, 50, 100);
        let p95 = percentile(&sorted, 95, 100);
        let max = *sorted.last().unwrap_or(&p95);
        let fast = samples.iter().filter(|&&g| g < 11.0).count();
        let sixty = samples.iter().filter(|&&g| (14.0..=19.0).contains(&g)).count();
        let slow = samples.iter().filter(|&&g| g > 22.0).count();
        let period = refresh_period_ms(rate);
        let size_tag = if small { "64x64" } else { "full" };
        let extra = if set_rate { format!(" set_rate={rate_rc}") } else { String::new() };
        let detail = format!(
            "size={size_tag} panel={rate:.0} period_ms={period:.3}{extra} min={min:.2} p50={p50:.2} p95={p95:.2} max={max:.2} fast={fast}/360 sixty={sixty}/360 slow={slow}/360"
        );
        if p50 > period + refresh_slack(period) || matches!(frame_pace(period, min, p95), Pace::Slow) {
            self.fail_live(detail)
        } else {
            self.pass_live(detail)
        }
    }

    fn poll_bar_appearance(
        &mut self,
        ui: &mut Ui<'_>,
        phase: u8,
        started: Instant,
        light_bits: i32,
        dark_bits: i32,
    ) -> Option<Live> {
        match phase {
            0 => {
                ui.set_appearance(Appearance::Light);
                Some(Live::BarAppearance {
                    phase: 1,
                    started: Instant::now(),
                    light_bits,
                    dark_bits,
                })
            }
            1 => {
                if started.elapsed() < Duration::from_millis(500) {
                    return Some(Live::BarAppearance { phase: 1, started, light_bits, dark_bits });
                }
                let Some(bits) = bridge::bar_appearance() else {
                    ui.set_appearance(Appearance::System);
                    return self.fail_live("bar_appearance unreadable in light mode");
                };
                ui.set_appearance(Appearance::Dark);
                Some(Live::BarAppearance {
                    phase: 2,
                    started: Instant::now(),
                    light_bits: bits,
                    dark_bits,
                })
            }
            _ => {
                if started.elapsed() < Duration::from_millis(500) {
                    return Some(Live::BarAppearance { phase: 2, started, light_bits, dark_bits });
                }
                let Some(dark) = bridge::bar_appearance() else {
                    ui.set_appearance(Appearance::System);
                    return self.fail_live("bar_appearance unreadable in dark mode");
                };
                ui.set_appearance(Appearance::System);
                let detail = format!("light={light_bits:#x} dark={dark:#x}");
                if (light_bits & 0x18) == 0x18 && (dark & 0x18) == 0 {
                    self.pass_live(detail)
                } else {
                    self.fail_live(detail)
                }
            }
        }
    }

    fn poll_ime_keys(
        &mut self,
        phase: u8,
        started: Instant,
        mut del_ok: bool,
        enter_ok: bool,
        mut text_after_del: String,
    ) -> Option<Live> {
        let retry = |status: &str| status == "no-connection" || status == "no-view" || status == "timeout";
        match phase {
            0 => {
                let status = bridge::ime("open");
                if status == "ok" {
                    let c = bridge::ime("commit:ab");
                    if c != "ok" {
                        let _ = bridge::ime("reset");
                        self.ime_focus = false;
                        self.page = Page::Home;
                        return self.fail_live(format!("commit:ab failed: {c}"));
                    }
                    Some(Live::ImeKeys {
                        phase: 1,
                        started: Instant::now(),
                        del_ok,
                        enter_ok,
                        text_after_del,
                    })
                } else if retry(&status) && started.elapsed() < Duration::from_secs(4) {
                    Some(Live::ImeKeys { phase: 0, started, del_ok, enter_ok, text_after_del })
                } else {
                    let _ = bridge::ime("reset");
                    self.ime_focus = false;
                    self.page = Page::Home;
                    self.fail_live(format!("ime open: {status}"))
                }
            }
            1 => {
                if self.manual.name == "ab" {
                    let d = bridge::ime("key_del");
                    if d != "ok" {
                        let _ = bridge::ime("reset");
                        self.ime_focus = false;
                        self.page = Page::Home;
                        return self.fail_live(format!("key_del failed: {d}"));
                    }
                    Some(Live::ImeKeys {
                        phase: 2,
                        started: Instant::now(),
                        del_ok,
                        enter_ok,
                        text_after_del,
                    })
                } else if started.elapsed() > Duration::from_secs(2) {
                    let _ = bridge::ime("reset");
                    self.ime_focus = false;
                    self.page = Page::Home;
                    self.fail_live(format!("commit:ab did not reach field: {:?}", self.manual.name))
                } else {
                    Some(Live::ImeKeys { phase: 1, started, del_ok, enter_ok, text_after_del })
                }
            }
            2 => {
                if self.manual.name == "a" || started.elapsed() >= Duration::from_millis(1500) {
                    del_ok = self.manual.name == "a";
                    text_after_del = self.manual.name.clone();
                    let e = bridge::ime("key_enter");
                    if e != "ok" {
                        let _ = bridge::ime("reset");
                        self.ime_focus = false;
                        self.page = Page::Home;
                        return self.fail_live(format!("key_enter failed: {e}"));
                    }
                    Some(Live::ImeKeys {
                        phase: 3,
                        started: Instant::now(),
                        del_ok,
                        enter_ok,
                        text_after_del,
                    })
                } else {
                    Some(Live::ImeKeys { phase: 2, started, del_ok, enter_ok, text_after_del })
                }
            }
            _ => {
                if self.ime_submitted || started.elapsed() >= Duration::from_millis(1500) {
                    let enter_ok = self.ime_submitted;
                    let _ = bridge::ime("reset");
                    self.ime_focus = false;
                    self.page = Page::Home;
                    let detail = format!(
                        "del_ok={del_ok} text_after_del={text_after_del:?} enter_ok={enter_ok}"
                    );
                    if del_ok && enter_ok {
                        self.pass_live(detail)
                    } else {
                        self.fail_live(detail)
                    }
                } else {
                    Some(Live::ImeKeys { phase: 3, started, del_ok, enter_ok, text_after_del })
                }
            }
        }
    }

    fn poll_fling_catch(
        &mut self,
        ui: &mut Ui<'_>,
        phase: u8,
        started: Instant,
        row_mark: usize,
        immediate_menu: bool,
        settled_menu: bool,
    ) -> Option<Live> {
        let overdue = started.elapsed() > Duration::from_secs(10);
        let scale = ui.scale_factor();
        match phase {
            0 if self.hits.list.h > 20.0 && self.hits.hold.w > 20.0 => {
                let list = self.hits.list;
                let x = list.x + list.w / 2.0;
                let y1 = list.bottom() - 12.0;
                let y2 = (y1 - 150.0).max(list.y + 8.0);
                let (x1, py1) = self.phys(x, y1, scale);
                let (x2, py2) = self.phys(x, y2, scale);
                self.results.clear();
                self.wait_for(&format!("audit-fling-swipe {x1} {py1} {x2} {py2}"));
                Some(Live::FlingCatch {
                    phase: 1,
                    started: Instant::now(),
                    row_mark: self.hits.row,
                    immediate_menu,
                    settled_menu,
                })
            }
            0 if overdue => self.fail_live("gestures page did not lay out"),
            0 => Some(Live::FlingCatch {
                phase: 0,
                started,
                row_mark,
                immediate_menu,
                settled_menu,
            }),
            1 => match self.peek_result() {
                Some("fling-ready") => {
                    self.take_result();
                    self.menu_seen = false;
                    let (hx, hy) = self.center(self.hits.hold, scale);
                    self.wait_for(&format!("audit-hold-imm {hx} {hy}"));
                    Some(Live::FlingCatch {
                        phase: 2,
                        started: Instant::now(),
                        row_mark,
                        immediate_menu,
                        settled_menu,
                    })
                }
                Some(other) => {
                    let other = other.to_string();
                    self.take_result();
                    self.fail_live(format!("unexpected fling-ready result {other}"))
                }
                None if overdue => self.fail_live("audit-fling-swipe timed out"),
                None => Some(Live::FlingCatch {
                    phase: 1,
                    started,
                    row_mark,
                    immediate_menu,
                    settled_menu,
                }),
            },
            2 => match self.peek_result() {
                Some("hold-imm-done") => {
                    self.take_result();
                    Some(Live::FlingCatch {
                        phase: 3,
                        started: Instant::now(),
                        row_mark,
                        immediate_menu,
                        settled_menu,
                    })
                }
                Some(other) => {
                    let other = other.to_string();
                    self.take_result();
                    self.fail_live(format!("unexpected hold-imm result {other}"))
                }
                None if overdue => self.fail_live("audit-hold-imm timed out"),
                None => Some(Live::FlingCatch {
                    phase: 2,
                    started,
                    row_mark,
                    immediate_menu,
                    settled_menu,
                }),
            },
            3 => {
                if started.elapsed() < Duration::from_millis(300) {
                    return Some(Live::FlingCatch {
                        phase: 3,
                        started,
                        row_mark,
                        immediate_menu,
                        settled_menu,
                    });
                }
                Some(Live::FlingCatch {
                    phase: 4,
                    started: Instant::now(),
                    row_mark,
                    immediate_menu: self.menu_seen,
                    settled_menu,
                })
            }
            4 => {
                if started.elapsed() < Duration::from_millis(2500) {
                    return Some(Live::FlingCatch {
                        phase: 4,
                        started,
                        row_mark,
                        immediate_menu,
                        settled_menu,
                    });
                }
                self.menu_seen = false;
                let (hx, hy) = self.center(self.hits.hold, scale);
                self.wait_for(&format!("audit-hold-settled {hx} {hy}"));
                Some(Live::FlingCatch {
                    phase: 5,
                    started: Instant::now(),
                    row_mark,
                    immediate_menu,
                    settled_menu,
                })
            }
            5 => match self.peek_result() {
                Some("hold-settled-done") => {
                    self.take_result();
                    Some(Live::FlingCatch {
                        phase: 6,
                        started: Instant::now(),
                        row_mark,
                        immediate_menu,
                        settled_menu,
                    })
                }
                Some(other) => {
                    let other = other.to_string();
                    self.take_result();
                    self.fail_live(format!("unexpected hold-settled result {other}"))
                }
                None if overdue => self.fail_live("audit-hold-settled timed out"),
                None => Some(Live::FlingCatch {
                    phase: 5,
                    started,
                    row_mark,
                    immediate_menu,
                    settled_menu,
                }),
            },
            _ => {
                if started.elapsed() < Duration::from_millis(300) {
                    return Some(Live::FlingCatch {
                        phase: 6,
                        started,
                        row_mark,
                        immediate_menu,
                        settled_menu,
                    });
                }
                let settled = self.menu_seen;
                let detail = format!(
                    "row_before={row_mark} row_now={} immediate_menu={immediate_menu} settled_menu={settled}",
                    self.hits.row
                );
                if immediate_menu && settled {
                    self.pass_live(detail)
                } else {
                    self.fail_live(detail)
                }
            }
        }
    }

    fn poll_overrun(
        &mut self,
        mut warm: u8,
        mut idx: u32,
        mut after_heavy: Vec<f64>,
        mut after_light: Vec<f64>,
        last: Option<Instant>,
        rate: f32,
    ) -> Option<Live> {
        let was_none = last.is_none();
        let (marked, gap) = next_frame_gap(last);
        if was_none {
            idx += 1;
        } else if let Some(gap) = gap {
            if warm < 10 {
                warm += 1;
            } else if idx % 2 == 0 {
                if after_heavy.len() < 30 {
                    after_heavy.push(gap);
                }
            } else if after_light.len() < 30 {
                after_light.push(gap);
            }
            idx += 1;
        }
        if after_heavy.len() < 30 || after_light.len() < 30 {
            return Some(Live::Overrun {
                warm,
                idx,
                after_heavy,
                after_light,
                last: marked,
                rate,
            });
        }
        let mut l2h = after_light.clone();
        l2h.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let mut h2l = after_heavy.clone();
        h2l.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let period = refresh_period_ms(rate);
        let short = after_light.iter().filter(|&&g| g < period * 0.75).count();
        let l2h_min = l2h[0];
        let l2h_p50 = percentile(&l2h, 50, 100);
        let h2l_p50 = percentile(&h2l, 50, 100);
        let detail = format!(
            "panel={rate:.0} period_ms={period:.3} short={short}/{} l2h_min={l2h_min:.2} l2h_p50={l2h_p50:.2} h2l_p50={h2l_p50:.2}",
            after_light.len()
        );
        if short >= 5 {
            self.fail_live(format!("{detail} short-remainder ticks after overrun"))
        } else {
            self.pass_live(detail)
        }
    }

    fn poll_anim_occluded(&mut self, phase: u8, mut ticks: u32, started: Instant) -> Option<Live> {
        match phase {
            0 => {
                ticks += 1;
                if ticks >= 10 {
                    self.results.clear();
                    self.wait_for("audit-occluded");
                    Some(Live::AnimOccluded { phase: 1, ticks, started: Instant::now() })
                } else {
                    Some(Live::AnimOccluded { phase: 0, ticks, started })
                }
            }
            _ => match self.peek_result() {
                Some(res) if res.starts_with("drawn=") => {
                    let res = self.take_result().unwrap_or_default();
                    let n: u32 = res.strip_prefix("drawn=").and_then(|s| s.parse().ok()).unwrap_or(0);
                    let detail = format!("occluded drew {n} frames in 2s");
                    if n > 2 {
                        self.fail_live(detail)
                    } else {
                        self.pass_live(detail)
                    }
                }
                Some(other) => {
                    let other = other.to_string();
                    self.take_result();
                    self.fail_live(format!("unexpected occluded result {other}"))
                }
                None if started.elapsed() > Duration::from_secs(15) => {
                    self.fail_live("audit-occluded host timed out")
                }
                None => Some(Live::AnimOccluded { phase: 1, ticks, started }),
            },
        }
    }

    fn poll_anim_suspend(
        &mut self,
        phase: u8,
        mut ticks: u32,
        started: Instant,
        creates: i32,
        bg_drawn: u32,
        mut warm: u8,
        mut samples: Vec<f64>,
        last: Option<Instant>,
        rate: f32,
    ) -> Option<Live> {
        match phase {
            0 => {
                ticks += 1;
                if ticks >= 10 {
                    self.results.clear();
                    self.wait_for("audit-suspend");
                    Some(Live::AnimSuspend {
                        phase: 1,
                        ticks,
                        started: Instant::now(),
                        creates,
                        bg_drawn,
                        warm,
                        samples,
                        last,
                        rate,
                    })
                } else {
                    Some(Live::AnimSuspend {
                        phase: 0,
                        ticks,
                        started,
                        creates,
                        bg_drawn,
                        warm,
                        samples,
                        last,
                        rate,
                    })
                }
            }
            1 => match self.peek_result() {
                Some(res) if res.starts_with("drawn=") => {
                    let res = self.take_result().unwrap_or_default();
                    let n: u32 = res.strip_prefix("drawn=").and_then(|s| s.parse().ok()).unwrap_or(0);
                    Some(Live::AnimSuspend {
                        phase: 2,
                        ticks,
                        started: Instant::now(),
                        creates,
                        bg_drawn: n,
                        warm: 0,
                        samples: Vec::new(),
                        last: None,
                        rate,
                    })
                }
                Some(other) => {
                    let other = other.to_string();
                    self.take_result();
                    self.fail_live(format!("unexpected suspend result {other}"))
                }
                None if started.elapsed() > Duration::from_secs(25) => {
                    self.fail_live("audit-suspend host timed out")
                }
                None => Some(Live::AnimSuspend {
                    phase: 1,
                    ticks,
                    started,
                    creates,
                    bg_drawn,
                    warm,
                    samples,
                    last,
                    rate,
                }),
            },
            _ => {
                let counts = bridge::counts();
                if counts.creates != creates {
                    return self.fail_live(format!(
                        "activity recreated {creates}->{} bg_drawn={bg_drawn}",
                        counts.creates
                    ));
                }
                let (marked, gap) = next_frame_gap(last);
                if let Some(gap) = gap {
                    if warm < 5 {
                        warm += 1;
                    } else if samples.len() < 24 {
                        samples.push(gap);
                    }
                }
                if samples.len() < 24 {
                    if started.elapsed() > Duration::from_secs(10) {
                        return self.fail_live(format!(
                            "resume stalled at {}/24 bg_drawn={bg_drawn}",
                            samples.len()
                        ));
                    }
                    return Some(Live::AnimSuspend {
                        phase: 2,
                        ticks,
                        started,
                        creates,
                        bg_drawn,
                        warm,
                        samples,
                        last: marked,
                        rate,
                    });
                }
                let mut sorted = samples.clone();
                sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                let resume_min = sorted[0];
                let resume_p50 = percentile(&sorted, 50, 100);
                let detail = format!(
                    "bg_drawn={bg_drawn} creates={creates} resume_min={resume_min:.2} resume_p50={resume_p50:.2}"
                );
                if bg_drawn > 0 {
                    self.fail_live(detail)
                } else {
                    self.pass_live(detail)
                }
            }
        }
    }

    fn poll_surface(&mut self, phase: u8, started: Instant, creates: i32, mark: u32) -> Option<Live> {
        match phase {
            0 => {
                self.results.clear();
                self.wait_for("surface");
                Some(Live::Surface { phase: 1, started: Instant::now(), creates, mark })
            }
            1 => match self.peek_result() {
                Some(result) if result.starts_with("pass") => {
                    let result = self.take_result().unwrap_or_default();
                    let counts = bridge::counts();
                    if counts.creates != creates || self.mark != mark {
                        self.fail_live(format!(
                            "state reset creates {creates}->{} mark {mark}->{}",
                            counts.creates, self.mark
                        ))
                    } else {
                        self.pass_live(format!("{result} creates={creates} mark={mark}"))
                    }
                }
                Some(result) if result.starts_with("fail") => {
                    let result = self.take_result().unwrap_or_default();
                    self.fail_live(result)
                }
                Some(other) => self.fail_live(format!("unexpected surface result {other}")),
                None if started.elapsed() > Duration::from_secs(15) => self.fail_live("surface host timed out"),
                None => Some(Live::Surface { phase, started, creates, mark }),
            },
            _ => self.fail_live(format!("surface phase {phase}")),
        }
    }

    fn poll_ime(&mut self, ui: &mut Ui<'_>, phase: u8, started: Instant) -> Option<Live> {
        let overdue = started.elapsed() > Duration::from_secs(4);
        let preedit = ui.input().preedit.clone();
        let typed = ui.input().text.clone();
        let name = self.manual.name.clone();
        let advance = |phase| Live::Ime { phase, started: Instant::now() };
        let retry = |status: &str| status == "no-connection" || status == "no-view" || status == "timeout";
        match phase {
            0 => {
                self.manual.name.clear();
                let _ = bridge::ime("reset");
                Some(advance(1))
            }
            1 => {
                self.ime_focus = true;
                Some(advance(2))
            }
            2 => {
                let status = bridge::ime("preedit:ni");
                if status == "ok" {
                    Some(advance(3))
                } else if retry(&status) && !overdue {
                    Some(Live::Ime { phase, started })
                } else {
                    self.ime_focus = false;
                    self.fail_live(format!("preedit ni: {status}"))
                }
            }
            3 if preedit == "ni" => self.ime_send(ui, "preedit:nih", 4, started, overdue),
            4 if preedit == "nih" => self.ime_send(ui, "commit:你", 5, started, overdue),
            5 if typed == "你" && preedit.is_empty() => Some(advance(6)),
            6 if name == "你" => self.ime_send(ui, "preedit:hao", 7, started, overdue),
            // A pinyin IME shortens the composing text. deleteSurroundingText leaves it alone.
            7 if preedit == "hao" => self.ime_send(ui, "preedit:ha", 8, started, overdue),
            8 if preedit == "ha" => self.ime_send(ui, "commit:好", 9, started, overdue),
            9 if typed == "好" && preedit.is_empty() => Some(advance(10)),
            10 if name == "你好" => self.ime_send(ui, "backspace", 11, started, overdue),
            11 if name == "你" => self.ime_send(ui, "enter", 12, started, overdue),
            12 if self.ime_submitted => {
                self.ime_focus = false;
                self.pass_live(format!("name={name}"))
            }
            _ if overdue => {
                self.ime_focus = false;
                self.fail_live(format!("phase {phase} name={name:?} preedit={preedit:?} text={typed:?}"))
            }
            _ => Some(Live::Ime { phase, started }),
        }
    }

    fn ime_send(&mut self, _ui: &mut Ui<'_>, op: &str, phase: u8, started: Instant, overdue: bool) -> Option<Live> {
        let status = bridge::ime(op);
        if status == "ok" {
            Some(Live::Ime { phase, started: Instant::now() })
        } else if (status == "no-connection" || status == "no-view" || status == "timeout") && !overdue {
            Some(Live::Ime { phase: phase - 1, started })
        } else {
            self.ime_focus = false;
            self.fail_live(format!("{op}: {status}"))
        }
    }

    fn poll_keyboard(
        &mut self,
        ui: &mut Ui<'_>,
        phase: u8,
        started: Instant,
        bottom0: i32,
        prev: i32,
        stable: u8,
    ) -> Option<Live> {
        let overdue = started.elapsed() > Duration::from_secs(10);
        let bottom = self.logical_bottom(ui).unwrap_or(-1);
        let grown = bottom >= bottom0 + 80 && self.area_fits(ui);
        let shut = bottom >= 0 && bottom <= bottom0 + 40;
        let stay = |prev, stable| Live::Keyboard { phase, started, bottom0, prev, stable };
        match phase {
            0 if started.elapsed() >= Duration::from_millis(400) && prev == bottom && prev >= 0 => {
                self.page = Page::Text;
                self.ime_focus = true;
                Some(Live::Keyboard { phase: 1, started: Instant::now(), bottom0: bottom, prev, stable: 0 })
            }
            0 if overdue => self.fail_live(format!("bottom inset did not settle at {bottom}")),
            0 => Some(Live::Keyboard { phase, started, bottom0, prev: bottom, stable }),
            1 => Some(Live::Keyboard { phase: 2, started: Instant::now(), bottom0, prev, stable: 0 }),
            2 if grown => {
                self.wait_for("keyboard-hide");
                self.anchor = Rect::default();
                Some(Live::Keyboard { phase: 3, started: Instant::now(), bottom0, prev: bottom, stable: 0 })
            }
            2 if overdue => {
                self.page = Page::Home;
                self.ime_focus = false;
                self.fail_live(format!(
                    "keyboard bottom {bottom0} -> {bottom}, content {}",
                    self.rect_text(self.content)
                ))
            }
            3 if shut && self.ime_field.w > 20.0 && self.content.h >= 600.0 => {
                let (stable, ready) = self.settled(self.ime_field, stable);
                if ready {
                    let (x, y) = self.center(self.ime_field, ui.scale_factor());
                    self.wait_for(&format!("keyboard-show {x} {y}"));
                    Some(Live::Keyboard { phase: 4, started: Instant::now(), bottom0, prev: bottom, stable: 0 })
                } else {
                    Some(stay(bottom, stable))
                }
            }
            3 if overdue => {
                self.page = Page::Home;
                self.ime_focus = false;
                self.fail_live(format!(
                    "keyboard layout did not settle, bottom {bottom0} -> {bottom}, field {}, content {}",
                    self.rect_text(self.ime_field),
                    self.rect_text(self.content)
                ))
            }
            3 => Some(stay(bottom, 0)),
            4 if grown => {
                self.page = Page::Home;
                self.ime_focus = false;
                Some(Live::Keyboard { phase: 5, started: Instant::now(), bottom0, prev: bottom, stable: 0 })
            }
            4 if overdue => {
                self.page = Page::Home;
                self.ime_focus = false;
                self.fail_live(format!(
                    "keyboard did not return, bottom {bottom0} -> {bottom}, field {}, content {}, {}",
                    self.rect_text(self.ime_field),
                    self.rect_text(self.content),
                    self.waiting
                ))
            }
            5 if shut => self.pass_live(format!("bottom {bottom0} -> open -> {bottom}")),
            5 if overdue => self.fail_live(format!("keyboard did not close, bottom {bottom0} -> {bottom}")),
            _ => Some(stay(prev, stable)),
        }
    }

    fn wait_for(&mut self, line: &str) {
        if self.waiting == line {
            return;
        }
        self.waiting = line.to_string();
        bridge::log_line(&format!("WAIT {line}"));
    }

    fn take_result(&mut self) -> Option<String> {
        if self.results.is_empty() {
            None
        } else {
            Some(self.results.remove(0))
        }
    }

    fn peek_result(&self) -> Option<&str> {
        self.results.first().map(String::as_str)
    }

    fn logical_insets(&self, ui: &Ui<'_>) -> Option<[f32; 4]> {
        let sides = bridge::insets()?;
        let scale = ui.scale_factor().max(0.01);
        Some(sides.map(|side| side as f32 / scale))
    }

    fn logical_bottom(&self, ui: &Ui<'_>) -> Option<i32> {
        self.logical_insets(ui).map(|sides| sides[3].round() as i32)
    }

    fn area_fits(&self, ui: &Ui<'_>) -> bool {
        let Some([left, top, right, bottom]) = self.logical_insets(ui) else {
            return false;
        };
        let (width, height) = ui.window_size();
        let rect = self.content;
        let slop = 2.0;
        (rect.x - left).abs() <= slop
            && (rect.y - top).abs() <= slop
            && (rect.right() - (width - right)).abs() <= slop
            && (rect.bottom() - (height - bottom)).abs() <= slop
    }

    fn phys(&self, x: f32, y: f32, scale: f32) -> (i32, i32) {
        ((x * scale).round() as i32, (y * scale).round() as i32)
    }

    fn center(&self, rect: Rect, scale: f32) -> (i32, i32) {
        self.phys(rect.x + rect.w / 2.0, rect.y + rect.h / 2.0, scale)
    }

    fn word_point(&self, ui: &Ui<'_>) -> (i32, i32) {
        let (x, y, advance, line) = self.text_origin(ui);
        self.phys(x + advance / 2.0, y + line / 2.0, ui.scale_factor())
    }

    fn copy_point(&self, ui: &Ui<'_>) -> (i32, i32) {
        let theme = ui.theme();
        let font = Font::ui(theme.font_size_sm);
        let pad = theme.spacing * 1.25;
        let locale = ui.locale();
        let labels = [locale.cut, locale.copy, locale.paste, locale.select_all];
        let widths: Vec<f32> = labels
            .iter()
            .map(|label| ui.font_system().measure(font, label) + 2.0 * pad)
            .collect();
        let menu_w = widths.iter().copied().sum::<f32>() + 8.0;
        let height = theme.control_height_sm + 8.0;
        let (origin_x, top, advance, line) = self.text_origin(ui);
        let bottom = top + line;
        let middle = origin_x + advance / 2.0;
        let above = top - 12.0 - 8.0 - height;
        let menu_y = if above >= 8.0 { above } else { bottom + 12.0 + 8.0 };
        let menu_x = middle - menu_w / 2.0;
        let copy_x = menu_x + 4.0 + widths[0] + widths[1] / 2.0;
        self.phys(copy_x, menu_y + height / 2.0, ui.scale_factor())
    }

    /// Text origin x, line top, word advance, and line height inside the gesture field.
    fn text_origin(&self, ui: &Ui<'_>) -> (f32, f32, f32, f32) {
        let theme = ui.theme();
        let font = Font::ui(theme.font_size);
        let metrics = ui.font_system().metrics(font);
        let line = (metrics.ascent + metrics.descent).ceil();
        let pad_x = theme.spacing * 1.75 * 10.0 / 14.0;
        let pad_y = ((theme.control_height - line) / 2.0).max(2.0);
        let advance = ui.font_system().measure(font, &self.word);
        let field = self.hits.field;
        (field.x + pad_x, field.y + pad_y, advance, line)
    }

    fn rect_text(&self, rect: Rect) -> String {
        format!("({:.0},{:.0} {:.0}x{:.0})", rect.x, rect.y, rect.w, rect.h)
    }

    /// Counts frames where `rect` matches the previous one. Ready after three unchanged frames.
    fn settled(&mut self, rect: Rect, stable: u8) -> (u8, bool) {
        let same = (rect.x - self.anchor.x).abs() < 0.5
            && (rect.y - self.anchor.y).abs() < 0.5
            && (rect.w - self.anchor.w).abs() < 0.5
            && (rect.h - self.anchor.h).abs() < 0.5
            && rect.w > 1.0;
        self.anchor = rect;
        let stable = if same { stable.saturating_add(1) } else { 0 };
        (stable, stable >= 3)
    }

    fn finish_live(&mut self, outcome: Outcome) {
        let ms = self.runner.as_ref().map(|runner| runner.started.elapsed().as_secs_f64() * 1000.0).unwrap_or(0.0);
        self.live = None;
        self.waiting.clear();
        self.results.clear();
        self.record(outcome, ms);
    }

    fn record(&mut self, outcome: Outcome, ms: f64) {
        let Some(runner) = self.runner.as_mut() else {
            return;
        };
        if runner.index >= runner.order.len() {
            return;
        }
        let case = &cases::catalog()[runner.order[runner.index]];
        let record = Record {
            suite: case.suite.into(),
            name: case.name.into(),
            status: outcome.name().into(),
            detail: outcome.detail,
            ms,
        };
        runner.index += 1;
        let done = runner.index >= runner.order.len();
        self.report.add(record);
        if done {
            self.finish_run();
        }
    }

    fn finish_run(&mut self) {
        self.report.finish();
        self.runner = None;
        self.live = None;
        self.page = Page::Home;
        self.progress.clear();
        self.stress_open = false;
        self.scroll_end = false;
    }

    fn current_name(&self) -> String {
        let Some(runner) = &self.runner else {
            return String::new();
        };
        let case = &cases::catalog()[runner.order[runner.index]];
        format!("{}.{}", case.suite, case.name)
    }

    fn note_sample(&mut self, label: &str) -> mem::Sample {
        let sample = mem::sample();
        self.mem_text = format!(
            "rss {} kB  pss {} kB  native {}",
            sample.rss_kb, sample.pss_kb, sample.native_heap
        );
        self.report.add_sample(MemSample {
            label: label.into(),
            rss_kb: sample.rss_kb,
            pss_kb: sample.pss_kb,
            native_heap: sample.native_heap,
            peak_rss_kb: sample.peak_rss_kb,
        });
        sample
    }

    fn draw(&mut self, ui: &mut Ui<'_>) {
        if matches!(
            self.live,
            Some(
                Live::Frame { .. }
                    | Live::ColdFrame { phase: 1, .. }
                    | Live::Overrun { .. }
                    | Live::AnimOccluded { .. }
                    | Live::AnimSuspend { .. }
            )
        ) {
            self.frame_tick = self.frame_tick.wrapping_add(1);
            let tick = self.frame_tick;
            let small = matches!(self.live, Some(Live::ColdFrame { phase: 1, small: true, .. }));
            let (cw, ch) = if small { (Sizing::Fixed(64.0), Sizing::Fixed(64.0)) } else { (Sizing::FILL, Sizing::FILL) };
            let response = ui.canvas(cw, ch).paint(|p| {
                let (w, h) = p.size();
                let color = Color::hex(0x1a2744 + (tick % 32) * 0x101);
                p.rect(Rect::new(0.0, 0.0, w, h), color);
            });
            self.canvas_h = response.rect().h;
            if let Some(Live::Overrun { idx, rate, .. }) = &self.live
                && *idx % 2 == 0
            {
                let sleep_ms = (refresh_period_ms(*rate) + 2.5).round() as u64;
                std::thread::sleep(Duration::from_millis(sleep_ms));
            }
            return;
        }
        let insets = bridge::insets()
            .map(|s| format!("{},{},{},{}", s[0], s[1], s[2], s[3]))
            .unwrap_or_else(|| "none".into());
        let night = bridge::night().map(|night| if night { "night" } else { "day" }).unwrap_or("?");
        let counts = bridge::counts();
        let (_, column) = ui.column().fill().p(16).gap(8).children_with_response(|ui| {
            let (_, probe) = ui.column().children_with_response(|ui| {
                ui.text("Ag");
            });
            self.probe_h = probe.rect().h;
            ui.text(&self.mem_text).text_sm();
            ui.text(format_args!(
                "insets {insets}  {night}  {:.0} dpi  creates {} pauses {} resumes {} mark {}",
                ui.scale_factor() * 160.0,
                counts.creates,
                counts.pauses,
                counts.resumes,
                self.mark
            ))
            .text_sm();
            ui.text(format_args!("last {cmd}", cmd = self.last_cmd)).text_sm().muted();
            if !self.progress.is_empty() {
                ui.text(&self.progress);
            }
            if self.runner.is_some() {
                if ui.button("Stop").clicked() {
                    self.cancel_run();
                    self.page = Page::Home;
                }
            }
            match self.page {
                Page::Home | Page::Running => self.draw_home(ui),
                Page::Controls => manual::controls(ui, &mut self.manual),
                Page::List => manual::list(ui, self.scroll_end),
                Page::Popups => manual::popups(ui),
                Page::Text => {
                    let (submitted, field) = manual::text_page(ui, &mut self.manual, self.ime_focus);
                    if submitted {
                        self.ime_submitted = true;
                    }
                    self.ime_field = field;
                }
                Page::Theme => manual::theme(ui, &mut self.manual),
                Page::Gestures => {
                    let hits = manual::gestures(ui, &mut self.taps, &mut self.volume, &mut self.word);
                    self.menu_seen |= hits.menu;
                    self.hits = hits;
                }
            }
            if self.stress_open {
                ui.open_dialog("stress");
            } else {
                ui.close_dialog("stress");
            }
            ui.dialog("stress").title("Stress").children(|ui| {
                ui.text("dialog");
            });
        });
        self.content = column.rect();
    }

    fn draw_home(&mut self, ui: &mut Ui<'_>) {
        ui.heading("CPUI Android test");
        let (pass, fail, skip) = self.report.summary();
        ui.text(format_args!("{pass} passed, {fail} failed, {skip} skipped"));
        if ui.button("Mark").clicked() {
            self.mark += 1;
        }
        if self.runner.is_none() {
            if ui.button("Run all").clicked() {
                self.begin_run("");
            }
            ui.row().gap(8).children(|ui| {
                for suite in ["inputs", "popups", "platform", "probes"] {
                    if ui.button(suite).clicked() {
                        self.begin_run(suite);
                    }
                }
            });
        }
    }
}

/// Measures the gap since `last` when at least 1.0 ms has elapsed, ignoring duplicate
/// `ui()` passes inside the same frame.
fn next_frame_gap(last: Option<Instant>) -> (Option<Instant>, Option<f64>) {
    let now = Instant::now();
    let Some(prev) = last else {
        return (Some(now), None);
    };
    let gap = now.saturating_duration_since(prev).as_secs_f64() * 1000.0;
    if gap < 1.0 {
        (Some(prev), None)
    } else {
        (Some(now), Some(gap))
    }
}

fn percentile(sorted: &[f64], num: usize, den: usize) -> f64 {
    let index = (sorted.len() * num / den).min(sorted.len() - 1);
    sorted[index]
}

/// One display refresh, in milliseconds. `hz` is the panel rate.
fn refresh_period_ms(hz: f32) -> f64 {
    1000.0 / f64::from(hz.max(1.0))
}

/// How a `request_repaint` loop sits on the display refresh.
enum Pace {
    /// The fastest frames and the p95 both landed on one refresh.
    OnTime,
    /// The fastest frames hit one refresh. The p95 missed one and caught the next.
    Late,
    /// The loop never held the refresh. The old 60 Hz timer did this on a faster panel:
    /// it waited 16.666 ms after the frame, so a 120 Hz run sat near 26 ms.
    Slow,
}

/// Slack around one refresh. A 60 Hz emulator stayed within a few hundredths of a
/// millisecond. Two milliseconds covers looper delay, and at 60 Hz the allowance grows
/// to 15 percent of the period. That is still short of the old timer, which added a
/// full 16.666 ms after the frame.
fn refresh_slack(period_ms: f64) -> f64 {
    (period_ms * 0.15).max(2.0)
}

fn frame_pace(period_ms: f64, wall_min: f64, wall_p95: f64) -> Pace {
    let slack = refresh_slack(period_ms);
    let one = period_ms + slack;
    let two = period_ms * 2.0 + slack;
    if wall_min > one || wall_p95 > two {
        Pace::Slow
    } else if wall_p95 > one {
        Pace::Late
    } else {
        Pace::OnTime
    }
}

fn poke_later(ms: u64) {
    if POKE.swap(true, Ordering::Relaxed) {
        return;
    }
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(ms));
        POKE.store(false, Ordering::Relaxed);
        bridge::wake();
    });
}

fn poke_once(ms: u64) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(ms));
        bridge::wake();
    });
}

fn panic_message(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        (*text).to_string()
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else {
        "case panicked".into()
    }
}

fn save_snapshot() -> Result<String, String> {
    let dir = bridge::files_dir().ok_or("files dir unavailable")?;
    let path = std::path::PathBuf::from(dir).join("snapshot.png");
    struct Shot;
    impl App for Shot {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            ui.heading("snapshot");
        }
    }
    let mut target = Offscreen::new(240.0, 80.0, 1.0).map_err(|error| error.to_string())?;
    let mut ctx = Context::new(Theme {
        motion: 0.0,
        ..Theme::light()
    });
    let mut shot = Shot;
    ctx.frame(&mut target, &mut shot);
    let snap = target.snapshot();
    let mut rgba = Vec::with_capacity(snap.pixels.len() * 4);
    for pixel in &snap.pixels {
        rgba.extend_from_slice(&[
            (pixel >> 16) as u8,
            (pixel >> 8) as u8,
            *pixel as u8,
            (pixel >> 24) as u8,
        ]);
    }
    let mut file = std::fs::File::create(&path).map_err(|error| error.to_string())?;
    let mut encoder = png::Encoder::new(&mut file, snap.width, snap.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|error| error.to_string())?;
    writer.write_image_data(&rgba).map_err(|error| error.to_string())?;
    writer.finish().map_err(|error| error.to_string())?;
    Ok(path.display().to_string())
}

/// Options kept here so `android_main` stays short. The name is the window title.
pub fn options() -> Options {
    Options::new("CPUI Test")
}
