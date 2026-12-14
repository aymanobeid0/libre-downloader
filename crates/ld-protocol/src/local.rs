//! Finding (and if needed starting) the local daemon. Used by the desktop app
//! and the browser's native messaging host, which ship next to `ld-daemon`.
//! Plain std, so small clients don't need an async runtime for this.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};

use crate::config::DataDir;

/// Where the daemon listens and the token its API wants.
#[derive(Clone, Debug)]
pub struct Endpoint {
    pub addr: SocketAddr,
    pub token: String,
}

impl Endpoint {
    pub fn base_url(&self) -> String {
        format!("http://{}", self.addr)
    }
}

fn daemon_addr(data: &DataDir) -> Result<SocketAddr> {
    Ok(SocketAddr::from((Ipv4Addr::LOCALHOST, data.load_settings()?.port)))
}

pub fn reachable(addr: SocketAddr) -> bool {
    TcpStream::connect_timeout(&addr, Duration::from_millis(300)).is_ok()
}

/// Connect to the daemon, starting `ld-daemon` first if nothing listens.
pub fn ensure_daemon(data: &DataDir) -> Result<Endpoint> {
    // Only one caller per process may start it.
    static STARTING: Mutex<()> = Mutex::new(());
    let _guard = STARTING.lock().unwrap_or_else(|e| e.into_inner());

    let addr = daemon_addr(data)?;
    if !reachable(addr) {
        let log = data.path().join(SERVICE_LOG);
        let mut child = spawn_logged("ld-daemon", "LD_DAEMON", &[], &log)?;
        let deadline = Instant::now() + Duration::from_secs(15);
        while !reachable(addr) {
            // It quit before listening: say why instead of waiting it out.
            if let Ok(Some(status)) = child.try_wait() {
                bail!("{}", service_failure(&log, &status.to_string()));
            }
            if Instant::now() > deadline {
                bail!("the download service did not start on port {}", addr.port());
            }
            std::thread::sleep(Duration::from_millis(150));
        }
    }
    Ok(Endpoint {
        addr,
        token: data.read_token()?,
    })
}

/// The service's own output (errors included) from its last start by a client.
pub const SERVICE_LOG: &str = "service.log";

/// "The download service stopped: <its error>", from the end of its log.
fn service_failure(log: &std::path::Path, status: &str) -> String {
    let text = std::fs::read_to_string(log).unwrap_or_default();
    let tail: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let tail = tail[tail.len().saturating_sub(6)..].join("\n");
    if tail.is_empty() {
        format!("the download service stopped ({status})")
    } else {
        format!("the download service stopped ({status}):\n{tail}")
    }
}

/// Ask a running daemon to stop (`POST /v1/shutdown`). Running downloads are
/// saved and resume the next time it starts. Not running is not an error.
pub fn stop_daemon(data: &DataDir) -> Result<()> {
    let addr = daemon_addr(data)?;
    if !reachable(addr) {
        return Ok(());
    }
    let token = data.read_token()?;
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_secs(1))?;
    s.set_read_timeout(Some(Duration::from_secs(3)))?;
    write!(
        s,
        "POST /v1/shutdown HTTP/1.1\r\nHost: {addr}\r\nAuthorization: Bearer {token}\r\n\
         Content-Length: 0\r\nConnection: close\r\n\r\n"
    )?;
    let mut reply = [0u8; 16];
    let n = s.read(&mut reply)?;
    if !reply[..n].starts_with(b"HTTP/1.1 202") {
        bail!("the service refused to stop");
    }
    Ok(())
}

/// Stop the service and wait until it has let go of its port (and, a moment
/// later, its files), e.g. before an installer replaces `ld-daemon.exe`.
pub fn stop_daemon_and_wait(data: &DataDir, timeout: Duration) -> Result<()> {
    stop_daemon(data)?;
    let addr = daemon_addr(data)?;
    let deadline = Instant::now() + timeout;
    while reachable(addr) {
        if Instant::now() > deadline {
            bail!("the download service is still running");
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    // The listener closes before the process has fully exited.
    std::thread::sleep(Duration::from_millis(800));
    Ok(())
}

/// A program shipped next to the current exe, else the `env` override, else
/// whatever PATH finds.
pub fn sibling_path(name: &str, env: &str) -> PathBuf {
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    if let Some(p) = std::env::var_os(env) {
        return p.into();
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
        && dir.join(&file).is_file()
    {
        return dir.join(file);
    }
    file.into()
}

/// Start a sibling program in the background, detached, with no console window.
pub fn spawn_sibling(name: &str, env: &str, args: &[&str]) -> Result<()> {
    spawn(name, env, args, Stdio::null(), Stdio::null())?;
    Ok(())
}

/// Like [`spawn_sibling`], with its output (and errors) written to `log`,
/// replaced on each start.
pub fn spawn_logged(name: &str, env: &str, args: &[&str], log: &std::path::Path) -> Result<std::process::Child> {
    if let Some(dir) = log.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let out = std::fs::File::create(log).with_context(|| format!("creating {}", log.display()))?;
    let err = out.try_clone()?;
    spawn(name, env, args, out.into(), err.into())
}

fn spawn(name: &str, env: &str, args: &[&str], out: Stdio, err: Stdio) -> Result<std::process::Child> {
    let path = sibling_path(name, env);
    let mut cmd = Command::new(&path);
    cmd.args(args).stdin(Stdio::null()).stdout(out).stderr(err);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
    }
    cmd.spawn().with_context(|| format!("starting {}", path.display()))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn a_service_that_quits_reports_its_error() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        // Port 1 never answers, so the fake service is started.
        std::fs::write(dir.path().join("config.toml"), "port = 1\n").unwrap();
        let fake = dir.path().join("fake-daemon");
        std::fs::write(&fake, "#!/bin/sh\necho 'Error: migrating the database' >&2\nexit 1\n").unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        // SAFETY: no other test reads or writes LD_DAEMON.
        unsafe { std::env::set_var("LD_DAEMON", &fake) };

        let started = Instant::now();
        let err = ensure_daemon(&DataDir::at(dir.path())).unwrap_err().to_string();
        assert!(err.contains("Error: migrating the database"), "{err}");
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "should not wait for the timeout"
        );
    }
}
