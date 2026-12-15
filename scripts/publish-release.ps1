# Publishes the files the release workflow built (collected in -Dir) as a
# GitHub Release, with latest.json for the app's updater and, when the Firefox
# add-on was signed, firefox-updates.json for Firefox.
#
# Both feeds also go to the fixed "updater" release, which installed copies
# check first: while a new release is still building (or if one is broken),
# they keep seeing the last good feed instead of "no valid release JSON".
param([Parameter(Mandatory)] [string] $Repo, [Parameter(Mandatory)] [string] $Tag, [string] $Dir = 'dist-release')
$ErrorActionPreference = 'Stop'

$version = (Get-Content app/src-tauri/tauri.conf.json -Raw | ConvertFrom-Json).version
$base = "https://github.com/$Repo/releases/download/$Tag"

# The extension for Chrome, Edge and Brave ("Load unpacked").
Compress-Archive -Path extension/* -DestinationPath "$Dir/LibreDownloader-extension-$version.zip" -Force

# Updater entries: platform key -> file. The app asks for "<os>-<arch>-<installer>"
# first and "<os>-<arch>" second, so each install updates with its own kind.
$entries = [ordered]@{
  'windows-x86_64'       = "LibreDownloader_${version}_x64.msi"
  'windows-x86_64-msi'   = "LibreDownloader_${version}_x64.msi"
  'windows-x86_64-nsis'  = "LibreDownloader_${version}_x64-setup.exe"
  'darwin-aarch64'       = "LibreDownloader_${version}_universal.app.tar.gz"
  'darwin-x86_64'        = "LibreDownloader_${version}_universal.app.tar.gz"
  'linux-x86_64-deb'     = "LibreDownloader_${version}_amd64.deb"
  'linux-x86_64-rpm'     = "LibreDownloader_${version}_x86_64.rpm"
}
$platforms = [ordered]@{}
foreach ($key in $entries.Keys) {
  $file = $entries[$key]
  $sig = Join-Path $Dir "$file.sig"
  if (-not (Test-Path $sig)) { throw "missing $file.sig" }
  $platforms[$key] = [ordered]@{ signature = (Get-Content $sig -Raw).Trim(); url = "$base/$file" }
}
[ordered]@{
  version   = $version
  notes     = "Libre Downloader $version"
  pub_date  = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
  platforms = $platforms
} | ConvertTo-Json -Depth 5 | Set-Content -Encoding utf8NoBOM "$Dir/latest.json"

$feeds = @("$Dir/latest.json")
$xpi = "LibreDownloader-firefox-$version.xpi"
if (Test-Path "$Dir/$xpi") {
  @{ addons = @{ 'extension@libredownloader.org' = @{ updates = @(@{ version = $version; update_link = "$base/$xpi" }) } } } |
    ConvertTo-Json -Depth 6 | Set-Content -Encoding utf8NoBOM "$Dir/firefox-updates.json"
  $feeds += "$Dir/firefox-updates.json"
}

$files = Get-ChildItem $Dir -File | ForEach-Object { $_.FullName }
gh release view $Tag --repo $Repo *> $null
if ($LASTEXITCODE -eq 0) {
  gh release upload $Tag @files --repo $Repo --clobber
} else {
  gh release create $Tag @files --repo $Repo --title "Libre Downloader $version" --generate-notes
}
if ($LASTEXITCODE -ne 0) { throw "publishing the release failed" }

# The update feeds, only once everything above is published.
$feed = 'updater'
gh release view $feed --repo $Repo *> $null
if ($LASTEXITCODE -eq 0) {
  gh release upload $feed @feeds --repo $Repo --clobber
} else {
  gh release create $feed @feeds --repo $Repo --prerelease --latest=false `
    --title "Update feed (do not delete)" `
    --notes "Update feeds for the app (latest.json) and the Firefox add-on. Replaced by every release build."
}
if ($LASTEXITCODE -ne 0) { throw "publishing the update feed failed" }
