# Releasing · إصدار نسخة

Everything is built on GitHub by `.github/workflows/release.yml`: Windows
(MSI and setup.exe), Linux (.deb and .rpm), macOS (one universal .dmg for
Apple silicon and Intel) and the Firefox add-on. It runs when a version tag
(`v0.8.0`, or `0.8.0`) is pushed, e.g. by publishing a release on GitHub.
Create the release *after* the version's pull request is merged, on `main`.

To try a build without publishing anything: Actions → Release → Run workflow,
on any branch. The files are attached to the run ("Artifacts").

## One-time setup

GitHub → repository → Settings → Secrets and variables → Actions.

### Required: the updater key

The updater only installs files signed with the project's key.

1. Keep the private key file (`libre-downloader.key`) somewhere safe and
   private. If it is lost, installed copies can no longer be updated
   automatically (the public key is in `app/src-tauri/tauri.conf.json`).
2. New repository secret: `TAURI_SIGNING_PRIVATE_KEY` = the whole content of
   the key file.

### Optional: Firefox add-on signing (free)

Firefox only installs add-ons signed by Mozilla. Without these secrets the
release still has the add-on as a zip, which only Firefox Developer Edition
or Nightly can load.

1. Sign in at <https://addons.mozilla.org> (a Firefox account).
2. <https://addons.mozilla.org/developers/addon/api/key/> → "Generate new
   credentials".
3. Secrets: `AMO_JWT_ISSUER` = "JWT issuer", `AMO_JWT_SECRET` = "JWT secret".

The add-on is signed as *unlisted*: Mozilla checks and signs it, but it is not
shown on the add-ons site. Signed copies update themselves from
`firefox-updates.json` in the updater release.

### Optional: Windows code signing (SignPath Foundation, free for open source)

Signed installers don't show "Unknown publisher" and build trust with
SmartScreen and antivirus programs faster.

1. Apply at <https://signpath.org/apply> (needs: OSI license — MIT is fine —,
   a public repository, releases built on GitHub Actions, and two-factor
   sign-in on GitHub). Approval is done by people and can take a few weeks.
2. Once approved, in SignPath: create the project `libre-downloader`, link it
   to this GitHub repository (Trusted Build System: GitHub.com), and give it an
   artifact configuration that signs the `.msi` (with the programs inside it)
   and the `-setup.exe` in the uploaded zip, and a signing policy
   `release-signing`.
3. GitHub: secret `SIGNPATH_API_TOKEN` (a SignPath CI user's token) and
   variable `SIGNPATH_ORGANIZATION_ID`. If the project or policy slugs differ,
   also the variables `SIGNPATH_PROJECT_SLUG` and `SIGNPATH_POLICY_SLUG`.

With `SIGNPATH_ORGANIZATION_ID` set, the Windows job sends the installers to
SignPath, waits for them, and signs the signed files again for the updater.

### macOS

The app is ad-hoc signed, so it runs on Apple silicon and Intel, but macOS
asks once ("Open Anyway"). Removing that needs an Apple Developer account
(99 USD a year) for a Developer ID certificate and notarization.

## Each release

1. Set the same version in `Cargo.toml` (`[workspace.package]`),
   `app/package.json`, `app/src-tauri/Cargo.toml`,
   `app/src-tauri/tauri.conf.json` and `extension/manifest.json`.
   The workflow refuses a tag that doesn't match.
2. Merge to `main`, then publish a release on GitHub with the tag `v0.8.0`
   (target: `main`).
3. The workflow publishes:
   - Windows: `LibreDownloader_<v>_x64.msi` (per machine) and
     `LibreDownloader_<v>_x64-setup.exe` (per user, no admin),
   - Linux: `LibreDownloader_<v>_amd64.deb`, `LibreDownloader_<v>_x86_64.rpm`,
   - macOS: `LibreDownloader_<v>_universal.dmg` (and the `.app.tar.gz` the
     updater uses),
   - their `.sig` signatures and `latest.json` for the updater,
   - the browser extension as a zip, and for Firefox as a zip and, when
     signed, `LibreDownloader-firefox-<v>.xpi`.

The build also copies `latest.json` (and `firefox-updates.json`) to the fixed
**updater** release (a pre-release named "Update feed"; do not delete it).
Installed apps check
`https://github.com/aymanobeid0/libre-downloader/releases/download/updater/latest.json`
first and the latest release's `latest.json` second, so a release that is
still building, or a broken one, never breaks updates. They check a few
seconds after they start (and from Settings → About). Each install updates
with its own kind of package (MSI, setup.exe, .deb, .rpm, macOS app);
unfinished downloads continue.

To try the bundle locally (Linux, `.deb`): copy the release binaries to
`app/src-tauri/binaries/<name>-<host triple>` and run
`npx tauri build --config src-tauri/tauri.release.conf.json --bundles deb`
from `app/`.
