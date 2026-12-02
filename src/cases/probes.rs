//! Frame times and which system fonts the process actually opened.

use std::collections::BTreeSet;
use std::time::Instant;

use cpui::{App, Context, Offscreen, Theme, Ui};

use super::Outcome;

const CANDIDATES: &[&str] = &[
    "/system/fonts/Roboto-Regular.ttf",
    "/system/fonts/RobotoStatic-Regular.ttf",
    "/system/fonts/DroidSans.ttf",
    "/system/fonts/DroidSansMono.ttf",
    "/system/fonts/CutiveMono.ttf",
    "/system/fonts/NotoSansCJK-Regular.ttc",
    "/system/fonts/NotoSansSC-Regular.otf",
    "/system/fonts/NotoNaskhArabicUI-Regular.ttf",
    "/system/fonts/NotoNaskhArabic-Regular.ttf",
    "/system/fonts/NotoSansArabic-Regular.ttf",
    "/system/fonts/NotoSansHebrew-Regular.ttf",
    "/system/fonts/NotoSansSymbols-Regular-Subsetted.ttf",
    "/system/fonts/NotoColorEmoji.ttf",
    "/system/fonts/DroidSansFallback.ttf",
];

pub fn fonts() -> Outcome {
    let present: Vec<_> = CANDIDATES
        .iter()
        .copied()
        .filter(|path| std::path::Path::new(path).is_file())
        .collect();
    let mut target = match Offscreen::new(80.0, 40.0, 1.0) {
        Ok(target) => target,
        Err(error) => {
            return Outcome::fail(format!("no UI font opened: {error}; present {}", present.join(" ")));
        }
    };
    struct Blank;
    impl App for Blank {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            ui.text("Aa汉字");
        }
    }
    let mut ctx = Context::new(Theme::light());
    ctx.frame(&mut target, &mut Blank);
    let maps = std::fs::read_to_string("/proc/self/maps").unwrap_or_default();
    let mut opened = BTreeSet::new();
    for line in maps.lines() {
        if let Some(path) = line.split_whitespace().last()
            && path.starts_with("/system/fonts/")
        {
            opened.insert(path.to_string());
        }
    }
    let opened: Vec<_> = opened.into_iter().collect();
    Outcome::detail(format!("present [{}] mapped [{}]", present.join(" "), opened.join(" ")))
}

struct Idle;

impl App for Idle {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.heading("Idle");
    }
}

struct Full {
    n: u32,
}

impl App for Full {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.column().children(|ui| {
            for i in 0..40 {
                ui.text(format_args!("line {i} {}", self.n));
            }
        });
    }
}

struct LongList {
    row: usize,
}

impl App for LongList {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let list = ui.list(100_000).row_height(24.0).h(300).show(|ui, row| {
            ui.text(format_args!("Row {row}"));
        });
        ui.scroll_to_row(&list, self.row);
    }
}

pub fn frames() -> Outcome {
    let theme = Theme {
        motion: 0.0,
        ..Theme::light()
    };
    let mut target = match Offscreen::new(400.0, 300.0, 1.0) {
        Ok(target) => target,
        Err(error) => return Outcome::fail(error.to_string()),
    };
    let mut ctx = Context::new(theme);
    let mut idle = Idle;
    ctx.frame(&mut target, &mut idle);
    let started = Instant::now();
    ctx.frame(&mut target, &mut idle);
    let idle_ms = started.elapsed().as_secs_f64() * 1000.0;

    let mut full = Full { n: 0 };
    ctx.frame(&mut target, &mut full);
    let mut full_ms = 0.0_f64;
    for n in 1..8 {
        full.n = n;
        let started = Instant::now();
        ctx.frame(&mut target, &mut full);
        full_ms = full_ms.max(started.elapsed().as_secs_f64() * 1000.0);
    }

    let mut list = LongList { row: 0 };
    ctx.frame(&mut target, &mut list);
    let mut samples = Vec::with_capacity(30);
    for step in 1..=30 {
        list.row = step * 40;
        let started = Instant::now();
        ctx.frame(&mut target, &mut list);
        samples.push(started.elapsed().as_secs_f64() * 1000.0);
    }
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let p95 = samples[samples.len() * 95 / 100];
    let detail = format!("idle {idle_ms:.2}ms full {full_ms:.2}ms list p95 {p95:.2}ms");
    if p95 > 16.0 {
        return Outcome::fail(format!("{detail} exceeds 16ms"));
    }
    if p95 > 8.0 {
        return Outcome::detail(format!("{detail} warn above 8ms"));
    }
    Outcome::detail(detail)
}
