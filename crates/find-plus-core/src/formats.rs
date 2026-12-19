//! Single registry for discovery, extraction, viewing, and format tests.

use std::path::Path;

use crate::model::ViewerKind;

/// A supported file family and the pipeline used to process it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FormatFamily {
    Text,
    Pdf,
    Word,
    Presentation,
    Spreadsheet,
    AccessDatabase,
    ProjectPlan,
    Image,
    Subtitle,
    Audio,
    Video,
}

impl FormatFamily {
    pub const fn viewer(self) -> ViewerKind {
        match self {
            Self::Text | Self::Subtitle => ViewerKind::Text,
            Self::Pdf => ViewerKind::Pdf,
            Self::Word | Self::Presentation => ViewerKind::Office,
            Self::Spreadsheet | Self::AccessDatabase | Self::ProjectPlan => ViewerKind::Table,
            Self::Image => ViewerKind::Image,
            Self::Audio => ViewerKind::Audio,
            Self::Video => ViewerKind::Video,
        }
    }

    pub const fn supports_text_search(self) -> bool {
        !matches!(self, Self::Audio | Self::Video)
    }

    pub const fn supports_visual_search(self) -> bool {
        matches!(
            self,
            Self::Pdf | Self::Image | Self::Word | Self::Presentation | Self::Spreadsheet
        )
    }

    pub const fn supports_media_search(self) -> bool {
        matches!(self, Self::Audio | Self::Video)
    }
}

/// One extension or filename rule and its process pipeline.
#[derive(Debug, Clone, Copy)]
pub struct FormatDefinition {
    pub family: FormatFamily,
    pub extensions: &'static [&'static str],
    pub file_names: &'static [&'static str],
    pub file_prefixes: &'static [&'static str],
}

/// Describes how one path should be discovered and viewed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormatInfo {
    pub family: FormatFamily,
    pub viewer: ViewerKind,
    pub requires_ocr: bool,
    pub supports_embedded_assets: bool,
}

/// Classifies every supported extension without reading file contents.
#[derive(Debug, Default, Clone, Copy)]
pub struct FormatRegistry;

impl FormatRegistry {
    pub fn classify(&self, path: &Path) -> Option<FormatInfo> {
        let extension = path
            .extension()
            .and_then(|extension| extension.to_str())
            .map(str::to_ascii_lowercase);
        let file_name = path.file_name().and_then(|name| name.to_str());

        FORMATS
            .iter()
            .find(|definition| {
                extension.as_deref().is_some_and(|extension| {
                    definition
                        .extensions
                        .iter()
                        .any(|candidate| candidate.eq_ignore_ascii_case(extension))
                }) || file_name.is_some_and(|name| {
                    definition
                        .file_names
                        .iter()
                        .any(|candidate| candidate.eq_ignore_ascii_case(name))
                        || definition
                            .file_prefixes
                            .iter()
                            .any(|prefix| name.starts_with(prefix))
                })
            })
            .map(|definition| {
                let viewer = match (definition.family, extension.as_deref()) {
                    (FormatFamily::Word, Some("rtf"))
                    | (FormatFamily::Presentation, Some("ppt")) => ViewerKind::Text,
                    _ => definition.family.viewer(),
                };
                FormatInfo {
                    family: definition.family,
                    viewer,
                    requires_ocr: definition.family == FormatFamily::Image,
                    supports_embedded_assets: definition.family.supports_visual_search(),
                }
            })
    }

    pub fn supports(&self, path: &Path) -> bool {
        self.classify(path).is_some()
    }
}

const TEXT: FormatDefinition = FormatDefinition {
    family: FormatFamily::Text,
    extensions: &[
        "txt",
        "log",
        "md",
        "markdown",
        "mdx",
        "rst",
        "adoc",
        "csv",
        "tsv",
        "json",
        "jsonc",
        "json5",
        "xml",
        "xsl",
        "xslt",
        "yaml",
        "yml",
        "toml",
        "ini",
        "cfg",
        "conf",
        "properties",
        "tex",
        "bib",
        "textile",
        "todo",
        "html",
        "htm",
        "css",
        "scss",
        "sass",
        "less",
        "ejs",
        "hbs",
        "vue",
        "svelte",
        "astro",
        "webmanifest",
        "rs",
        "c",
        "h",
        "cc",
        "cpp",
        "cxx",
        "hpp",
        "hxx",
        "cs",
        "fs",
        "fsx",
        "vb",
        "java",
        "kt",
        "kts",
        "scala",
        "groovy",
        "go",
        "py",
        "pyi",
        "rb",
        "php",
        "swift",
        "m",
        "mm",
        "dart",
        "js",
        "mjs",
        "cjs",
        "jsx",
        "ts",
        "tsx",
        "mts",
        "cts",
        "sh",
        "zsh",
        "ps1",
        "bat",
        "cmd",
        "lua",
        "r",
        "pl",
        "sql",
        "ex",
        "exs",
        "erl",
        "hrl",
        "coffee",
        "asm",
        "as",
        "lisp",
        "gradle",
        "pom",
        "props",
        "pro",
        "sln",
        "vbproj",
        "proto",
        "graphql",
        "gql",
        "diff",
        "patch",
        "ipynb",
        "env",
        "npmrc",
        "nvmrc",
        "yarnrc",
        "browserslistrc",
        "firebaserc",
        "gitignore",
        "gitattributes",
        "gitmodules",
        "editorconfig",
        "eslintrc",
        "eslintignore",
        "prettierrc",
        "babelrc",
        "clang-format",
        "clang-tidy",
        "stylelintrc",
        "dockerignore",
        "htaccess",
    ],
    file_names: &[
        "Makefile",
        "Justfile",
        "Vagrantfile",
        "LICENSE",
        "README",
        ".env",
        ".gitignore",
        ".gitattributes",
        ".gitmodules",
        ".editorconfig",
        ".eslintrc",
        ".eslintignore",
        ".prettierrc",
        ".babelrc",
        ".clang-format",
        ".clang-tidy",
        ".stylelintrc",
        ".dockerignore",
        ".htaccess",
        ".npmrc",
        ".nvmrc",
        ".yarnrc",
        ".browserslistrc",
        ".firebaserc",
    ],
    file_prefixes: &["Dockerfile", "Containerfile", ".env"],
};

const SUBTITLE: FormatDefinition = FormatDefinition {
    family: FormatFamily::Subtitle,
    extensions: &["srt", "vtt", "ass", "ssa"],
    file_names: &[],
    file_prefixes: &[],
};

const PDF: FormatDefinition = FormatDefinition {
    family: FormatFamily::Pdf,
    extensions: &["pdf"],
    file_names: &[],
    file_prefixes: &[],
};

const WORD: FormatDefinition = FormatDefinition {
    family: FormatFamily::Word,
    extensions: &["doc", "docx", "rtf"],
    file_names: &[],
    file_prefixes: &[],
};

const PRESENTATION: FormatDefinition = FormatDefinition {
    family: FormatFamily::Presentation,
    extensions: &["ppt", "pptx"],
    file_names: &[],
    file_prefixes: &[],
};

const SPREADSHEET: FormatDefinition = FormatDefinition {
    family: FormatFamily::Spreadsheet,
    extensions: &["xls", "xlsx", "xlsm", "xlsb"],
    file_names: &[],
    file_prefixes: &[],
};

const ACCESS_DATABASE: FormatDefinition = FormatDefinition {
    family: FormatFamily::AccessDatabase,
    extensions: &["mdb", "accdb"],
    file_names: &[],
    file_prefixes: &[],
};

const PROJECT_PLAN: FormatDefinition = FormatDefinition {
    family: FormatFamily::ProjectPlan,
    extensions: &["mpp", "mpx", "mspdi"],
    file_names: &[],
    file_prefixes: &[],
};

const IMAGE: FormatDefinition = FormatDefinition {
    family: FormatFamily::Image,
    extensions: &[
        "png", "jpg", "jpeg", "tif", "tiff", "bmp", "webp", "gif", "avif", "heic", "ico", "svg",
        "pnm", "pbm", "pgm", "ppm",
    ],
    file_names: &[],
    file_prefixes: &[],
};

const AUDIO: FormatDefinition = FormatDefinition {
    family: FormatFamily::Audio,
    extensions: &[
        "mp3", "wav", "flac", "aac", "m4a", "ogg", "opus", "wma", "aiff", "amr",
    ],
    file_names: &[],
    file_prefixes: &[],
};

const VIDEO: FormatDefinition = FormatDefinition {
    family: FormatFamily::Video,
    extensions: &[
        "mp4", "mkv", "mov", "avi", "webm", "m4v", "wmv", "flv", "mpg", "mpeg", "3gp",
    ],
    file_names: &[],
    file_prefixes: &[],
};

/// The only discovery registry used by search and settings.
pub const FORMATS: &[FormatDefinition] = &[
    TEXT,
    SUBTITLE,
    PDF,
    WORD,
    PRESENTATION,
    SPREADSHEET,
    ACCESS_DATABASE,
    PROJECT_PLAN,
    IMAGE,
    AUDIO,
    VIDEO,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extension_matching_is_case_insensitive() {
        let registry = FormatRegistry;

        let upper = registry.classify(Path::new("NOTES.TXT"));
        let lower = registry.classify(Path::new("notes.txt"));

        assert_eq!(upper, lower);
        assert_eq!(upper.map(|info| info.family), Some(FormatFamily::Text));
    }

    #[test]
    fn requested_source_and_visual_studio_formats_are_registered() {
        let registry = FormatRegistry;

        for path in [
            "example.sln",
            "example.vbproj",
            "example.coffee",
            "example.asm",
            "example.as",
            "example.lisp",
            "example.textile",
            "example.todo",
        ] {
            assert!(
                registry.supports(Path::new(path)),
                "{path} should be searchable"
            );
        }
    }

    #[test]
    fn dockerfile_variants_match_by_prefix() {
        let registry = FormatRegistry;

        assert!(registry.supports(Path::new("Dockerfile.dev")));
        assert!(registry.supports(Path::new("Containerfile.prod")));
    }

    #[test]
    fn gpui_supported_image_extensions_use_the_image_viewer() {
        let registry = FormatRegistry;

        for path in [
            "photo.png",
            "photo.jpg",
            "photo.webp",
            "photo.bmp",
            "photo.gif",
            "photo.tiff",
            "photo.ico",
            "diagram.svg",
            "photo.ppm",
        ] {
            let info = registry
                .classify(Path::new(path))
                .unwrap_or_else(|| panic!("{path} should be supported"));
            assert_eq!(info.family, FormatFamily::Image, "{path}");
            assert_eq!(info.viewer, ViewerKind::Image, "{path}");
        }
    }

    #[test]
    fn office_database_and_project_formats_use_lightweight_viewers() {
        let registry = FormatRegistry;

        for path in ["report.docx", "deck.pptx"] {
            let info = registry
                .classify(Path::new(path))
                .unwrap_or_else(|| panic!("{path} should be supported"));
            assert_eq!(info.viewer, ViewerKind::Office, "{path}");
        }
        for path in ["workbook.xlsx", "database.accdb", "plan.mpp"] {
            let info = registry
                .classify(Path::new(path))
                .unwrap_or_else(|| panic!("{path} should be supported"));
            assert_eq!(info.viewer, ViewerKind::Table, "{path}");
        }
    }

    #[test]
    fn legacy_formats_without_layout_renderers_use_the_selectable_text_viewer() {
        let registry = FormatRegistry;

        for (path, family) in [
            ("note.rtf", FormatFamily::Word),
            ("legacy.ppt", FormatFamily::Presentation),
        ] {
            let info = registry
                .classify(Path::new(path))
                .unwrap_or_else(|| panic!("{path} should be supported"));
            assert_eq!(info.family, family, "{path}");
            assert_eq!(info.viewer, ViewerKind::Text, "{path}");
        }
    }
}
