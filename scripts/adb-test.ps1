# Installs (optional), starts the test app, runs every case, and pulls report.json.
# Exit code 1 when a case fails, the host checks fail, or the run times out.
param(
    [switch]$Install,
    [string]$Suite = ""
)

$ErrorActionPreference = "Stop"
if (-not $env:ANDROID_HOME) { $env:ANDROID_HOME = "F:\AndroidSDK" }
if (-not $env:JAVA_HOME) { $env:JAVA_HOME = "F:\Android Studio\jbr" }
$adb = Join-Path $env:ANDROID_HOME "platform-tools\adb.exe"
$pkg = "dev.cpui.androidtest"
$component = "$pkg/dev.cpui.CpuiActivity"

function Send-Cmd([string]$Name, [string]$Arg) {
    $receiver = "$pkg/.CommandReceiver"
    $action = "$pkg.COMMAND"
    if ([string]::IsNullOrEmpty($Arg)) {
        & $adb shell am broadcast -n $receiver -a $action --es cmd $Name | Out-Null
    } else {
        # One device-shell argument, with the value in single quotes, so spaces survive `am --es`.
        & $adb shell "am broadcast -n $receiver -a $action --es cmd $Name --es arg '$Arg'" | Out-Null
    }
}

function Get-SfList {
    @(& $adb shell dumpsys SurfaceFlinger --list)
}

function Test-WindowLayer([string[]]$Lines) {
    foreach ($line in $Lines) {
        # The VRI layer is the window surface. The activity container stays listed in recents.
        if ($line -match "VRI-dev\.cpui\.androidtest") {
            return $true
        }
    }
    return $false
}

function Show-Layers([string]$Label, [string[]]$Lines) {
    Write-Output "---- $Label ----"
    $shown = @($Lines | Where-Object { $_ -match "cpui|VRI-dev" })
    if ($shown.Count -eq 0) {
        Write-Output "(no cpui layer)"
    } else {
        $shown | ForEach-Object { Write-Output $_.Trim() }
    }
}

function Invoke-Wait([string]$Payload) {
    Write-Output "WAIT $Payload"
    if ($Payload -eq "safe-rotate") {
        & $adb shell settings put system user_rotation 1 | Out-Null
    } elseif ($Payload -eq "safe-portrait" -or $Payload -eq "rotate") {
        if ($Payload -eq "rotate") {
            & $adb shell settings put system user_rotation 1 | Out-Null
        } else {
            & $adb shell settings put system user_rotation 0 | Out-Null
        }
    } elseif ($Payload -eq "keyboard-hide") {
        & $adb shell input keyevent 4 | Out-Null
    } elseif ($Payload -eq "keyboard-close") {
        # Focus loss hides the keyboard. A second Back can finish the activity.
    } elseif ($Payload -eq "background") {
        & $adb shell input keyevent KEYCODE_HOME | Out-Null
        Start-Sleep -Seconds 2
        & $adb shell am start -n $component | Out-Null
    } elseif ($Payload -eq "surface") {
        $before = Get-SfList
        Show-Layers "surface before" $before
        $listed = Test-WindowLayer $before
        & $adb shell input keyevent KEYCODE_HOME | Out-Null
        Start-Sleep -Seconds 1
        $after = Get-SfList
        Show-Layers "surface after" $after
        $stayed = Test-WindowLayer $after
        & $adb shell am start -n $component | Out-Null
        Start-Sleep -Milliseconds 500
        if (-not $listed) {
            Send-Cmd "result" "fail:never-listed"
        } elseif ($stayed) {
            Send-Cmd "result" "fail:still-listed"
        } else {
            Send-Cmd "result" "pass"
        }
    } elseif ($Payload -eq "idle-redraw") {
        $since = (& $adb shell "date '+%m-%d %H:%M:%S.000'").Trim()
        Start-Sleep -Seconds 3
        $trace = & $adb logcat -d -t $since --pid=$script:PidOfApp
        $drawn = @($trace | Select-String -SimpleMatch "frame drawn=true").Count
        if ($drawn -gt 2) {
            Send-Cmd "result" "fail:frames=$drawn"
        } else {
            Send-Cmd "result" "pass:frames=$drawn"
        }
    } elseif ($Payload -eq "audit-occluded") {
        & $adb shell cmd statusbar expand-notifications | Out-Null
        Start-Sleep -Milliseconds 500
        $since = (& $adb shell "date '+%m-%d %H:%M:%S.000'").Trim()
        Start-Sleep -Seconds 2
        $trace = & $adb logcat -d -t $since --pid=$script:PidOfApp
        $drawn = @($trace | Select-String -SimpleMatch "frame drawn=true").Count
        & $adb shell cmd statusbar collapse | Out-Null
        Send-Cmd "result" "drawn=$drawn"
    } elseif ($Payload -eq "audit-suspend") {
        $totalDrawn = 0
        for ($i = 0; $i -lt 3; $i++) {
            & $adb shell input keyevent KEYCODE_HOME | Out-Null
            Start-Sleep -Milliseconds 400
            $since = (& $adb shell "date '+%m-%d %H:%M:%S.000'").Trim()
            Start-Sleep -Milliseconds 1500
            $trace = & $adb logcat -d -t $since --pid=$script:PidOfApp
            $totalDrawn += @($trace | Select-String -SimpleMatch "frame drawn=true").Count
            & $adb shell am start -n $component | Out-Null
            Start-Sleep -Milliseconds 800
        }
        Send-Cmd "result" "drawn=$totalDrawn"
    } elseif ($Payload -match "^audit-fling-swipe (\d+) (\d+) (\d+) (\d+)$") {
        & $adb shell input swipe $Matches[1] $Matches[2] $Matches[3] $Matches[4] 100 | Out-Null
        Start-Sleep -Milliseconds 450
        Send-Cmd "result" "fling-ready"
    } elseif ($Payload -match "^audit-hold-imm (\d+) (\d+)$") {
        $x = $Matches[1]
        $y = [int]$Matches[2] + 12
        & $adb shell input swipe $Matches[1] $Matches[2] $x $y 700 | Out-Null
        Send-Cmd "result" "hold-imm-done"
    } elseif ($Payload -match "^audit-hold-settled (\d+) (\d+)$") {
        $x = $Matches[1]
        $y = [int]$Matches[2] + 12
        & $adb shell input swipe $Matches[1] $Matches[2] $x $y 700 | Out-Null
        Send-Cmd "result" "hold-settled-done"
    } elseif ($Payload -match "^touch-tap (\d+) (\d+)$") {
        & $adb shell input tap $Matches[1] $Matches[2] | Out-Null
    } elseif ($Payload -match "^touch-slider (\d+) (\d+) (\d+) (\d+)$") {
        & $adb shell input swipe $Matches[1] $Matches[2] $Matches[3] $Matches[4] 350 | Out-Null
    } elseif ($Payload -match "^touch-swipe (\d+) (\d+) (\d+) (\d+)$") {
        & $adb shell input swipe $Matches[1] $Matches[2] $Matches[3] $Matches[4] 100 | Out-Null
        Send-Cmd "result" "drag-end"
        Start-Sleep -Milliseconds 450
        Send-Cmd "result" "fling-end"
    } elseif ($Payload -match "^touch-hold (\d+) (\d+)$") {
        # ~12 physical px is under CPUI's 8 logical-px drag slop at this phone's scale, and long enough to be a hold.
        $x = $Matches[1]
        $y = [int]$Matches[2] + 12
        & $adb shell input swipe $Matches[1] $Matches[2] $x $y 700 | Out-Null
    } elseif ($Payload -match "^touch-word (\d+) (\d+)$") {
        $x = $Matches[1]
        $y = [int]$Matches[2] + 12
        & $adb shell input swipe $Matches[1] $Matches[2] $x $y 700 | Out-Null
        Send-Cmd "result" "word-held"
    } elseif ($Payload -match "^touch-copy (\d+) (\d+)$") {
        & $adb shell input tap $Matches[1] $Matches[2] | Out-Null
    } elseif ($Payload -match "^keyboard-show (\d+) (\d+)$") {
        & $adb shell input tap $Matches[1] $Matches[2] | Out-Null
    } elseif ($Payload -match "^ui-night (yes|no)$") {
        & $adb shell cmd uimode night $Matches[1] | Out-Null
    } elseif ($Payload -match "^ui-font ([0-9.]+)$") {
        & $adb shell settings put system font_scale $Matches[1] | Out-Null
    } else {
        Write-Output "UNHANDLED $Payload"
    }
}

function ConvertTo-PathSegment([string]$Text) {
    $clean = ($Text -replace '[\\/:*?"<>|]+', '_').Trim(' ', '.')
    if ([string]::IsNullOrWhiteSpace($clean)) { return "unknown" }
    return $clean
}

function Get-AdbProp([string]$Name) {
    return (& $adb shell getprop $Name).Trim()
}

# Copies report.json into records/<model>/<cpui-version>/<branch>/<time>/.
# The directory is gitignored. A failed copy does not change the suite result.
function Save-RunRecord([string]$ReportPath, [int]$Pass, [int]$Fail, [int]$Skip) {
    $cpui = Resolve-Path (Join-Path $PSScriptRoot "..\..\cpui")
    $crateCargo = Get-Content (Join-Path $cpui "crates\cpui\Cargo.toml") -Raw
    $rootCargo = Get-Content (Join-Path $cpui "Cargo.toml") -Raw
    $version = if ($crateCargo -match '(?m)^version\s*=\s*"([^"]+)"') {
        $Matches[1]
    } elseif ($rootCargo -match '(?ms)\[workspace\.package\].*?^version\s*=\s*"([^"]+)"') {
        $Matches[1]
    } else {
        "unknown"
    }
    $branch = (& git -C $cpui rev-parse --abbrev-ref HEAD).Trim()
    $commit = (& git -C $cpui rev-parse HEAD).Trim()
    $dirty = [bool]((& git -C $cpui status --porcelain) -join "")
    $base = $null
    foreach ($candidate in @("upstream/dev", "origin/dev")) {
        & git -C $cpui rev-parse --verify --quiet $candidate 2>$null | Out-Null
        if ($LASTEXITCODE -eq 0) { $base = $candidate; break }
    }
    $fixes = @()
    if ($base) {
        $fixes = @(& git -C $cpui log --format="%h %s" "$base..HEAD")
    }
    $model = Get-AdbProp "ro.product.model"
    $finished = Get-Date
    $stamp = $finished.ToString("yyyyMMdd-HHmmss")
    $dest = Join-Path $PSScriptRoot "..\records" |
        Join-Path -ChildPath (ConvertTo-PathSegment $model) |
        Join-Path -ChildPath (ConvertTo-PathSegment $version) |
        Join-Path -ChildPath (ConvertTo-PathSegment $branch) |
        Join-Path -ChildPath $stamp
    New-Item -ItemType Directory -Force -Path $dest | Out-Null
    Copy-Item $ReportPath (Join-Path $dest "report.json")
    $meta = [ordered]@{
        finished_at = $finished.ToString("yyyy-MM-ddTHH:mm:ssK")
        started_at  = $script:RunStarted.ToString("yyyy-MM-ddTHH:mm:ssK")
        suite       = if ([string]::IsNullOrEmpty($Suite)) { "all" } else { $Suite }
        summary     = [ordered]@{ pass = $Pass; fail = $Fail; skip = $Skip }
        device      = [ordered]@{
            serial       = (& $adb get-serialno).Trim()
            manufacturer = Get-AdbProp "ro.product.manufacturer"
            model        = $model
            device       = Get-AdbProp "ro.product.device"
            android      = Get-AdbProp "ro.build.version.release"
            sdk          = Get-AdbProp "ro.build.version.sdk"
            build        = Get-AdbProp "ro.build.display.id"
            size         = $(
                $wm = ((& $adb shell wm size) -join " ")
                if ($wm -match '(\d+x\d+)\s*$') { $Matches[1] } else { $wm.Trim() }
            )
        }
        cpui        = [ordered]@{
            version = $version
            branch  = $branch
            commit  = $commit
            dirty   = $dirty
            base    = $base
            fixes   = @($fixes)
        }
    }
    $metaPath = Join-Path $dest "meta.json"
    $json = ($meta | ConvertTo-Json -Depth 6) + "`n"
    [System.IO.File]::WriteAllText($metaPath, $json, [System.Text.UTF8Encoding]::new($false))
    $index = [ordered]@{
        finished_at = $meta.finished_at
        model       = $model
        android     = $meta.device.android
        version     = $version
        branch      = $branch
        commit      = $commit.Substring(0, [Math]::Min(12, $commit.Length))
        fixes       = @($fixes)
        pass        = $Pass
        fail        = $Fail
        skip        = $Skip
        path        = (Resolve-Path $dest).Path
    }
    $indexPath = Join-Path $PSScriptRoot "..\records\index.jsonl"
    Add-Content -Path $indexPath -Value ($index | ConvertTo-Json -Compress -Depth 5) -Encoding utf8
    Write-Output "record $((Resolve-Path $dest).Path)"
}

if ($Install) {
    Push-Location (Join-Path $PSScriptRoot "..\android")
    & .\gradlew.bat installDebug
    if ($LASTEXITCODE -ne 0) { throw "gradlew installDebug failed: $LASTEXITCODE" }
    Pop-Location
}

& $adb shell input keyevent KEYCODE_WAKEUP | Out-Null
& $adb shell wm dismiss-keyguard | Out-Null
$script:FontScale = (& $adb shell settings get system font_scale).Trim()
if ([string]::IsNullOrEmpty($script:FontScale) -or $script:FontScale -eq "null") { $script:FontScale = "1.0" }
$nightLine = (& $adb shell cmd uimode night | Out-String).Trim()
$script:Night = if ($nightLine -match "yes") { "yes" } else { "no" }
Write-Output "device font_scale=$($script:FontScale) night=$($script:Night)"

& $adb shell settings put system accelerometer_rotation 0 | Out-Null
& $adb shell settings put system user_rotation 0 | Out-Null
& $adb shell am force-stop $pkg
& $adb logcat -c
& $adb shell am start -n $component | Out-Null

$script:PidOfApp = $null
$readyDeadline = (Get-Date).AddMinutes(3)
while ((Get-Date) -lt $readyDeadline) {
    $dump = (& $adb logcat -d -s CPUI_TEST:I) -join "`n"
    if ($dump -match "READY pid=(\d+)") {
        $script:PidOfApp = $Matches[1]
        break
    }
    Start-Sleep -Milliseconds 400
}
if (-not $script:PidOfApp) {
    Write-Output "FAILED no READY"
    exit 1
}
Write-Output "READY pid=$($script:PidOfApp)"

$handled = @{}
$printed = @{}
$pass = $null
$fail = $null
$skip = $null
$runDeadline = (Get-Date).AddMinutes(15)
$script:RunStarted = Get-Date
Send-Cmd "run" $Suite

try {
    while ((Get-Date) -lt $runDeadline -and $null -eq $pass) {
        $lines = & $adb logcat -d -v time -s CPUI_TEST:I
        foreach ($line in $lines) {
            $text = "$line".Trim()
            if ($text -match "WAIT (.+)$") {
                $payload = $Matches[1].Trim()
                if (-not $handled.ContainsKey($payload)) {
                    $handled[$payload] = $true
                    Invoke-Wait $payload
                }
            } elseif ($text -match "SUMMARY pass=(\d+) fail=(\d+) skip=(\d+)") {
                $pass = [int]$Matches[1]
                $fail = [int]$Matches[2]
                $skip = [int]$Matches[3]
            } elseif ($text -match "CASE " -and -not $printed.ContainsKey($text)) {
                $printed[$text] = $true
                Write-Output $text
            }
        }
        if ($null -eq $pass) { Start-Sleep -Milliseconds 400 }
    }
} finally {
    & $adb shell settings put system user_rotation 0 | Out-Null
    & $adb shell settings put system font_scale $script:FontScale | Out-Null
    & $adb shell cmd uimode night $script:Night | Out-Null
}

if ($null -eq $pass) {
    Write-Output "FAILED timeout"
    exit 1
}

Write-Output "---- dumpsys meminfo ----"
& $adb shell dumpsys meminfo $pkg

$report = Join-Path $PSScriptRoot "report.json"
# Redirect the process stdout handle. Piping through PowerShell decodes the bytes as the ANSI code page and corrupts UTF-8.
$pull = Start-Process -FilePath $adb -ArgumentList @("exec-out", "run-as", $pkg, "cat", "files/report.json") -RedirectStandardOutput $report -Wait -PassThru -NoNewWindow
if ($pull.ExitCode -ne 0) { throw "pull report.json failed: $($pull.ExitCode)" }
Write-Output "SUMMARY pass=$pass fail=$fail skip=$skip"
Write-Output "report $report"
try {
    Save-RunRecord -ReportPath $report -Pass $pass -Fail $fail -Skip $skip
} catch {
    Write-Output "RECORD FAILED $($_.Exception.Message)"
}
if ($fail -gt 0) { exit 1 }
exit 0
