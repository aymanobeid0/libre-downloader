//! Desktop shell: a window for the React UI, a tray icon, and the link to the
//! download service (`ld-daemon`). The UI talks to the service directly over
//! its local HTTP API; the shell only tells it where the service is and starts
//! the service when it is not running.

use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::{Context, bail};
use ld_protocol::config::DataDir;
use serde::Serialize;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WindowEvent, Wry};

#[derive(Serialize)]
struct Connection {
    base_url: String,
    token: String,
}

/// Tray menu entries, kept so their text can follow the UI language.
struct TrayItems {
    show: MenuItem<Wry>,
    quit: MenuItem<Wry>,
    quit_stop: MenuItem<Wry>,
}

fn tray_labels(lang: &str) -> [&'static str; 3] {
    match lang {
        "ar" => ["إظهار النافذة", "خروج (التحميلات تكمل بالخلفية)", "خروج وإيقاف التحميلات"],
        _ => ["Show window", "Quit (downloads continue)", "Quit and stop downloads"],
    }
}

/// Where the service listens and its token. Starts the service first when needed.
#[tauri::command]
async fn connection() -> Result<Connection, String> {
    // Only one caller at a time may start the service.
    static STARTING: Mutex<()> = Mutex::new(());
    tauri::async_runtime::spawn_blocking(|| {
        let _guard = STARTING.lock().unwrap_or_else(|e| e.into_inner());
        connect_daemon()
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("{e:#}"))
}

#[tauri::command]
fn set_language(lang: String, items: tauri::State<'_, TrayItems>) {
    let [show, quit, quit_stop] = tray_labels(&lang);
    let _ = items.show.set_text(show);
    let _ = items.quit.set_text(quit);
    let _ = items.quit_stop.set_text(quit_stop);
}

fn connect_daemon() -> anyhow::Result<Connection> {
    let data = DataDir::default_location()?;
    let port = data.load_settings()?.port;
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    if !reachable(addr) {
        spawn_daemon()?;
        let deadline = Instant::now() + Duration::from_secs(15);
        while !reachable(addr) {
            if Instant::now() > deadline {
                bail!("the download service did not start on port {port}");
            }
            std::thread::sleep(Duration::from_millis(150));
        }
    }
    Ok(Connection {
        base_url: format!("http://{addr}"),
        token: data.read_token()?,
    })
}

/// Ask the service to stop. Running downloads are saved and resume next start.
fn stop_daemon() -> anyhow::Result<()> {
    use std::io::{Read, Write};
    let data = DataDir::default_location()?;
    let port = data.load_settings()?.port;
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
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

fn reachable(addr: SocketAddr) -> bool {
    TcpStream::connect_timeout(&addr, Duration::from_millis(300)).is_ok()
}

/// `ld-daemon` next to the app's own exe, else `LD_DAEMON` or whatever is on PATH.
fn daemon_path() -> PathBuf {
    let name = format!("ld-daemon{}", std::env::consts::EXE_SUFFIX);
    if let Some(p) = std::env::var_os("LD_DAEMON") {
        return p.into();
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
        && dir.join(&name).is_file()
    {
        return dir.join(name);
    }
    name.into()
}

/// Start the service in the background. It keeps running after the app quits
/// (unless the user picks "quit and stop downloads"), so downloads go on.
fn spawn_daemon() -> anyhow::Result<()> {
    let path = daemon_path();
    let mut cmd = Command::new(&path);
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
    }
    cmd.spawn()
        .with_context(|| format!("starting the download service ({})", path.display()))?;
    Ok(())
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

pub fn run() {
    tauri::Builder::default()
        // A second launch brings the running window forward instead.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main(app)))
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![connection, set_language])
        .setup(|app| {
            let [l_show, l_quit, l_stop] = tray_labels("ar");
            let show = MenuItem::with_id(app, "show", l_show, true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", l_quit, true, None::<&str>)?;
            let quit_stop = MenuItem::with_id(app, "quit_stop", l_stop, true, None::<&str>)?;
            let sep = PredefinedMenuItem::separator(app)?;
            let menu = Menu::with_items(app, &[&show, &sep, &quit, &quit_stop])?;
            let mut tray = TrayIconBuilder::with_id("main")
                .tooltip("Libre Downloader")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "show" => show_main(app),
                    "quit" => app.exit(0),
                    "quit_stop" => {
                        if let Err(e) = stop_daemon() {
                            eprintln!("could not stop the download service: {e:#}");
                        }
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main(tray.app_handle());
                    }
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;
            app.manage(TrayItems { show, quit, quit_stop });
            Ok(())
        })
        // Closing the window hides it to the tray; downloads keep going.
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running Libre Downloader");
}
