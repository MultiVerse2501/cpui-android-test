//! On-device function tests for CPUI.

mod app;
mod bridge;
mod cases;
mod manual;
mod mem;
mod report;

/// Called by `CpuiActivity` once the activity exists.
#[cfg(target_os = "android")]
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
fn android_main(android: cpui::AndroidApp) {
    bridge::install(&android);
    cases::install_translations();
    if let Err(error) = cpui::run(android, app::options(), app::Shell::new()) {
        bridge::log_line(&format!("run failed: {error}"));
    }
}
