param([switch]$Test,[switch]$Refresh,[ValidateRange(1,64)][int]$Jobs=3)
$ErrorActionPreference='Stop'
Push-Location $PSScriptRoot
try {
    $env:Path="$HOME\.cargo\bin;$env:Path"
    $env:APP_LLD="$(rustc --print sysroot)\lib\rustlib\x86_64-pc-windows-gnu\bin\rust-lld.exe"
    $env:TEMP=$env:TMP=(New-Item -ItemType Directory -Force build-tmp).FullName
    $env:CARGO_TARGET_DIR="$PSScriptRoot\target"
    $env:CARGO_NET_OFFLINE='true'
    if (!(Test-Path build-tmp\relative.exe)) {
        rustc --edition 2024 -C linker=rust-lld.exe -C linker-flavor=ld.lld tools\relative.rs -o build-tmp\relative.exe
        if ($LASTEXITCODE) {throw 'toolchain error'}
    }
    $env:CARGO_ENCODED_RUSTFLAGS=@('-C','linker=rust-lld.exe','-C','linker-flavor=ld.lld','-C',"dlltool=$PSScriptRoot\build-tmp\relative.exe") -join [char]31
    $out='standard'
    New-Item -ItemType Directory -Force $out | Out-Null
    if (!(Test-Path -LiteralPath native/e_sqlcipher.dll)) {throw 'Missing SQLCipher. See item223-http/r2/native/README.md.'}
    if((Get-FileHash native/e_sqlcipher.dll).Hash -ne '895C0F5203352446F159D7780021B69B280DEC6347C434C7A643AD6B7D0D883B'){throw 'SQLCipher verification failed'}
    if(!$Test){Copy-Item native/e_sqlcipher.dll $out}
    $action=if($Test){'test'}else{'build'}
    $options=@($action,'--offline','--release','-j',"$Jobs",'--manifest-path','rust-client/Cargo.toml')
    if(!$Refresh){$options+='--locked'}
    cargo @options
    if($LASTEXITCODE){throw "$action failed for rust-client"}
    if(!$Test){Copy-Item 'target/release/shop-data.exe' $out}
    if (!$Test) {
        rustc --edition 2024 -O -C strip=symbols -C linker=rust-lld.exe -C linker-flavor=ld.lld tools/launcher.rs -o build-tmp/shop-data-launcher.exe
        if ($LASTEXITCODE) { throw 'root launcher build failed' }
        Copy-Item -LiteralPath build-tmp/shop-data-launcher.exe -Destination "$PSScriptRoot/../../shop-data.exe"
    }
} finally {Pop-Location}
