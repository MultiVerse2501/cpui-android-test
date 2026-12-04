# CPUI Android tests

On-device function tests for [CPUI](https://github.com/DEEIX-AI/cpui). The app is `dev.cpui.androidtest`. Cases run inside the process and report on logcat tag `CPUI_TEST`. A debug broadcast receiver accepts commands from `adb`.

This repo does not vendor CPUI. Clone CPUI as a sibling of this repo. `Cargo.toml` depends on `../cpui/crates/cpui`. The Android frame clock (#132) has to be in that checkout. The published 0.1.3 crate still paces Android on a 60 Hz timer.

## Requirements

- Rust 1.89 or newer, with the `aarch64-linux-android` target
- [cargo-ndk](https://github.com/bbqsrc/cargo-ndk)
- Android SDK, platform 36 or newer, and NDK `28.2.13676358`. `ANDROID_HOME` points at the SDK.
- JDK 17 or newer. `JAVA_HOME` points at it.
- A device with USB debugging, visible to `adb`

`scripts/setup-toolchain.ps1` is an optional Windows bootstrap. It adds the Rust target, NDK `28.2.13676358`, and `cargo-ndk`. It expects an Android SDK and a JDK to be installed already.

On a Windows host whose linker cannot see `kernel32` and the UCRT, `android/app/build.gradle.kts` adds two library directories to `LIB` when those directories exist. A machine with a normal Windows SDK on `LIB` does not need them.

## Build and run

Set `ANDROID_HOME` and `JAVA_HOME`, then:

```powershell
./scripts/adb-test.ps1 -Install
```

`-Install` builds the release native library, installs the debug APK, runs every case, and prints `dumpsys meminfo`. The exit code is 1 when a case fails. Without `-Install`, the script runs the APK already on the device.

The script writes `scripts/report.json` on the machine that ran it. That file stays local. Pass `-Suite` to run one suite or one `suite.case`. Omit it to run the full suite.

## Commands

```text
adb shell am broadcast -n dev.cpui.androidtest/.CommandReceiver -a dev.cpui.androidtest.COMMAND --es cmd run --es arg inputs
```

The receiver is exported so `adb shell am broadcast` can reach it. It only queues test commands.

`cmd` is `list`, `run` (all, one suite, or `suite.case`), `screen` (`home`, `controls`, `list`, `popups`, `text`, `theme`), `mem`, `mem-watch` (`on`, `off`, `dump`), `insets`, `snapshot`, `ready`, or `result`.

`run-as dev.cpui.androidtest cat files/report.json` reads the report on the device. `snapshot` writes `files/snapshot.png`.

## What the suite covers

Offscreen cases build a small CPUI interface in memory and check widget values. Live cases drive the real window: safe area, touch, night mode, the input method, the keyboard, rotation, backgrounding, and a full-window `request_repaint` probe. That probe checks the redraws follow `Display.getRefreshRate`. The published 0.1.3 release still paces Android on a 60 Hz timer, so the checkout has to include the frame clock.

`platform.file_dialog` is skipped. The [distribution guide](https://cpui.io/guides/distribution/) already says `ui.show_file_dialog` has no Android result yet.

## Device results, 2026-12-04

Full 66-case suite on three phones. The before tree is CPUI `dev` at `f4a1586` (system text size, #134, which already includes the frame clock). The after tree is that same commit with the changes from [#151](https://github.com/DEEIX-AI/cpui/pull/151), [#152](https://github.com/DEEIX-AI/cpui/pull/152), and [#153](https://github.com/DEEIX-AI/cpui/pull/153) applied together.

| Phone | Before | After |
|---|---|---|
| OPPO Reno 5a (A103OP), Android 12 | 58 passed, 7 failed, 1 skipped | 60 passed, 5 failed, 1 skipped |
| Google Pixel 10, Android 17 | 59 passed, 6 failed, 1 skipped | 65 passed, 0 failed, 1 skipped |
| OnePlus 13 (CPH2723), Android 16 | 57 passed, 8 failed, 1 skipped | 60 passed, 5 failed, 1 skipped |

The Reno paced the app at 60 Hz. The Pixel ran at 120 Hz once the presenter change was applied. The OnePlus display reported 120 Hz while the steady loop stayed near 16.6 ms.

### Solved in CPUI

These failed on every phone before the three changes and passed on every phone after them.

- **#151.** A touch outside a flinging scroll area was caught, and a touch-hold did not open its menu. After the fix the menu opens during the fling.
- **#152.** Enter from `InputConnection.sendKeyEvent` was dropped. Backspace already worked. After the fix Enter submits.
- **#153.** Presenting by copying the whole surface missed the refresh. On the Pixel, cold-loop p95 fell from 24–27 ms, with 26–30 of 360 frames slow, to p50 8.32 ms and p95 8.7–8.9 ms with none slow. On the Reno, the short live-frame probe p95 fell from 32.01 ms to 17.44 ms. On the OnePlus, slow frames in the cold loops fell from 14–20 to 0 or 1.

`platform.ui_mode` passed on the Pixel and the OnePlus on both trees. Night mode flipped, and the probe height went from 17.0 to 22.0 at a font scale of 1.3. That behavior is #134, which is already in the before tree.

### Still open

- **CPUI, frame clock (#132).** A late frame posts the next callback from that late point, so the following gap can be only the remainder of the refresh. After the three fixes, `audit.frame_overrun` was 5 of 30 short gaps on the Reno, which fails the bar of 5, 2 of 30 on the Pixel, and 0 of 30 on the OnePlus. It does not fail on every phone.
- **Device.** The OnePlus reports 120 Hz and paces the steady 360-frame loop at about 16.6 ms on both trees. `ANativeWindow_setFrameRate` returns success and does not change that pace, so the four cold-frame cases fail. The Reno reports 60 Hz, so the same pace passes. The Pixel holds 8.3 ms.
- **Device.** ColorOS on the Reno rejects `settings put` for font scale and user rotation (`WRITE_SETTINGS`). `platform.safe_area`, `platform.rotation`, and `platform.ui_mode` fail on both trees. The other two phones rotate, and they apply the font scale.
- **Host script, not CPUI.** `platform.surface` accepts only a layer whose name contains `VRI-`. The Pixel has that name and passes. The Reno and the OnePlus list the activity under its component name, so the case reports `never-listed` on both trees. The window is on screen.
- **CPUI, unchanged.** `platform.file_dialog` skips on every phone. `ui.show_file_dialog` has no Android result yet.
