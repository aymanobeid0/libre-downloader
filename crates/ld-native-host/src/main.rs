//! `ld-native-host`: started by the browser when the Libre Downloader
//! extension sends a message. It reads native messaging frames on stdin,
//! passes downloads to the daemon (starting it if needed), and replies on stdout.
//!
//! Run by hand:
//!   ld-native-host install [--extension DIR]
//!                              register with Chrome, Edge, Chromium, Brave, Firefox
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
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("install") => report(install::install(&data, flag(&args, "--extension").map(Into::into))?),
        Some("uninstall") => report(install::uninstall(&data)?),
        Some("--help" | "-h" | "help") => {
            println!("ld-native-host install [--extension DIR] | uninstall\n(the browser starts it with no command)");
            Ok(())
        }
        _ => serve(&data),
    }
}

/// The value after `name`, e.g. `--extension DIR`.
fn flag<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    let i = args.iter().position(|a| a == name)?;
    args.get(i + 1).map(String::as_str)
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
