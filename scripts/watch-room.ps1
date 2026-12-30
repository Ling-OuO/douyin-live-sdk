param(
    [Parameter(Mandatory)][ValidatePattern("^[0-9]+$")][string]$WebRoomId,
    [int]$PollSeconds = 30
)

$ErrorActionPreference = "Stop"
$workspace = Split-Path -Parent $PSScriptRoot
$cli = Join-Path $workspace "target\release\douyin-live-cli.exe"

if (-not (Test-Path -LiteralPath $cli)) {
    throw "找不到 release CLI，请先在 $workspace 执行 cargo build --workspace --release"
}

# 弹幕和首页 Cookie 都强制直连，不读取代理环境变量。
$env:HTTP_PROXY = $null
$env:HTTPS_PROXY = $null
$env:ALL_PROXY = $null
$env:http_proxy = $null
$env:https_proxy = $null
$env:all_proxy = $null

while ($true) {
    try {
        $resolved = (& $cli resolve $WebRoomId | ConvertFrom-Json)
        if ($resolved.status -ne "live" -or [string]::IsNullOrWhiteSpace($resolved.roomId)) {
            Write-Host "[$(Get-Date -Format s)] room $WebRoomId is $($resolved.status), retrying in ${PollSeconds}s"
            Start-Sleep -Seconds $PollSeconds
            continue
        }

        $roomId = [string]$resolved.roomId
        Write-Host "[$(Get-Date -Format s)] room $WebRoomId is live, room_id=$roomId"
        Write-Host "automatic ttwid retrieval is enabled, output is NDJSON"
        & $cli watch `
            --room-id $roomId `
            --user-unique-id $roomId `
            --native-signature `
            --heartbeat-mode binary

        Write-Host "[$(Get-Date -Format s)] watcher exited with code $LASTEXITCODE, re-resolving"
        Start-Sleep -Seconds 5
    }
    catch {
        Write-Warning "watch loop error: $($_.Exception.Message)"
        Start-Sleep -Seconds $PollSeconds
    }
}
