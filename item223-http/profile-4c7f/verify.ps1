$ErrorActionPreference='Stop'
Set-Location "$PSScriptRoot/../r2"
$env:Path="$HOME\.cargo\bin;$env:Path"
$env:APP_LLD="$(rustc --print sysroot)\lib\rustlib\x86_64-pc-windows-gnu\bin\rust-lld.exe"
$env:TEMP=$env:TMP=(Resolve-Path build-tmp).Path
$env:CARGO_TARGET_DIR="$PWD\target"
$env:CARGO_NET_OFFLINE='true'
$env:CARGO_ENCODED_RUSTFLAGS=@('-C','linker=rust-lld.exe','-C','linker-flavor=ld.lld','-C',"dlltool=$PWD\build-tmp\relative.exe") -join [char]31
$options=@('--offline','--locked','--release','-j','3','--manifest-path','rust-client/Cargo.toml')
cargo test @options --lib -- 'auth::tests::profile_tests::' 'auth::tests::isolation_rename_conflicts_atomic_rollback_and_revocation' --nocapture
if($LASTEXITCODE){throw 'profile tests failed'}
cargo build @options --bin shop-data
if($LASTEXITCODE){throw 'CLI build failed'}
Copy-Item target/release/shop-data.exe standard/shop-data.exe
Get-FileHash standard/shop-data.exe | Format-List
