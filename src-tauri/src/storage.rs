use log::error;
use serde::{de::DeserializeOwned, Serialize};
use std::path::Path;

/// Load JSON from a file, falling back to the default. A file that can't be parsed is kept
/// next to the original as `.bak` instead of being overwritten by the next save.
pub fn load_json<T: DeserializeOwned + Default>(path: &Path) -> T {
    let Ok(contents) = std::fs::read_to_string(path) else {
        return T::default();
    };
    serde_json::from_str(&contents).unwrap_or_else(|e| {
        error!("Failed to parse {}: {}", path.display(), e);
        if let Err(e) = std::fs::rename(path, path.with_extension("json.bak")) {
            error!("Failed to back up {}: {}", path.display(), e);
        }
        T::default()
    })
}

/// Write JSON to a temporary file and move it into place, so that an interrupted write
/// can't leave a truncated file behind.
pub fn save_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let write = || -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(value)?)?;
        std::fs::rename(&tmp, path)
    };
    write().map_err(|e| {
        let message = format!("Failed to save {}: {}", path.display(), e);
        error!("{message}");
        message
    })
}
