mod config;
mod discovery;
mod event;
mod formats;
mod index;
mod model;
mod privacy;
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
mod vector_index;

pub use config::{
    AppConfig, ConfigError, MediaConfig, ModelDownloadRegion, OcrConfig, PrivacyConfig,
    SearchDefaults, ThemePreference, app_data_dir, config_path, model_data_dir,
};
pub use discovery::{DiscoveredFile, DiscoveryError, discover_supported_files};
pub use event::{SearchError, SearchEvent, SearchSession, SearchStats};
pub use formats::{FORMATS, FormatDefinition, FormatFamily, FormatInfo, FormatRegistry};
pub use index::{IndexError, IndexStats, SyncReport, WorkspaceIndex, workspace_index_path};
pub use model::{
    AssetId, DocumentId, DocumentPage, ExtractedDocument, FileMatch, HighlightSpan, HitKind, Match,
    MatchLocation, MatchMode, MediaSegment, PageSource, QueryId, QueryMedia, Rect, SearchConfig,
    SearchKind, SearchQuery, ViewerKind,
};
pub use privacy::SensitiveFilePolicy;
pub use query::CompiledQuery;
pub use render::{RenderError, render_office_page, render_pdf_page};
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
pub use vector_index::{
    PersistentVectorIndex, VectorIndexError, VectorIndexStats, VectorKind, VectorRecord,
    VectorSearchHit,
};
