mod autostart;
mod background;
mod commands;
mod compression;
mod config;
mod log;
mod platform;
mod processor;
mod storage;
mod tray;
mod watcher;
mod window;
use std::sync::Mutex;
use tauri::Manager;

pub const DEFAULT_QUALITY: u8 = 80;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    background::init();

    let mut builder = tauri::Builder::default();

    #[cfg(desktop)]
    {
        builder = builder
            .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
                if !autostart::is_hidden_launch(args) {
                    window::show_main_window(app);
                }
            }))
            .plugin(tauri_plugin_autostart::init(
                tauri_plugin_autostart::MacosLauncher::LaunchAgent,
                Some(vec![autostart::HIDDEN_ARG]),
            ));
    }

    builder
        .plugin(tauri_plugin_log::Builder::new().build())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            commands::set_quality,
            commands::get_quality,
            commands::get_compression_history,
            commands::clear_compression_history,
            commands::convert_image,
            commands::check_file_exists,
            commands::recompress,
            commands::compress_files,
            commands::process_studio_image,
            commands::cleanup_studio_preview,
            commands::get_watched_folders,
            commands::add_watched_folder,
            commands::remove_watched_folder,
            commands::search_directories,
            commands::get_show_background_notification,
            commands::set_show_background_notification,
            commands::get_show_system_notifications,
            commands::set_show_system_notifications,
            commands::get_free_memory_on_close,
            commands::set_free_memory_on_close,
            commands::get_format_options,
            commands::set_format_options,
            commands::reset_config,
            commands::open_config_dir,
            commands::quit_app,
        ])
        .on_window_event(window::handle_window_event)
        .setup(|app| {
            tray::setup_tray(app, platform::load_icon())?;

            // Initialize Managed State
            let config_path = app
                .path()
                .app_config_dir()
                .expect("config dir")
                .join("config.json");
            let config_manager = crate::config::ConfigManager::load(config_path);
            let migrated_from = config_manager.migrated_from;
            app.manage(Mutex::new(config_manager));
            if migrated_from.is_some_and(|v| v < config::HIDDEN_AUTOSTART_VERSION) {
                autostart::refresh_entry(app.handle());
            }

            let log_path = app
                .path()
                .app_config_dir()
                .expect("config dir")
                .join("compression_log.json");
            let compression_log = crate::log::CompressionLog::load(log_path);
            app.manage(Mutex::new(compression_log));

            watcher::init_watcher(app.handle());

            if !autostart::is_hidden_launch(std::env::args()) {
                window::create_main_window(app.handle())?;
            }

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            // Without a code the last window was destroyed: keep running in the tray.
            // Quitting goes through `app.exit`, which sets one.
            if let tauri::RunEvent::ExitRequested {
                code: None, api, ..
            } = event
            {
                api.prevent_exit();
                background::restart_when_idle(app);
            }
        });
}
