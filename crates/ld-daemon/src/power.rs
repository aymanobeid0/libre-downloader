//! Sleep or shut down the computer after a scheduled run (the user's choice).

use std::process::Command;

use anyhow::{Context, Result, bail};
use ld_protocol::WhenDone;
use tracing::info;

pub fn act(when: WhenDone) -> Result<()> {
    let (prog, args): (&str, &[&str]) = match when {
        WhenDone::Nothing => return Ok(()),
        // Windows: a minute's notice, so `shutdown /a` can still cancel it.
        WhenDone::Shutdown if cfg!(windows) => (
            "shutdown",
            &["/s", "/t", "60", "/c", "Libre Downloader finished its downloads."],
        ),
        WhenDone::Sleep if cfg!(windows) => ("rundll32.exe", &["powrprof.dll,SetSuspendState", "0,1,0"]),
        WhenDone::Shutdown if cfg!(target_os = "macos") => {
            ("osascript", &["-e", "tell app \"System Events\" to shut down"])
        }
        WhenDone::Sleep if cfg!(target_os = "macos") => ("pmset", &["sleepnow"]),
        WhenDone::Shutdown => ("systemctl", &["poweroff"]),
        WhenDone::Sleep => ("systemctl", &["suspend"]),
    };
    info!(?when, "queue finished; running {prog}");
    let status = Command::new(prog)
        .args(args)
        .status()
        .with_context(|| format!("running {prog}"))?;
    if !status.success() {
        bail!("{prog} exited with {status}");
    }
    Ok(())
}
