#requires -Version 7.0
[CmdletBinding()]
param(
    [switch]$Setup,
    [switch]$Test,
    [ValidateRange(1,64)][int]$Jobs = 4,
    [string]$Python = 'python.exe'
)

$ErrorActionPreference = 'Stop'
function Invoke-DevCommand([string]$Program, [string[]]$Arguments) {
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Program $Arguments failed ($LASTEXITCODE)" }
}
$root = Split-Path -Parent $PSScriptRoot
$original = @{}
foreach ($key in 'Path','RUSTUP_TOOLCHAIN','CARGO_NET_OFFLINE','CARGO_TARGET_DIR','APP_LLD','CARGO_ENCODED_RUSTFLAGS','TEMP','TMP') {
    $original[$key] = [Environment]::GetEnvironmentVariable($key)
}
Push-Location $root
try {
    $target = 'x86_64-pc-windows-gnu'
    $env:RUSTUP_TOOLCHAIN = "stable-$target"
    $env:Path = "$HOME\.cargo\bin;$env:Path"
    if ($Setup) {
        if ("$(& rustup toolchain list)" -notmatch [regex]::Escape($env:RUSTUP_TOOLCHAIN)) {
            Invoke-DevCommand rustup @('toolchain','install',$env:RUSTUP_TOOLCHAIN,'--profile','minimal')
        }
        $env:CARGO_NET_OFFLINE = 'false'
        Invoke-DevCommand cargo @('fetch','--locked','--target',$target)
        Invoke-DevCommand npm.cmd @('ci','--ignore-scripts','--no-audit','--no-fund','--prefer-offline')
        Invoke-DevCommand node @('node_modules/playwright-core/cli.js','install','chromium','--no-shell')
    }
    $env:CARGO_NET_OFFLINE = 'true'
    $bin = "$(rustc --print sysroot)\lib\rustlib\$target\bin"
    if (!(Test-Path "$bin\rust-lld.exe") -or !(Test-Path node_modules/playwright-core/package.json)) {
        throw 'Missing GNU Rust or Node dependencies. Run pwsh -File .\scripts\dev.ps1 -Setup.'
    }
    if (!(Test-Path -LiteralPath native/e_sqlcipher.dll)) {throw 'Missing SQLCipher. See native/README.md.'}
    if ((Get-FileHash native/e_sqlcipher.dll).Hash -ne '895C0F5203352446F159D7780021B69B280DEC6347C434C7A643AD6B7D0D883B') {
        throw 'SQLCipher verification failed'
    }
    $env:Path = "$bin;$bin\self-contained;$env:Path"
    $env:APP_LLD = "$bin\rust-lld.exe"
    $env:CARGO_TARGET_DIR = Join-Path $root 'target'
    $env:TEMP = $env:TMP = (New-Item -ItemType Directory -Force target/build-tmp).FullName
    $tool = Join-Path $env:TEMP 'relative.exe'
    if (!(Test-Path $tool) -or (Get-Item scripts/relative.rs).LastWriteTimeUtc -gt (Get-Item $tool).LastWriteTimeUtc) {
        Invoke-DevCommand rustc @('--edition','2024','-C','linker=rust-lld.exe','-C','linker-flavor=ld.lld','scripts/relative.rs','-o',$tool)
    }
    $env:CARGO_ENCODED_RUSTFLAGS = @('-C','linker=rust-lld.exe','-C','linker-flavor=ld.lld','-C',"dlltool=$tool") -join [char]31
    $options = @('--offline','--locked','--release','-j',"$Jobs")
    Invoke-DevCommand cargo (@('build','--bin','omnishop') + $options)
    Copy-Item -LiteralPath target/release/omnishop.exe -Destination omnishop.exe
    if ($Test) {
        $Python = (Get-Command $Python -CommandType Application -ErrorAction Stop | Select-Object -First 1).Source
        $env:Path = "$(Split-Path -Parent $Python);$env:Path"
        Invoke-DevCommand $Python @('-I','-c','import sqlite3, ctypes')
        Invoke-DevCommand npm.cmd @('test')
        Invoke-DevCommand cargo (@('test') + $options)
        foreach ($check in 'console_test.py','process.py') {
            Invoke-DevCommand $Python @('-I','-X','utf8',"tests/$check")
        }
    }
    Write-Host "Ready: $root\omnishop.exe"
} finally {
    Pop-Location
    foreach ($key in $original.Keys) {
        [Environment]::SetEnvironmentVariable($key,$original[$key])
    }
}
