# Installs Rust, the Android command-line tools, and NDK r28 for the CPUI test app.
# Idempotent. Prints one DONE or FAILED line.
$ErrorActionPreference = "Stop"
$log = Join-Path $env:TEMP "cpui-android-test-setup.log"
function Log([string]$msg) { Add-Content -Path $log -Value $msg }

try {
    Set-Content -Path $log -Value "start $(Get-Date -Format o)"
    $cargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
    $cargo = Join-Path $cargoBin "cargo.exe"
    if (-not (Test-Path $cargo)) {
        Log "download rustup"
        $init = Join-Path $env:TEMP "rustup-init.exe"
        & curl.exe -L --fail --retry 3 -o $init "https://win.rustup.rs/x86_64"
        if ($LASTEXITCODE -ne 0) { throw "rustup download failed: $LASTEXITCODE" }
        Log "install rustup"
        & $init -y --default-toolchain stable --profile minimal
        if ($LASTEXITCODE -ne 0) { throw "rustup-init failed: $LASTEXITCODE" }
    } else {
        Log "rustup already present"
    }
    $env:Path = "$cargoBin;" + $env:Path
    $userPath = [Environment]::GetEnvironmentVariable("Path", "User")
    if ($userPath -notlike "*$cargoBin*") {
        [Environment]::SetEnvironmentVariable("Path", "$cargoBin;$userPath", "User")
        Log "user PATH updated"
    }
    & rustup target add aarch64-linux-android
    if ($LASTEXITCODE -ne 0) { throw "rustup target add failed: $LASTEXITCODE" }
    $rustc = & rustup run stable rustc --version
    Log "rustc $rustc"

    $sdk = "F:\AndroidSDK"
    $sdkmanager = Join-Path $sdk "cmdline-tools\latest\bin\sdkmanager.bat"
    if (-not (Test-Path $sdkmanager)) {
        Log "download commandlinetools"
        $zip = Join-Path $env:TEMP "commandlinetools-win.zip"
        & curl.exe -L --fail --retry 3 -o $zip "https://dl.google.com/android/repository/commandlinetools-win-15859902_latest.zip"
        if ($LASTEXITCODE -ne 0) { throw "commandlinetools download failed: $LASTEXITCODE" }
        $extract = Join-Path $env:TEMP "commandlinetools-extract"
        if (Test-Path $extract) { Remove-Item -Recurse -Force $extract }
        Expand-Archive -Path $zip -DestinationPath $extract -Force
        $latest = Join-Path $sdk "cmdline-tools\latest"
        New-Item -ItemType Directory -Force -Path (Split-Path $latest) | Out-Null
        if (Test-Path $latest) { Remove-Item -Recurse -Force $latest }
        $inner = Join-Path $extract "cmdline-tools"
        if (-not (Test-Path (Join-Path $inner "bin\sdkmanager.bat"))) {
            throw "sdkmanager.bat not in the commandlinetools archive"
        }
        Move-Item $inner $latest
        Log "commandlinetools installed"
    } else {
        Log "sdkmanager already present"
    }

    $ndk = Join-Path $sdk "ndk\28.2.13676358"
    if (-not (Test-Path (Join-Path $ndk "source.properties"))) {
        $env:JAVA_HOME = "F:\Android Studio\jbr"
        Log "accept licenses and install ndk"
        $yes = ((1..40 | ForEach-Object { "y" }) -join "`n") + "`n"
        $yes | & $sdkmanager --sdk_root=$sdk --licenses
        & $sdkmanager --sdk_root=$sdk --install "ndk;28.2.13676358"
        if ($LASTEXITCODE -ne 0) { throw "ndk install failed: $LASTEXITCODE" }
    } else {
        Log "ndk already present"
    }
    if (-not (Test-Path (Join-Path $ndk "source.properties"))) {
        throw "NDK directory missing after install: $ndk"
    }

    $vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
    $vs = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    $vcvars = Join-Path $vs "VC\Auxiliary\Build\vcvars64.bat"
    if (-not (Test-Path $vcvars)) { throw "vcvars64.bat missing at $vcvars" }
    if (-not (Get-Command cargo-ndk -ErrorAction SilentlyContinue)) {
        Log "cargo install cargo-ndk"
        & cmd.exe /c "`"$vcvars`" >nul && `"$cargo`" install cargo-ndk --locked"
        if ($LASTEXITCODE -ne 0) { throw "cargo install cargo-ndk failed: $LASTEXITCODE" }
    } else {
        Log "cargo-ndk already present"
    }
    $ndkVersion = & cargo-ndk --version
    Log "cargo-ndk $ndkVersion"
    Write-Output "DONE toolchain rust=$rustc ndk=$ndk"
} catch {
    Log "$_"
    Write-Output "FAILED: $_"
    exit 1
}
