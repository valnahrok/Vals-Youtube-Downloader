use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Default and minimum window dimensions shared between settings persistence and window creation.
pub const DEFAULT_WINDOW_WIDTH: f32 = 800.0;
pub const DEFAULT_WINDOW_HEIGHT: f32 = 560.0;
pub const MIN_WINDOW_WIDTH: f32 = 750.0;
pub const MIN_WINDOW_HEIGHT: f32 = 520.0;

/// Valid persisted window dimension bounds to protect against corrupt or off-screen configs.
const MIN_PERSISTED_SIZE: f32 = 300.0;
const MAX_PERSISTED_SIZE: f32 = 10_000.0;
const MAX_PERSISTED_COORD: f32 = 10_000.0;

pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    De,
    En,
}

/// Map a Windows `LANGID` to `Language::De` for any German locale (`PRIMARYLANGID == 0x07`,
/// covering de-DE, de-AT, de-CH, de-LI, de-LU) and `Language::En` for all other locales.
pub const fn language_from_win32_langid(lang_id: u16) -> Language {
    const LANG_GERMAN: u16 = 0x07;
    if (lang_id & 0x03FF) == LANG_GERMAN {
        Language::De
    } else {
        Language::En
    }
}

/// Detect the OS UI language on first launch: German Windows -> `De`, all other locales -> `En`.
pub fn detect_system_language() -> Language {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;
        let lang_id = unsafe { GetUserDefaultUILanguage() };
        language_from_win32_langid(lang_id)
    }
    #[cfg(not(target_os = "windows"))]
    {
        for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
            if let Ok(val) = std::env::var(key)
                && !val.is_empty()
            {
                let lower = val.to_ascii_lowercase();
                return if lower.starts_with("de") {
                    Language::De
                } else {
                    Language::En
                };
            }
        }
        Language::En
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AudioFormat {
    #[default]
    Mp3,
    Ogg,
    Mp4,
}

impl AudioFormat {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Mp3 => "mp3",
            Self::Ogg => "ogg",
            Self::Mp4 => "mp4",
        }
    }

    pub const fn upper_str(self) -> &'static str {
        match self {
            Self::Mp3 => "MP3",
            Self::Ogg => "OGG",
            Self::Mp4 => "MP4",
        }
    }

    pub const fn default_bitrate(self) -> &'static str {
        match self {
            Self::Mp4 => "1080p",
            Self::Mp3 | Self::Ogg => "192kbps",
        }
    }

    pub fn is_valid_bitrate(self, bitrate: &str) -> bool {
        match self {
            Self::Mp3 | Self::Ogg => matches!(bitrate, "128kbps" | "192kbps" | "320kbps"),
            Self::Mp4 => matches!(bitrate, "720p" | "1080p"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    #[default]
    DarkBlue,
    Dark,
    Light,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub language: Language,
    pub audio_format: AudioFormat,
    pub bitrate: String,
    pub download_dir: String,
    pub theme: ThemeMode,
    pub max_concurrent_downloads: usize,
    pub embed_cover: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window_width: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window_height: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window_x: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window_y: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_ytdlp_check: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cached_ytdlp_version: Option<String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language: detect_system_language(),
            audio_format: AudioFormat::Mp3,
            bitrate: "192kbps".to_string(),
            download_dir: default_download_dir().to_string_lossy().into_owned(),
            theme: ThemeMode::DarkBlue,
            max_concurrent_downloads: 2,
            embed_cover: true,
            window_width: Some(DEFAULT_WINDOW_WIDTH),
            window_height: Some(DEFAULT_WINDOW_HEIGHT),
            window_x: None,
            window_y: None,
            last_ytdlp_check: None,
            cached_ytdlp_version: None,
        }
    }
}

pub fn default_download_dir() -> PathBuf {
    dirs::download_dir()
        .or_else(|| dirs::home_dir().map(|h| h.join("Downloads")))
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn app_data_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = std::env::var("APPDATA")
            && !appdata.is_empty()
        {
            return PathBuf::from(appdata).join("ValsYoutubeDownloader");
        }
        if let Ok(local) = std::env::var("LOCALAPPDATA")
            && !local.is_empty()
        {
            return PathBuf::from(local).join("ValsYoutubeDownloader");
        }
        dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("ValsYoutubeDownloader")
    }
    #[cfg(not(target_os = "windows"))]
    {
        dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join(".vals_youtube_downloader")
    }
}

pub fn bin_dir() -> PathBuf {
    app_data_dir().join("bin")
}

pub fn settings_file() -> PathBuf {
    app_data_dir().join("settings.json")
}

/// Load persisted settings from disk, migrating legacy Windows configs on first run and
/// sanitizing any out-of-range or invalid fields.
pub fn load_settings() -> AppSettings {
    let dir = app_data_dir();
    let _ = fs::create_dir_all(&dir);
    let file = settings_file();

    #[cfg(target_os = "windows")]
    if !file.exists()
        && let Some(migrated) = migrate_legacy_settings()
    {
        return migrated;
    }

    if !file.exists() {
        let defaults = AppSettings::default();
        let _ = save_settings(&defaults);
        return defaults;
    }

    fs::read_to_string(&file).map_or_else(
        |_| AppSettings::default(),
        |raw| {
            serde_json::from_str::<AppSettings>(&raw).map_or_else(
                |_| AppSettings::default(),
                |mut parsed| {
                    sanitize_settings(&mut parsed);
                    parsed
                },
            )
        },
    )
}

/// One-time migration from legacy `ShardRipper` AppData locations on Windows.
#[cfg(target_os = "windows")]
fn migrate_legacy_settings() -> Option<AppSettings> {
    let candidates = ["APPDATA", "LOCALAPPDATA"]
        .into_iter()
        .filter_map(|var| std::env::var(var).ok().filter(|v| !v.is_empty()))
        .map(|base| Path::new(&base).join("ShardRipper").join("settings.json"));

    for legacy in candidates {
        if legacy.exists()
            && let Ok(raw) = fs::read_to_string(&legacy)
            && let Ok(mut parsed) = serde_json::from_str::<AppSettings>(&raw)
        {
            sanitize_settings(&mut parsed);
            let _ = save_settings(&parsed);
            return Some(parsed);
        }
    }
    None
}

/// Clamp and validate user-editable settings so corrupt or hand-edited JSON cannot break startup.
fn sanitize_settings(s: &mut AppSettings) {
    s.max_concurrent_downloads = s.max_concurrent_downloads.clamp(1, 3);
    if !s.audio_format.is_valid_bitrate(&s.bitrate) {
        s.bitrate = s.audio_format.default_bitrate().to_string();
    }
    if s.download_dir.trim().is_empty() {
        s.download_dir = default_download_dir().to_string_lossy().into_owned();
    }
    if let Some(w) = s.window_width
        && !(MIN_PERSISTED_SIZE..=MAX_PERSISTED_SIZE).contains(&w)
    {
        s.window_width = Some(DEFAULT_WINDOW_WIDTH);
    }
    if let Some(h) = s.window_height
        && !(MIN_PERSISTED_SIZE..=MAX_PERSISTED_SIZE).contains(&h)
    {
        s.window_height = Some(DEFAULT_WINDOW_HEIGHT);
    }
    if let Some(x) = s.window_x
        && !(-MAX_PERSISTED_COORD..=MAX_PERSISTED_COORD).contains(&x)
    {
        s.window_x = None;
    }
    if let Some(y) = s.window_y
        && !(-MAX_PERSISTED_COORD..=MAX_PERSISTED_COORD).contains(&y)
    {
        s.window_y = None;
    }
}

/// Atomically persist settings via a sibling `.tmp` file + rename so crashes never truncate config.
pub fn save_settings(settings: &AppSettings) -> std::io::Result<()> {
    let dir = app_data_dir();
    fs::create_dir_all(&dir)?;
    let file = settings_file();
    let tmp = dir.join("settings.json.tmp");
    let json = serde_json::to_string_pretty(settings)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    fs::write(&tmp, &json)?;
    if fs::rename(&tmp, &file).is_err() {
        fs::write(&file, &json)?;
        let _ = fs::remove_file(&tmp);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_settings_json_deserializes_cleanly() {
        let legacy_json = r#"{
            "language": "en",
            "audio_format": "ogg",
            "bitrate": "320kbps",
            "download_dir": "C:\\Users\\Test\\Downloads",
            "theme": "dark_blue",
            "max_concurrent_downloads": 3,
            "embed_cover": false
        }"#;
        let parsed: AppSettings = serde_json::from_str(legacy_json).expect("valid settings json");
        assert_eq!(parsed.language, Language::En);
        assert_eq!(parsed.audio_format, AudioFormat::Ogg);
        assert_eq!(parsed.bitrate, "320kbps");
        assert_eq!(parsed.theme, ThemeMode::DarkBlue);
        assert_eq!(parsed.max_concurrent_downloads, 3);
        assert!(!parsed.embed_cover);
    }

    #[test]
    fn sanitizes_out_of_range_and_invalid_settings() {
        let mut s = AppSettings {
            audio_format: AudioFormat::Mp4,
            bitrate: "999kbps; rm -rf".to_string(),
            download_dir: "   ".to_string(),
            max_concurrent_downloads: 99,
            window_width: Some(50.0),
            window_height: Some(f32::NAN),
            window_x: Some(99999.0),
            window_y: Some(-99999.0),
            ..AppSettings::default()
        };
        sanitize_settings(&mut s);
        assert_eq!(s.bitrate, "1080p");
        assert_ne!(s.download_dir.trim(), "");
        assert_eq!(s.max_concurrent_downloads, 3);
        assert_eq!(s.window_width, Some(800.0));
        assert_eq!(s.window_height, Some(560.0));
        assert_eq!(s.window_x, None);
        assert_eq!(s.window_y, None);
    }

    #[test]
    fn maps_win32_ui_langids_to_german_or_english() {
        // German locales (DE, AT, CH, LU, LI)
        assert_eq!(language_from_win32_langid(0x0407), Language::De);
        assert_eq!(language_from_win32_langid(0x0C07), Language::De);
        assert_eq!(language_from_win32_langid(0x0807), Language::De);
        // Non-German locales fall back to English (en-US, en-GB, fr-FR, ja-JP, unknown)
        assert_eq!(language_from_win32_langid(0x0409), Language::En);
        assert_eq!(language_from_win32_langid(0x0809), Language::En);
        assert_eq!(language_from_win32_langid(0x040C), Language::En);
        assert_eq!(language_from_win32_langid(0x0411), Language::En);
        assert_eq!(language_from_win32_langid(0x0000), Language::En);
    }
}
