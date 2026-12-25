use std::collections::{BTreeMap, BTreeSet};
use std::ops::{Range, RangeInclusive};
use std::sync::Arc;

use find_plus_core::{ClipboardImage, HighlightSpan, PageObjectBounds, PageObjectPage};
use gpui_kit::base::text::TextViewState;
use gpui_kit::component::tree::TreeState;
use gpui_kit::{Bounds, Entity, Pixels, RenderImage};

use crate::syntax::{SyntaxMode, SyntaxSpan};

use super::table::state::TableSession;
use super::text::TextHighlighter;

#[derive(Clone)]
pub(crate) enum ViewerSession {
    Text(TextSession),
    Paged(PagedSession),
    Table(TableSession),
    Image(ImageSession),
    Media(MediaSession),
    Unsupported,
}

impl ViewerSession {
    pub(crate) fn text(&self) -> Option<&TextSession> {
        match self {
            Self::Text(session) => Some(session),
            _ => None,
        }
    }

    pub(crate) fn text_mut(&mut self) -> Option<&mut TextSession> {
        match self {
            Self::Text(session) => Some(session),
            _ => None,
        }
    }

    pub(crate) fn paged(&self) -> Option<&PagedSession> {
        match self {
            Self::Paged(session) => Some(session),
            _ => None,
        }
    }

    pub(crate) fn paged_mut(&mut self) -> Option<&mut PagedSession> {
        match self {
            Self::Paged(session) => Some(session),
            _ => None,
        }
    }

    pub(crate) fn table(&self) -> Option<&TableSession> {
        match self {
            Self::Table(session) => Some(session),
            _ => None,
        }
    }

    pub(crate) fn table_mut(&mut self) -> Option<&mut TableSession> {
        match self {
            Self::Table(session) => Some(session),
            _ => None,
        }
    }

    pub(crate) fn image(&self) -> Option<&ImageSession> {
        match self {
            Self::Image(session) => Some(session),
            _ => None,
        }
    }

    pub(crate) fn media(&self) -> Option<&MediaSession> {
        match self {
            Self::Media(session) => Some(session),
            _ => None,
        }
    }

    pub(crate) fn media_mut(&mut self) -> Option<&mut MediaSession> {
        match self {
            Self::Media(session) => Some(session),
            _ => None,
        }
    }
}

#[derive(Clone)]
pub(crate) struct TextSession {
    pub(crate) syntax_mode: SyntaxMode,
    pub(crate) syntax_spans: Arc<Vec<Vec<SyntaxSpan>>>,
    pub(crate) text_display: String,
    pub(crate) text_chunked: bool,
    pub(crate) text_search_spans: Arc<Vec<Vec<HighlightSpan>>>,
    pub(crate) text_view: Option<Entity<TextViewState>>,
    pub(crate) text_highlighter: Option<TextHighlighter>,
    pub(crate) text_theme_dark: bool,
}

impl TextSession {
    pub(crate) fn new(dark: bool) -> Self {
        Self {
            syntax_mode: SyntaxMode::Plain,
            syntax_spans: Arc::new(Vec::new()),
            text_display: String::new(),
            text_chunked: false,
            text_search_spans: Arc::new(Vec::new()),
            text_view: None,
            text_highlighter: None,
            text_theme_dark: dark,
        }
    }
}

#[derive(Clone)]
pub(crate) struct PagedSession {
    pub(crate) zoom: f32,
    pub(crate) page_render_generation: u64,
    pub(crate) rendered_pages: BTreeMap<u32, RenderedDocumentPage>,
    pub(crate) page_clipboard_image: Option<ClipboardImage>,
    pub(crate) page_objects: Option<PageObjectPage>,
    pub(crate) selected_page_objects: BTreeSet<usize>,
    pub(crate) page_text_anchor: Option<usize>,
    pub(crate) page_text_selection: Option<Range<usize>>,
    pub(crate) page_text_dragging: bool,
    pub(crate) page_marquee: Option<PageMarquee>,
    pub(crate) page_errors: BTreeMap<u32, String>,
    pub(crate) document_navigation_visible: bool,
    pub(crate) document_navigation_tree: Entity<TreeState>,
    pub(crate) visible_pages: RangeInclusive<u32>,
}

impl PagedSession {
    pub(crate) fn new(
        active_page: u32,
        document_navigation_tree: Entity<TreeState>,
        continuous: bool,
    ) -> Self {
        Self {
            zoom: 1.0,
            page_render_generation: 0,
            rendered_pages: BTreeMap::new(),
            page_clipboard_image: None,
            page_objects: None,
            selected_page_objects: BTreeSet::new(),
            page_text_anchor: None,
            page_text_selection: None,
            page_text_dragging: false,
            page_marquee: None,
            page_errors: BTreeMap::new(),
            document_navigation_visible: continuous,
            document_navigation_tree,
            visible_pages: active_page..=active_page,
        }
    }
}

#[derive(Clone)]
pub(crate) struct RenderedDocumentPage {
    pub(crate) dark: bool,
    pub(crate) dpi: u32,
    pub(crate) image: Arc<RenderImage>,
    pub(crate) clipboard_image: Option<ClipboardImage>,
    pub(crate) objects: Option<PageObjectPage>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct PageMarquee {
    pub(crate) start_x: f32,
    pub(crate) start_y: f32,
    pub(crate) current_x: f32,
    pub(crate) current_y: f32,
    pub(crate) additive: bool,
}

impl PageMarquee {
    pub(crate) fn bounds(self) -> PageObjectBounds {
        let left = self.start_x.min(self.current_x);
        let top = self.start_y.min(self.current_y);
        PageObjectBounds::new(
            left,
            top,
            (self.start_x - self.current_x).abs(),
            (self.start_y - self.current_y).abs(),
        )
    }

    pub(crate) fn is_drag(self) -> bool {
        let bounds = self.bounds();
        bounds.width() > 0.004 || bounds.height() > 0.004
    }
}

#[derive(Clone, Default)]
pub(crate) struct ImageSession {
    pub(crate) image_frame: Option<Arc<RenderImage>>,
}

#[derive(Clone, Default)]
pub(crate) struct MediaSession {
    pub(crate) media_position_ms: u64,
    pub(crate) media_duration_ms: Option<u64>,
    pub(crate) media_playing: bool,
    pub(crate) media_seek: Option<Entity<MediaSeekState>>,
    pub(crate) video_frame: Option<Arc<RenderImage>>,
    pub(crate) media_error: Option<String>,
}

#[derive(Debug, Default)]
pub(crate) struct MediaSeekState {
    pub(crate) bounds: Bounds<Pixels>,
    pub(crate) dragging: bool,
    pub(crate) resume_after_drag: bool,
}
