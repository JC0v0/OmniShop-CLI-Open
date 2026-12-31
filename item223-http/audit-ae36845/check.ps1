param([switch]$Refresh)
$ErrorActionPreference='Stop'
Set-Location "$PSScriptRoot/../.."
$env:Path="$HOME\.cargo\bin;$env:Path"
$bin="$(rustc --print sysroot)\lib\rustlib\x86_64-pc-windows-gnu\bin"
$env:Path="$env:Path;$bin;$bin\self-contained"
$env:APP_LLD="$bin\rust-lld.exe"
$env:CARGO_ENCODED_RUSTFLAGS=@('-C','linker=rust-lld.exe','-C','linker-flavor=ld.lld','-C',"dlltool=$PWD\item223-http\r2\build-tmp\relative.exe") -join [char]31
$env:TEMP=$env:TMP="$PWD\item223-http\r2\build-tmp"
$env:CARGO_NET_OFFLINE='true'
$extra=@(); if (!$Refresh){$extra+='--locked'}
$failures=@()
foreach ($d in 'rust-client','rust-client/compat','item223-http/rust-client') {
  Write-Output "Checking $d"
  cargo check --offline --release -j 3 --manifest-path "$d/Cargo.toml" --target-dir item223-http/r2/target @extra
  if ($LASTEXITCODE){$failures+=$d}
}
if($failures.Count){throw ($failures -join ', ')}
