#requires -Version 7.0
# Forward native arguments without constructing a shell command.
$cli = Join-Path $PSScriptRoot 'item223-http/r2/standard/shop-data.exe'
if (!(Test-Path -LiteralPath $cli -PathType Leaf)) {
    throw '未找到本机 CLI，请先运行 pwsh -File .\dev.ps1 -Setup'
}
$previousEncoding = [Console]::OutputEncoding
try {
    [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
    & $cli @args
    $code = $LASTEXITCODE
} finally {
    [Console]::OutputEncoding = $previousEncoding
}
exit $code
