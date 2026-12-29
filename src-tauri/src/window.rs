use log::error;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex,
};
use tauri::{Manager, WebviewWindowBuilder};
use tauri_plugin_notification::NotificationExt;

pub const MAIN_WINDOW: &str = "main";
static HAS_NOTIFIED_ON_CLOSE: AtomicBool = AtomicBool::new(false);

/// Focuses the main window, recreating it if it was closed to the tray.
pub fn show_main_window(app: &tauri::AppHandle) {
    let app = app.clone();
    // Creating a window from an event handler deadlocks on Windows, so do it on its own thread
    std::thread::spawn(move || {
        if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
        } else if let Err(e) = create_main_window(&app) {
            error!("[window] Failed to create main window: {e}");
        }
    });
}

pub fn create_main_window(app: &tauri::AppHandle) -> tauri::Result<()> {
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == MAIN_WINDOW)
        .ok_or(tauri::Error::WindowNotFound)?;
    let window = WebviewWindowBuilder::from_config(app, config)?
        .icon(crate::platform::load_icon())?
        .build()?;
    let _ = window.set_focus();
    Ok(())
}

/// Closing the main window keeps the app running in the tray. The window is only hidden, unless
/// `free_memory_on_close` is on: then it is destroyed, which frees the webview's memory.
pub fn handle_window_event(window: &tauri::Window, event: &tauri::WindowEvent) {
    if window.label() != MAIN_WINDOW {
        return;
    }
    match event {
        tauri::WindowEvent::CloseRequested { api, .. } => {
            let free_memory = window
                .state::<Mutex<crate::config::ConfigManager>>()
                .lock()
                .is_ok_and(|c| c.config.free_memory_on_close);
            if !free_memory {
                let _ = window.hide();
                api.prevent_close();
            }
            notify_running_in_background(window);
        }
        // The frontend is gone before it can clean up after itself
        tauri::WindowEvent::Destroyed => crate::commands::remove_studio_previews(),
        _ => {}
    }
}

fn notify_running_in_background(window: &tauri::Window) {
    let config = window.state::<Mutex<crate::config::ConfigManager>>();
    let show_notif = config
        .lock()
        .map(|c| c.config.show_background_notification)
        .unwrap_or(true);

    if show_notif
        && !crate::background::was_restarted()
        && !HAS_NOTIFIED_ON_CLOSE.swap(true, Ordering::Relaxed)
    {
        let _ = window
            .notification()
            .builder()
            .title("Hat")
            .body("Hat is compressing images as they arrive in the background.")
            .show();
    }
}
