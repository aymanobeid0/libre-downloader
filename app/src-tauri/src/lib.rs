//! Desktop shell: a window for the React UI, a tray icon, and the link to the
//! download service (`ld-daemon`). The UI talks to the service directly over
//! its local HTTP API; the shell only tells it where the service is and starts
//! the service when it is not running.

mod update;

use ld_protocol::config::DataDir;
use ld_protocol::local;
use serde::Serialize;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder, Wry};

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
    tauri::async_runtime::spawn_blocking(connect_daemon)
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("{e:#}"))
}

/// The folder the browser should load the extension from (kept up to date by
/// the native host's `install`, which runs at every start).
#[tauri::command]
fn extension_dir() -> Result<String, String> {
    let dir = DataDir::default_location().map_err(|e| e.to_string())?.extension_dir();
    Ok(dir.to_string_lossy().into_owned())
}

#[tauri::command]
fn set_language(lang: String, items: tauri::State<'_, TrayItems>) {
    let [show, quit, quit_stop] = tray_labels(&lang);
    let _ = items.show.set_text(show);
    let _ = items.quit.set_text(quit);
    let _ = items.quit_stop.set_text(quit_stop);
}

fn connect_daemon() -> anyhow::Result<Connection> {
    let ep = local::ensure_daemon(&DataDir::default_location()?)?;
    Ok(Connection {
        base_url: ep.base_url(),
        token: ep.token,
    })
}

/// Open (or bring forward) the small window for one download.
/// Must be async: on Windows, building a window inside a synchronous command
/// deadlocks WebView2 (blank window, app frozen).
#[tauri::command]
async fn open_download_window(app: AppHandle, id: i64) -> Result<(), String> {
    show_download(&app, id).map_err(|e| e.to_string())
}

fn show_download(app: &AppHandle, id: i64) -> tauri::Result<()> {
    let label = format!("dl-{id}");
    if let Some(w) = app.get_webview_window(&label) {
        let _ = w.unminimize();
        w.show()?;
        return w.set_focus();
    }
    let w = WebviewWindowBuilder::new(app, label, WebviewUrl::App(format!("index.html#/download/{id}").into()))
        .title("Libre Downloader")
        .inner_size(580.0, 340.0)
        .min_inner_size(460.0, 320.0)
        .center()
        .always_on_top(false)
        .build()?;
    w.set_focus()
}

/// `--show-download <id>` from the browser helper: the download it just added.
fn download_arg(args: &[String]) -> Option<i64> {
    let i = args.iter().position(|a| a == "--show-download")?;
    args.get(i + 1)?.parse().ok()
}

/// Show the main window, creating it if it was closed. Closing it to the tray
/// destroys it, so its web view (most of the app's memory) is freed while the
/// service keeps downloading.
fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    let Some(config) = app.config().app.windows.iter().find(|w| w.label == "main") else {
        return;
    };
    match WebviewWindowBuilder::from_config(app, config).and_then(|b| b.visible(true).build()) {
        Ok(w) => {
            let _ = w.set_focus();
        }
        Err(e) => eprintln!("could not open the main window: {e}"),
    }
}

pub fn run() {
    tauri::Builder::default()
        // A second launch brings the running window forward instead.
        .plugin(tauri_plugin_single_instance::init(
            |app, args, _cwd| match download_arg(&args) {
                Some(id) => {
                    let _ = show_download(app, id);
                }
                None => show_main(app),
            },
        ))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            connection,
            set_language,
            open_download_window,
            extension_dir,
            update::check_update,
            update::install_update
        ])
        .setup(|app| {
            // Started by the browser for one download: show just its window.
            let args: Vec<String> = std::env::args().collect();
            match download_arg(&args) {
                Some(id) => show_download(app.handle(), id)?,
                None => show_main(app.handle()),
            }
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
                        if let Err(e) = DataDir::default_location().and_then(|d| local::stop_daemon(&d)) {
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
            // Keep the browser extension's helper registered (cheap, per user, no
            // admin), and the extension in the data folder up to date.
            let mut args = vec!["install".to_owned()];
            if let Ok(dir) = app.path().resource_dir() {
                args.extend([
                    "--extension".to_owned(),
                    dir.join("extension").to_string_lossy().into_owned(),
                ]);
            }
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            let _ = local::spawn_sibling("ld-native-host", "LD_NATIVE_HOST", &args);
            app.manage(TrayItems { show, quit, quit_stop });
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while running Libre Downloader")
        .run(|app, event| match event {
            // Closing the last window leaves the app in the tray (downloads keep
            // going); only the tray's Quit entries, which pass an exit code, end it.
            RunEvent::ExitRequested { code: None, api, .. } => api.prevent_exit(),
            // macOS: clicking the Dock icon with no window open.
            #[cfg(target_os = "macos")]
            RunEvent::Reopen {
                has_visible_windows: false,
                ..
            } => show_main(app),
            _ => {
                let _ = app;
            }
        });
}
