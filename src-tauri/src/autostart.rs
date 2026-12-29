use log::{error, info};
use tauri_plugin_autostart::ManagerExt;

/// Passed by the login entry so that Hat starts in the tray, without a window.
pub const HIDDEN_ARG: &str = "--hidden";

pub fn is_hidden_launch(args: impl IntoIterator<Item = String>) -> bool {
    args.into_iter().any(|arg| arg == HIDDEN_ARG)
}

/// Rewrites a login entry made by a version that didn't pass `HIDDEN_ARG` yet.
pub fn refresh_entry(app: &tauri::AppHandle) {
    // A dev build would point the entry of the installed app at itself
    if tauri::is_dev() {
        return;
    }
    let autolaunch = app.autolaunch();
    if !autolaunch.is_enabled().unwrap_or(false) || is_disabled_by_desktop(app) {
        return;
    }
    match autolaunch.enable() {
        Ok(()) => info!("[autostart] Login entry updated to start hidden"),
        Err(e) => error!("[autostart] Failed to update login entry: {e}"),
    }
}

/// Desktop environments can turn an entry off without deleting it, which the plugin still
/// reports as enabled. Rewriting it would turn it back on.
#[cfg(target_os = "linux")]
fn is_disabled_by_desktop(app: &tauri::AppHandle) -> bool {
    let entry = dirs::home_dir().map(|home| {
        home.join(".config/autostart")
            .join(format!("{}.desktop", app.package_info().name))
    });
    entry
        .and_then(|path| std::fs::read_to_string(path).ok())
        .is_some_and(|contents| {
            contents.lines().any(|line| {
                let line = line.replace(' ', "").to_lowercase();
                line == "hidden=true" || line == "x-gnome-autostart-enabled=false"
            })
        })
}

#[cfg(not(target_os = "linux"))]
fn is_disabled_by_desktop(_app: &tauri::AppHandle) -> bool {
    false
}
