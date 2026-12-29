mod document;
mod image;
mod media;
mod ocr;
pub(crate) mod office;
mod spreadsheet;
mod text;

use std::fmt;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use thiserror::Error;

use crate::config::SpeechLanguage;
use crate::formats::{FormatInfo, FormatRegistry};
use crate::model::{
    ExtractedDocument, FileMatch, HitKind, MatchLocation, PageSource, Rect, ViewerKind,
};
use crate::query::CompiledQuery;

pub use document::DocumentScanner;
pub use image::ImageScanner;
pub use media::{MediaScanner, SubtitleCue, parse_subtitle};
pub use text::TextScanner;

#[derive(Debug, Error)]
pub enum ScanError {
    #[error("could not read {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("could not decode {path} as UTF-8")]
    Encoding { path: String },
    #[error("file exceeds the configured size limit: {path}")]
    TooLarge { path: String },
    #[error("unsupported format: {path}")]
    Unsupported { path: String },
    #[error("could not parse {path}: {message}")]
    Archive { path: String, message: String },
    #[error("could not extract {path}: {message}")]
    Extraction { path: String, message: String },
    #[error("{engine} is unavailable: {message}")]
    Engine {
        engine: &'static str,
        message: String,
    },
}

impl ScanError {
    pub(crate) fn io(path: &Path, source: std::io::Error) -> Self {
        Self::Io {
            path: path.display().to_string(),
            source,
        }
    }

    pub(crate) fn encoding(path: &Path) -> Self {
        Self::Encoding {
            path: path.display().to_string(),
        }
    }

    pub(crate) fn too_large(path: &Path) -> Self {
        Self::TooLarge {
            path: path.display().to_string(),
        }
    }

    pub(crate) fn unsupported(path: &Path) -> Self {
        Self::Unsupported {
            path: path.display().to_string(),
        }
    }

    pub(crate) fn archive(path: &Path, message: impl Into<String>) -> Self {
        Self::Archive {
            path: path.display().to_string(),
            message: message.into(),
        }
    }

    pub(crate) fn extraction(path: &Path, message: impl Into<String>) -> Self {
        Self::Extraction {
            path: path.display().to_string(),
            message: message.into(),
        }
    }

    pub(crate) fn engine(engine: &'static str, message: impl Into<String>) -> Self {
        Self::Engine {
            engine,
            message: message.into(),
        }
    }
}

pub trait Scanner: Send + Sync {
    fn name(&self) -> &'static str;
    fn supports(&self, info: FormatInfo) -> bool;
    fn extract(
        &self,
        path: &Path,
        relative_path: &Path,
        max_file_bytes: u64,
        cancelled: &Arc<AtomicBool>,
    ) -> Result<Option<ExtractedDocument>, ScanError>;

    /// Extracts only the metadata needed to open a document preview.
    ///
    /// Indexing and search continue to use [`Scanner::extract`]. Viewers can
    /// override this method when expensive search-oriented work, such as OCR,
    /// is not required to show the first page.
    fn extract_preview(
        &self,
        path: &Path,
        relative_path: &Path,
        max_file_bytes: u64,
        cancelled: &Arc<AtomicBool>,
    ) -> Result<Option<ExtractedDocument>, ScanError> {
        self.extract(path, relative_path, max_file_bytes, cancelled)
    }

    fn scan(
        &self,
        path: &Path,
        relative_path: &Path,
        query: &CompiledQuery,
        max_file_bytes: u64,
        cancelled: &Arc<AtomicBool>,
    ) -> Result<Option<FileMatch>, ScanError> {
        let Some(document) = self.extract(path, relative_path, max_file_bytes, cancelled)? else {
            return Ok(None);
        };
        if cancelled.load(std::sync::atomic::Ordering::Relaxed) {
            return Ok(None);
        }
        Ok(match_document(&document, query))
    }
}

pub(crate) fn match_document(
    document: &ExtractedDocument,
    query: &CompiledQuery,
) -> Option<FileMatch> {
    if query.requires_all_terms() {
        let texts = document
            .pages
            .iter()
            .map(|page| page.text.as_str())
            .chain(
                document
                    .media_segments
                    .iter()
                    .map(|segment| segment.text.as_str()),
            )
            .collect::<Vec<_>>();
        if !query.contains_all_terms(&texts) {
            return None;
        }
    }

    let mut matches = Vec::new();
    for page in &document.pages {
        let mut page_matches = query.matches_in_text(&page.text, 1);
        for matched in &mut page_matches {
            matched.kind = match page.source {
                PageSource::Ocr | PageSource::Mixed => HitKind::Ocr,
                PageSource::TextLayer | PageSource::Converted => HitKind::Text,
            };
            if !matches!(document.viewer, ViewerKind::Text) {
                matched.location = page_location(document.viewer, page);
            }
        }
        matches.extend(page_matches);
    }
    for segment in &document.media_segments {
        let mut segment_matches = query.matches_in_text(&segment.text, 1);
        for matched in &mut segment_matches {
            matched.kind = segment.kind;
            matched.location = MatchLocation::MediaRange {
                start_ms: segment.start_ms,
                end_ms: segment.end_ms,
            };
        }
        matches.extend(segment_matches);
    }

    (!matches.is_empty()).then(|| {
        FileMatch::new(
            document.path.clone(),
            document.relative_path.clone(),
            document.viewer,
            matches,
        )
    })
}

fn page_location(viewer: ViewerKind, page: &crate::model::DocumentPage) -> MatchLocation {
    match viewer {
        ViewerKind::Pdf => MatchLocation::PdfPage {
            page: page.page_number,
            rect: Rect::new(0.0, 0.0, page.width, page.height),
        },
        ViewerKind::Office | ViewerKind::Table => MatchLocation::OfficePage {
            page: page.page_number,
            rect: Rect::new(0.0, 0.0, page.width, page.height),
        },
        ViewerKind::Image => MatchLocation::ImageRegion {
            rect: Rect::new(0.0, 0.0, page.width, page.height),
        },
        ViewerKind::Text | ViewerKind::Audio | ViewerKind::Video | ViewerKind::Unsupported => {
            MatchLocation::TextLine { line: 1, column: 1 }
        }
    }
}

#[derive(Clone)]
pub struct ScannerRegistry {
    scanners: Vec<Arc<dyn Scanner>>,
    extraction_signature: String,
}

impl fmt::Debug for ScannerRegistry {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_list()
            .entries(self.scanners.iter().map(|scanner| scanner.name()))
            .finish()
    }
}

impl Default for ScannerRegistry {
    fn default() -> Self {
        Self::with_default_scanners_and_ocr(None, None)
    }
}

impl ScannerRegistry {
    pub fn with_text_scanner() -> Self {
        Self {
            scanners: vec![Arc::new(TextScanner)],
            extraction_signature: "text-v1".to_owned(),
        }
    }

    pub fn with_default_scanners() -> Self {
        Self::with_default_scanners_and_ocr(None, None)
    }

    pub fn with_default_scanners_and_ocr(
        tesseract_path: Option<String>,
        tesseract_languages: Option<String>,
    ) -> Self {
        Self::with_ocr_options(tesseract_path, tesseract_languages, true)
    }

    pub fn with_ocr_options(
        tesseract_path: Option<String>,
        tesseract_languages: Option<String>,
        ocr_enabled: bool,
    ) -> Self {
        Self::with_options(tesseract_path, tesseract_languages, ocr_enabled, false)
    }

    pub fn with_options(
        tesseract_path: Option<String>,
        tesseract_languages: Option<String>,
        ocr_enabled: bool,
        transcription_enabled: bool,
    ) -> Self {
        Self::with_recognition_options(
            tesseract_path,
            tesseract_languages,
            ocr_enabled,
            transcription_enabled,
            SpeechLanguage::Auto,
        )
    }

    /// Builds scanners with OCR and spoken-language settings.
    pub fn with_recognition_options(
        tesseract_path: Option<String>,
        tesseract_languages: Option<String>,
        ocr_enabled: bool,
        transcription_enabled: bool,
        speech_language: SpeechLanguage,
    ) -> Self {
        let effective_languages = tesseract_languages.clone().unwrap_or_else(ocr::languages);
        let extraction_signature = format!(
            "ocr-v1:{ocr_enabled}:{effective_languages}|speech-v1:{transcription_enabled}:{speech_language}"
        );
        Self {
            scanners: vec![
                Arc::new(TextScanner),
                Arc::new(
                    DocumentScanner::new(ocr_enabled)
                        .with_ocr_options(tesseract_path.clone(), tesseract_languages.clone()),
                ),
                Arc::new(
                    ImageScanner::new(tesseract_path.clone(), tesseract_languages.clone())
                        .with_enabled(ocr_enabled),
                ),
                Arc::new(
                    MediaScanner::new(tesseract_path.clone(), tesseract_languages.clone())
                        .with_frame_ocr(ocr_enabled)
                        .with_transcription(transcription_enabled)
                        .with_speech_language(speech_language),
                ),
            ],
            extraction_signature,
        }
    }

    /// Identifies extraction semantics that affect persisted index content.
    pub fn extraction_signature(&self) -> &str {
        &self.extraction_signature
    }

    pub fn scanner_for(&self, path: &Path) -> Option<&dyn Scanner> {
        let info = FormatRegistry.classify(path)?;
        self.scanners
            .iter()
            .find_map(|scanner| scanner.supports(info).then_some(scanner.as_ref()))
    }

    /// Extracts a normalized document for indexing or preview.
    pub fn extract(
        &self,
        path: &Path,
        relative_path: &Path,
        max_file_bytes: u64,
        cancelled: &Arc<AtomicBool>,
    ) -> Result<Option<ExtractedDocument>, ScanError> {
        let Some(scanner) = self.scanner_for(path) else {
            return Ok(None);
        };
        scanner.extract(path, relative_path, max_file_bytes, cancelled)
    }

    /// Extracts the lightweight metadata needed to render a document preview.
    pub fn extract_preview(
        &self,
        path: &Path,
        relative_path: &Path,
        max_file_bytes: u64,
        cancelled: &Arc<AtomicBool>,
    ) -> Result<Option<ExtractedDocument>, ScanError> {
        let Some(scanner) = self.scanner_for(path) else {
            return Ok(None);
        };
        scanner.extract_preview(path, relative_path, max_file_bytes, cancelled)
    }
}
