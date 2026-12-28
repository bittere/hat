use crate::compression::{
    compressed_output_path, CompressionFlags, CompressionRecord, ImageFormat, Vips,
};
use log::info;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{Emitter, Manager};

#[derive(Clone, serde::Serialize)]
struct CompressionRetry {
    path: String,
    attempt: u8,
    original_quality: u8,
    retry_quality: u8,
    initial_size: u64,
    compressed_size: u64,
}

#[derive(Clone, serde::Serialize)]
pub struct CompressionStarted {
    pub initial_path: String,
    pub timestamp: u64,
}

#[derive(Clone, serde::Serialize)]
pub struct CompressionFailed {
    pub initial_path: String,
    pub timestamp: u64,
    pub error: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum InputMode {
    Manual,
    Watched,
}

pub fn process_file(
    app: &tauri::AppHandle,
    vips: &Arc<Vips>,
    path: &Path,
) -> Result<CompressionRecord, String> {
    process_file_with_mode(app, vips, path, InputMode::Watched)
}

pub fn process_file_with_mode(
    app: &tauri::AppHandle,
    vips: &Arc<Vips>,
    path: &Path,
    mode: InputMode,
) -> Result<CompressionRecord, String> {
    let format = ImageFormat::from_path(path).ok_or_else(|| "Unsupported format".to_string())?;

    // Only wait for file stability on watched/download paths
    if mode == InputMode::Watched {
        wait_for_file_stability(path)?;
        if !path.is_file() {
            return Err("Not a regular file".to_string());
        }
    }

    let initial_size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let (original_quality, flags, convert_to) = app
        .state::<Mutex<crate::config::ConfigManager>>()
        .lock()
        .map(|c| {
            let opts = &c.config.format_options;
            let convert_to_str = match format {
                ImageFormat::Png => opts.png.convert_to.clone(),
                ImageFormat::Jpeg => opts.jpeg.convert_to.clone(),
                ImageFormat::WebP => opts.webp.convert_to.clone(),
                ImageFormat::Avif => opts.avif.convert_to.clone(),
                ImageFormat::Heif => opts.heif.convert_to.clone(),
                ImageFormat::Tiff => opts.tiff.convert_to.clone(),
            };
            let target = convert_to_str.and_then(|s| ImageFormat::from_extension(&s));
            let effective = target.unwrap_or(format);
            let quality = match effective {
                ImageFormat::Png => opts.png.quality,
                ImageFormat::Jpeg => opts.jpeg.quality,
                ImageFormat::WebP => opts.webp.quality,
                ImageFormat::Avif => opts.avif.quality,
                ImageFormat::Heif => opts.heif.quality,
                ImageFormat::Tiff => opts.tiff.quality,
            };
            let flags = CompressionFlags::from_format_options(opts, effective);
            (quality, flags, target)
        })
        .unwrap_or((
            crate::DEFAULT_QUALITY,
            CompressionFlags::default(),
            None::<ImageFormat>,
        ));

    let target_ext = convert_to.map(|f| f.extension());
    let output = compressed_output_path(path, target_ext)
        .ok_or_else(|| "Invalid output path".to_string())?;

    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    // Notify frontend that we're starting
    let _ = app.emit(
        "compression-started",
        &CompressionStarted {
            initial_path: path.display().to_string(),
            timestamp,
        },
    );

    let mut current_quality = original_quality;
    let mut compressed_size = 0u64;
    let mut success = false;
    const MAX_RETRIES: u8 = 5;
    const QUALITY_STEP: u8 = 10;

    let effective_format = convert_to.unwrap_or(format);
    let img = vips.load_image(path).map_err(|e| {
        let err_msg = format!("Failed to load {}: {e}", path.display());
        let _ = app.emit(
            "compression-failed",
            &CompressionFailed {
                initial_path: path.display().to_string(),
                timestamp,
                error: err_msg.clone(),
            },
        );
        err_msg
    })?;

    for attempt in 0..=MAX_RETRIES {
        match vips.compress_loaded(
            &img,
            path,
            &output,
            current_quality,
            &flags,
            effective_format,
        ) {
            Ok(size) => {
                compressed_size = size;
                if size <= initial_size || current_quality <= 1 {
                    success = true;
                    break;
                }

                // Compressed file is larger — reduce quality and retry
                let retry_quality = current_quality.saturating_sub(QUALITY_STEP).max(1);
                info!(
                    "[compression] Compressed size ({size}) > original ({initial_size}), retrying with quality {retry_quality} (attempt {})",
                    attempt + 1
                );

                let _ = app.emit(
                    "compression-retry",
                    &CompressionRetry {
                        path: path.display().to_string(),
                        attempt: attempt + 1,
                        original_quality,
                        retry_quality,
                        initial_size,
                        compressed_size: size,
                    },
                );

                current_quality = retry_quality;
                if current_quality <= 1 {
                    continue;
                }
            }
            Err(e) => {
                let err_msg = format!("Failed to compress {}: {e}", path.display());
                let _ = app.emit(
                    "compression-failed",
                    &CompressionFailed {
                        initial_path: path.display().to_string(),
                        timestamp,
                        error: err_msg.clone(),
                    },
                );
                return Err(err_msg);
            }
        }
    }

    // A larger file is still what was asked for when converting to another format
    if success || effective_format != format {
        let record = CompressionRecord {
            initial_path: path.display().to_string(),
            final_path: output.display().to_string(),
            initial_size,
            compressed_size,
            initial_format: format.to_string(),
            final_format: convert_to.unwrap_or(format).to_string(),
            quality: current_quality,
            timestamp,
            original_deleted: false,
        };

        // Log it
        let log = app.state::<Mutex<crate::log::CompressionLog>>();
        if let Ok(mut log) = log.lock() {
            log.append(record.clone());
        }

        // Notify frontend
        let _ = app.emit("compression-complete", &record);

        // System Notification
        let config = app.state::<Mutex<crate::config::ConfigManager>>();
        let show_system_notif = if let Ok(c) = config.lock() {
            c.config.show_system_notifications
        } else {
            true
        };

        if show_system_notif {
            use tauri_plugin_notification::NotificationExt;
            let file_name = path.file_name().and_then(|s| s.to_str()).unwrap_or("image");

            let _ = app
                .notification()
                .builder()
                .title("Image Compressed")
                .body(format!(
                    "{} compressed to {} ({})",
                    file_name,
                    format_bytes(record.compressed_size),
                    describe_size_change(record.initial_size, record.compressed_size)
                ))
                .show();
        }

        Ok(record)
    } else {
        // Don't leave behind an output that is larger than the original
        let _ = std::fs::remove_file(&output);
        let err_msg = "Failed to compress file after retries".to_string();
        let _ = app.emit(
            "compression-failed",
            &CompressionFailed {
                initial_path: path.display().to_string(),
                timestamp,
                error: err_msg.clone(),
            },
        );
        Err(err_msg)
    }
}

fn describe_size_change(initial: u64, compressed: u64) -> String {
    if initial == 0 {
        return "size unchanged".to_string();
    }
    let percent = (initial.abs_diff(compressed) as f64 / initial as f64 * 100.0).round();
    if compressed <= initial {
        format!("saved {percent}%")
    } else {
        format!("{percent}% larger")
    }
}

fn format_bytes(bytes: u64) -> String {
    let kb = bytes as f64 / 1024.0;
    if kb < 1024.0 {
        return format!("{:.1} KB", kb);
    }
    let mb = kb / 1024.0;
    format!("{:.1} MB", mb)
}

/// Wait until the file has stopped growing. Large downloads can take a while, so this only
/// gives up if the file stays missing or empty.
fn wait_for_file_stability(path: &Path) -> Result<(), String> {
    let mut last_size = 0;
    let mut stable_count = 0;
    const POLLING_INTERVAL: std::time::Duration = std::time::Duration::from_millis(100);
    const STABLE_THRESHOLD: u32 = 3; // Must be stable for 300ms
    const MAX_EMPTY_WAIT: std::time::Duration = std::time::Duration::from_secs(5);

    let mut last_non_empty = std::time::Instant::now();

    loop {
        let current_size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        if current_size > 0 {
            last_non_empty = std::time::Instant::now();
        } else if last_non_empty.elapsed() >= MAX_EMPTY_WAIT {
            return Err("File never appeared or remained empty".to_string());
        }

        if current_size > 0 && current_size == last_size {
            stable_count += 1;
            if stable_count >= STABLE_THRESHOLD {
                return Ok(());
            }
        } else {
            last_size = current_size;
            stable_count = 0;
        }
        std::thread::sleep(POLLING_INTERVAL);
    }
}
