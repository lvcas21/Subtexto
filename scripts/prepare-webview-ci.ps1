$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'This preparation script is only for disposable GitHub Actions runners.' }
function Find-WebViewRuntime {
  $roots = @("${env:ProgramFiles(x86)}/Microsoft/EdgeWebView/Application", "$env:LOCALAPPDATA/Microsoft/EdgeWebView/Application")
  foreach ($root in $roots) {
    if (Test-Path -LiteralPath $root) {
      $runtime = Get-ChildItem -LiteralPath $root -Directory |
        Where-Object { $_.Name -match '^\d+\.\d+\.\d+\.\d+$' -and (Test-Path -LiteralPath (Join-Path $_.FullName 'msedgewebview2.exe')) } |
        Sort-Object { [version]$_.Name } -Descending | Select-Object -First 1
      if ($runtime) { return $runtime }
    }
  }
}
$runtime = Find-WebViewRuntime
if (-not $runtime) {
  $bootstrap = Join-Path $env:RUNNER_TEMP 'MicrosoftEdgeWebview2Setup.exe'
  Invoke-WebRequest -Uri 'https://go.microsoft.com/fwlink/p/?LinkId=2124703' -OutFile $bootstrap
  $signature = Get-AuthenticodeSignature -LiteralPath $bootstrap
  if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch 'Microsoft Corporation') { throw 'The WebView2 bootstrapper does not have a valid Microsoft signature.' }
  $installation = Start-Process -FilePath $bootstrap -ArgumentList '/silent','/install' -Wait -PassThru -WindowStyle Hidden
  if ($installation.ExitCode -notin @(0,3010)) { throw "WebView2 setup failed: $($installation.ExitCode)" }
  $runtime = Find-WebViewRuntime
}
if (-not $runtime) { throw 'WebView2 Runtime was not found after preparation.' }
"WEBVIEW2_BROWSER_EXECUTABLE_FOLDER=$($runtime.FullName)" | Out-File -LiteralPath $env:GITHUB_ENV -Encoding utf8 -Append
Write-Output "WebView2 Runtime ready: $($runtime.Name)"
# Elevated runners ignore WEBVIEW2_* environment arguments in recent runtimes.
# Scope the supported machine policy to this application's IDs on this disposable VM.
$policy = 'HKLM:\SOFTWARE\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments'
New-Item -Path $policy -Force | Out-Null
foreach ($appId in @('subtexto-desktop.exe','cl.subtexto.desktop')) {
  New-ItemProperty -LiteralPath $policy -Name $appId -Value '--disable-gpu --remote-debugging-port=9281' -PropertyType String -Force | Out-Null
}
Write-Output 'Subtexto-only WebView2 debugging policy ready for the CI runner.'
