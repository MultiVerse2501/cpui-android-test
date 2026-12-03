# CPUI Android tests

On-device function tests for [CPUI](https://github.com/DEEIX-AI/cpui). The app is `dev.cpui.androidtest`. Cases run inside the process and report on logcat tag `CPUI_TEST`. A debug broadcast receiver accepts commands from `adb`.

This repo does not vendor CPUI. Clone it as a sibling of the CPUI checkout:

```text
OSS/
  cpui/                  the framework, dev with the Android frame clock (#132)
  cpui-android-test/     this repo
```

`Cargo.toml` depends on `../cpui/crates/cpui`.

## Requirements

- Rust 1.89 or newer, with `aarch64-linux-android`
- [cargo-ndk](https://github.com/bbqsrc/cargo-ndk)
- Android SDK, platform 36 or newer, and NDK `28.2.13676358`
- JDK 17 or newer (`JAVA_HOME`)
- A device with USB debugging

`scripts/setup-toolchain.ps1` is the Windows bootstrap used for this machine. It installs the NDK under `ANDROID_HOME`, or `F:\AndroidSDK` when that variable is unset.

On a Windows host whose linker cannot see `kernel32` and the UCRT, `android/app/build.gradle.kts` adds two local library directories to `LIB` when those directories exist. A machine with a normal Windows SDK on `LIB` does not need them.

## Build and run

```powershell
$env:ANDROID_HOME = "F:\AndroidSDK"          # skip if already set
$env:JAVA_HOME = "F:\Android Studio\jbr"     # skip if already set
./scripts/adb-test.ps1 -Install
```

`-Install` builds the release native library, installs the debug APK, runs every case, prints `dumpsys meminfo`, and writes `scripts/report.json`. The exit code is 1 when a case fails. Without `-Install`, the script runs the APK already on the device.

The script writes `scripts/report.json` on the machine that ran it. That file, and any written report, stay local.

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
