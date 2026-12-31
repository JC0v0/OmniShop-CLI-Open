#requires -Version 7.0
$ErrorActionPreference='Stop'
$Host.UI.RawUI.WindowTitle='OmniShop CLI · 抖店登录'
$bin=Join-Path $PSScriptRoot 'item223-http\r2\standard'
$cli=Join-Path $bin 'omnishop.exe'
$statusFile=Join-Path $PSScriptRoot 'item223-http\r2\build-tmp\douyin-login.status'
function Set-LoginStep([string]$Stage){
    Set-Content -LiteralPath $statusFile -Value $Stage -Encoding utf8
}
function Invoke-LoginAction([string[]]$Options){
    $info=[Diagnostics.ProcessStartInfo]::new($cli)
    $info.UseShellExecute=$false
    $info.RedirectStandardOutput=$true
    $info.StandardOutputEncoding=[Text.UTF8Encoding]::new($false,$true)
    foreach($opt in ($Options + @('--windows-user'))){ $info.ArgumentList.Add($opt) }
    $child=[Diagnostics.Process]::Start($info)
    try {
        $json=$child.StandardOutput.ReadToEnd()
        $child.WaitForExit()
        $exitCode=$child.ExitCode
        if([string]::IsNullOrWhiteSpace($json)){throw 'empty'}
        $result=ConvertFrom-Json -InputObject $json -ErrorAction Stop
    } catch {
        Set-LoginStep 'failed invalid_response'
        throw '未收到完整的登录结果，请重新运行登录命令。'
    } finally { $child.Dispose() }
    if($exitCode -ne 0 -or $result.status -ne 'ok'){
        Set-LoginStep ("failed "+$result.error.code)
        throw $result.error.message
    }
    return $result.data
}
try {
    Clear-Host
    Write-Host 'OmniShop CLI · 抖店登录' -ForegroundColor Cyan
    Write-Host '只在本机输入。所有输入均不显示字符，输完按回车。关闭此窗口可取消。'
    Write-Host '输入抖店邮箱和密码，或手机号。无需额外口令。'
    Write-Host '登录成功后，账号、密码和会话会加密保存在本机，当前 Windows 用户可自动使用。'
    Write-Host '继续即授权在抖店登录页勾选用户协议和隐私条款。邮箱模式将自动提交一次。'
    Write-Host '短信、拼图请本人处理。单店自动进入，多店可用 omnishop.exe account login --platform douyin --shop 店铺全名 指定店铺。' -ForegroundColor Yellow
    Set-LoginStep 'login'
    $record=Invoke-LoginAction @('login','--platform','douyin','--open-official')
    if(!$record.saved){throw '登录未完成，未保存。'}
    Set-LoginStep 'saved'
    Write-Host "已保存 $($record.shop) 的登录状态。正在自动复验，请等待。" -ForegroundColor Green
    $checked=Invoke-LoginAction @('auth','check-session','--binding',$record.binding)
    if($checked.browser -ne 'session_checked'){throw '复验未完成。'}
    Write-Host "复验通过，已重新进入 $($checked.shop)。" -ForegroundColor Green
    Set-LoginStep 'verified'
} catch {
    Write-Host $_.Exception.Message -ForegroundColor Red
}
$null=Read-Host '按回车关闭窗口'
