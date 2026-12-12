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
        spawn_sibling("ld-daemon", "LD_DAEMON", &[])?;
        let deadline = Instant::now() + Duration::from_secs(15);
        while !reachable(addr) {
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
    let path = sibling_path(name, env);
    let mut cmd = Command::new(&path);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
    }
    cmd.spawn().with_context(|| format!("starting {}", path.display()))?;
    Ok(())
}
