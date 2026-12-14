# Releasing · إصدار نسخة

Windows installers are built on GitHub (an MSI can only be built on Windows)
by `.github/workflows/release.yml`. It runs when a version tag (`v0.7.1`, or
`0.7.1`) is pushed, e.g. by publishing a release on GitHub. Create the release
*after* the version's pull request is merged, on `main`.

## One-time setup

The updater only installs files signed with the project's key.

1. Keep the private key file (`libre-downloader.key`) somewhere safe and
   private. If it is lost, installed copies can no longer be updated
   automatically (the public key is in `app/src-tauri/tauri.conf.json`).
2. GitHub → repository → Settings → Secrets and variables → Actions →
   New repository secret: name `TAURI_SIGNING_PRIVATE_KEY`, value = the
   whole content of the key file.

## Each release

1. Set the same version in `Cargo.toml` (`[workspace.package]`),
   `app/package.json`, `app/src-tauri/Cargo.toml`,
   `app/src-tauri/tauri.conf.json` and `extension/manifest.json`.
2. Merge to `main`, then tag and push: `git tag v0.6.0 && git push origin v0.6.0`.
3. The workflow publishes a release with:
   - `LibreDownloader_<v>_x64.msi` (per machine) and
     `LibreDownloader_<v>_x64-setup.exe` (per user, no admin),
   - their `.sig` signatures and `latest.json` for the updater,
   - the browser extension as a zip.

The build also copies `latest.json` to the fixed **updater** release (a
pre-release named "Update feed"; do not delete it). Installed apps check
`https://github.com/aymanobeid0/libre-downloader/releases/download/updater/latest.json`
first and the latest release's `latest.json` second, so a release that is
still building, or a broken one, never breaks updates. They check a few seconds after they start (and from Settings → About). Updating
downloads the MSI, stops the download service, installs, and reopens the app;
unfinished downloads continue.

To try the bundle locally (Linux, `.deb`): copy the release binaries to
`app/src-tauri/binaries/<name>-<host triple>` and run
`npx tauri build --config src-tauri/tauri.release.conf.json --bundles deb`
from `app/`.
