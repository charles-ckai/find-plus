//! Version-tolerant application configuration.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Theme preference selected in Settings.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemePreference {
    #[default]
    System,
    Light,
    Dark,
}

/// Preferred route used when downloading optional model weights.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelDownloadRegion {
    #[default]
    Auto,
    China,
    UnitedStates,
    Japan,
    Europe,
}

impl ModelDownloadRegion {
    pub const ALL: [Self; 5] = [
        Self::Auto,
        Self::China,
        Self::UnitedStates,
        Self::Japan,
        Self::Europe,
    ];
}

/// OCR controls.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OcrConfig {
    pub enabled: bool,
    pub languages: String,
    pub max_dpi: u32,
}

impl Default for OcrConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            languages: "chi_sim+eng".to_owned(),
            max_dpi: 300,
        }
    }
}

/// Media analysis controls.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MediaConfig {
    pub transcription: bool,
    pub audio_semantic: bool,
    pub video_vision: bool,
    pub frame_ocr: bool,
}

impl Default for MediaConfig {
    fn default() -> Self {
        Self {
            transcription: true,
            audio_semantic: true,
            video_vision: true,
            frame_ocr: true,
        }
    }
}

/// Search defaults and worker limits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchDefaults {
    pub match_case: bool,
    pub whole_word: bool,
    pub regex: bool,
    pub group_by_file: bool,
    pub search_workers: usize,
}

impl Default for SearchDefaults {
    fn default() -> Self {
        Self {
            match_case: false,
            whole_word: false,
            regex: false,
            group_by_file: true,
            search_workers: 4,
        }
    }
}

/// Persistent privacy policy.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PrivacyConfig {
    pub persist_sensitive_content: bool,
}

/// All user-editable configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub theme: ThemePreference,
    #[serde(default = "default_true")]
    pub follow_document_theme: bool,
    pub language: String,
    pub model_download_region: ModelDownloadRegion,
    pub max_results: usize,
    pub max_file_bytes: u64,
    pub index_quota_bytes: u64,
    pub search: SearchDefaults,
    pub ocr: OcrConfig,
    pub media: MediaConfig,
    pub privacy: PrivacyConfig,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme: ThemePreference::System,
            follow_document_theme: true,
            language: "zh-CN".to_owned(),
            model_download_region: ModelDownloadRegion::Auto,
            max_results: 50_000,
            max_file_bytes: 16 * 1024 * 1024,
            index_quota_bytes: 5 * 1024 * 1024 * 1024,
            search: SearchDefaults::default(),
            ocr: OcrConfig::default(),
            media: MediaConfig::default(),
            privacy: PrivacyConfig::default(),
        }
    }
}

const fn default_true() -> bool {
    true
}

impl AppConfig {
    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let bytes = std::fs::read(path)?;
        Ok(serde_json::from_slice(&bytes)?)
    }

    pub fn save(&self, path: &Path) -> Result<(), ConfigError> {
        let parent = path
            .parent()
            .ok_or_else(|| ConfigError::InvalidPath(path.to_string_lossy().into_owned()))?;
        std::fs::create_dir_all(parent)?;
        let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
        serde_json::to_writer_pretty(&mut temporary, self)?;
        temporary.as_file().sync_all()?;
        temporary
            .persist(path)
            .map_err(|error| ConfigError::Write(error.to_string()))?;
        Ok(())
    }
}

/// Default application data root for indexes and caches.
pub fn app_data_dir() -> PathBuf {
    if let Some(path) = std::env::var_os("FIND_PLUS_DATA_DIR") {
        return PathBuf::from(path);
    }
    dirs::data_local_dir()
        .or_else(dirs::data_dir)
        .unwrap_or_else(std::env::temp_dir)
        .join("find-plus")
}

/// Writable directory for optional model weights.
pub fn model_data_dir() -> PathBuf {
    if let Some(path) = std::env::var_os("FIND_PLUS_MODEL_DIR") {
        return PathBuf::from(path);
    }
    app_data_dir().join("models")
}

/// Default user config path.
pub fn config_path() -> PathBuf {
    if let Some(path) = std::env::var_os("FIND_PLUS_CONFIG_PATH") {
        return PathBuf::from(path);
    }
    dirs::config_dir()
        .unwrap_or_else(|| app_data_dir().join("config"))
        .join("find-plus")
        .join("config.json")
}

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("configuration I/O failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("configuration JSON is invalid: {0}")]
    Json(#[from] serde_json::Error),
    #[error("configuration path has no parent: {0}")]
    InvalidPath(String),
    #[error("configuration write failed: {0}")]
    Write(String),
}

#[cfg(test)]
mod tests {
    use tempfile::tempdir;

    use super::*;

    #[test]
    fn missing_configuration_uses_safe_defaults() {
        let directory = tempdir().expect("temp directory");

        let config = AppConfig::load(&directory.path().join("config.json")).expect("load defaults");

        assert_eq!(config, AppConfig::default());
        assert!(!config.privacy.persist_sensitive_content);
        assert_eq!(config.ocr.languages, "chi_sim+eng");
    }

    #[test]
    fn configuration_round_trips_through_atomic_file_replace() {
        let directory = tempdir().expect("temp directory");
        let path = directory.path().join("nested/config.json");
        let mut config = AppConfig {
            theme: ThemePreference::Light,
            model_download_region: ModelDownloadRegion::Europe,
            ..AppConfig::default()
        };
        config.search.whole_word = true;

        config.save(&path).expect("save");
        let loaded = AppConfig::load(&path).expect("load");

        assert_eq!(loaded, config);
    }

    #[test]
    fn old_config_without_new_fields_keeps_defaults() {
        let directory = tempdir().expect("temp directory");
        let path = directory.path().join("config.json");
        std::fs::write(&path, r#"{"theme":"dark","language":"en"}"#).expect("write legacy");

        let config = AppConfig::load(&path).expect("load legacy");

        assert_eq!(config.theme, ThemePreference::Dark);
        assert!(config.follow_document_theme);
        assert_eq!(config.ocr, OcrConfig::default());
        assert_eq!(config.max_results, 50_000);
        assert_eq!(config.model_download_region, ModelDownloadRegion::Auto);
    }
}
