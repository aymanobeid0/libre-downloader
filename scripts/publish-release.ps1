# Collects the installers built by `tauri build`, writes latest.json for the
# updater (pointing at the MSI) and publishes them as a GitHub Release.
#
# latest.json also goes to the fixed "updater" release, which the app checks
# first: while a new release is still building (or if one is broken), the app
# keeps seeing the last good feed instead of "no valid release JSON".
param([Parameter(Mandatory)] [string] $Repo, [string] $Tag = '')
$ErrorActionPreference = 'Stop'

$version = (Get-Content app/src-tauri/tauri.conf.json -Raw | ConvertFrom-Json).version
$tag = if ($Tag) { $Tag } else { "v$version" }
$bundle = 'app/src-tauri/target/release/bundle'
$out = New-Item -ItemType Directory -Force dist-release

# Asset names without spaces (GitHub would rewrite them).
$msi = Get-ChildItem "$bundle/msi/*.msi" | Select-Object -First 1
$exe = Get-ChildItem "$bundle/nsis/*-setup.exe" | Select-Object -First 1
$msiName = "LibreDownloader_${version}_x64.msi"
$exeName = "LibreDownloader_${version}_x64-setup.exe"
Copy-Item $msi.FullName "$out/$msiName"
Copy-Item "$($msi.FullName).sig" "$out/$msiName.sig"
Copy-Item $exe.FullName "$out/$exeName"
Copy-Item "$($exe.FullName).sig" "$out/$exeName.sig"

# The browser extension, for "Load unpacked".
Compress-Archive -Path extension/* -DestinationPath "$out/LibreDownloader-extension-$version.zip" -Force

$latest = [ordered]@{
  version   = $version
  notes     = "Libre Downloader $version"
  pub_date  = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
  platforms = [ordered]@{
    'windows-x86_64' = [ordered]@{
      signature = (Get-Content "$out/$msiName.sig" -Raw).Trim()
      url       = "https://github.com/$Repo/releases/download/$tag/$msiName"
    }
  }
}
$latest | ConvertTo-Json -Depth 5 | Set-Content -Encoding utf8NoBOM "$out/latest.json"

$files = Get-ChildItem $out | ForEach-Object { $_.FullName }
gh release view $tag --repo $Repo *> $null
if ($LASTEXITCODE -eq 0) {
  gh release upload $tag @files --repo $Repo --clobber
} else {
  gh release create $tag @files --repo $Repo --title "Libre Downloader $version" --generate-notes
}
if ($LASTEXITCODE -ne 0) { throw "publishing the release failed" }

# The update feed, only once everything above is published.
$feed = 'updater'
gh release view $feed --repo $Repo *> $null
if ($LASTEXITCODE -eq 0) {
  gh release upload $feed "$out/latest.json" --repo $Repo --clobber
} else {
  gh release create $feed "$out/latest.json" --repo $Repo --prerelease --latest=false `
    --title "Update feed (do not delete)" `
    --notes "latest.json for the app's automatic updates. It is replaced by every release build."
}
if ($LASTEXITCODE -ne 0) { throw "publishing the update feed failed" }
