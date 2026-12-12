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
use tauri::menu::{Menu, MenuItem};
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
    let (show, quit) = match lang.as_str() {
        "ar" => ("إظهار النافذة", "إغلاق الواجهة"),
        _ => ("Show window", "Quit"),
    };
    let _ = items.show.set_text(show);
    let _ = items.quit.set_text(quit);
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

/// Start the service in the background. It keeps running after the window
/// closes, so downloads go on; the next app launch just connects to it.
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
            let show = MenuItem::with_id(app, "show", "إظهار النافذة", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "إغلاق الواجهة", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show, &quit])?;
            let mut tray = TrayIconBuilder::with_id("main")
                .tooltip("Libre Downloader")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "show" => show_main(app),
                    "quit" => app.exit(0),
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
            app.manage(TrayItems { show, quit });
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
