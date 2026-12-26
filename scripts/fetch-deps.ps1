<#
.SYNOPSIS
  Dev setup (Windows x64): install yt-dlp, FFmpeg and Deno into Syphra's own bin folder.

.DESCRIPTION
  Downloads the official release builds from GitHub, verifies every file's SHA-256
  against the digest GitHub publishes for the release asset (yt-dlp is also checked
  against its SHA2-256SUMS file), then installs them into
  %LOCALAPPDATA%\com.syphra.desktop\bin, where Syphra looks before PATH.
  Nothing is installed system-wide and PATH is not touched.

  Optional: the app installs and updates these itself (Settings > Tools). This
  script is for setting up a dev machine from the command line.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File scripts\fetch-deps.ps1
  powershell -ExecutionPolicy Bypass -File scripts\fetch-deps.ps1 -Tools yt-dlp
#>
param(
  [string] $BinDir = (Join-Path $env:LOCALAPPDATA 'com.syphra.desktop\bin'),
  [ValidateSet('yt-dlp', 'ffmpeg', 'deno')]
  [string[]] $Tools = @('yt-dlp', 'ffmpeg', 'deno')
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$headers = @{ 'User-Agent' = 'syphra-dev-setup'; 'Accept' = 'application/vnd.github+json' }

# Each download goes into its own fresh folder, deleted at the end.
$work = Join-Path ([IO.Path]::GetTempPath()) ("syphra-deps-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force $work, $BinDir | Out-Null

function Get-Asset($repo, $tag, $name) {
  $url = if ($tag) { "https://api.github.com/repos/$repo/releases/tags/$tag" } else { "https://api.github.com/repos/$repo/releases/latest" }
  $release = Invoke-RestMethod -Uri $url -Headers $headers
  $asset = $release.assets | Where-Object { $_.name -eq $name } | Select-Object -First 1
  if (-not $asset) { throw "asset $name not found in $repo" }
  if (-not $asset.digest) { throw "GitHub published no digest for $name" }
  [pscustomobject]@{ Tag = $release.tag_name; Url = $asset.browser_download_url; Sha = ($asset.digest -replace '^sha256:', '').ToLower(); Name = $asset.name }
}

function Get-Verified($asset) {
  $dir = Join-Path $work ([guid]::NewGuid().ToString('N'))
  New-Item -ItemType Directory -Force $dir | Out-Null
  $out = Join-Path $dir $asset.Name
  & curl.exe -fsSL --retry 3 -o $out $asset.Url
  if ($LASTEXITCODE -ne 0) { throw "download failed: $($asset.Url)" }
  $got = (Get-FileHash -Algorithm SHA256 $out).Hash.ToLower()
  if ($got -ne $asset.Sha) { throw "SHA-256 mismatch for $($asset.Name): expected $($asset.Sha), got $got" }
  Write-Host "verified $($asset.Name) ($($asset.Tag)) sha256=$got"
  return $out
}

function Expand-Fresh($zip) {
  $dir = Join-Path $work ([guid]::NewGuid().ToString('N'))
  Expand-Archive -Path $zip -DestinationPath $dir -Force
  return $dir
}

try {
  if ($Tools -contains 'yt-dlp') {
    # The unpacked build starts ~2 s faster per call than the single-file yt-dlp.exe.
    $asset = Get-Asset 'yt-dlp/yt-dlp' $null 'yt-dlp_win.zip'
    $zip = Get-Verified $asset
    $sums = Get-Verified (Get-Asset 'yt-dlp/yt-dlp' $null 'SHA2-256SUMS')
    $line = Get-Content $sums | Where-Object { $_ -match '\s\*?yt-dlp_win\.zip$' } | Select-Object -First 1
    if (-not $line -or ($line -split '\s+')[0].ToLower() -ne $asset.Sha) { throw "yt-dlp_win.zip does not match SHA2-256SUMS" }
    Write-Host "cross-checked yt-dlp_win.zip against SHA2-256SUMS"
    $x = Expand-Fresh $zip
    $exe = Get-ChildItem $x -Recurse -Filter 'yt-dlp.exe' | Select-Object -First 1
    if (-not $exe) { throw "yt-dlp.exe not found in yt-dlp_win.zip" }
    $dest = Join-Path $BinDir 'yt-dlp'
    if (Test-Path $dest) { Remove-Item -Recurse -Force $dest }
    Copy-Item $exe.DirectoryName $dest -Recurse
    # Older setups used the single-file build; remove it so only one copy exists.
    Remove-Item (Join-Path $BinDir 'yt-dlp.exe') -Force -ErrorAction SilentlyContinue
  }

  if ($Tools -contains 'ffmpeg') {
    # Shared build: ffmpeg/ffprobe plus their DLLs, kept together in bin\ffmpeg.
    $zip = Get-Verified (Get-Asset 'yt-dlp/FFmpeg-Builds' 'latest' 'ffmpeg-master-latest-win64-gpl-shared.zip')
    $x = Expand-Fresh $zip
    $src = Get-ChildItem $x -Recurse -Filter 'ffmpeg.exe' | Select-Object -First 1
    if (-not $src) { throw "ffmpeg.exe not found in the archive" }
    $dest = Join-Path $BinDir 'ffmpeg'
    if (Test-Path $dest) { Remove-Item -Recurse -Force $dest }
    New-Item -ItemType Directory -Force $dest | Out-Null
    Get-ChildItem $src.DirectoryName | Where-Object { $_.Name -ne 'ffplay.exe' } | Copy-Item -Destination $dest
  }

  if ($Tools -contains 'deno') {
    # yt-dlp needs a JavaScript runtime for full YouTube support.
    $zip = Get-Verified (Get-Asset 'denoland/deno' $null 'deno-x86_64-pc-windows-msvc.zip')
    $x = Expand-Fresh $zip
    Copy-Item (Join-Path $x 'deno.exe') (Join-Path $BinDir 'deno.exe') -Force
  }
}
finally {
  Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
}

Write-Host "`ninstalled in $BinDir"
$yt = Join-Path $BinDir 'yt-dlp\yt-dlp.exe'
if (Test-Path $yt) { Write-Host ("yt-dlp  " + (& $yt --version)) }
$ff = Join-Path $BinDir 'ffmpeg\ffmpeg.exe'
if (Test-Path $ff) { Write-Host ("ffmpeg  " + ((& $ff -hide_banner -version | Select-Object -First 1) -split ' ')[2]) }
$deno = Join-Path $BinDir 'deno.exe'
if (Test-Path $deno) { Write-Host ("deno    " + ((& $deno --version | Select-Object -First 1) -split ' ')[1]) }
