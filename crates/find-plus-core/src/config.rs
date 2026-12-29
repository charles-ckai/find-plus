//! Version-tolerant application configuration.

use std::collections::BTreeSet;
use std::fmt;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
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

/// Language used for OCR of images, scanned pages, and video frames.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum OcrLanguage {
    /// Try every bundled OCR language.
    #[default]
    Auto,
    /// Simplified Chinese OCR data.
    SimplifiedChinese,
    /// Traditional Chinese OCR data.
    TraditionalChinese,
    /// English.
    English,
    /// Spanish OCR data.
    Spanish,
    /// Japanese OCR data.
    Japanese,
}

impl OcrLanguage {
    /// Languages in settings order.
    pub const ALL: [Self; 6] = [
        Self::Auto,
        Self::SimplifiedChinese,
        Self::TraditionalChinese,
        Self::English,
        Self::Spanish,
        Self::Japanese,
    ];

    /// Stable locale code persisted by the application.
    pub const fn code(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::SimplifiedChinese => "zh-CN",
            Self::TraditionalChinese => "zh-TW",
            Self::English => "en",
            Self::Spanish => "es",
            Self::Japanese => "ja",
        }
    }

    /// Tesseract language data used for this language preference.
    pub const fn tessdata_codes(self) -> &'static str {
        match self {
            Self::Auto => "chi_sim+chi_tra+eng+spa+jpn",
            Self::SimplifiedChinese => "chi_sim",
            Self::TraditionalChinese => "chi_tra",
            Self::English => "eng",
            Self::Spanish => "spa",
            Self::Japanese => "jpn",
        }
    }

    /// Resolves supported or legacy Tesseract language identifiers.
    pub fn from_tessdata_codes(value: &str) -> Option<Self> {
        let normalized = value.trim().to_ascii_lowercase();
        if normalized == Self::Auto.code() || normalized == Self::Auto.tessdata_codes() {
            return Some(Self::Auto);
        }

        let codes = normalized
            .split('+')
            .map(str::trim)
            .filter(|code| !code.is_empty())
            .collect::<BTreeSet<_>>();
        if codes.len() == 5 && codes.iter().all(|code| is_supported_ocr_code(code)) {
            return Some(Self::Auto);
        }
        if codes == BTreeSet::from(["eng"]) {
            return Some(Self::English);
        }

        let primary = [
            Self::SimplifiedChinese,
            Self::TraditionalChinese,
            Self::Spanish,
            Self::Japanese,
        ]
        .into_iter()
        .filter(|language| {
            language
                .tessdata_codes()
                .split('+')
                .any(|code| code != "eng" && codes.contains(code))
        })
        .collect::<Vec<_>>();
        if primary.len() != 1 || codes.iter().any(|code| !is_supported_ocr_code(code)) {
            return None;
        }

        let language = primary[0];
        let primary_count = codes.iter().filter(|&&code| code != "eng").count();
        (primary_count == 1).then_some(language)
    }

    /// Resolves any non-empty subset of supported Tesseract language data.
    pub fn from_tessdata_codes_set(value: &str) -> Vec<Self> {
        let normalized = value.trim().to_ascii_lowercase();
        if normalized == Self::Auto.code() || normalized == Self::Auto.tessdata_codes() {
            return Self::ALL.into_iter().skip(1).collect();
        }
        let codes = normalized
            .split('+')
            .map(str::trim)
            .collect::<BTreeSet<_>>();
        Self::ALL
            .into_iter()
            .skip(1)
            .filter(|language| codes.contains(language.tessdata_codes()))
            .collect()
    }

    /// Serializes selected OCR languages in stable settings order.
    pub fn tessdata_codes_for(languages: &[Self]) -> String {
        let selected = languages.iter().copied().collect::<BTreeSet<_>>();
        let codes = Self::ALL
            .into_iter()
            .skip(1)
            .filter(|language| selected.contains(language))
            .map(Self::tessdata_codes)
            .collect::<Vec<_>>()
            .join("+");
        if codes.is_empty() {
            Self::Auto.tessdata_codes().to_owned()
        } else {
            codes
        }
    }
}

impl fmt::Display for OcrLanguage {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.code())
    }
}

impl FromStr for OcrLanguage {
    type Err = UnsupportedRecognitionLanguage;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().replace('_', "-").to_ascii_lowercase().as_str() {
            "auto" => Ok(Self::Auto),
            "zh-cn" | "zh-hans" | "zh-sg" | "chi-sim" => Ok(Self::SimplifiedChinese),
            "zh-tw" | "zh-hk" | "zh-mo" | "zh-hant" | "chi-tra" => Ok(Self::TraditionalChinese),
            "en" | "en-us" | "en-gb" | "eng" => Ok(Self::English),
            "es" | "es-es" | "es-mx" | "spa" => Ok(Self::Spanish),
            "ja" | "ja-jp" | "jpn" => Ok(Self::Japanese),
            _ => Self::from_tessdata_codes(value)
                .ok_or_else(|| UnsupportedRecognitionLanguage(value.to_owned())),
        }
    }
}

impl Serialize for OcrLanguage {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(self.code())
    }
}

impl<'de> Deserialize<'de> for OcrLanguage {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        Ok(String::deserialize(deserializer)?
            .parse()
            .unwrap_or_default())
    }
}

/// Spoken language passed to the local speech recognizer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SpeechLanguage {
    /// Detect the spoken language from the audio.
    #[default]
    Auto,
    /// Chinese speech. Whisper uses the shared `zh` model.
    Chinese,
    /// English speech.
    English,
    /// Spanish speech.
    Spanish,
    /// Japanese speech.
    Japanese,
}

impl SpeechLanguage {
    /// Languages in settings order.
    pub const ALL: [Self; 5] = [
        Self::Auto,
        Self::Chinese,
        Self::English,
        Self::Spanish,
        Self::Japanese,
    ];

    /// Stable language code persisted by the application.
    pub const fn code(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Chinese => "zh",
            Self::English => "en",
            Self::Spanish => "es",
            Self::Japanese => "ja",
        }
    }

    /// Language argument accepted by `whisper-cli`.
    pub const fn whisper_code(self) -> &'static str {
        self.code()
    }
}

impl fmt::Display for SpeechLanguage {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.code())
    }
}

impl FromStr for SpeechLanguage {
    type Err = UnsupportedRecognitionLanguage;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().replace('_', "-").to_ascii_lowercase().as_str() {
            "auto" => Ok(Self::Auto),
            "zh" | "zh-cn" | "zh-tw" | "zh-hans" | "zh-hant" | "cmn" => Ok(Self::Chinese),
            "en" | "en-us" | "en-gb" => Ok(Self::English),
            "es" | "es-es" | "es-mx" => Ok(Self::Spanish),
            "ja" | "ja-jp" => Ok(Self::Japanese),
            _ => Err(UnsupportedRecognitionLanguage(value.to_owned())),
        }
    }
}

impl Serialize for SpeechLanguage {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(self.code())
    }
}

impl<'de> Deserialize<'de> for SpeechLanguage {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        Ok(String::deserialize(deserializer)?
            .parse()
            .unwrap_or_default())
    }
}

/// Error returned when a persisted recognition language is not supported.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("unsupported recognition language: {0}")]
pub struct UnsupportedRecognitionLanguage(String);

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
            languages: OcrLanguage::Auto.tessdata_codes().to_owned(),
            max_dpi: 300,
        }
    }
}

impl OcrConfig {
    /// Resolves the configured Tesseract identifiers to a known language choice.
    pub fn language(&self) -> Option<OcrLanguage> {
        OcrLanguage::from_tessdata_codes(&self.languages)
    }

    /// Resolves every selected OCR language.
    pub fn selected_languages(&self) -> Vec<OcrLanguage> {
        OcrLanguage::from_tessdata_codes_set(&self.languages)
    }

    /// Applies one supported OCR language.
    pub fn set_language(&mut self, language: OcrLanguage) {
        self.languages = language.tessdata_codes().to_owned();
    }

    /// Applies a multi-select OCR language set.
    pub fn set_selected_languages(&mut self, languages: &[OcrLanguage]) {
        self.languages = OcrLanguage::tessdata_codes_for(languages);
    }
}

/// Media analysis controls.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MediaConfig {
    pub transcription: bool,
    pub transcription_language: SpeechLanguage,
    pub audio_semantic: bool,
    pub video_vision: bool,
    pub frame_ocr: bool,
}

impl Default for MediaConfig {
    fn default() -> Self {
        Self {
            transcription: true,
            transcription_language: SpeechLanguage::Auto,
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
    pub tokenized: bool,
    pub regex: bool,
    pub group_by_file: bool,
    pub search_workers: usize,
}

impl Default for SearchDefaults {
    fn default() -> Self {
        Self {
            match_case: false,
            whole_word: false,
            tokenized: false,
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
    /// Whether the "Open with find+" folder context menu is registered.
    #[serde(default = "default_true")]
    pub folder_context_menu: bool,
    pub language: String,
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
            folder_context_menu: true,
            language: "zh-CN".to_owned(),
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

fn is_supported_ocr_code(code: &str) -> bool {
    matches!(code, "chi_sim" | "chi_tra" | "eng" | "spa" | "jpn")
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
        assert!(!config.search.tokenized);
        assert!(!config.search.regex);
        assert_eq!(config.ocr.language(), Some(OcrLanguage::Auto));
        assert_eq!(config.media.transcription_language, SpeechLanguage::Auto);
    }

    #[test]
    fn configuration_round_trips_through_atomic_file_replace() {
        let directory = tempdir().expect("temp directory");
        let path = directory.path().join("nested/config.json");
        let mut config = AppConfig {
            theme: ThemePreference::Light,
            language: "es".to_owned(),
            ..AppConfig::default()
        };
        config.search.whole_word = true;
        config.search.tokenized = true;
        config.folder_context_menu = false;
        config.ocr.set_language(OcrLanguage::TraditionalChinese);
        config.media.transcription_language = SpeechLanguage::Spanish;

        config.save(&path).expect("save");
        let loaded = AppConfig::load(&path).expect("load");

        assert_eq!(loaded, config);
        assert_eq!(loaded.language, "es");
        assert!(loaded.search.tokenized);
        assert!(!loaded.folder_context_menu);
        assert_eq!(loaded.ocr.languages, "chi_tra");
        assert_eq!(loaded.media.transcription_language, SpeechLanguage::Spanish);
    }

    #[test]
    fn old_config_without_new_fields_keeps_defaults() {
        let directory = tempdir().expect("temp directory");
        let path = directory.path().join("config.json");
        std::fs::write(&path, r#"{"theme":"dark","language":"en"}"#).expect("write legacy");

        let config = AppConfig::load(&path).expect("load legacy");

        assert_eq!(config.theme, ThemePreference::Dark);
        assert!(config.follow_document_theme);
        assert!(config.folder_context_menu);
        assert!(!config.search.tokenized);
        assert_eq!(config.ocr, OcrConfig::default());
        assert_eq!(config.max_results, 50_000);
    }

    #[test]
    fn supported_ocr_languages_map_to_bundled_tessdata_packs() {
        let expected = [
            (OcrLanguage::SimplifiedChinese, "chi_sim"),
            (OcrLanguage::TraditionalChinese, "chi_tra"),
            (OcrLanguage::English, "eng"),
            (OcrLanguage::Spanish, "spa"),
            (OcrLanguage::Japanese, "jpn"),
        ];

        for (language, codes) in expected {
            assert_eq!(language.tessdata_codes(), codes);
            assert_eq!(OcrLanguage::from_tessdata_codes(codes), Some(language));
        }
        assert_eq!(
            OcrLanguage::from_tessdata_codes("eng+chi_sim"),
            Some(OcrLanguage::SimplifiedChinese)
        );
        assert_eq!(
            OcrLanguage::from_tessdata_codes("chi_tra+eng"),
            Some(OcrLanguage::TraditionalChinese)
        );
    }

    #[test]
    fn speech_languages_map_to_whisper_language_codes() {
        assert_eq!(SpeechLanguage::Auto.whisper_code(), "auto");
        assert_eq!(SpeechLanguage::Chinese.whisper_code(), "zh");
        assert_eq!(SpeechLanguage::English.whisper_code(), "en");
        assert_eq!(SpeechLanguage::Spanish.whisper_code(), "es");
        assert_eq!(SpeechLanguage::Japanese.whisper_code(), "ja");
    }

    #[test]
    fn ocr_language_selection_supports_multiple_checkboxes() {
        let mut config = OcrConfig {
            languages: "jpn+chi_sim+eng+chi_tra".to_owned(),
            ..OcrConfig::default()
        };

        assert_eq!(
            config.selected_languages(),
            [
                OcrLanguage::SimplifiedChinese,
                OcrLanguage::TraditionalChinese,
                OcrLanguage::English,
                OcrLanguage::Japanese,
            ]
        );

        config.set_selected_languages(&[
            OcrLanguage::Spanish,
            OcrLanguage::English,
            OcrLanguage::English,
        ]);
        assert_eq!(config.languages, "eng+spa");
        assert_eq!(
            config.selected_languages(),
            [OcrLanguage::English, OcrLanguage::Spanish]
        );
    }

    #[test]
    fn legacy_chinese_ocr_configuration_still_resolves() {
        let directory = tempdir().expect("temp directory");
        let path = directory.path().join("config.json");
        std::fs::write(
            &path,
            r#"{"ocr":{"enabled":true,"languages":"chi_sim+eng","max_dpi":300}}"#,
        )
        .expect("write legacy OCR config");

        let config = AppConfig::load(&path).expect("load legacy OCR config");

        assert_eq!(config.ocr.language(), Some(OcrLanguage::SimplifiedChinese));
        assert_eq!(config.media.transcription_language, SpeechLanguage::Auto);
    }

    #[test]
    fn unknown_recognition_language_values_fall_back_to_auto() {
        let ocr: OcrLanguage = serde_json::from_str(r#""deu""#).expect("OCR language config");
        let speech: SpeechLanguage =
            serde_json::from_str(r#""fr""#).expect("speech language config");

        assert_eq!(ocr, OcrLanguage::Auto);
        assert_eq!(speech, SpeechLanguage::Auto);
    }
}
