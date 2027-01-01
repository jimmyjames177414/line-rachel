# Tries the setup file from start to end. Only on a test machine: it really installs and uninstalls.
$ErrorActionPreference = 'Stop'
if (-not $env:CI) { throw 'Only on a test machine' }
$app = "$env:LOCALAPPDATA\Programs\Talk It Done Desktop"
$link = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Talk It Done Desktop.lnk"
$entry = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{23FB379C-225B-4A9D-B096-59A05ECAAC07}_is1'
$quiet = '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART'

function Check($ok, $what) {
  if (-not $ok) { throw "NOT SO: $what" }
  Write-Host "ok   $what"
}
function Setup($name) {
  $log = "$env:RUNNER_TEMP\setup-$name.log"
  $t = Get-Date
  $p = Start-Process out\talk-it-done-desktop-setup.exe -ArgumentList ($quiet + "/LOG=$log") -Wait -PassThru
  if ($p.ExitCode -ne 0) { Get-Content $log -Tail 40; throw "setup ended with $($p.ExitCode)" }
  Write-Host "     setup ($name) took $([int]((Get-Date) - $t).TotalSeconds) s"
  Get-Content $log -Raw
}
function Runs { $m = $null; $r = [Threading.Mutex]::TryOpenExisting('talk-it-done-desktop-running', [ref]$m); if ($m) { $m.Dispose() }; $r }
function Start-App {
  $p = Start-Process "$app\talk-it-done-desktop.exe" -PassThru
  $null = $p.Handle # without this the exit code is lost
  foreach ($i in 1..100) { if (Runs) { break }; Start-Sleep -Milliseconds 100 }
  Start-Sleep 2
  Check ((Runs) -and -not $p.HasExited) 'the installed app runs'
  $p
}

# Another app in the folder next to ours, running, with the same file name as ours.
$next = "$env:LOCALAPPDATA\Programs\Somebody Else"
New-Item -ItemType Directory -Force $next | Out-Null
Copy-Item "$env:SystemRoot\System32\PING.EXE" "$next\talk-it-done-desktop.exe"
$other = Start-Process "$next\talk-it-done-desktop.exe" -ArgumentList '-t', '127.0.0.1' -WindowStyle Hidden -PassThru
$files = Get-ChildItem $next | ForEach-Object { "$($_.Name) $($_.LastWriteTimeUtc.Ticks)" }

# Without internet: the rest is installed, and it says what is missing.
$hosts = "$env:SystemRoot\System32\drivers\etc\hosts"
$old = [IO.File]::ReadAllText($hosts)
[IO.File]::WriteAllText($hosts, "$old`r`n127.0.0.1 github.com`r`n")
try { $log = Setup 'offline' } finally { [IO.File]::WriteAllText($hosts, $old); ipconfig /flushdns | Out-Null }
Check ($log -match 'speech is missing') 'without internet it says that speech is missing'
$t = & "$app\talk-it-done-desktop.exe" check | Out-String
Check ($t -match 'stop program: ready' -and $t -match "hearing: the voice pack isn't installed") 'and the rest is there'
Check (Test-Path $link) 'it is in the Start menu'

# With internet.
$log = Setup 'online'
Check ($log -notmatch 'speech is missing') 'speech was fetched'
$t = & "$app\talk-it-done-desktop.exe" check | Out-String
Write-Host $t
Check ($t -match 'stop program: ready' -and $t -match 'hearing: ready' -and $t -match 'her voice: (ready|this PC is too slow)') 'both programs, the ear and the voice are there'
Add-Type -AssemblyName System.Speech
$f = New-Object System.Speech.AudioFormat.SpeechAudioFormatInfo(16000, 'Sixteen', 'Mono')
$s = New-Object System.Speech.Synthesis.SpeechSynthesizer
$s.SetOutputToWaveFile("$env:RUNNER_TEMP\say.wav", $f); $s.Speak('Turn on dark mode, please.'); $s.Dispose()
$t = & "$app\talk-it-done-desktop.exe" hear "$env:RUNNER_TEMP\say.wav" | Out-String
Write-Host $t
Check ($t -match '(?i)turn on dark mode') 'the installed app hears a spoken sentence'
# Her name, and one that is almost her name.
foreach ($w in 'I told Rachel about it. Hey Rachel, turn on dark mode, please.', 'Hey Richard, turn on dark mode, please.') {
  $s = New-Object System.Speech.Synthesis.SpeechSynthesizer
  $s.SetOutputToWaveFile("$env:RUNNER_TEMP\name.wav", $f); $s.Speak($w); $s.Dispose()
  $t = & "$app\talk-it-done-desktop.exe" name "$env:RUNNER_TEMP\name.wav" | Out-String
  Write-Host $t
  if ($w -match 'Richard') { Check ($t -match "her name isn't in it") 'another name is nothing to her' }
  else { Check ($t -match '(?i)her name, and then: turn on dark mode' -and ([regex]::Matches($t, 'her name')).Count -eq 1) 'she hears her name when she is called, and what comes after it' }
}
$t = & "$app\talk-it-done-desktop.exe" hand tests\hands | Out-String
Write-Host $t
foreach ($up in 'raised', 'raised-far', 'raised-leaning') { Check ($t -match "(?m)^$up\.png: a raised hand") "it sees the hand in $up.png" }
foreach ($no in 'fist', 'hanging', 'nobody', 'sideways', 'somebody') { Check ($t -match "(?m)^$no\.png: no raised hand") "and none in $no.png" }
$t = & "$app\talk-it-done-desktop.exe" say 'I took back the text. I checked: it is as before.' | Out-String
Write-Host $t
Check ($t -match '(?i)it hears: .*took back the text.*as before') 'she speaks with her own voice, and the app understands her'

# A second copy, and an update over a running one.
$run = Start-App
$two = Start-Process "$app\talk-it-done-desktop.exe" -PassThru
Start-Sleep 4
$two.Refresh()
Check ($two.MainWindowTitle -eq "Talk It Done Desktop can't start") 'a second copy says that one runs already'
Check (-not $run.HasExited) 'and the first one stays'
$voice = (Get-Item "$app\voice\complete.txt").LastWriteTimeUtc
$model = (Get-Item "$app\voice\model").CreationTimeUtc
# As after a version that couldn't hear her name yet: only that part is fetched.
Remove-Item "$app\voice\name" -Recurse -Force
$null = Setup 'update'
Check ($run.HasExited -and $run.ExitCode -eq 0) 'the running copy quit by itself before the update'
Check ($two.HasExited) 'and the message of the second one was closed'
Check ((Test-Path "$app\voice\name") -and (Get-Item "$app\voice\complete.txt").LastWriteTimeUtc -gt $voice) 'the part that was missing was fetched'
Check ((Get-Item "$app\voice\model").CreationTimeUtc -eq $model) 'and the others were not fetched again'

# Away with it, also while it runs.
$run = Start-App
Start-Process "$app\unins000.exe" -ArgumentList $quiet -Wait
foreach ($i in 1..100) { if (-not (Test-Path $app)) { break }; Start-Sleep -Milliseconds 200 }
Check ($run.HasExited -and $run.ExitCode -eq 0) 'the running copy quit by itself before the uninstall'
if (Test-Path $app) { Get-ChildItem $app -Recurse | Select-Object -First 20 | Out-String | Write-Host }
Check (-not (Test-Path $app)) 'no program is left behind'
Check (-not (Test-Path $link) -and -not (Test-Path $entry)) 'and no entry in the Start menu or in the list of apps'
Check (Test-Path "$env:APPDATA\Talk It Done Desktop\settings.json") 'his settings are still there'

$now = Get-ChildItem $next | ForEach-Object { "$($_.Name) $($_.LastWriteTimeUtc.Ticks)" }
Check (-not $other.HasExited -and "$now" -eq "$files") 'another app with the same file name still runs, and nothing in its folder changed'
Stop-Process $other
