$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path -Parent $PSScriptRoot
$toolsDirectory = Join-Path $projectRoot '.tools/github-mcp'
New-Item -ItemType Directory -Force $toolsDirectory | Out-Null
$releaseVersion = 'v2.4.2'
$archiveName = 'github-mcp-server_Windows_x86_64.zip'
$downloadUrl = "https://github.com/github/github-mcp-server/releases/download/$releaseVersion/$archiveName"
$archivePath = Join-Path $toolsDirectory $archiveName
Invoke-WebRequest -Uri $downloadUrl -OutFile $archivePath
$expectedHash = '56b1fdcaa3a1cb6b596a8ca22a37e5d597846553ad9b7f551eada6651ad63aa0'
if ((Get-FileHash -LiteralPath $archivePath -Algorithm SHA256).Hash.ToLowerInvariant() -ne $expectedHash) {
    throw 'La descarga del servidor MCP no coincide con la suma de la versión oficial.'
}
Expand-Archive -LiteralPath $archivePath -DestinationPath $toolsDirectory -Force
$launcher = Join-Path $PSScriptRoot 'github-mcp.cjs'
& codex mcp add github -- node $launcher
if ($LASTEXITCODE -ne 0) { throw 'No se pudo registrar el MCP en Codex.' }
Write-Host 'MCP de GitHub instalado. Reinicia Codex para cargar sus herramientas.'
