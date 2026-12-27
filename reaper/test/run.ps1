# Tests the scripts beside this folder in a silent Reaper of its own. See ../README.md.
#
#   powershell -ExecutionPolicy Bypass -File reaper\test\run.ps1 [-Only Balance,Jam] [-Plugin <Mercy Suite.vst3>]
#
# It prints failures and a summary, and exits with 1 if anything failed. Reaper's windows are on a
# desktop that is never shown; -Show puts them on the screen, for finding out what goes wrong.
param(
  [string[]]$Only = @(),
  [string]$Plugin = "$env:CommonProgramFiles\VST3\Mercy Suite.vst3",
  [string]$Folder = "$PSScriptRoot\..\..\target\reaper-test",
  [string]$Reaper = "$env:ProgramFiles\REAPER (x64)\reaper.exe",
  [int]$Seconds = 600,
  [uint32]$Processors = 3,
  [switch]$Show
)
$ErrorActionPreference = 'Stop'

# From another shell, a list arrives as one text.
$Only = @($Only | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
$Folder = [IO.Path]::GetFullPath($Folder)
$marker = "$Folder\made by run.ps1"
if (-not (Test-Path $Reaper)) { throw "There is no Reaper at $Reaper" }
if (-not (Test-Path $Plugin)) { throw "There is no Mercy Suite at $Plugin" }

# A fresh folder, so nothing is left of a Reaper that was stopped, such as a project it would warn
# about. Only a folder made here is ever deleted.
if (Test-Path $Folder) {
  if ((Get-ChildItem $Folder -Force) -and -not (Test-Path $marker)) { throw "$Folder has other files in it" }
  Remove-Item $Folder -Recurse -Force
}
foreach ($name in 'Scripts', 'plugins', 'recordings', 'renders', 'user\AppData') { [void](New-Item "$Folder\$name" -ItemType Directory) }
[void](New-Item $marker)

# A build is the plugin's folder, or only the library, which works by itself too.
Copy-Item $Plugin "$Folder\plugins\Mercy Suite.vst3" -Recurse
$library = "$Folder\plugins\Mercy Suite.vst3"
if (Test-Path $library -PathType Container) { $library += '\Contents\x86_64-win\Mercy Suite.vst3' }

# Without vstfullstate, Reaper takes this for the settings of an old version and adds the folders with
# the computer's other plugins.
$ini = "$Folder\reaper.ini"
@"
[REAPER]
vstpath64=$Folder\plugins
clap_path_win64=$Folder\plugins
defrecpath=$Folder\recordings
audiodriver=0
verchk=0
vstfullstate=49989
splash=0
[audioconfig]
mode=4
"@ | Set-Content $ini -Encoding ASCII

$slashes = { param($path) $path.Replace('\', '/') }
@"
test_run = {
  scripts = "$(& $slashes ([IO.Path]::GetFullPath("$PSScriptRoot\..")))/",
  folder = "$(& $slashes $Folder)/",
  plugin = "$(& $slashes $library)",
  only = { $(($Only | ForEach-Object { '"' + $_ + '"' }) -join ', ') },
}
dofile(test_run.scripts .. "test/harness.lua")
"@ | Set-Content "$Folder\Scripts\__startup.lua" -Encoding ASCII

Add-Type -Path "$PSScriptRoot\Hidden.cs"

# With the dummy audio device Reaper makes no sound. It must never start with another one.
$audio = (Get-Content $ini -Raw) -split '\[audioconfig\]'
if ($audio.Count -ne 2 -or $audio[1].Trim() -ne 'mode=4') { throw 'The dummy audio device is not set, so Reaper is not started' }

# Scripts and plugin look for the user's music and presets here instead.
$mine = $env:USERPROFILE, $env:APPDATA
$env:USERPROFILE, $env:APPDATA = "$Folder\user", "$Folder\user\AppData"
$log, $clock = "$Folder\log.txt", [Diagnostics.Stopwatch]::StartNew()
$finished, $process = $false, $null
try {
  # On two processors, or those in the mask, whatever number of threads Reaper likes.
  try { $process = New-Object Hidden $Reaper, "-newinst -nosplash -new -cfgfile `"$ini`"", $Processors, $Show.IsPresent }
  finally { $env:USERPROFILE, $env:APPDATA = $mine }
  while (-not $finished -and -not $process.HasExited -and $clock.Elapsed.TotalSeconds -lt $Seconds) {
    Start-Sleep -Milliseconds 300
    $finished = (Test-Path $log) -and (Select-String '^finished' $log -Quiet)
  }
  if (-not $finished -and -not $process.HasExited) {
    "Not finished after $Seconds seconds. Open windows:"
    $process.Titles() | ForEach-Object { "  $_" }
  } elseif (-not $finished) { 'Reaper ended before the tests did.' }
} finally {
  if ($process) { $process.Dispose() }
}

$lines = @(if (Test-Path $log) { Get-Content $log -Encoding UTF8 })
$lines | Where-Object { $_ -notmatch '^(ok|note|started|finished)\b' }
$passed, $failed = @($lines -match '^ok ').Count, @($lines -match '^FAILED ').Count
if (-not $finished) { "Was in: $(@($lines -match '^started ')[-1] -replace '^started ')" }
"$passed passed, $failed failed, $([int]$clock.Elapsed.TotalSeconds) s. Log: $log"
if ($failed -or -not $finished -or -not $passed) { exit 1 }
