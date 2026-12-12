//! Desktop shell: a window for the React UI, a tray icon, and the link to the
//! download service (`ld-daemon`). The UI talks to the service directly over
//! its local HTTP API; the shell only tells it where the service is and starts
//! the service when it is not running.

use ld_protocol::config::DataDir;
use ld_protocol::local;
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
    tauri::async_runtime::spawn_blocking(connect_daemon)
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
    let ep = local::ensure_daemon(&DataDir::default_location()?)?;
    Ok(Connection {
        base_url: ep.base_url(),
        token: ep.token,
    })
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
            // Keep the browser extension's helper registered (cheap, per user, no admin).
            let _ = local::spawn_sibling("ld-native-host", "LD_NATIVE_HOST", &["install"]);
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
