#requires -Version 7.0
[CmdletBinding()]
param(
    [switch]$Setup,
    [switch]$Test,
    [ValidateRange(1,64)][int]$Jobs = 4,
    [string]$Python = 'python.exe'
)

$ErrorActionPreference = 'Stop'
if (!$IsWindows) { throw 'Use bash scripts/dev.sh on macOS or Linux.' }
function Invoke-DevCommand([string]$Program, [string[]]$Arguments) {
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Program $Arguments failed ($LASTEXITCODE)" }
}
function Initialize-SqlCipher([string]$NativeDir, [switch]$Setup) {
    $dll = Join-Path $NativeDir 'e_sqlcipher.dll'
    $pins = @(Get-Content -LiteralPath (Join-Path $NativeDir 'SHA256SUMS') | Where-Object { $_ -cmatch '^[0-9a-f]{64}  e_sqlcipher\.dll$' })
    if ($pins.Count -ne 1) { throw 'Invalid native/SHA256SUMS' }
    $expected = $pins[0].Substring(0,64)
    $upgrade = Test-Path -LiteralPath $dll
    if ($upgrade) {
        $current = (Get-FileHash -LiteralPath $dll -Algorithm SHA256).Hash
        if ($current -eq $expected) { return }
        # Only replace the exact 4.5.2 build previously installed by this project.
        if ($current -ne '895C0F5203352446F159D7780021B69B280DEC6347C434C7A643AD6B7D0D883B') {
            throw 'SQLCipher verification failed. Existing DLL left unchanged. See native/README.md.'
        }
        if (!$Setup) { throw 'SQLCipher upgrade required. Run pwsh -File .\scripts\dev.ps1 -Setup.' }
    } elseif (!$Setup) { throw 'Missing SQLCipher. Run pwsh -File .\scripts\dev.ps1 -Setup.' }

    $uri = 'https://github.com/JC0v0/OmniShop-CLI-Open/releases/download/sqlcipher-4.22.0-r1/e_sqlcipher.dll'
    $staged = Join-Path $NativeDir ([IO.Path]::GetRandomFileName() + '.tmp')
    try {
        Write-Host 'Downloading SQLCipher 4.22.0 for Windows x64 from GitHub Releases...'
        Invoke-WebRequest -Uri $uri -OutFile $staged -TimeoutSec 120
        if ((Get-FileHash -LiteralPath $staged -Algorithm SHA256).Hash -ne $expected) {
            throw 'SQLCipher verification failed. Downloaded DLL discarded. See native/README.md.'
        }
        if ($upgrade) {
            $backup = Join-Path $NativeDir 'e_sqlcipher-4.5.2.dll'
            if ((Test-Path -LiteralPath $backup) -or (Get-FileHash -LiteralPath $dll).Hash -ne $current) {
                throw 'SQLCipher files changed or backup already exists. See native/README.md.'
            }
            [IO.File]::Replace($staged, $dll, $backup)
        } else {
            [IO.File]::Move($staged, $dll)
        }
    } finally {
        [IO.File]::Delete($staged)
    }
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
    Initialize-SqlCipher -NativeDir (Join-Path $root 'native') -Setup:$Setup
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
