mod clipboard;
mod config;
mod discovery;
mod docx;
mod event;
mod formats;
mod index;
mod model;
mod page_objects;
mod privacy;
mod process;
mod query;
mod render;
mod runtime;
mod runtime_paths;
mod scanner;
mod search;
mod semantic;
mod semantic_search;
mod similar_audio;
mod similar_images;
mod table;
mod vector_index;

pub use clipboard::{
    ClipboardBundle, ClipboardContentKind, ClipboardError, ClipboardGradientStop, ClipboardImage,
    ClipboardPaint, ClipboardPart, ClipboardShape, ClipboardStroke, ClipboardTable,
    ClipboardTableCell, ClipboardTextAlignment, ClipboardTextBody, ClipboardTextParagraph,
    ClipboardTextRun, TableSelection,
};
pub use config::{
    AppConfig, ConfigError, MediaConfig, OcrConfig, OcrLanguage, PrivacyConfig, SearchDefaults,
    SpeechLanguage, ThemePreference, UnsupportedRecognitionLanguage, app_data_dir, config_path,
    model_data_dir,
};
pub use discovery::{
    DiscoveredDirectoryEntry, DiscoveredFile, DiscoveryError, discover_directory_entries,
    discover_supported_files,
};
pub use event::{SearchError, SearchEvent, SearchSession, SearchStats};
pub use formats::{FORMATS, FormatDefinition, FormatFamily, FormatInfo, FormatRegistry};
pub use index::{IndexError, IndexStats, SyncReport, WorkspaceIndex, workspace_index_path};
pub use model::{
    AssetId, DocumentHeading, DocumentId, DocumentPage, ExtractedDocument, FileMatch,
    HighlightSpan, HitKind, Match, MatchLocation, MatchMode, MediaSegment, PageSource, QueryId,
    QueryMedia, Rect, SearchConfig, SearchKind, SearchQuery, ViewerKind,
};
pub use page_objects::{
    PageLink, PageLinkTarget, PageObject, PageObjectBounds, PageObjectContent, PageObjectKind,
    PageObjectPage, PageTextGlyph, PageTextLine,
};
pub use privacy::SensitiveFilePolicy;
pub use query::{CompiledQuery, escape_glob_literal};
pub use render::{
    RenderError, extract_office_page_objects, extract_pdf_page_objects, render_office_page,
    render_pdf_page,
};
pub use runtime::{EngineStatus, RuntimeCapabilities};
pub use runtime_paths::{
    RUNTIME_DIR_ENV, bundled_executable, configured_executable, font_dir, onnxruntime_library,
    pdfium_library, runtime_dir, tessdata_dir,
};
pub use scanner::{
    DocumentScanner, ImageScanner, MediaScanner, ScanError, Scanner, ScannerRegistry, SubtitleCue,
    TextScanner, parse_subtitle,
};
pub use semantic::{SemanticError, SemanticModels};
pub use semantic_search::{SemanticSearchError, search_semantic_visual};
pub use similar_audio::{SimilarAudioError, SimilarAudioHit, search_similar_audio};
pub use similar_images::{SimilarImageError, SimilarImageHit, search_similar_images};
pub use table::{
    RgbaColor, TableBorder, TableBorderStyle, TableBorders, TableCell, TableCellKind,
    TableCellStyle, TableColumn, TableHorizontalAlignment, TablePage, TableRow,
    TableVerticalAlignment,
};
pub use vector_index::{
    PersistentVectorIndex, VectorIndexError, VectorIndexStats, VectorKind, VectorRecord,
    VectorSearchHit,
};
