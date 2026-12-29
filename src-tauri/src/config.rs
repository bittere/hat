use crate::compression::ImageFormat;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Bump when existing installs need a one-time change, and extend `AppConfig::migrate`.
const CONFIG_VERSION: u32 = 2;
/// Since this version, login entries start Hat hidden.
pub const HIDDEN_AUTOSTART_VERSION: u32 = 2;

// The `serde` defaults on these structs describe config files written before a field existed,
// so they keep the old behaviour. The `Default` impls hold the recommended settings.

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct PngConfig {
    pub quality: u8,
    #[serde(default)]
    pub palette: bool,
    #[serde(default)]
    pub convert_to: Option<String>,
    #[serde(default)]
    pub interlace: bool,
    #[serde(default)]
    pub bitdepth: u8,
    #[serde(default)]
    pub filter: Option<String>,
    #[serde(default = "default_png_colors")]
    pub colors: u16,
    /// Deflate level (1-9). Lossless, so it only trades time for size.
    #[serde(default = "default_level_9")]
    pub compression: u8,
    /// Save losslessly if a palette can't reach this quality (0 = always use the palette).
    #[serde(default)]
    pub min_quality: u8,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct JpegConfig {
    pub quality: u8,
    #[serde(default)]
    pub convert_to: Option<String>,
    #[serde(default = "default_true")]
    pub optimize_coding: bool,
    #[serde(default)]
    pub interlace: bool,
    #[serde(default)]
    pub subsample_mode: Option<String>,
    #[serde(default)]
    pub trellis_quant: bool,
    #[serde(default)]
    pub overshoot_deringing: bool,
    /// Only has an effect together with `interlace`.
    #[serde(default)]
    pub optimize_scans: bool,
    /// mozjpeg quantization table (0-8)
    #[serde(default)]
    pub quant_table: u8,
    #[serde(default)]
    pub quantize: bool,
    #[serde(default = "default_quantize_colors")]
    pub colors: u16,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct WebpConfig {
    pub quality: u8,
    #[serde(default)]
    pub convert_to: Option<String>,
    #[serde(default = "default_effort_4")]
    pub effort: u8,
    #[serde(default)]
    pub lossless: bool,
    #[serde(default)]
    pub near_lossless: bool,
    #[serde(default)]
    pub smart_subsample: bool,
    #[serde(default)]
    pub smart_deblock: bool,
    #[serde(default)]
    pub preset: Option<String>,
    #[serde(default = "default_alpha_q")]
    pub alpha_q: u8,
    #[serde(default)]
    pub quantize: bool,
    #[serde(default = "default_quantize_colors")]
    pub colors: u16,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct AvifConfig {
    pub quality: u8,
    #[serde(default)]
    pub convert_to: Option<String>,
    #[serde(default = "default_effort_4")]
    pub effort: u8,
    #[serde(default)]
    pub lossless: bool,
    #[serde(default)]
    pub bitdepth: u8,
    #[serde(default)]
    pub subsample_mode: Option<String>,
    #[serde(default)]
    pub quantize: bool,
    #[serde(default = "default_quantize_colors")]
    pub colors: u16,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct HeifConfig {
    pub quality: u8,
    #[serde(default)]
    pub convert_to: Option<String>,
    #[serde(default = "default_effort_4")]
    pub effort: u8,
    #[serde(default)]
    pub lossless: bool,
    #[serde(default)]
    pub bitdepth: u8,
    #[serde(default)]
    pub quantize: bool,
    #[serde(default = "default_quantize_colors")]
    pub colors: u16,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct TiffConfig {
    pub quality: u8,
    #[serde(default)]
    pub convert_to: Option<String>,
    #[serde(default)]
    pub compression: Option<String>,
    #[serde(default)]
    pub predictor: Option<String>,
    /// Deflate level (1-9)
    #[serde(default = "default_level_6")]
    pub level: u8,
    #[serde(default)]
    pub tile: bool,
    #[serde(default)]
    pub pyramid: bool,
    #[serde(default)]
    pub bitdepth: u8,
    #[serde(default)]
    pub quantize: bool,
    #[serde(default = "default_quantize_colors")]
    pub colors: u16,
}

fn default_png_colors() -> u16 {
    256
}

fn default_quantize_colors() -> u16 {
    256
}

fn default_true() -> bool {
    true
}

fn default_effort_4() -> u8 {
    4
}

fn default_level_6() -> u8 {
    6
}

fn default_level_9() -> u8 {
    9
}

fn default_alpha_q() -> u8 {
    100
}

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct FormatOptions {
    pub png: PngConfig,
    pub jpeg: JpegConfig,
    #[serde(default)]
    pub webp: WebpConfig,
    #[serde(default)]
    pub avif: AvifConfig,
    #[serde(default)]
    pub heif: HeifConfig,
    #[serde(default)]
    pub tiff: TiffConfig,
}

impl FormatOptions {
    /// The configured quality for a format.
    pub fn quality(&self, format: ImageFormat) -> u8 {
        match format {
            ImageFormat::Png => self.png.quality,
            ImageFormat::Jpeg => self.jpeg.quality,
            ImageFormat::WebP => self.webp.quality,
            ImageFormat::Avif => self.avif.quality,
            ImageFormat::Heif => self.heif.quality,
            ImageFormat::Tiff => self.tiff.quality,
        }
    }

    /// The format that images of this format should be converted to, if any.
    pub fn convert_to(&self, format: ImageFormat) -> Option<ImageFormat> {
        match format {
            ImageFormat::Png => &self.png.convert_to,
            ImageFormat::Jpeg => &self.jpeg.convert_to,
            ImageFormat::WebP => &self.webp.convert_to,
            ImageFormat::Avif => &self.avif.convert_to,
            ImageFormat::Heif => &self.heif.convert_to,
            ImageFormat::Tiff => &self.tiff.convert_to,
        }
        .as_deref()
        .and_then(ImageFormat::from_extension)
    }
}

// Recommended settings. Measured with SSIMULACRA2 on photos and screenshots so that every lossy
// format lands at about the same visual quality as a JPEG at quality 80.

impl Default for PngConfig {
    fn default() -> Self {
        Self {
            quality: crate::DEFAULT_QUALITY,
            // About a third of the lossless size; `min_quality` guards images that need more colours
            palette: true,
            convert_to: None,
            interlace: false,
            bitdepth: 0,
            filter: None,
            colors: 256,
            compression: 9,
            min_quality: 65,
        }
    }
}

impl Default for JpegConfig {
    fn default() -> Self {
        Self {
            quality: crate::DEFAULT_QUALITY,
            convert_to: None,
            // The options libvips recommends for maximum compression with mozjpeg
            optimize_coding: true,
            interlace: true,
            subsample_mode: None,
            trellis_quant: true,
            overshoot_deringing: true,
            optimize_scans: true,
            quant_table: 3,
            quantize: false,
            colors: 256,
        }
    }
}

impl Default for WebpConfig {
    fn default() -> Self {
        Self {
            quality: crate::DEFAULT_QUALITY,
            convert_to: None,
            // 6 takes about twice as long for another 1-2%
            effort: 5,
            lossless: false,
            near_lossless: false,
            smart_subsample: false,
            smart_deblock: false,
            preset: None,
            alpha_q: 100,
            quantize: false,
            colors: 256,
        }
    }
}

impl Default for AvifConfig {
    fn default() -> Self {
        Self {
            // AV1's quality scale runs higher than JPEG's: 65 looks like a JPEG at 80
            quality: 65,
            convert_to: None,
            effort: 4,
            lossless: false,
            bitdepth: 0,
            subsample_mode: None,
            quantize: false,
            colors: 256,
        }
    }
}

impl Default for HeifConfig {
    fn default() -> Self {
        Self {
            quality: 65,
            convert_to: None,
            effort: 4,
            lossless: false,
            bitdepth: 0,
            quantize: false,
            colors: 256,
        }
    }
}

impl Default for TiffConfig {
    fn default() -> Self {
        Self {
            quality: crate::DEFAULT_QUALITY,
            convert_to: None,
            compression: None,
            predictor: None,
            level: 9,
            tile: false,
            pyramid: false,
            bitdepth: 0,
            quantize: false,
            colors: 256,
        }
    }
}

/// Switch a format to the recommended settings if its options were never changed from the
/// ones the app shipped with before `CONFIG_VERSION` 1.
fn upgrade_untouched<T: DeserializeOwned + Default + PartialEq>(
    config: &mut T,
    convert_to: fn(&mut T) -> &mut Option<String>,
) {
    // Conversion is a separate choice, so it neither counts as a change nor gets reset
    let target = convert_to(config).take();
    let shipped = serde_json::from_value::<T>(serde_json::json!({ "quality": 80 }));
    if shipped.is_ok_and(|shipped| shipped == *config) {
        *config = T::default();
    }
    *convert_to(config) = target;
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct AppConfig {
    // Files from before versioning count as version 0, not as the current one
    #[serde(default)]
    pub version: u32,
    pub watched_folders: Vec<String>,
    pub quality: u8,
    pub show_background_notification: bool,
    pub show_system_notifications: bool,
    /// Destroy the window instead of hiding it when it is closed.
    pub free_memory_on_close: bool,
    pub format_options: FormatOptions,
}

impl Default for AppConfig {
    fn default() -> Self {
        let mut watched_folders = Vec::new();
        if let Some(downloads) = dirs::download_dir() {
            watched_folders.push(downloads.display().to_string());
        }
        Self {
            version: CONFIG_VERSION,
            watched_folders,
            quality: crate::DEFAULT_QUALITY,
            show_background_notification: true,
            show_system_notifications: true,
            free_memory_on_close: false,
            format_options: FormatOptions::default(),
        }
    }
}

impl AppConfig {
    /// Bring a config from an older version up to date. Returns that version if it was older.
    fn migrate(&mut self) -> Option<u32> {
        let previous = self.version;
        if previous >= CONFIG_VERSION {
            return None;
        }
        if previous < 1 {
            let opts = &mut self.format_options;
            upgrade_untouched(&mut opts.png, |c| &mut c.convert_to);
            upgrade_untouched(&mut opts.jpeg, |c| &mut c.convert_to);
            upgrade_untouched(&mut opts.webp, |c| &mut c.convert_to);
            upgrade_untouched(&mut opts.avif, |c| &mut c.convert_to);
            upgrade_untouched(&mut opts.heif, |c| &mut c.convert_to);
            upgrade_untouched(&mut opts.tiff, |c| &mut c.convert_to);
        }
        self.version = CONFIG_VERSION;
        Some(previous)
    }
}

pub struct ConfigManager {
    pub config: AppConfig,
    /// The version the config was upgraded from when it was loaded, if any.
    pub migrated_from: Option<u32>,
    path: PathBuf,
}

impl ConfigManager {
    pub fn load(path: PathBuf) -> Self {
        let mut config: AppConfig = crate::storage::load_json(&path);
        let migrated_from = config.migrate();
        let manager = Self {
            config,
            migrated_from,
            path,
        };
        if migrated_from.is_some() {
            let _ = manager.save();
        }
        manager
    }

    pub fn save(&self) -> Result<(), String> {
        crate::storage::save_json(&self.path, &self.config)
    }

    pub fn add_folder(&mut self, folder: String) {
        // Compare as paths so that "/a" and "/a/" count as the same folder
        let exists = self
            .config
            .watched_folders
            .iter()
            .any(|f| Path::new(f) == Path::new(&folder));
        if !exists {
            self.config.watched_folders.push(folder);
            let _ = self.save();
        }
    }

    pub fn remove_folder(&mut self, folder: &str) {
        self.config.watched_folders.retain(|f| f != folder);
        let _ = self.save();
    }

    pub fn set_quality(&mut self, quality: u8) {
        self.config.quality = quality;
        let _ = self.save();
    }

    pub fn set_show_background_notification(&mut self, show: bool) {
        self.config.show_background_notification = show;
        let _ = self.save();
    }

    pub fn set_show_system_notifications(&mut self, show: bool) {
        self.config.show_system_notifications = show;
        let _ = self.save();
    }

    pub fn set_free_memory_on_close(&mut self, enabled: bool) {
        self.config.free_memory_on_close = enabled;
        let _ = self.save();
    }

    pub fn set_format_options(&mut self, options: FormatOptions) {
        self.config.format_options = options;
        let _ = self.save();
    }

    pub fn reset(&mut self) -> Result<(), String> {
        self.config = AppConfig::default();
        self.save()
    }
}
