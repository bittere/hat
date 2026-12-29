use crate::compression::{
    compressed_output_path, CompressionFlags, CompressionRecord, ImageFormat,
};
use crate::watcher::VipsState;
use log::{error, info};
use notify::Watcher;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{Emitter, Manager};

#[tauri::command]
pub fn set_quality(
    value: u8,
    config: tauri::State<'_, Mutex<crate::config::ConfigManager>>,
) -> Result<u8, String> {
    let clamped = value.clamp(1, 100);
    let mut config_manager = config.lock().map_err(|e| e.to_string())?;

    let previous = config_manager.config.quality;
    config_manager.set_quality(clamped);
    info!("[compression] Quality changed: {previous} → {clamped}");
    Ok(clamped)
}

#[tauri::command]
pub fn get_quality(
    config: tauri::State<'_, Mutex<crate::config::ConfigManager>>,
) -> Result<u8, String> {
    let config_manager = config.lock().map_err(|e| e.to_string())?;
    Ok(config_manager.config.quality)
}

#[tauri::command]
pub fn get_show_background_notification(
    config: tauri::State<'_, Mutex<crate::config::ConfigManager>>,
) -> Result<bool, String> {
    let config_manager = config.lock().map_err(|e| e.to_string())?;
    Ok(config_manager.config.show_background_notification)
}

#[tauri::command]
pub fn set_show_background_notification(
    value: bool,
    config: tauri::State<'_, Mutex<crate::config::ConfigManager>>,
) -> Result<bool, String> {
    let mut config_manager = config.lock().map_err(|e| e.to_string())?;
    config_manager.set_show_background_notification(value);
    Ok(value)
}

#[tauri::command]
pub fn get_show_system_notifications(
    config: tauri::State<'_, Mutex<crate::config::ConfigManager>>,
) -> Result<bool, String> {
    let config_manager = config.lock().map_err(|e| e.to_string())?;
    Ok(config_manager.config.show_system_notifications)
}

#[tauri::command]
pub fn set_show_system_notifications(
    value: bool,
    config: tauri::State<'_, Mutex<crate::config::ConfigManager>>,
) -> Result<bool, String> {
    let mut config_manager = config.lock().map_err(|e| e.to_string())?;
    config_manager.set_show_system_notifications(value);
    Ok(value)
}

#[tauri::command]
pub fn get_free_memory_on_close(
    config: tauri::State<'_, Mutex<crate::config::ConfigManager>>,
) -> Result<bool, String> {
    let config_manager = config.lock().map_err(|e| e.to_string())?;
    Ok(config_manager.config.free_memory_on_close)
}

#[tauri::command]
pub fn set_free_memory_on_close(
    value: bool,
    config: tauri::State<'_, Mutex<crate::config::ConfigManager>>,
) -> Result<bool, String> {
    let mut config_manager = config.lock().map_err(|e| e.to_string())?;
    config_manager.set_free_memory_on_close(value);
    Ok(value)
}

#[tauri::command]
pub fn get_format_options(
    config: tauri::State<'_, Mutex<crate::config::ConfigManager>>,
) -> Result<crate::config::FormatOptions, String> {
    let config_manager = config.lock().map_err(|e| e.to_string())?;
    Ok(config_manager.config.format_options.clone())
}

#[tauri::command]
pub fn set_format_options(
    options: crate::config::FormatOptions,
    config: tauri::State<'_, Mutex<crate::config::ConfigManager>>,
) -> Result<crate::config::FormatOptions, String> {
    let mut config_manager = config.lock().map_err(|e| e.to_string())?;
    config_manager.set_format_options(options.clone());
    info!("[config] Format options updated: {:?}", options);
    Ok(options)
}

#[tauri::command]
pub fn reset_config(
    config: tauri::State<'_, Mutex<crate::config::ConfigManager>>,
    watcher_state: tauri::State<'_, crate::watcher::WatcherHandle>,
) -> Result<(), String> {
    let mut config_manager = config.lock().map_err(|e| e.to_string())?;

    // 1. Unwatch all current folders
    let mut watcher = watcher_state.watcher.lock().map_err(|e| e.to_string())?;
    if let Some(ref mut w) = *watcher {
        for folder in &config_manager.config.watched_folders {
            let _ = w.unwatch(Path::new(folder));
        }
    }

    // 2. Reset config to default
    config_manager.reset()?;

    // 3. Watch new default folders
    if let Some(ref mut w) = *watcher {
        for folder in &config_manager.config.watched_folders {
            let path = Path::new(folder);
            if path.exists() {
                if let Err(e) = w.watch(path, notify::RecursiveMode::NonRecursive) {
                    error!("Failed to watch directory {}: {}", folder, e);
                } else {
                    info!("Watching directory: {}", folder);
                }
            }
        }
    }

    info!("[config] Config reset to default");
    Ok(())
}

#[tauri::command]
pub fn get_compression_history(
    log: tauri::State<'_, Mutex<crate::log::CompressionLog>>,
) -> Vec<CompressionRecord> {
    log.lock().map(|l| l.records.clone()).unwrap_or_default()
}

#[tauri::command]
pub fn clear_compression_history(log: tauri::State<'_, Mutex<crate::log::CompressionLog>>) {
    if let Ok(mut log) = log.lock() {
        log.clear();
    }
}

#[tauri::command(async)]
pub fn recompress(
    path: String,
    previous_quality: u8,
    app: tauri::AppHandle,
    vips_state: tauri::State<'_, VipsState>,
) -> Result<(), String> {
    let _job = crate::background::Job::begin();
    let vips = vips_state
        .inner()
        .vips
        .as_ref()
        .ok_or("libvips not available")?;
    let input = Path::new(&path);

    let format =
        ImageFormat::from_path(input).ok_or_else(|| "Unsupported image format".to_string())?;
    let opts = app
        .state::<Mutex<crate::config::ConfigManager>>()
        .lock()
        .map(|c| c.config.format_options.clone())
        .map_err(|e| e.to_string())?;
    // Follow the same conversion rule that produced the original result
    let convert_to = opts.convert_to(format);
    let dest_format = convert_to.unwrap_or(format);
    let flags = CompressionFlags::from_format_options(&opts, dest_format);
    // Failed entries have no previous quality, so retry them with the configured one
    let quality: u8 = if previous_quality == 0 {
        opts.quality(dest_format)
    } else {
        previous_quality.saturating_add(10).min(100)
    };

    let output = compressed_output_path(input, convert_to.map(|f| f.extension()))
        .ok_or_else(|| "Could not determine output path".to_string())?;
    let initial_size = std::fs::metadata(input)
        .map(|m| m.len())
        .map_err(|e| e.to_string())?;

    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    // Notify frontend that we're starting
    let _ = app.emit(
        "compression-started",
        &crate::processor::CompressionStarted {
            initial_path: path.clone(),
            timestamp,
        },
    );

    let compressed_size = match vips.compress(input, &output, quality, &flags, convert_to) {
        Ok(s) => s,
        Err(e) => {
            let err_msg = e.to_string();
            let _ = app.emit(
                "compression-failed",
                &crate::processor::CompressionFailed {
                    initial_path: path.clone(),
                    timestamp,
                    error: err_msg.clone(),
                },
            );
            return Err(err_msg);
        }
    };

    let record = CompressionRecord {
        initial_path: path.clone(),
        final_path: output.display().to_string(),
        initial_size,
        compressed_size,
        initial_format: format.to_string(),
        final_format: dest_format.to_string(),
        quality,
        timestamp,
        original_deleted: false,
    };

    info!(
        "[compression] Recompressed {} → {} ({} → {} bytes, quality={})",
        record.initial_path,
        record.final_path,
        record.initial_size,
        record.compressed_size,
        quality
    );

    let _ = app.emit("compression-complete", &record);
    let log = app.state::<Mutex<crate::log::CompressionLog>>();
    if let Ok(mut log) = log.lock() {
        log.append(record);
    }

    Ok(())
}

#[tauri::command(async)]
pub fn convert_image(
    path: String,
    target_format: String,
    app: tauri::AppHandle,
    vips_state: tauri::State<'_, VipsState>,
) -> Result<(), String> {
    let _job = crate::background::Job::begin();
    let vips = vips_state
        .inner()
        .vips
        .as_ref()
        .ok_or("libvips not available")?;
    let input = Path::new(&path);

    let source_format =
        ImageFormat::from_path(input).ok_or_else(|| "Unsupported image format".to_string())?;
    let dest_format = ImageFormat::from_extension(&target_format)
        .ok_or_else(|| format!("Unsupported target format: {}", target_format))?;

    let output = compressed_output_path(input, Some(dest_format.extension()))
        .ok_or_else(|| "Could not determine output path".to_string())?;
    let initial_size = std::fs::metadata(input)
        .map(|m| m.len())
        .map_err(|e| e.to_string())?;

    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    let _ = app.emit(
        "compression-started",
        &crate::processor::CompressionStarted {
            initial_path: path.clone(),
            timestamp,
        },
    );

    let config = app.state::<Mutex<crate::config::ConfigManager>>();
    let (quality, flags) = config
        .lock()
        .map(|c| {
            let opts = &c.config.format_options;
            let q = opts.quality(dest_format);
            let flags = CompressionFlags::from_format_options(opts, dest_format);
            (q, flags)
        })
        .unwrap_or((crate::DEFAULT_QUALITY, CompressionFlags::default()));

    let compressed_size = match vips.compress(input, &output, quality, &flags, Some(dest_format)) {
        Ok(s) => s,
        Err(e) => {
            let err_msg = e.to_string();
            let _ = app.emit(
                "compression-failed",
                &crate::processor::CompressionFailed {
                    initial_path: path.clone(),
                    timestamp,
                    error: err_msg.clone(),
                },
            );
            return Err(err_msg);
        }
    };

    let record = CompressionRecord {
        initial_path: path.clone(),
        final_path: output.display().to_string(),
        initial_size,
        compressed_size,
        initial_format: source_format.to_string(),
        final_format: dest_format.to_string(),
        quality,
        timestamp,
        original_deleted: false,
    };

    info!(
        "[conversion] Converted {} → {} ({} → {} bytes)",
        record.initial_path, record.final_path, record.initial_size, record.compressed_size,
    );

    let _ = app.emit("compression-complete", &record);
    let log = app.state::<Mutex<crate::log::CompressionLog>>();
    if let Ok(mut log) = log.lock() {
        log.append(record);
    }

    Ok(())
}

#[tauri::command]
pub fn check_file_exists(path: String) -> bool {
    Path::new(&path).exists()
}

#[tauri::command]
pub async fn compress_files(
    paths: Vec<String>,
    app: tauri::AppHandle,
    vips_state: tauri::State<'_, VipsState>,
) -> Result<(), String> {
    let _job = crate::background::Job::begin();
    let vips = vips_state
        .inner()
        .vips
        .as_ref()
        .ok_or("libvips not available")?;

    use rayon::prelude::*;

    paths.par_iter().for_each(|path_str| {
        let path = Path::new(path_str);
        if let Err(e) = crate::processor::process_file_with_mode(
            &app,
            vips,
            path,
            crate::processor::InputMode::Manual,
        ) {
            error!(
                "[manual-compression] Failed to compress {}: {}",
                path_str, e
            );
        }
    });

    Ok(())
}

const STUDIO_PREVIEW_PREFIX: &str = "hat-studio-";

#[derive(Serialize)]
pub struct StudioOutput {
    path: String,
    initial_size: u64,
    output_size: u64,
}

#[tauri::command(async)]
pub fn process_studio_image(
    path: String,
    target_format: String,
    options: crate::config::FormatOptions,
    output_path: Option<String>,
    vips_state: tauri::State<'_, VipsState>,
) -> Result<StudioOutput, String> {
    let _job = crate::background::Job::begin();
    let vips = vips_state
        .inner()
        .vips
        .as_ref()
        .ok_or("libvips not available")?;
    let input = Path::new(&path);
    let format = ImageFormat::from_extension(&target_format)
        .ok_or_else(|| format!("Unsupported target format: {target_format}"))?;
    let id = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let preview = std::env::temp_dir().join(format!(
        "{STUDIO_PREVIEW_PREFIX}{id}.{}",
        format.extension()
    ));
    let quality = options.quality(format);
    let flags = CompressionFlags::from_format_options(&options, format);
    let initial_size = std::fs::metadata(input)
        .map(|metadata| metadata.len())
        .map_err(|error| error.to_string())?;
    let output_size = vips
        .compress(input, &preview, quality, &flags, Some(format))
        .map_err(|error| {
            let _ = std::fs::remove_file(&preview);
            error.to_string()
        })?;

    // Encode to a temporary file first: the destination may be the image being read, and
    // libvips picks the encoder from the file extension, which the user can change.
    let output = match output_path.map(PathBuf::from) {
        Some(destination) => {
            let copied = std::fs::copy(&preview, &destination);
            let _ = std::fs::remove_file(&preview);
            copied.map_err(|error| error.to_string())?;
            destination
        }
        None => preview,
    };

    Ok(StudioOutput {
        path: output.display().to_string(),
        initial_size,
        output_size,
    })
}

#[tauri::command]
pub fn cleanup_studio_preview(path: String) -> Result<(), String> {
    let path = PathBuf::from(path);
    let is_preview = path.parent() == Some(std::env::temp_dir().as_path())
        && path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with(STUDIO_PREVIEW_PREFIX));
    if is_preview && path.exists() {
        std::fs::remove_file(path).map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// Removes every leftover studio preview from the temp directory.
pub fn remove_studio_previews() {
    let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) else {
        return;
    };
    for entry in entries.flatten() {
        if entry
            .file_name()
            .to_string_lossy()
            .starts_with(STUDIO_PREVIEW_PREFIX)
        {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[tauri::command]
pub fn get_watched_folders(
    config: tauri::State<'_, Mutex<crate::config::ConfigManager>>,
) -> Result<Vec<String>, String> {
    let config_manager = config.lock().map_err(|e| e.to_string())?;
    Ok(config_manager.config.watched_folders.clone())
}

#[tauri::command]
pub fn add_watched_folder(
    path: String,
    config: tauri::State<'_, Mutex<crate::config::ConfigManager>>,
    watcher_state: tauri::State<'_, crate::watcher::WatcherHandle>,
) -> Result<Vec<String>, String> {
    let mut config_manager = config.lock().map_err(|e| e.to_string())?;

    let p = Path::new(&path);
    if !p.exists() || !p.is_dir() {
        return Err("Path does not exist or is not a directory".to_string());
    }

    let mut watcher = watcher_state.watcher.lock().map_err(|e| e.to_string())?;

    if let Some(ref mut w) = *watcher {
        w.watch(p, notify::RecursiveMode::NonRecursive)
            .map_err(|e| format!("Failed to watch directory: {}", e))?;
    } else {
        return Err("File watcher is not initialized".to_string());
    }

    config_manager.add_folder(path.clone());

    Ok(config_manager.config.watched_folders.clone())
}

#[tauri::command]
pub fn remove_watched_folder(
    path: String,
    config: tauri::State<'_, Mutex<crate::config::ConfigManager>>,
    watcher_state: tauri::State<'_, crate::watcher::WatcherHandle>,
) -> Result<Vec<String>, String> {
    let mut config_manager = config.lock().map_err(|e| e.to_string())?;

    let mut watcher = watcher_state.watcher.lock().map_err(|e| e.to_string())?;

    if let Some(ref mut w) = *watcher {
        let _ = w.unwatch(Path::new(&path));
    }

    config_manager.remove_folder(&path);

    Ok(config_manager.config.watched_folders.clone())
}

#[tauri::command]
pub async fn search_directories(query: String) -> Vec<String> {
    // Expand a leading "~" to the home directory
    let query = match (query.strip_prefix('~'), dirs::home_dir()) {
        (Some(rest), Some(home)) if rest.is_empty() || rest.starts_with(['/', '\\']) => {
            format!(
                "{}{}",
                home.display(),
                if rest.is_empty() { "/" } else { rest }
            )
        }
        _ => query,
    };
    let mut results = Vec::new();
    let query_lower = query.to_lowercase();

    // 1. Collect special "common" folders
    let mut special_folders = Vec::new();
    if let Some(h) = dirs::home_dir() {
        special_folders.push(h.display().to_string());
    }
    if let Some(d) = dirs::download_dir() {
        special_folders.push(d.display().to_string());
    }
    if let Some(d) = dirs::document_dir() {
        special_folders.push(d.display().to_string());
    }
    if let Some(p) = dirs::picture_dir() {
        special_folders.push(p.display().to_string());
    }
    if let Some(d) = dirs::desktop_dir() {
        special_folders.push(d.display().to_string());
    }

    // 2. If query is empty, return all special folders
    if query.is_empty() {
        return special_folders;
    }

    // 3. Filter special folders whose name contains the query (case-insensitive)
    for folder in special_folders {
        let name = Path::new(&folder)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase();
        let folder_lower = folder.to_lowercase();
        if (name.contains(&query_lower) || folder_lower.starts_with(&query_lower))
            && !results.contains(&folder)
        {
            results.push(folder);
        }
    }

    // If we already have 5, no need to search FS
    if results.len() >= 5 {
        return results;
    }

    // 4. Standard directory search
    let path = Path::new(&query);
    let is_path_query = query.contains('/') || query.contains('\\');

    // Determine the directory to search in and the prefix to match
    let (search_dir, prefix) = if query.ends_with('/') || query.ends_with('\\') {
        (path.to_path_buf(), "".to_string())
    } else if is_path_query {
        if let Some(parent) = path.parent() {
            let p_str = parent.as_os_str().to_string_lossy();
            if p_str.is_empty() {
                if let Some(stripped) = query.strip_prefix('/') {
                    (Path::new("/").to_path_buf(), stripped.to_string())
                } else {
                    (Path::new(".").to_path_buf(), query.clone())
                }
            } else {
                (
                    parent.to_path_buf(),
                    path.file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_string(),
                )
            }
        } else {
            (Path::new("/").to_path_buf(), query.clone())
        }
    } else {
        // Plain name query (e.g. "Down") — search inside home directory
        let home = dirs::home_dir().unwrap_or_else(|| Path::new(".").to_path_buf());
        (home, query.clone())
    };

    // If the path itself is a directory, include it
    if is_path_query && path.is_dir() {
        let p_str = path.display().to_string();
        if !results.contains(&p_str) {
            results.push(p_str);
        }
    }

    if let Ok(entries) = std::fs::read_dir(&search_dir) {
        let mut fs_results = Vec::new();
        let prefix_lower = prefix.to_lowercase();
        for entry in entries.flatten() {
            if let Ok(file_type) = entry.file_type() {
                if file_type.is_dir() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    let name_lower = name.to_lowercase();
                    // For plain name queries, use contains; for path queries, use starts_with
                    let matches = if is_path_query {
                        name_lower.starts_with(&prefix_lower)
                    } else {
                        name_lower.contains(&prefix_lower)
                    };
                    if matches {
                        let full_path = entry.path().display().to_string();
                        fs_results.push(full_path);
                    }
                }
            }
        }
        // Sort FS results by length to prefer shallower paths
        fs_results.sort_by_key(|a| a.len());

        for r in fs_results {
            if !results.contains(&r) {
                results.push(r);
                if results.len() >= 10 {
                    break;
                }
            }
        }
    }

    results
}

#[tauri::command]
pub fn open_config_dir(app: tauri::AppHandle) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let config_dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
    let _ = app
        .opener()
        .open_path(config_dir.display().to_string(), None::<String>);
    Ok(())
}

#[tauri::command]
pub fn quit_app(app: tauri::AppHandle) {
    app.exit(0);
}
