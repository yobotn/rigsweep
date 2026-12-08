# Renders the README / landing-page screenshots from the real UI with made-up demo data
# (mock-tauri.js), in headless Edge (the same engine as the app's WebView2): Dev Cleanup in every
# language, plus Dashboard, Tweaks and Startup in English (tweak names come from the English catalog).
# Usage: powershell -ExecutionPolicy Bypass -File scripts\screenshots\make-screenshots.ps1
#        add -Langs ar (one language) to render only that one
param([string[]]$Langs = @("en", "de", "es", "fr", "it", "pt-BR", "ru", "ja", "ko", "zh-CN", "ar"))  # no Hebrew: the screenshots are published on the site
$ErrorActionPreference = "Stop"
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$repo = Resolve-Path (Join-Path $here "..\..")
$out = Join-Path $repo "docs\screenshots"
$work = Join-Path $env:TEMP "rigsweep-shots"

$edge = @(
  "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe",
  "$env:ProgramFiles\Microsoft\Edge\Application\msedge.exe"
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $edge) { throw "Microsoft Edge not found" }

if (Test-Path $work) { Remove-Item -Recurse -Force $work }
New-Item -ItemType Directory -Force "$work\ui" | Out-Null
Copy-Item -Recurse (Join-Path $repo "ui\*") "$work\ui"
Copy-Item (Join-Path $here "mock-tauri.js"), (Join-Path $here "mock-after.js") "$work\ui"

# the real tweak catalog, for the Tweaks screenshot
$catalog = [IO.File]::ReadAllText((Join-Path $repo "src-tauri\catalog\tweaks.json")).TrimStart([char]0xFEFF)
[IO.File]::WriteAllText("$work\ui\catalog.js", "window.__CATALOG__ = $catalog;", (New-Object Text.UTF8Encoding $false))

$index = "$work\ui\index.html"
$html = [IO.File]::ReadAllText($index)
$html = $html.Replace('<script src="i18n.js"></script>', '<script src="catalog.js"></script><script src="mock-tauri.js"></script><script src="i18n.js"></script>')
$html = $html.Replace('<script src="app.js"></script>', '<script src="app.js"></script><script src="mock-after.js"></script>')
[IO.File]::WriteAllText($index, $html, (New-Object Text.UTF8Encoding $false))

$url = ([Uri]$index).AbsoluteUri
function Shot($lang, $tab, $name, $query = "", $dir = $out) {
  $png = Join-Path $dir $name
  # separate profile so an open Edge window is never reused
  $args = @("--headless=new", "--disable-gpu", "--hide-scrollbars", "--force-device-scale-factor=1",
    "--user-data-dir=$work\profile-$lang-$tab", "--window-size=1240,820", "--virtual-time-budget=4000",
    "--screenshot=$png", "$url`?lang=$lang&tab=$tab$query")
  Start-Process -FilePath $edge -ArgumentList $args -Wait -WindowStyle Hidden
  Write-Host "wrote $png"
}
foreach ($lang in $Langs) {
  Shot $lang "cleanup" $(if ($lang -eq "en") { "cleanup.png" } else { "cleanup-$lang.png" })
}
if ($Langs -contains "en") {
  # the homepage gallery and the README use these
  foreach ($tab in "dashboard", "impact", "disk", "browser", "tweaks", "startup", "flashes", "settings") { Shot "en" $tab "$tab.png" }
  # the expert pages only show in Pro mode
  $pro = "&prefs=" + [Uri]::EscapeDataString('{"mode":"pro"}')
  foreach ($tab in "processes", "gpu", "network", "hardware") { Shot "en" $tab "$tab.png" $pro }
  Shot "en" "finders" "finders.png" "&scan=finders"
  # the Claude Code chat history guide shows the chats section of Dev Disk
  Shot "en" "disk" "disk-chats.png" "&scrollto=chats"
  # the phone / dev server guide shows the Dev network page
  Shot "en" "devnet" "devnet.png"
}
# the homepage shows these Dashboards to Spanish and French visitors
foreach ($lang in "es", "fr") { if ($Langs -contains $lang) { Shot $lang "dashboard" "dashboard-$lang.png" } }

# The README banner: a short tour GIF per language (tour.gif, tour-<lang>.gif). Frames stay in the
# temp folder; only the GIFs are committed. Tweaks is English-only (catalog names), so it closes the
# English tour alone. Needs ffmpeg (winget install Gyan.FFmpeg); skipped with a warning without it.
$ffmpeg = Get-Command ffmpeg -ErrorAction SilentlyContinue
if (-not $ffmpeg) { Write-Warning "ffmpeg not found: README tour GIFs not rebuilt" }
else {
  $pro = "&prefs=" + [Uri]::EscapeDataString('{"mode":"pro"}')
  foreach ($lang in $Langs) {
    $dir = Join-Path $work "tour-$lang"
    New-Item -ItemType Directory -Force $dir | Out-Null
    $frames = @(@("cleanup", ""), @("dashboard", ""), @("disk", ""), @("processes", $pro), @("startup", ""))
    if ($lang -eq "en") { $frames += , @("tweaks", "") }
    $list = @()
    $i = 0
    foreach ($f in $frames) {
      $name = "{0:d2}.png" -f $i++
      Shot $lang $f[0] $name $f[1] $dir
      $list += "file '$((Join-Path $dir $name) -replace '\\', '/')'", "duration $(if ($i -eq 1) { 3.5 } else { 2.5 })"
    }
    $list += $list[-2]  # concat demuxer: the last file again, or its duration is dropped
    [IO.File]::WriteAllLines("$dir\list.txt", $list)
    $gif = Join-Path $out $(if ($lang -eq "en") { "tour.gif" } else { "tour-$lang.gif" })
    # 128 colors, no dithering: the UI is flat colors, so this stays sharp and ~300 KB
    & $ffmpeg.Source -loglevel error -y -f concat -safe 0 -i "$dir\list.txt" `
      -vf "fps=10,split[a][b];[a]palettegen=max_colors=128:stats_mode=full[p];[b][p]paletteuse=dither=none:diff_mode=rectangle" `
      -loop 0 $gif
    if ($LASTEXITCODE -ne 0) { throw "ffmpeg failed for $gif" }
    Write-Host "wrote $gif"
  }
}
