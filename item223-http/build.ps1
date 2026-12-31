param([switch]$Test,[switch]$Refresh)
& "$PSScriptRoot/r2/build.ps1" -Test:$Test -Refresh:$Refresh
