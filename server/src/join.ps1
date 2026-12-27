# Sets this computer up as a worker machine for an Alcova server. Alcova made it for one machine: the code in it
# works once and for ten minutes. Everything goes into one folder of this user's; nothing needs an administrator.
& {
  $ErrorActionPreference = 'Stop'
  $ProgressPreference = 'SilentlyContinue'
  $server = '@SERVER@'
  $code = '@CODE@'
  $dir = if ($env:ALCOVA_WORKER_HOME) { $env:ALCOVA_WORKER_HOME } else { Join-Path $env:LOCALAPPDATA 'alcova-worker' }
  if (-not [Environment]::Is64BitOperatingSystem) { Write-Host 'This needs a 64-bit Windows.' -ForegroundColor Red; return }
  $joined = Join-Path $dir 'worker.json'
  if ((Test-Path $joined) -and -not $env:ALCOVA_WORKER_REPLACE) {
    $now = (Get-Content -Raw -Encoding UTF8 $joined | ConvertFrom-Json).server
    if ($now -ne $server) {
      Write-Host "This computer already works for the Alcova at $now. Nothing was changed." -ForegroundColor Red
      Write-Host 'To have it work for this one instead, run $env:ALCOVA_WORKER_REPLACE = 1 and then the setup line again.'
      return
    }
  }
  New-Item -ItemType Directory -Force $dir | Out-Null
  $program = Join-Path $dir 'alcova.exe'
  Write-Host "Fetching the worker program from $server"
  try { Invoke-WebRequest -UseBasicParsing -OutFile "$program.part" "$server/api/v1/work/program?code=$code&os=windows&arch=x86_64" }
  catch { Write-Host "Alcova couldn't hand out its program for Windows: $_" -ForegroundColor Red; return }
  # One that runs can be moved aside, but not written over.
  Get-ChildItem $dir -Filter 'alcova.old-*' | Remove-Item -Force -ErrorAction SilentlyContinue
  if (Test-Path $program) { Move-Item $program (Join-Path $dir "alcova.old-$([guid]::NewGuid()).exe") }
  Move-Item "$program.part" $program
  $uv = Join-Path $dir 'uv'
  # Plugins in Python are set up with uv, which brings the Python each asks for without touching the system's.
  if (-not (Test-Path (Join-Path $uv 'uv.exe'))) {
    Write-Host 'Fetching uv, for plugins in Python'
    # Its own installer would need a second PowerShell that may run scripts, which many computers don't allow.
    $zip = Join-Path $dir 'uv.zip'
    try {
      $from = 'https://github.com/astral-sh/uv/releases/latest/download/uv-x86_64-pc-windows-msvc.zip'
      [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
      Invoke-WebRequest -UseBasicParsing -OutFile "$zip.sha256" "$from.sha256"
      Invoke-WebRequest -UseBasicParsing -OutFile $zip $from
      $stream = [IO.File]::OpenRead($zip)
      try { $is = [BitConverter]::ToString([Security.Cryptography.SHA256]::Create().ComputeHash($stream)).Replace('-', '') } finally { $stream.Dispose() }
      if ($is -ne ([IO.File]::ReadAllText("$zip.sha256").Trim() -split '\s+')[0]) { throw "its checksum differs" }
      if (Test-Path $uv) { Remove-Item -Recurse -Force $uv }
      Add-Type -AssemblyName System.IO.Compression.FileSystem
      [IO.Compression.ZipFile]::ExtractToDirectory($zip, $uv)
    }
    catch { Write-Host "uv couldn't be fetched ($_), so plugins in Python won't work. Run a new setup line to try again." -ForegroundColor Yellow }
    finally { Remove-Item -Force -ErrorAction SilentlyContinue $zip, "$zip.sha256" }
  }
  & $program worker join $server $code
}
