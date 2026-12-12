# Collects the installers built by `tauri build`, writes latest.json for the
# updater (pointing at the MSI) and publishes them as a GitHub Release.
param([Parameter(Mandatory)] [string] $Repo)
$ErrorActionPreference = 'Stop'

$version = (Get-Content app/src-tauri/tauri.conf.json -Raw | ConvertFrom-Json).version
$tag = "v$version"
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
