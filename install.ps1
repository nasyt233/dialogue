# dialogue Windows installer (PowerShell 5+)
# Usage:
#   iwr -useb https://raw.githubusercontent.com/nasyt233/dialogue/main/install.ps1 | iex
$ErrorActionPreference = "Stop"
$App = "dialogue"
$Repo = "nasyt233/dialogue"
$Arch = if ($env:PROCESSOR_ARCHITECTURE -eq "ARM64") { "arm64" } else { "amd64" }
$AssetArch = if ($Arch -eq "arm64") { "arm64" } else { "amd64" }
$Api = "https://api.github.com/repos/$Repo/releases/latest"
$Headers = @{ "User-Agent" = "dialogue-installer" }

Write-Host "[dialogue] 正在获取最新版本..." -ForegroundColor Cyan
$Release = Invoke-RestMethod -Uri $Api -Headers $Headers
$Tag = $Release.tag_name
$Version = $Tag.TrimStart("v")
$Asset = "$App-$Version-win-$AssetArch.exe"
$Url = "https://github.com/$Repo/releases/download/$Tag/$Asset"
$FallbackUrl = "https://github.com/$Repo/releases/download/$Tag/$App-$Version-win-amd64.exe"

$InstallDir = Join-Path $env:LOCALAPPDATA "Programs\dialogue"
New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
$Target = Join-Path $InstallDir "dialogue.exe"

Write-Host "[dialogue] 下载: $Url" -ForegroundColor Cyan
try {
    Invoke-WebRequest -Uri $Url -OutFile $Target -Headers $Headers
} catch {
    if ($Arch -eq "arm64") {
        Write-Host "[dialogue] arm64 产物暂不可用，尝试 x64 兼容版本（需要系统仿真）" -ForegroundColor Yellow
        Invoke-WebRequest -Uri $FallbackUrl -OutFile $Target -Headers $Headers
    } else { throw }
}

$UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
if ($UserPath -notlike "*$InstallDir*") {
    [Environment]::SetEnvironmentVariable("Path", "$UserPath;$InstallDir", "User")
    Write-Host "[dialogue] 已把 $InstallDir 加入用户 PATH（重开终端生效）" -ForegroundColor Yellow
}
Write-Host "[dialogue] 已安装: $Target (v$Version)" -ForegroundColor Green
& $Target --version
