//! Process memory from `/proc` and from `Debug.getMemoryInfo`.

use crate::bridge;

#[derive(Clone, Copy)]
pub struct Sample {
    pub rss_kb: u64,
    pub peak_rss_kb: u64,
    pub pss_kb: u64,
    pub native_heap: u64,
}

pub fn sample() -> Sample {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let rollup = std::fs::read_to_string("/proc/self/smaps_rollup").unwrap_or_default();
    let java = bridge::java_memory();
    let pss = kb(&rollup, "Pss:");
    Sample {
        rss_kb: kb(&status, "VmRSS:"),
        peak_rss_kb: kb(&status, "VmHWM:"),
        pss_kb: if pss > 0 { pss } else { java.pss_kb },
        native_heap: java.native_heap,
    }
}

fn kb(text: &str, key: &str) -> u64 {
    text.lines()
        .find(|line| line.starts_with(key))
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|value| value.parse().ok())
        .unwrap_or(0)
}

/// RSS growth above the idle sample that counts as a leak, in kB.
pub const LEAK_KB: u64 = 20 * 1024;

pub fn leaked(idle_rss: u64, later_rss: u64) -> bool {
    later_rss > idle_rss.saturating_add(LEAK_KB)
}
