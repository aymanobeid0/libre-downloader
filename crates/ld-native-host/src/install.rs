//! Registering the host with the browsers: a JSON manifest that names this
//! exe and the extension allowed to call it, plus (on Windows) a registry key
//! per browser pointing at that manifest. Per user, no admin rights needed.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use ld_protocol::config::DataDir;
use serde_json::json;

pub const HOST_NAME: &str = "org.libredownloader.host";

/// Fixed by the `key` in extension/manifest.json, so it is the same for an
/// unpacked install on every machine.
pub const CHROME_EXTENSION_ID: &str = "mfhbellknapgcdigcapphdpipbgelihm";
pub const FIREFOX_EXTENSION_ID: &str = "extension@libredownloader.org";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Family {
    Chromium,
    Firefox,
}

/// Browsers we register with: (name, family, Windows registry key, per-OS manifest dirs).
struct Browser {
    name: &'static str,
    family: Family,
    #[cfg_attr(not(windows), allow(dead_code))]
    reg_key: &'static str,
}

const BROWSERS: &[Browser] = &[
    Browser {
        name: "Chrome",
        family: Family::Chromium,
        reg_key: r"HKCU\Software\Google\Chrome\NativeMessagingHosts",
    },
    Browser {
        name: "Edge",
        family: Family::Chromium,
        reg_key: r"HKCU\Software\Microsoft\Edge\NativeMessagingHosts",
    },
    Browser {
        name: "Chromium",
        family: Family::Chromium,
        reg_key: r"HKCU\Software\Chromium\NativeMessagingHosts",
    },
    Browser {
        name: "Brave",
        family: Family::Chromium,
        reg_key: r"HKCU\Software\BraveSoftware\Brave-Browser\NativeMessagingHosts",
    },
    Browser {
        name: "Firefox",
        family: Family::Firefox,
        reg_key: r"HKCU\Software\Mozilla\NativeMessagingHosts",
    },
];

pub fn manifest(family_firefox: bool, exe: &Path) -> serde_json::Value {
    let mut m = json!({
        "name": HOST_NAME,
        "description": "Libre Downloader",
        "path": exe.to_string_lossy(),
        "type": "stdio",
    });
    if family_firefox {
        m["allowed_extensions"] = json!([FIREFOX_EXTENSION_ID]);
    } else {
        m["allowed_origins"] = json!([format!("chrome-extension://{CHROME_EXTENSION_ID}/")]);
    }
    m
}

fn write_manifest(path: &Path, family: Family, exe: &Path) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let text = serde_json::to_string_pretty(&manifest(family == Family::Firefox, exe))?;
    std::fs::write(path, text).with_context(|| format!("writing {}", path.display()))
}

/// Register for every supported browser. Returns what was done, one line each.
/// `extension` is the extension the app ships (its resource folder on macOS
/// and Linux); by default the `extension` folder beside this exe (Windows).
pub fn install(data: &DataDir, extension: Option<PathBuf>) -> Result<Vec<String>> {
    let exe = std::env::current_exe()?.canonicalize()?;
    let exe = strip_verbatim(exe);
    let mut done = Vec::new();

    // One manifest per family in our data folder; Windows points the registry at them.
    let dir = data.path().join("native-messaging");
    let chromium = dir.join(format!("{HOST_NAME}.chromium.json"));
    let firefox = dir.join(format!("{HOST_NAME}.firefox.json"));
    write_manifest(&chromium, Family::Chromium, &exe)?;
    write_manifest(&firefox, Family::Firefox, &exe)?;

    for b in BROWSERS {
        let manifest = if b.family == Family::Firefox {
            &firefox
        } else {
            &chromium
        };
        match register(b, manifest, &exe) {
            Ok(()) => done.push(format!("{}: registered", b.name)),
            Err(e) => done.push(format!("{}: skipped ({e:#})", b.name)),
        }
    }

    // Browsers load the shipped extension from our data folder, which is
    // updated in place and never goes away.
    if let Some(shipped) = extension.or_else(|| exe.parent().map(|d| d.join("extension")))
        && shipped.join("manifest.json").is_file()
    {
        let dest = data.extension_dir();
        match sync_dir(&shipped, &dest) {
            Ok(n) => done.push(format!("extension: {} ({n} files changed)", dest.display())),
            Err(e) => done.push(format!("extension: not copied ({e:#})")),
        }
    }
    Ok(done)
}

/// Make `dest` an exact copy of `src`, touching only files that differ.
/// Returns how many files were written or removed.
pub fn sync_dir(src: &Path, dest: &Path) -> Result<usize> {
    std::fs::create_dir_all(dest).with_context(|| format!("creating {}", dest.display()))?;
    let mut changed = 0;
    let mut keep = std::collections::HashSet::new();
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let name = entry.file_name();
        keep.insert(name.clone());
        let (from, to) = (entry.path(), dest.join(&name));
        if entry.file_type()?.is_dir() {
            if to.is_file() {
                std::fs::remove_file(&to)?;
            }
            changed += sync_dir(&from, &to)?;
        } else {
            let new = std::fs::read(&from)?;
            if std::fs::read(&to).ok().as_deref() != Some(new.as_slice()) {
                if to.is_dir() {
                    std::fs::remove_dir_all(&to)?;
                }
                std::fs::write(&to, &new).with_context(|| format!("writing {}", to.display()))?;
                changed += 1;
            }
        }
    }
    for entry in std::fs::read_dir(dest)? {
        let entry = entry?;
        if !keep.contains(&entry.file_name()) {
            if entry.file_type()?.is_dir() {
                std::fs::remove_dir_all(entry.path())?;
            } else {
                std::fs::remove_file(entry.path())?;
            }
            changed += 1;
        }
    }
    Ok(changed)
}

pub fn uninstall(data: &DataDir) -> Result<Vec<String>> {
    let mut done = Vec::new();
    for b in BROWSERS {
        match unregister(b) {
            Ok(()) => done.push(format!("{}: removed", b.name)),
            Err(e) => done.push(format!("{}: {e:#}", b.name)),
        }
    }
    let _ = std::fs::remove_dir_all(data.path().join("native-messaging"));
    Ok(done)
}

/// `canonicalize` on Windows gives `\\?\C:\...`, which browsers don't accept.
fn strip_verbatim(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC") => PathBuf::from(rest),
        _ => p,
    }
}

#[cfg(windows)]
fn reg(args: &[&str]) -> Result<()> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let out = std::process::Command::new("reg")
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .context("running reg.exe")?;
    if !out.status.success() {
        anyhow::bail!("{}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(())
}

#[cfg(windows)]
fn register(b: &Browser, manifest: &Path, _exe: &Path) -> Result<()> {
    let key = format!(r"{}\{HOST_NAME}", b.reg_key);
    reg(&[
        "add",
        &key,
        "/ve",
        "/t",
        "REG_SZ",
        "/d",
        &manifest.to_string_lossy(),
        "/f",
    ])
}

#[cfg(windows)]
fn unregister(b: &Browser) -> Result<()> {
    let key = format!(r"{}\{HOST_NAME}", b.reg_key);
    reg(&["delete", &key, "/f"])
}

/// Linux and macOS read manifests from a folder per browser.
#[cfg(not(windows))]
fn manifest_dirs(b: &Browser) -> Vec<PathBuf> {
    let Some(home) = dirs::home_dir() else {
        return Vec::new();
    };
    let rel: &[&str] = if cfg!(target_os = "macos") {
        match b.name {
            "Chrome" => &["Library/Application Support/Google/Chrome/NativeMessagingHosts"],
            "Edge" => &["Library/Application Support/Microsoft Edge/NativeMessagingHosts"],
            "Chromium" => &["Library/Application Support/Chromium/NativeMessagingHosts"],
            "Brave" => &["Library/Application Support/BraveSoftware/Brave-Browser/NativeMessagingHosts"],
            _ => &["Library/Application Support/Mozilla/NativeMessagingHosts"],
        }
    } else {
        match b.name {
            "Chrome" => &[".config/google-chrome/NativeMessagingHosts"],
            "Edge" => &[".config/microsoft-edge/NativeMessagingHosts"],
            "Chromium" => &[".config/chromium/NativeMessagingHosts"],
            "Brave" => &[".config/BraveSoftware/Brave-Browser/NativeMessagingHosts"],
            _ => &[".mozilla/native-messaging-hosts"],
        }
    };
    rel.iter().map(|r| home.join(r)).collect()
}

#[cfg(not(windows))]
fn register(b: &Browser, _manifest: &Path, exe: &Path) -> Result<()> {
    for dir in manifest_dirs(b) {
        // Only for browsers that are installed (their profile folder exists).
        if dir.parent().is_some_and(Path::is_dir) {
            write_manifest(&dir.join(format!("{HOST_NAME}.json")), b.family, exe)?;
            return Ok(());
        }
    }
    anyhow::bail!("not installed")
}

#[cfg(not(windows))]
fn unregister(b: &Browser) -> Result<()> {
    for dir in manifest_dirs(b) {
        let _ = std::fs::remove_file(dir.join(format!("{HOST_NAME}.json")));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extension_folder_is_kept_in_step() {
        let tmp = tempfile::tempdir().unwrap();
        let (src, dest) = (tmp.path().join("src"), tmp.path().join("dest"));
        std::fs::create_dir_all(src.join("icons")).unwrap();
        std::fs::write(src.join("manifest.json"), "v1").unwrap();
        std::fs::write(src.join("icons/a.png"), "a").unwrap();
        assert_eq!(sync_dir(&src, &dest).unwrap(), 2);
        assert_eq!(sync_dir(&src, &dest).unwrap(), 0, "nothing to do the second time");

        std::fs::write(src.join("manifest.json"), "v2").unwrap();
        std::fs::remove_file(src.join("icons/a.png")).unwrap();
        std::fs::write(dest.join("stale.js"), "old").unwrap();
        assert_eq!(sync_dir(&src, &dest).unwrap(), 3);
        assert_eq!(std::fs::read_to_string(dest.join("manifest.json")).unwrap(), "v2");
        assert!(!dest.join("icons/a.png").exists());
        assert!(!dest.join("stale.js").exists());
    }

    #[test]
    fn manifests_name_the_right_extension() {
        let exe = Path::new("/opt/ld/ld-native-host");
        let c = manifest(false, exe);
        assert_eq!(c["name"], HOST_NAME);
        assert_eq!(c["type"], "stdio");
        assert_eq!(
            c["allowed_origins"][0],
            "chrome-extension://mfhbellknapgcdigcapphdpipbgelihm/"
        );
        assert!(c.get("allowed_extensions").is_none());
        let f = manifest(true, exe);
        assert_eq!(f["allowed_extensions"][0], FIREFOX_EXTENSION_ID);
    }

    #[test]
    fn strips_windows_verbatim_prefix() {
        assert_eq!(
            strip_verbatim(PathBuf::from(r"\\?\C:\Apps\ld-native-host.exe")),
            PathBuf::from(r"C:\Apps\ld-native-host.exe")
        );
    }
}
