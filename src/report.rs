//! JSON report under the app files directory, plus the log lines the host script scrapes.

use std::fs;
use std::path::PathBuf;

use crate::bridge;

#[derive(Clone)]
pub struct Record {
    pub suite: String,
    pub name: String,
    pub status: String,
    pub detail: String,
    pub ms: f64,
}

#[derive(Clone)]
pub struct MemSample {
    pub label: String,
    pub rss_kb: u64,
    pub pss_kb: u64,
    pub native_heap: u64,
    pub peak_rss_kb: u64,
}

pub struct Report {
    pub records: Vec<Record>,
    pub samples: Vec<MemSample>,
    path: Option<PathBuf>,
}

impl Report {
    pub fn new() -> Report {
        Report {
            records: Vec::new(),
            samples: Vec::new(),
            path: None,
        }
    }

    pub fn add(&mut self, record: Record) {
        let status = record.status.to_uppercase();
        bridge::log_line(&format!(
            "CASE {}.{} {status} {:.1}ms {}",
            record.suite, record.name, record.ms, record.detail
        ));
        self.records.push(record);
        self.write();
    }

    pub fn add_sample(&mut self, sample: MemSample) {
        bridge::log_line(&format!(
            "MEM label={} rss_kb={} pss_kb={} native_heap={} peak_rss_kb={}",
            sample.label, sample.rss_kb, sample.pss_kb, sample.native_heap, sample.peak_rss_kb
        ));
        self.samples.push(sample);
        self.write();
    }

    pub fn summary(&self) -> (usize, usize, usize) {
        let mut pass = 0;
        let mut fail = 0;
        let mut skip = 0;
        for record in &self.records {
            match record.status.as_str() {
                "pass" => pass += 1,
                "fail" => fail += 1,
                _ => skip += 1,
            }
        }
        (pass, fail, skip)
    }

    pub fn finish(&mut self) {
        let (pass, fail, skip) = self.summary();
        bridge::log_line(&format!("SUMMARY pass={pass} fail={fail} skip={skip}"));
        self.write();
        if let Some(path) = &self.path {
            bridge::log_line(&format!("REPORT {}", path.display()));
        }
    }

    fn write(&mut self) {
        if self.path.is_none() {
            self.path = bridge::files_dir().map(|dir| PathBuf::from(dir).join("report.json"));
        }
        let Some(path) = &self.path else {
            return;
        };
        let json = self.to_json();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(path, json);
    }

    fn to_json(&self) -> String {
        let mut out = String::from("{\n  \"cases\": [\n");
        for (i, record) in self.records.iter().enumerate() {
            if i > 0 {
                out.push_str(",\n");
            }
            out.push_str(&format!(
                "    {{\"suite\": \"{}\", \"name\": \"{}\", \"status\": \"{}\", \"ms\": {:.3}, \"detail\": \"{}\"}}",
                esc(&record.suite),
                esc(&record.name),
                esc(&record.status),
                record.ms,
                esc(&record.detail)
            ));
        }
        out.push_str("\n  ],\n  \"samples\": [\n");
        for (i, sample) in self.samples.iter().enumerate() {
            if i > 0 {
                out.push_str(",\n");
            }
            out.push_str(&format!(
                "    {{\"label\": \"{}\", \"rss_kb\": {}, \"pss_kb\": {}, \"native_heap\": {}, \"peak_rss_kb\": {}}}",
                esc(&sample.label),
                sample.rss_kb,
                sample.pss_kb,
                sample.native_heap,
                sample.peak_rss_kb
            ));
        }
        out.push_str("\n  ]\n}\n");
        out
    }
}

fn esc(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}
