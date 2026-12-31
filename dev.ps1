#requires -Version 7.0
# Build the CLI. No live platform requests.
[CmdletBinding()]
param(
    [switch]$Setup,
    [switch]$Test,
    [ValidateRange(1,64)][int]$Jobs = 6,
    [string]$Python
)
$ErrorActionPreference = 'Stop'
function Invoke-DevCommand([string]$Program, [string[]]$Arguments) {
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Program $Arguments failed ($LASTEXITCODE)" }
}
function Invoke-DevScript([string]$File, [string[]]$Options = @()) {
    Invoke-DevCommand "$PSHOME/pwsh.exe" (@('-NoProfile','-File',$File) + $Options)
}
$originalPath = $env:Path
$originalToolchain = $env:RUSTUP_TOOLCHAIN
$originalOffline = $env:CARGO_NET_OFFLINE
Push-Location "$PSScriptRoot/item223-http"
try {
    $target = 'x86_64-pc-windows-gnu'
    $env:RUSTUP_TOOLCHAIN = "stable-$target"
    $env:Path = "$HOME\.cargo\bin;$originalPath"
    if ($Setup) {
        if ("$(& rustup toolchain list)" -notmatch [regex]::Escape($env:RUSTUP_TOOLCHAIN)) {
            Invoke-DevCommand rustup @('toolchain','install',$env:RUSTUP_TOOLCHAIN,'--profile','minimal')
        }
        $env:CARGO_NET_OFFLINE = 'false'
        $projects = @('r2/rust-client','../rust-client','../rust-client/compat')
        foreach ($project in $projects) {
            Invoke-DevCommand cargo @('fetch','--locked','--target',$target,'--manifest-path',"$project/Cargo.toml")
        }
        Invoke-DevCommand npm.cmd @('ci','--prefix','r2/login','--ignore-scripts','--no-audit','--no-fund','--prefer-offline')
        Invoke-DevCommand node @('r2/login/node_modules/playwright-core/cli.js','install','chromium','--no-shell')
    }
    $env:CARGO_NET_OFFLINE = 'true'
    $bin = "$(rustc --print sysroot)\lib\rustlib\$target\bin"
    if (!(Test-Path "$bin/rust-lld.exe") -or !(Test-Path r2/login/node_modules/playwright-core/package.json)) {
        throw 'Missing GNU Rust or CLI login dependencies. Run pwsh -File .\dev.ps1 -Setup from the project root.'
    }
    $env:Path = "$bin;$bin\self-contained;$env:Path"
    if ($Test) {
        # A Rust integration test also runs python.exe to create an ordinary SQLite file.
        if (!$Python) { $Python = 'python.exe' }
        $Python = (Get-Command $Python -CommandType Application -ErrorAction Stop | Select-Object -First 1).Source
        $env:Path = "$(Split-Path -Parent $Python);$env:Path"
        Invoke-DevCommand python.exe @('-I','-c','import sqlite3, ctypes, sys; print(sys.version)')
    }
    Invoke-DevCommand rustc @('--version')
    Invoke-DevCommand node @('--version')
    Invoke-DevScript 'r2/build.ps1' @('-Jobs',"$Jobs")
    if ($Test) {
        Invoke-DevCommand node @('r2/login/test.mjs')
        Invoke-DevCommand node @('r2/login/compass.test.mjs')
        Invoke-DevCommand node @('r2/login/compass-recheck.test.mjs')
        Invoke-DevCommand node @('r2/login/extra25.test.mjs')
        Invoke-DevCommand node @('r2/login/sections.test.mjs')
        Invoke-DevCommand node @('r2/login/workbench.test.mjs')
        Invoke-DevCommand node @('r2/login/feige.test.mjs')
        Invoke-DevCommand node @('r2/login/feige-chat.test.mjs')
        Invoke-DevCommand node @('r2/login/pdd.test.mjs')
        Invoke-DevCommand node @('r2/login/http-only.test.mjs')
        Invoke-DevCommand node @('r2/login/pdd-wire.test.mjs')
        Invoke-DevCommand node @('r2/login/pdd-browser.test.mjs')
        Invoke-DevScript 'r2/build.ps1' @('-Test','-Jobs',"$Jobs")
        Invoke-DevScript 'audit-ae36845/check.ps1'
        foreach ($check in 'console_test.py','process.py') {
            Invoke-DevCommand $Python @('-I','-X','utf8',"auth-5210/$check")
        }
    }
    Write-Host "Ready: $PWD\r2\standard"
} finally {
    Pop-Location
    $env:Path = $originalPath
    $env:RUSTUP_TOOLCHAIN = $originalToolchain
    $env:CARGO_NET_OFFLINE = $originalOffline
}
