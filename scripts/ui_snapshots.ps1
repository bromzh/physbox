<#
.SYNOPSIS
UI capture matrix: three tabs, window sizes and panel sets.

.DESCRIPTION
Each capture starts a separate PHYSBOX_CAPTURE run with paused time and isolated preferences.
PHYSBOX_WINDOW sets logical dimensions at scale 1.0; PHYSBOX_PANELS=all opens all tab panels.
Output: target/ui-snapshots/<Label>/<tab>-<size>-<default|all>.png and .layout.txt.
The report includes allocated/natural panel heights, scrolling and free column space.
Warn when scrolling occurs despite available column space.

.EXAMPLE
powershell -ExecutionPolicy Bypass -File scripts/ui_snapshots.ps1 -Label before
#>
param(
    [string]$Label = 'current',
    [string[]]$Sizes = @('1440x900', '1366x768'),
    [switch]$NoBuild
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$out = Join-Path $root "target/ui-snapshots/$Label"
New-Item -ItemType Directory -Force $out | Out-Null
if (-not $NoBuild) {
    Push-Location $root
    try { cargo build --locked } finally { Pop-Location }
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
}
$exe = Join-Path $root $(if ($env:OS -eq 'Windows_NT') { 'target/debug/physbox.exe' } else { 'target/debug/physbox' })
# Tab → capture scenario opening it (see src/capture.rs).
$tabs = [ordered]@{ atom = 'multiscale'; electrons = '1s'; hadron = 'proton' }
# Suppress Bevy informational output; retain errors and warnings.
$log = $env:RUST_LOG
$env:RUST_LOG = 'warn'
# The application prints UTF-8 reports.
$encoding = [Console]::OutputEncoding
[Console]::OutputEncoding = [Text.Encoding]::UTF8
try {
    foreach ($size in $Sizes) {
        foreach ($tab in $tabs.Keys) {
            foreach ($panels in 'default', 'all') {
                $name = "$tab-$size-$panels"
                $ppm = Join-Path $out "$name.ppm"
                $env:PHYSBOX_CAPTURE = $ppm
                $env:PHYSBOX_PREVIEW = $tabs[$tab]
                $env:PHYSBOX_WINDOW = $size
                if ($panels -eq 'all') {
                    $env:PHYSBOX_PANELS = 'all'
                } else {
                    Remove-Item Env:PHYSBOX_PANELS -ErrorAction SilentlyContinue
                }
                # Store the docked-layout report beside its capture.
                $report = @(& $exe | Where-Object { $_ -like 'Layout:*' })
                if ($LASTEXITCODE) { throw "Capture failed: $name" }
                $report | Set-Content -Encoding utf8 (Join-Path $out "$name.layout.txt")
                $extra = @($report | Where-Object { $_ -like '*UNNECESSARY SCROLLING*' }).Count
                if ($extra) { Write-Warning "${name}: unnecessary scrolling in $extra panels" }
                python (Join-Path $root 'scripts/ppm_to_png.py') $ppm
                Remove-Item $ppm
                Write-Host "$name.png"
            }
        }
    }
} finally {
    Remove-Item Env:PHYSBOX_CAPTURE, Env:PHYSBOX_PREVIEW, Env:PHYSBOX_WINDOW, Env:PHYSBOX_PANELS -ErrorAction SilentlyContinue
    if ($null -eq $log) { Remove-Item Env:RUST_LOG -ErrorAction SilentlyContinue } else { $env:RUST_LOG = $log }
    [Console]::OutputEncoding = $encoding
}
Write-Host "Snapshots: $out"
