//! `ld-native-host`: started by the browser when the Libre Downloader
//! extension sends a message. It reads native messaging frames on stdin,
//! passes downloads to the daemon (starting it if needed), and replies on stdout.
//!
//! Run by hand:
//!   ld-native-host install     register with Chrome, Edge, Chromium, Brave, Firefox
//!   ld-native-host uninstall   remove those registrations

mod install;
mod messaging;

use std::io::{self, Write};

use anyhow::Result;
use ld_protocol::config::DataDir;

fn main() -> Result<()> {
    let data = DataDir::default_location()?;
    // Browsers pass the caller's origin (Chrome) or manifest path + id (Firefox);
    // anything that isn't one of our commands means "run as host".
    match std::env::args().nth(1).as_deref() {
        Some("install") => report(install::install(&data)?),
        Some("uninstall") => report(install::uninstall(&data)?),
        Some("--help" | "-h" | "help") => {
            println!("ld-native-host install | uninstall\n(the browser starts it with no command)");
            Ok(())
        }
        _ => serve(&data),
    }
}

fn report(lines: Vec<String>) -> Result<()> {
    for l in lines {
        println!("{l}");
    }
    Ok(())
}

/// Answer messages until the browser closes the pipe. Stdout carries only
/// frames; anything else would break the channel.
fn serve(data: &DataDir) -> Result<()> {
    let mut stdin = io::stdin().lock();
    let mut stdout = io::stdout().lock();
    while let Some(body) = messaging::read_message(&mut stdin)? {
        let reply = messaging::handle(&body, data);
        messaging::write_message(&mut stdout, &serde_json::to_vec(&reply)?)?;
    }
    stdout.flush()?;
    Ok(())
}
