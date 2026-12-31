# Fetches what she needs to hear and to speak into the folder "voice" beside the app.
# Every file is checked against a fixed fingerprint before they are unpacked. Nothing is sent anywhere.
param([string]$To = (Join-Path $PSScriptRoot 'voice'))
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$parts = @(
  @{ Name = 'engine'
     Url  = 'https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/sherpa-onnx-v2.0.4-win-x64-shared-MT-Release-lib.tar.bz2'
     Sha  = '895a0160132486804490370626028fc97eac9c2fa3fcf6284b838ebbe4d15050' }
  @{ Name = 'model'
     Url  = 'https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-x-asr-160ms-streaming-zipformer-transducer-zh-en-punct-int8-2026-06-05.tar.bz2'
     Sha  = '8a6fca056e1a342546edd78be4d50274e2c01898e7b8ae8fc336f6410319c399' }
  # Her own voice: Pocket TTS by Kyutai, licence CC BY 4.0.
  @{ Name = 'her'
     Url  = 'https://github.com/k2-fsa/sherpa-onnx/releases/download/tts-models/sherpa-onnx-pocket-tts-int8-2026-01-26.tar.bz2'
     Sha  = 'f4da7c7bd465f7b91e89191487fe90504396a51d6f0bcf94d0787633e2657293' }
)
# Written when all parts are in place, so half a voice is never taken for a whole one.
$mark = Join-Path $To 'complete.txt'
$want = ($parts | ForEach-Object { $_.Sha }) -join ' '
if ((Test-Path $mark) -and (Get-Content $mark -Raw).Trim() -eq $want) {
  Write-Host "The voice is there already."
  return
}
New-Item -ItemType Directory -Force $To | Out-Null
foreach ($p in $parts) {
  $file = Join-Path ([IO.Path]::GetTempPath()) ("talk-it-done-desktop-" + [Guid]::NewGuid().ToString('N') + '.tar.bz2')
  try {
    Write-Host "Fetching the $($p.Name)..."
    Invoke-WebRequest -UseBasicParsing -TimeoutSec 60 -Uri $p.Url -OutFile $file
    if ((Get-FileHash $file -Algorithm SHA256).Hash -ne $p.Sha) { throw "The $($p.Name) is not the file it should be. Nothing was unpacked." }
    $out = Join-Path $To $p.Name
    if (Test-Path $out) { Remove-Item $out -Recurse -Force }
    New-Item -ItemType Directory -Force $out | Out-Null
    & "$env:SystemRoot\System32\tar.exe" -xf $file -C $out --exclude 'test_wavs' --exclude '*.py'
    if ($LASTEXITCODE -ne 0) { throw "The $($p.Name) could not be unpacked." }
  } finally {
    Remove-Item $file -ErrorAction SilentlyContinue
  }
}
Set-Content $mark $want
Write-Host "Done. The voice is in $To"
