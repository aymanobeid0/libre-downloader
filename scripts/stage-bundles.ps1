# Copies what `tauri build` made for one OS into dist/, under release names
# without spaces (GitHub would rewrite them), with their updater signatures.
param([Parameter(Mandatory)] [ValidateSet('windows', 'linux', 'macos')] [string] $Os)
$ErrorActionPreference = 'Stop'

$version = (Get-Content app/src-tauri/tauri.conf.json -Raw | ConvertFrom-Json).version
$target = if ($Os -eq 'macos') { 'app/src-tauri/target/universal-apple-darwin/release' } else { 'app/src-tauri/target/release' }
$bundle = "$target/bundle"
$out = New-Item -ItemType Directory -Force dist

# (pattern under the bundle folder, release name, is it an updater artifact)
$wanted = switch ($Os) {
  'windows' {
    @(@('msi/*.msi', "LibreDownloader_${version}_x64.msi", $true),
      @('nsis/*-setup.exe', "LibreDownloader_${version}_x64-setup.exe", $true))
  }
  'linux' {
    @(@('deb/*.deb', "LibreDownloader_${version}_amd64.deb", $true),
      @('rpm/*.rpm', "LibreDownloader_${version}_x86_64.rpm", $true))
  }
  'macos' {
    @(@('dmg/*.dmg', "LibreDownloader_${version}_universal.dmg", $false),
      @('macos/*.app.tar.gz', "LibreDownloader_${version}_universal.app.tar.gz", $true))
  }
}

foreach ($w in $wanted) {
  $pattern, $name, $updater = $w
  $file = Get-ChildItem "$bundle/$pattern" | Select-Object -First 1
  if (-not $file) { throw "nothing matches $bundle/$pattern" }
  Copy-Item $file.FullName "$out/$name"
  if ($updater) {
    if (-not (Test-Path "$($file.FullName).sig")) { throw "$($file.Name) has no updater signature (.sig)" }
    Copy-Item "$($file.FullName).sig" "$out/$name.sig"
  }
  Write-Host "dist/$name"
}
