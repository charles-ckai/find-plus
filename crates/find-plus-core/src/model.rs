use std::fmt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::table::TablePage;

static NEXT_QUERY_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct QueryId(pub u64);

impl QueryId {
    pub fn next() -> Self {
        Self(NEXT_QUERY_ID.fetch_add(1, Ordering::Relaxed))
    }
}

impl fmt::Display for QueryId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

/// Stable identity for a document within one workspace index.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DocumentId(String);

impl DocumentId {
    pub fn from_relative_path(relative_path: &std::path::Path) -> Self {
        let normalized = relative_path.to_string_lossy().replace('\\', "/");
        Self(normalized)
    }

    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for DocumentId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

/// Stable identity for an image, page, frame, or audio window.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AssetId(String);

impl AssetId {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for AssetId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MatchMode {
    Literal,
    Tokenized,
    Regex,
}

/// The user's intended retrieval mode.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchKind {
    #[default]
    Text,
    ImageDescription,
    SimilarImage,
    AudioDescription,
    SimilarAudio,
    VideoDescription,
    Hybrid,
}

/// A local example image, audio range, or video range used as a query.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "path", rename_all = "snake_case")]
pub enum QueryMedia {
    Image(PathBuf),
    Audio(PathBuf),
    Video(PathBuf),
}

/// A query accepted by the search engine.
///
/// Use the fluent setters to add optional controls. Keeping these fields private
/// lets the query format evolve without breaking the GPUI crate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchQuery {
    id: QueryId,
    root: PathBuf,
    pattern: String,
    kind: SearchKind,
    mode: MatchMode,
    match_case: bool,
    whole_word: bool,
    include: Option<String>,
    exclude: Option<String>,
    query_media: Option<QueryMedia>,
}

impl SearchQuery {
    pub fn new(root: PathBuf, pattern: impl Into<String>) -> Self {
        Self {
            id: QueryId::next(),
            root,
            pattern: pattern.into(),
            kind: SearchKind::Text,
            mode: MatchMode::Literal,
            match_case: false,
            whole_word: false,
            include: None,
            exclude: None,
            query_media: None,
        }
    }

    pub fn with_kind(mut self, kind: SearchKind) -> Self {
        self.kind = kind;
        self
    }

    pub fn with_mode(mut self, mode: MatchMode) -> Self {
        self.mode = mode;
        self
    }

    pub fn with_match_case(mut self, match_case: bool) -> Self {
        self.match_case = match_case;
        self
    }

    pub fn with_whole_word(mut self, whole_word: bool) -> Self {
        self.whole_word = whole_word;
        self
    }

    pub fn with_include(mut self, include: Option<String>) -> Self {
        self.include = include;
        self
    }

    pub fn with_exclude(mut self, exclude: Option<String>) -> Self {
        self.exclude = exclude;
        self
    }

    pub fn with_query_media(mut self, query_media: Option<QueryMedia>) -> Self {
        self.query_media = query_media;
        self
    }

    pub fn id(&self) -> QueryId {
        self.id
    }

    pub fn root(&self) -> &std::path::Path {
        &self.root
    }

    pub fn pattern(&self) -> &str {
        &self.pattern
    }

    pub fn kind(&self) -> SearchKind {
        self.kind
    }

    pub fn mode(&self) -> MatchMode {
        self.mode
    }

    pub fn match_case(&self) -> bool {
        self.match_case
    }

    pub fn whole_word(&self) -> bool {
        self.whole_word
    }

    pub fn include(&self) -> Option<&str> {
        self.include.as_deref()
    }

    pub fn exclude(&self) -> Option<&str> {
        self.exclude.as_deref()
    }

    pub fn query_media(&self) -> Option<&QueryMedia> {
        self.query_media.as_ref()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchConfig {
    pub max_file_bytes: u64,
    pub max_results: usize,
    pub worker_threads: usize,
}

impl Default for SearchConfig {
    fn default() -> Self {
        Self {
            max_file_bytes: 16 * 1024 * 1024,
            max_results: 50_000,
            worker_threads: 4,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HighlightSpan {
    pub start: usize,
    pub end: usize,
}

/// Rectangle in source-document points or source-image pixels.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }
}

/// The exact place a result should reveal in its viewer.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MatchLocation {
    TextLine { line: u64, column: u32 },
    PdfPage { page: u32, rect: Rect },
    OfficePage { page: u32, rect: Rect },
    ImageRegion { rect: Rect },
    MediaRange { start_ms: u64, end_ms: u64 },
}

/// The content source of a result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HitKind {
    Text,
    Ocr,
    Image,
    Audio,
    Video,
    Subtitle,
    Hybrid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewerKind {
    Text,
    Pdf,
    Office,
    Table,
    Image,
    Audio,
    Video,
    Unsupported,
}

/// A single file, page, image, or timestamped media match.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Match {
    pub line_number: u64,
    pub column_start: u32,
    pub byte_start: u64,
    pub byte_end: u64,
    pub preview: String,
    pub spans: Vec<HighlightSpan>,
    pub location: MatchLocation,
    pub kind: HitKind,
    pub score: f32,
}

impl Match {
    pub fn text_line(
        line_number: u64,
        column_start: u32,
        byte_start: u64,
        byte_end: u64,
        preview: String,
        spans: Vec<HighlightSpan>,
    ) -> Self {
        Self {
            line_number,
            column_start,
            byte_start,
            byte_end,
            preview,
            spans,
            location: MatchLocation::TextLine {
                line: line_number,
                column: column_start,
            },
            kind: HitKind::Text,
            score: 1.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileMatch {
    pub document_id: DocumentId,
    pub path: PathBuf,
    pub relative_path: PathBuf,
    pub viewer: ViewerKind,
    pub matches: Vec<Match>,
}

impl FileMatch {
    pub fn new(
        path: PathBuf,
        relative_path: PathBuf,
        viewer: ViewerKind,
        matches: Vec<Match>,
    ) -> Self {
        let document_id = DocumentId::from_relative_path(&relative_path);
        Self {
            document_id,
            path,
            relative_path,
            viewer,
            matches,
        }
    }
}

/// Text origin for a document page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PageSource {
    TextLayer,
    Ocr,
    Mixed,
    Converted,
}

/// A page-level extraction result used by indexes and document viewers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DocumentPage {
    pub page_number: u32,
    pub width: f32,
    pub height: f32,
    pub text: String,
    pub source: PageSource,
    #[serde(skip)]
    pub table: Option<TablePage>,
}

/// One heading in a document's logical outline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentHeading {
    title: String,
    page: u32,
    level: u8,
    children: Vec<DocumentHeading>,
}

impl DocumentHeading {
    pub fn new(title: impl Into<String>, page: u32, level: u8) -> Self {
        Self {
            title: title.into(),
            page: page.max(1),
            level: level.clamp(1, 9),
            children: Vec::new(),
        }
    }

    pub fn with_children(mut self, children: Vec<DocumentHeading>) -> Self {
        self.children = children;
        self
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn page(&self) -> u32 {
        self.page
    }

    pub fn level(&self) -> u8 {
        self.level
    }

    pub fn children(&self) -> &[DocumentHeading] {
        &self.children
    }

    fn push_child(&mut self, child: DocumentHeading) {
        self.children.push(child);
    }
}

pub(crate) fn nest_document_headings(
    headings: impl IntoIterator<Item = DocumentHeading>,
) -> Vec<DocumentHeading> {
    let mut roots = Vec::new();
    let mut stack = Vec::<DocumentHeading>::new();

    for heading in headings {
        while stack
            .last()
            .is_some_and(|parent| parent.level() >= heading.level())
        {
            let completed = stack.pop().expect("stack is non-empty");
            if let Some(parent) = stack.last_mut() {
                parent.push_child(completed);
            } else {
                roots.push(completed);
            }
        }
        stack.push(heading);
    }

    while let Some(completed) = stack.pop() {
        if let Some(parent) = stack.last_mut() {
            parent.push_child(completed);
        } else {
            roots.push(completed);
        }
    }

    roots
}

/// Time range and text extracted from a media file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MediaSegment {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
    pub kind: HitKind,
    pub score: f32,
}

/// A normalized document produced by a format adapter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExtractedDocument {
    pub document_id: DocumentId,
    pub path: PathBuf,
    pub relative_path: PathBuf,
    pub viewer: ViewerKind,
    pub pages: Vec<DocumentPage>,
    #[serde(default)]
    pub outline: Vec<DocumentHeading>,
    pub media_segments: Vec<MediaSegment>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn document_outline_nests_by_level_and_keeps_pages() {
        let outline = nest_document_headings([
            DocumentHeading::new("Chapter 1", 1, 1),
            DocumentHeading::new("Section 1.1", 2, 2),
            DocumentHeading::new("Subsection 1.1.1", 2, 3),
            DocumentHeading::new("Section 1.2", 3, 2),
            DocumentHeading::new("Chapter 2", 4, 1),
        ]);

        assert_eq!(outline.len(), 2);
        assert_eq!(outline[0].title(), "Chapter 1");
        assert_eq!(outline[0].children().len(), 2);
        assert_eq!(outline[0].children()[0].title(), "Section 1.1");
        assert_eq!(
            outline[0].children()[0].children()[0].title(),
            "Subsection 1.1.1"
        );
        assert_eq!(outline[0].children()[1].page(), 3);
        assert_eq!(outline[1].title(), "Chapter 2");
        assert_eq!(outline[1].page(), 4);
    }
}
