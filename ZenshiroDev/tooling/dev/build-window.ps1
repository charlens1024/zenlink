# Builds ZenLink.exe for Start ZenLink.bat and shows the elapsed time and an
# estimate in the window title.
#
# Dev loop uses the "fast" cargo profile (thin LTO, 16 codegen units,
# incremental) instead of "release" (fat LTO + codegen-units = 1, which makes
# every build a 10-13 minute single-threaded whole-program optimisation).
# The exe is copied to target\release\ZenLink.exe afterwards, so
# Start ZenLink.bat and every other script keep the same path. Only "release"
# is for shipping.
# -Workspace: the repository root (the Cargo workspace).
param([Parameter(Mandatory = $true)][string]$Workspace)

$profileName = "fast"

$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $Workspace "target" }
$stamp = Join-Path $target "last-build-seconds-$profileName.txt"
$last = 0
if (Test-Path $stamp) { [int]::TryParse((Get-Content $stamp -Raw).Trim(), [ref]$last) | Out-Null }

function Format-Time([int]$s) { "{0}:{1:00}" -f [math]::Floor($s / 60), ($s % 60) }

$est = if ($last -gt 0) { "~" + (Format-Time $last) } else { "a minute or two" }
Write-Host "Expected time: $est (profile '$profileName': incremental + parallel codegen)."
Write-Host "Keep this window open."

$oldTitle = $Host.UI.RawUI.WindowTitle
$sw = [Diagnostics.Stopwatch]::StartNew()
# ProcessStartInfo, not Start-Process: on Windows PowerShell 5.1 Start-Process
# throws "key HTTPS_PROXY already added / https_proxy" when the environment
# carries both spellings of the same variable.
$psi = New-Object System.Diagnostics.ProcessStartInfo
$psi.FileName = "cargo"
$psi.Arguments = "build --profile $profileName -p zenlink-app"
$psi.WorkingDirectory = $Workspace
$psi.UseShellExecute = $false
$psi.RedirectStandardOutput = $false
$psi.RedirectStandardError = $false
$p = [System.Diagnostics.Process]::Start($psi)
if (-not $p) { Write-Host "Could not start cargo."; exit 1 }
$null = $p.Handle  # keeps the exit code readable after the process ends
while (-not $p.WaitForExit(1000)) {
    $s = [int]$sw.Elapsed.TotalSeconds
    $pct = if ($last -gt 0) { " (~{0}%)" -f [math]::Min(99, [int](100 * $s / $last)) } else { "" }
    $Host.UI.RawUI.WindowTitle = "ZenLink - building {0} / {1}{2}" -f (Format-Time $s), $est, $pct
}
$p.WaitForExit()
$Host.UI.RawUI.WindowTitle = $oldTitle
$took = [int]$sw.Elapsed.TotalSeconds
if ($p.ExitCode -eq 0) {
    # Start ZenLink.bat looks for target\release\ZenLink.exe, so keep that path
    # valid no matter which profile produced the binary.
    $built = Join-Path $target "$profileName\ZenLink.exe"
    $expected = Join-Path $target "release\ZenLink.exe"
    if ((Test-Path $built) -and ($built -ne $expected)) {
        $releaseDir = Join-Path $target "release"
        if (-not (Test-Path $releaseDir)) { New-Item -ItemType Directory -Path $releaseDir | Out-Null }
        try {
            Copy-Item -Path $built -Destination $expected -Force -ErrorAction Stop
        } catch {
            # A running ZenLink keeps its exe locked. Failing loudly beats
            # starting the previous build and calling it "built".
            Write-Host ""
            Write-Host "ZenLink is still open, so the new build could not be put in place."
            Write-Host "Close the ZenLink window, then run this again."
            exit 1
        }
    }
    Write-Host ("Built in " + (Format-Time $took) + ".")
    # Only real builds count; a no-change build takes about a second.
    if ($took -ge 5) { Set-Content -Path $stamp -Value $took -Encoding ascii }
}
exit $p.ExitCode
