//! Where the daemon keeps its files, and reading/writing `config.toml`.
//!
//! | OS      | Data directory                                   |
//! |---------|--------------------------------------------------|
//! | Windows | `%APPDATA%\LibreDownloader`                      |
//! | Linux   | `~/.local/share/libre-downloader`                |
//! | macOS   | `~/Library/Application Support/LibreDownloader`  |
//!
//! `LD_DATA_DIR` overrides it (tests, portable installs).

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::Settings;

pub const DATA_DIR_ENV: &str = "LD_DATA_DIR";

#[derive(Clone, Debug)]
pub struct DataDir(PathBuf);

impl DataDir {
    /// The platform default, or `LD_DATA_DIR` when set.
    pub fn default_location() -> Result<Self> {
        if let Some(dir) = std::env::var_os(DATA_DIR_ENV) {
            return Ok(Self(dir.into()));
        }
        let base = dirs::data_dir().context("cannot find the user data directory")?;
        let name = if cfg!(target_os = "linux") {
            "libre-downloader"
        } else {
            "LibreDownloader"
        };
        Ok(Self(base.join(name)))
    }

    pub fn at(path: impl Into<PathBuf>) -> Self {
        Self(path.into())
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
    /// The browser extension's files, kept here so the folder the browser
    /// loads it from survives app updates (installers replace their own folder).
    pub fn extension_dir(&self) -> PathBuf {
        self.0.join("extension")
    }
    pub fn config_file(&self) -> PathBuf {
        self.0.join("config.toml")
    }
    pub fn database(&self) -> PathBuf {
        self.0.join("library.db")
    }
    /// Random secret every API request must carry as a bearer token.
    pub fn token_file(&self) -> PathBuf {
        self.0.join("api-token")
    }
    pub fn log_dir(&self) -> PathBuf {
        self.0.join("logs")
    }

    pub fn load_settings(&self) -> Result<Settings> {
        let path = self.config_file();
        match std::fs::read_to_string(&path) {
            Ok(text) => toml::from_str(&text).with_context(|| format!("reading {}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Settings::default()),
            Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
        }
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<()> {
        std::fs::create_dir_all(&self.0)?;
        let path = self.config_file();
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(&tmp, toml::to_string_pretty(settings)?)?;
        std::fs::rename(&tmp, &path)?;
        Ok(())
    }

    pub fn read_token(&self) -> Result<String> {
        let path = self.token_file();
        Ok(std::fs::read_to_string(&path)
            .with_context(|| format!("reading {} (is the daemon running?)", path.display()))?
            .trim()
            .to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_roundtrip_and_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let data = DataDir::at(dir.path());
        assert_eq!(data.load_settings().unwrap(), Settings::default());
        let s = Settings {
            max_parallel: 5,
            speed_limit: 1000,
            ..Settings::default()
        };
        data.save_settings(&s).unwrap();
        assert_eq!(data.load_settings().unwrap(), s);
        // A partial file keeps defaults for missing keys.
        std::fs::write(data.config_file(), "max_parallel = 2\n").unwrap();
        let loaded = data.load_settings().unwrap();
        assert_eq!(loaded.max_parallel, 2);
        assert_eq!(loaded.port, Settings::default().port);
    }
}
