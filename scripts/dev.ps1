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
function Initialize-SqlCipher([string]$NativeDir, [switch]$Setup) {
    $dll = Join-Path $NativeDir 'e_sqlcipher.dll'
    $dllHash = '895C0F5203352446F159D7780021B69B280DEC6347C434C7A643AD6B7D0D883B'
    if (Test-Path -LiteralPath $dll) {
        if ((Get-FileHash -LiteralPath $dll -Algorithm SHA256).Hash -ne $dllHash) {
            throw 'SQLCipher verification failed. Existing DLL left unchanged. See native/README.md.'
        }
        return
    }
    if (!$Setup) { throw 'Missing SQLCipher. Run pwsh -File .\scripts\dev.ps1 -Setup.' }

    $uri = 'https://api.nuget.org/v3-flatcontainer/sqlitepclraw.lib.e_sqlcipher/2.1.11/sqlitepclraw.lib.e_sqlcipher.2.1.11.nupkg'
    $packageHash = '461EF5DD142784B44B22662F853DD5DE7A2D28E9C98E0165F26733D81A355696'
    [void][IO.Directory]::CreateDirectory($NativeDir)
    $temp = Join-Path $NativeDir ([IO.Path]::GetRandomFileName())
    $package = "$temp.nupkg"
    $staged = "$temp.tmp"
    try {
        Write-Host 'Downloading SQLCipher for Windows x64 from NuGet...'
        Invoke-WebRequest -Uri $uri -OutFile $package -TimeoutSec 120
        if ((Get-FileHash -LiteralPath $package -Algorithm SHA256).Hash -ne $packageHash) {
            throw 'SQLCipher NuGet package verification failed. See native/README.md.'
        }
        $zip = [IO.Compression.ZipFile]::OpenRead($package)
        try {
            $entry = $zip.GetEntry('runtimes/win-x64/native/e_sqlcipher.dll')
            if (!$entry) { throw 'SQLCipher Windows x64 DLL missing from NuGet package.' }
            [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $staged)
        } finally { $zip.Dispose() }
        if ((Get-FileHash -LiteralPath $staged -Algorithm SHA256).Hash -ne $dllHash) {
            throw 'SQLCipher verification failed. Downloaded DLL discarded. See native/README.md.'
        }
        # Publish only a verified file, without replacing a concurrent installation.
        [IO.File]::Move($staged, $dll)
    } finally {
        [IO.File]::Delete($staged)
        [IO.File]::Delete($package)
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
