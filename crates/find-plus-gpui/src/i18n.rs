//! Runtime localization and supported language selection.

use std::fmt;
use std::str::FromStr;

use thiserror::Error;

/// Product name shown in platform chrome.
pub const APP_TITLE: &str = "find+";

/// Language available in the interface.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Language {
    /// Simplified Chinese.
    #[default]
    SimplifiedChinese,
    /// Traditional Chinese.
    TraditionalChinese,
    /// English.
    English,
    /// Spanish.
    Spanish,
    /// Japanese.
    Japanese,
}

impl Language {
    /// Languages in selector order.
    pub const ALL: [Self; 5] = [
        Self::SimplifiedChinese,
        Self::TraditionalChinese,
        Self::English,
        Self::Spanish,
        Self::Japanese,
    ];

    /// Stable locale code persisted in application configuration.
    pub const fn code(self) -> &'static str {
        match self {
            Self::SimplifiedChinese => "zh-CN",
            Self::TraditionalChinese => "zh-TW",
            Self::English => "en",
            Self::Spanish => "es",
            Self::Japanese => "ja",
        }
    }

    /// Language name written in that language.
    pub const fn native_name(self) -> &'static str {
        match self {
            Self::SimplifiedChinese => "简体中文",
            Self::TraditionalChinese => "繁體中文",
            Self::English => "English",
            Self::Spanish => "Español",
            Self::Japanese => "日本語",
        }
    }

    /// Resolves a persisted locale code, falling back to Simplified Chinese.
    pub fn from_config(value: &str) -> Self {
        value.parse().unwrap_or_default()
    }
}

impl fmt::Display for Language {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.code())
    }
}

impl FromStr for Language {
    type Err = UnsupportedLanguage;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let normalized = value.trim().replace('_', "-").to_ascii_lowercase();
        match normalized.as_str() {
            "zh-cn" | "zh-hans" | "zh-sg" => Ok(Self::SimplifiedChinese),
            "zh-tw" | "zh-hk" | "zh-mo" | "zh-hant" => Ok(Self::TraditionalChinese),
            "en" | "en-us" | "en-gb" => Ok(Self::English),
            "es" | "es-es" | "es-mx" => Ok(Self::Spanish),
            "ja" | "ja-jp" => Ok(Self::Japanese),
            _ => Err(UnsupportedLanguage(value.to_owned())),
        }
    }
}

/// Error returned when a locale is not supported by the application.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("unsupported language: {0}")]
pub struct UnsupportedLanguage(String);

/// Applies a language to application and GPUI Kit component strings.
pub fn set_language(language: Language) {
    rust_i18n::set_locale(language.code());
}

/// Returns the active language.
pub fn language() -> Language {
    rust_i18n::locale()
        .parse()
        .unwrap_or(Language::SimplifiedChinese)
}

/// Returns the localized native file-browser action label.
pub fn open_with_find(language: Language) -> String {
    rust_i18n::t!("integration.open_with_find", locale = language.code()).into_owned()
}

/// Returns the localized native file-browser action description.
pub fn open_with_find_description(language: Language) -> String {
    rust_i18n::t!(
        "integration.open_with_find_description",
        locale = language.code()
    )
    .into_owned()
}

macro_rules! tr {
    ($($arguments:tt)*) => {
        rust_i18n::t!($($arguments)*).into_owned()
    };
}

pub(crate) use tr;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_codes_accept_territory_aliases() {
        assert_eq!(
            "zh_Hans".parse::<Language>().expect("simplified"),
            Language::SimplifiedChinese
        );
        assert_eq!(
            "zh-HK".parse::<Language>().expect("traditional"),
            Language::TraditionalChinese
        );
        assert_eq!(
            "es-MX".parse::<Language>().expect("Spanish"),
            Language::Spanish
        );
        assert_eq!(
            "ja-JP".parse::<Language>().expect("Japanese"),
            Language::Japanese
        );
    }

    #[test]
    fn all_supported_languages_translate_the_appearance_page() {
        let expected = [
            (Language::SimplifiedChinese, "外观"),
            (Language::TraditionalChinese, "外觀"),
            (Language::English, "Appearance"),
            (Language::Spanish, "Apariencia"),
            (Language::Japanese, "外観"),
        ];

        for (language, label) in expected {
            assert_eq!(
                rust_i18n::t!("settings.appearance", locale = language.code()),
                label
            );
        }
    }

    #[test]
    fn all_supported_languages_define_file_browser_settings_copy() {
        let keys = [
            "settings.file_browser",
            "settings.file_browser_description",
            "settings.folder_context_menu",
            "settings.folder_context_menu_description",
            "settings.folder_context_menu_toggle",
            "settings.folder_context_menu_toggle_description",
            "settings.folder_context_menu_error",
        ];

        for language in Language::ALL {
            for key in keys {
                let translated = rust_i18n::t!(key, locale = language.code()).into_owned();
                assert!(
                    !translated.trim().is_empty(),
                    "empty translation for {key} in {language}"
                );
                assert_ne!(
                    translated, key,
                    "missing translation for {key} in {language}"
                );
            }
        }
    }

    #[test]
    fn all_supported_languages_translate_context_menu_action() {
        let expected = [
            (Language::SimplifiedChinese, "使用 find+ 打开"),
            (Language::TraditionalChinese, "使用 find+ 開啟"),
            (Language::English, "Open with find+"),
            (Language::Spanish, "Abrir con find+"),
            (Language::Japanese, "find+ で開く"),
        ];

        for (language, label) in expected {
            assert_eq!(open_with_find(language), label);
            assert!(!open_with_find_description(language).trim().is_empty());
        }
    }

    #[test]
    fn all_supported_languages_define_scope_picker_copy() {
        let keys = [
            "scope.choose",
            "scope.choose_include_tooltip",
            "scope.choose_exclude_tooltip",
            "scope.include_title",
            "scope.exclude_title",
            "scope.include_description",
            "scope.exclude_description",
            "scope.filter_placeholder",
            "scope.expand_folder",
            "scope.collapse_folder",
            "scope.file_count",
            "scope.file_count_one",
            "scope.empty",
            "scope.selected_count",
            "scope.selected_count_one",
            "scope.clear_selected",
            "scope.apply",
            "scope.remove",
            "scope.view_selected_tooltip",
        ];

        for language in Language::ALL {
            for key in keys {
                let translated = rust_i18n::t!(key, locale = language.code()).into_owned();
                assert!(
                    !translated.trim().is_empty(),
                    "empty translation for {key} in {language}"
                );
                assert_ne!(
                    translated, key,
                    "missing translation for {key} in {language}"
                );
            }
        }
    }

    #[test]
    fn all_supported_languages_define_search_mode_copy() {
        let keys = [
            "search.mode",
            "search.literal",
            "search.literal_short",
            "search.tokenized",
            "search.tokenized_description",
            "search.tokenized_short",
            "search.regex_short",
        ];

        for language in Language::ALL {
            for key in keys {
                let translated = rust_i18n::t!(key, locale = language.code()).into_owned();
                assert!(
                    !translated.trim().is_empty(),
                    "empty translation for {key} in {language}"
                );
                assert_ne!(
                    translated, key,
                    "missing translation for {key} in {language}"
                );
            }
        }
    }

    #[test]
    fn all_supported_languages_define_file_context_menu_copy() {
        let expected = [
            (
                Language::SimplifiedChinese,
                ["复制", "从系统打开", "在资源管理器中浏览"],
            ),
            (
                Language::TraditionalChinese,
                ["複製", "從系統開啟", "在檔案總管中瀏覽"],
            ),
            (
                Language::English,
                ["Copy", "Open with system", "Browse in File Explorer"],
            ),
            (
                Language::Spanish,
                [
                    "Copiar",
                    "Abrir con el sistema",
                    "Mostrar en el Explorador de archivos",
                ],
            ),
            (
                Language::Japanese,
                ["コピー", "システムで開く", "エクスプローラーで表示"],
            ),
        ];
        let keys = [
            "file_context_menu.copy",
            "file_context_menu.open_with_system",
            "file_context_menu.reveal_in_file_manager",
        ];

        for (language, labels) in expected {
            for (key, label) in keys.into_iter().zip(labels) {
                assert_eq!(rust_i18n::t!(key, locale = language.code()), label);
            }
        }
    }
}
