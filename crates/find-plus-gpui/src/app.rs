use std::borrow::BorrowMut as _;
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use find_plus_core::{
    AppConfig, ClipboardBundle, ClipboardContentKind, ClipboardError, ClipboardImage,
    ClipboardTable, ClipboardTableCell, ClipboardTextBody, ClipboardTextParagraph,
    ClipboardTextRun, CompiledQuery, DiscoveredFile, DocumentId, DocumentPage, ExtractedDocument,
    FileMatch, HighlightSpan, IndexError, IndexStats, Match, MatchLocation, MatchMode, OcrLanguage,
    PageObjectBounds, PageObjectPage, PageSource, PersistentVectorIndex, QueryId, QueryMedia,
    RgbaColor, RuntimeCapabilities, ScannerRegistry, SearchConfig, SearchEvent, SearchKind,
    SearchQuery, SearchSession, SearchStats, SensitiveFilePolicy, SpeechLanguage, SyncReport,
    TableBorder, TableCell, TableCellKind, TableCellStyle, TableColumn, TableHorizontalAlignment,
    TablePage, TableRow, TableSelection, TableVerticalAlignment, ViewerKind, WorkspaceIndex,
    app_data_dir, config_path, discover_supported_files, extract_office_page_objects,
    extract_pdf_page_objects, render_office_page, render_pdf_page, search_semantic_visual,
    search_similar_audio, search_similar_images, workspace_index_path,
};
use gpui_kit::base::text::{CodeBlock, TextView, TextViewState};
use gpui_kit::base::{ElementExt as _, InteractiveElementExt as _, StyledExt as _};
use gpui_kit::{
    Anchor, AppContext as _, Bounds, Context, DragMoveEvent, Entity, FocusHandle, HighlightStyle,
    ImageSource, InteractiveElement, IntoElement, MouseButton, ObjectFit, ParentElement,
    PathPromptOptions, Pixels, Render, RenderImage, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, StyledImage, Subscription, Task, Window, WindowBounds,
    WindowControlArea,
    component::{
        Disableable, Icon, IconName, Selectable, Sizable, VirtualListScrollHandle, WindowExt,
        button::{Button, ButtonVariant, ButtonVariants},
        checkbox::Checkbox,
        h_resizable,
        input::{Input, InputEvent, InputState},
        menu::{ContextMenuExt as _, DropdownMenu, PopupMenuItem},
        notification::Notification,
        popover::Popover,
        radio::{Radio, RadioGroup},
        resizable_panel,
        scroll::{ScrollableElement, Scrollbar, ScrollbarMode},
        spinner::Spinner,
        switch::Switch,
        tooltip::Tooltip,
        v_virtual_list,
    },
    div, img, point,
    prelude::FluentBuilder as _,
    px, relative, rems, size,
};

use crate::actions::{
    BuildIndex, CancelSearch, ClearIndex, CloseActiveTab, CopySelection, FocusSearch, NextResult,
    OpenFolder, OpenSelectedMatch, PauseIndex, PreviousResult, RunSearch, SelectAllViewer,
    ShowExplorer, ShowSearch, ShowSettings, ToggleTheme,
};
use crate::clipboard::write_bundle;
use crate::document_theme;
use crate::i18n::{self, Language, tr};
use crate::media::{self, MediaMetadata, MediaPlayback};
use crate::model_download::{
    ModelCategory, ModelDownloadEvent, ModelDownloadState, download_model,
    installed_state_in_environment, model_root,
};
use crate::scope_picker::{
    ScopePicker, ScopeSelection, combine_search_rules, inline_scope_selection_summary,
    workspace_scope_tree,
};
use crate::syntax::{self, SyntaxKind, SyntaxMode, SyntaxSpan};
use crate::theme;

type FileBatchReceiver = Receiver<Result<Vec<FileMatch>, String>>;
type QueryBatchReceiver = Option<(QueryId, FileBatchReceiver)>;
struct PageRenderOutcome {
    path: PathBuf,
    objects: Option<PageObjectPage>,
}
type PageRenderReceiver = Option<(DocumentId, u32, Receiver<Result<PageRenderOutcome, String>>)>;
type IndexTaskReceiver = Receiver<IndexTaskOutcome>;
type TextHighlighter = Arc<dyn Fn(&CodeBlock) -> Vec<(Range<usize>, HighlightStyle)> + Send + Sync>;

#[cfg(feature = "test-support")]
trait TestObserve {
    type Output;
    fn observe(self) -> Self::Output;
}

#[cfg(feature = "test-support")]
impl<T: gpui_kit::test::TestSupportExt> TestObserve for T {
    type Output = gpui_kit::base::ObservedElement<T>;

    fn observe(self) -> Self::Output {
        self.test_support()
    }
}

#[cfg(not(feature = "test-support"))]
trait TestObserve {
    fn observe(self) -> Self;
}

#[cfg(not(feature = "test-support"))]
impl<T> TestObserve for T {
    fn observe(self) -> Self {
        self
    }
}

#[derive(Debug, Clone)]
struct FileGroup {
    document_id: DocumentId,
    path: PathBuf,
    relative_path: String,
    viewer: ViewerKind,
    matches: Vec<Match>,
    expanded: bool,
}

#[derive(Debug, Clone, Copy)]
enum ResultRow {
    File { group: usize },
    Match { group: usize, index: usize },
}

#[derive(Clone)]
struct DocumentTab {
    document_id: DocumentId,
    path: PathBuf,
    relative_path: String,
    document: ExtractedDocument,
    selected: Option<Match>,
    active_page: u32,
    zoom: f32,
    page_image: Option<(u32, bool, Arc<RenderImage>)>,
    page_clipboard_image: Option<ClipboardImage>,
    page_objects: Option<PageObjectPage>,
    selected_page_objects: BTreeSet<usize>,
    page_marquee: Option<PageMarquee>,
    render_error: Option<String>,
    syntax_mode: SyntaxMode,
    syntax_spans: Arc<Vec<Vec<SyntaxSpan>>>,
    text_search_spans: Arc<Vec<Vec<HighlightSpan>>>,
    text_view: Option<Entity<TextViewState>>,
    text_highlighter: Option<TextHighlighter>,
    text_theme_dark: bool,
    table_selection: Option<TableSelection>,
    table_anchor: Option<TableSelectionAnchor>,
    table_dragging: bool,
    table_column_widths: BTreeMap<(u32, u32), f32>,
    table_row_heights: BTreeMap<(u32, u32), f32>,
    table_resize_origin: Option<TableResizeOrigin>,
    media_position_ms: u64,
    media_duration_ms: Option<u64>,
    media_playing: bool,
    media_seek: Option<Entity<MediaSeekState>>,
    image_frame: Option<Arc<RenderImage>>,
    video_frame: Option<Arc<RenderImage>>,
    media_error: Option<String>,
}

#[derive(Debug, Default)]
struct ViewerPointerState {
    bounds: Bounds<Pixels>,
}

#[derive(Debug, Clone, Copy)]
struct PageMarquee {
    start_x: f32,
    start_y: f32,
    current_x: f32,
    current_y: f32,
    additive: bool,
}

impl PageMarquee {
    fn bounds(self) -> PageObjectBounds {
        let left = self.start_x.min(self.current_x);
        let top = self.start_y.min(self.current_y);
        PageObjectBounds::new(
            left,
            top,
            (self.start_x - self.current_x).abs(),
            (self.start_y - self.current_y).abs(),
        )
    }

    fn is_drag(self) -> bool {
        let bounds = self.bounds();
        bounds.width() > 0.004 || bounds.height() > 0.004
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TableHit {
    Cell { row: u32, column: u32 },
    Row(u32),
    Column(u32),
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TableSelectionAnchor {
    Cell { row: u32, column: u32 },
    Row(u32),
    Column(u32),
    All,
}

impl From<TableHit> for TableSelectionAnchor {
    fn from(hit: TableHit) -> Self {
        match hit {
            TableHit::Cell { row, column } => Self::Cell { row, column },
            TableHit::Row(row) => Self::Row(row),
            TableHit::Column(column) => Self::Column(column),
            TableHit::All => Self::All,
        }
    }
}

#[derive(Debug, Clone)]
struct TableHitGrid {
    column_edges: Vec<f32>,
    row_edges: Vec<f32>,
    column_indices: Vec<u32>,
    row_indices: Vec<u32>,
    row_header_width: f32,
    column_header_height: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TableResizeAxis {
    Column,
    Row,
}

#[derive(Debug, Clone, Copy)]
struct TableResizeOrigin {
    page_number: u32,
    axis: TableResizeAxis,
    index: u32,
    start_position: f32,
    start_size: f32,
}

#[derive(Debug, Clone)]
struct TableResizeDrag {
    document_id: DocumentId,
    page_number: u32,
    axis: TableResizeAxis,
    index: u32,
}

struct TableScrollLayers {
    overlays: Vec<gpui_kit::AnyElement>,
    resize_handles: Vec<gpui_kit::AnyElement>,
    resize_workspace: gpui_kit::WeakEntity<Workspace>,
}

impl Render for TableResizeDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui_kit::Empty
    }
}

impl TableHitGrid {
    fn hit(&self, x: f32, y: f32) -> Option<TableHit> {
        let in_row_header = x < self.row_header_width;
        let in_column_header = y < self.column_header_height;
        if in_row_header && in_column_header {
            return Some(TableHit::All);
        }
        if in_column_header {
            return self.column_at(x).map(TableHit::Column);
        }
        if in_row_header {
            return self.row_at(y).map(TableHit::Row);
        }
        let row = self.row_at(y)?;
        let column = self.column_at(x)?;
        Some(TableHit::Cell { row, column })
    }

    fn select_hit(&self, hit: TableHit) -> Option<TableSelection> {
        let first_row = *self.row_indices.first()?;
        let last_row = *self.row_indices.last()?;
        let first_column = *self.column_indices.first()?;
        let last_column = *self.column_indices.last()?;
        Some(match hit {
            TableHit::Cell { row, column } => TableSelection::between(row, column, row, column),
            TableHit::Row(row) => TableSelection::between(row, first_column, row, last_column),
            TableHit::Column(column) => {
                TableSelection::between(first_row, column, last_row, column)
            }
            TableHit::All => {
                TableSelection::between(first_row, first_column, last_row, last_column)
            }
        })
    }

    fn extend_selection(
        &self,
        anchor: TableSelectionAnchor,
        hit: TableHit,
    ) -> Option<TableSelection> {
        let first_row = *self.row_indices.first()?;
        let last_row = *self.row_indices.last()?;
        let first_column = *self.column_indices.first()?;
        let last_column = *self.column_indices.last()?;
        Some(match (anchor, hit) {
            (
                TableSelectionAnchor::Cell {
                    row: anchor_row,
                    column: anchor_column,
                },
                TableHit::Cell { row, column },
            ) => TableSelection::between(anchor_row, anchor_column, row, column),
            (TableSelectionAnchor::Row(anchor_row), TableHit::Row(row)) => TableSelection::between(
                anchor_row.min(row),
                first_column,
                anchor_row.max(row),
                last_column,
            ),
            (TableSelectionAnchor::Column(anchor_column), TableHit::Column(column)) => {
                TableSelection::between(
                    first_row,
                    anchor_column.min(column),
                    last_row,
                    anchor_column.max(column),
                )
            }
            (TableSelectionAnchor::All, _) | (_, TableHit::All) => {
                TableSelection::between(first_row, first_column, last_row, last_column)
            }
            _ => return self.select_hit(hit),
        })
    }

    fn row_at(&self, y: f32) -> Option<u32> {
        self.row_edges
            .windows(2)
            .position(|edges| y >= edges[0] && y < edges[1])
            .and_then(|index| self.row_indices.get(index).copied())
    }

    fn column_at(&self, x: f32) -> Option<u32> {
        self.column_edges
            .windows(2)
            .position(|edges| x >= edges[0] && x < edges[1])
            .and_then(|index| self.column_indices.get(index).copied())
    }

    fn column_width_at(&self, position: usize) -> Option<f32> {
        let left = *self.column_edges.get(position)?;
        let right = *self.column_edges.get(position + 1)?;
        Some((right - left).max(0.0))
    }

    fn row_height_at(&self, position: usize) -> Option<f32> {
        let top = *self.row_edges.get(position)?;
        let bottom = *self.row_edges.get(position + 1)?;
        Some((bottom - top).max(0.0))
    }

    fn column_position(&self, index: u32) -> Option<usize> {
        self.column_indices
            .iter()
            .position(|candidate| *candidate == index)
    }

    fn row_position(&self, index: u32) -> Option<usize> {
        self.row_indices
            .iter()
            .position(|candidate| *candidate == index)
    }
}

impl DocumentTab {
    fn has_current_rendered_page(&self, dark: bool) -> bool {
        matches!(self.document.viewer, ViewerKind::Pdf | ViewerKind::Office)
            && self
                .page_image
                .as_ref()
                .is_some_and(|(rendered_page, rendered_dark, _)| {
                    *rendered_page == self.active_page && *rendered_dark == dark
                })
    }
}

#[derive(Debug, Default)]
struct MediaSeekState {
    bounds: Bounds<Pixels>,
    dragging: bool,
    resume_after_drag: bool,
}

#[derive(Debug, Clone)]
enum SearchPhase {
    Idle,
    Running,
    Finished(SearchStats),
    Cancelled,
    Failed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Screen {
    Search,
    Explorer,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsSection {
    Appearance,
    Search,
    Index,
    Recognition,
    Engines,
    Privacy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ScopePickerTarget {
    Include,
    Exclude,
}

impl ScopePickerTarget {
    const fn key(self) -> &'static str {
        match self {
            Self::Include => "include",
            Self::Exclude => "exclude",
        }
    }

    fn title(self) -> String {
        match self {
            Self::Include => tr!("scope.include_title"),
            Self::Exclude => tr!("scope.exclude_title"),
        }
    }

    fn description(self) -> String {
        match self {
            Self::Include => tr!("scope.include_description"),
            Self::Exclude => tr!("scope.exclude_description"),
        }
    }
}

fn selected_scope_count_label(count: usize) -> String {
    if count == 1 {
        tr!("scope.selected_count_one")
    } else {
        tr!("scope.selected_count", count = count)
    }
}

fn scope_kind_icon(is_directory: bool) -> IconName {
    if is_directory {
        IconName::Folder
    } else {
        IconName::File
    }
}

#[derive(Debug)]
enum IndexTaskOutcome {
    Ready(IndexStats),
    Stale,
    Failed(String),
}

#[derive(Debug, Clone)]
enum IndexPhase {
    NotBuilt,
    Building,
    Ready(IndexStats),
    Stale,
    Failed(String),
}

pub struct Workspace {
    root: Option<PathBuf>,
    window_width: f32,
    query_input: Entity<InputState>,
    include_input: Entity<InputState>,
    exclude_input: Entity<InputState>,
    include_scopes: Vec<ScopeSelection>,
    exclude_scopes: Vec<ScopeSelection>,
    include_scope_popup_scroll: ScrollHandle,
    exclude_scope_popup_scroll: ScrollHandle,
    match_case: bool,
    whole_word: bool,
    regex: bool,
    search_kind: SearchKind,
    screen: Screen,
    sidebar_visible: bool,
    window_maximized: bool,
    titlebar_move_armed: bool,
    settings_section: SettingsSection,
    groups: Vec<FileGroup>,
    rows: Vec<ResultRow>,
    results_scroll: VirtualListScrollHandle,
    results_focus: FocusHandle,
    selected_row: Option<usize>,
    session: Option<SearchSession>,
    active_query_id: Option<QueryId>,
    active_query: Option<SearchQuery>,
    phase: SearchPhase,
    warning_count: u64,
    tabs: Vec<DocumentTab>,
    active_tab: Option<usize>,
    tabs_scroll: ScrollHandle,
    viewer_focus: FocusHandle,
    table_pointer: Entity<ViewerPointerState>,
    page_pointer: Entity<ViewerPointerState>,
    config: AppConfig,
    config_error: Option<String>,
    capabilities: RuntimeCapabilities,
    explorer_files: Vec<DiscoveredFile>,
    explorer_receiver: Option<Receiver<Vec<DiscoveredFile>>>,
    index_phase: IndexPhase,
    index_receiver: Option<IndexTaskReceiver>,
    index_cancel: Option<Arc<AtomicBool>>,
    index_search_receiver: QueryBatchReceiver,
    index_search_cancel: Option<Arc<AtomicBool>>,
    visual_receiver: QueryBatchReceiver,
    visual_started: Option<Instant>,
    visual_cancel: Option<Arc<AtomicBool>>,
    query_media: Option<QueryMedia>,
    page_render_receiver: PageRenderReceiver,
    media_playback: Option<MediaPlayback>,
    media_poll_task: Option<Task<()>>,
    model_downloads: Vec<(ModelCategory, ModelDownloadState)>,
    model_download_receiver: Option<Receiver<ModelDownloadEvent>>,
    model_download_category: Option<ModelCategory>,
    model_download_task: Option<Task<()>>,
    folder_task: Option<Task<()>>,
    pending_search_after_open: bool,
    _subscriptions: Vec<Subscription>,
    _poll_task: Option<Task<()>>,
    _index_task: Option<Task<()>>,
}

impl Workspace {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (config, config_error) = match AppConfig::load(&config_path()) {
            Ok(config) => (config, None),
            Err(error) => (AppConfig::default(), Some(error.to_string())),
        };
        i18n::set_language(Language::from_config(&config.language));
        let dark = matches!(
            config.theme,
            find_plus_core::ThemePreference::Dark | find_plus_core::ThemePreference::System
        );
        theme::set_dark(dark);
        gpui_kit::component::Theme::change(
            if dark {
                gpui_kit::component::ThemeMode::Dark
            } else {
                gpui_kit::component::ThemeMode::Light
            },
            None,
            cx,
        );
        let query_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(tr!("search.placeholder")));
        let include_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(tr!("search.include_placeholder")));
        let exclude_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(tr!("search.exclude_placeholder")));
        let model_downloads = ModelCategory::ALL
            .into_iter()
            .map(|category| (category, installed_state_in_environment(category)))
            .collect();

        let query_subscription =
            cx.subscribe_in(&query_input, window, |this, _, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.start_search(window, cx);
                }
            });
        let bounds_subscription = cx.observe_window_bounds(window, |this, window, cx| {
            let maximized = matches!(
                window.window_bounds(),
                WindowBounds::Maximized(_) | WindowBounds::Fullscreen(_)
            );
            let width = f32::from(window.bounds().size.width);
            let width_changed = (this.window_width - width).abs() > 0.5;
            if width_changed {
                this.window_width = width;
            }
            if this.window_maximized != maximized || width_changed {
                this.window_maximized = maximized;
                cx.notify();
            }
        });

        Self {
            root: None,
            window_width: f32::from(window.bounds().size.width),
            query_input,
            include_input,
            exclude_input,
            include_scopes: Vec::new(),
            exclude_scopes: Vec::new(),
            include_scope_popup_scroll: ScrollHandle::new(),
            exclude_scope_popup_scroll: ScrollHandle::new(),
            match_case: config.search.match_case,
            whole_word: config.search.whole_word,
            regex: config.search.regex,
            search_kind: SearchKind::Text,
            screen: Screen::Search,
            sidebar_visible: true,
            window_maximized: matches!(
                window.window_bounds(),
                WindowBounds::Maximized(_) | WindowBounds::Fullscreen(_)
            ),
            titlebar_move_armed: false,
            settings_section: SettingsSection::Appearance,
            groups: Vec::new(),
            rows: Vec::new(),
            results_scroll: VirtualListScrollHandle::new(),
            results_focus: cx.focus_handle().tab_stop(true),
            selected_row: None,
            session: None,
            active_query_id: None,
            active_query: None,
            phase: SearchPhase::Idle,
            warning_count: 0,
            tabs: Vec::new(),
            active_tab: None,
            tabs_scroll: ScrollHandle::new(),
            viewer_focus: cx.focus_handle().tab_stop(true),
            table_pointer: cx.new(|_| ViewerPointerState::default()),
            page_pointer: cx.new(|_| ViewerPointerState::default()),
            config,
            config_error,
            capabilities: RuntimeCapabilities::detect(),
            explorer_files: Vec::new(),
            explorer_receiver: None,
            index_phase: IndexPhase::NotBuilt,
            index_receiver: None,
            index_cancel: None,
            index_search_receiver: None,
            index_search_cancel: None,
            visual_receiver: None,
            visual_started: None,
            visual_cancel: None,
            query_media: None,
            page_render_receiver: None,
            media_playback: None,
            media_poll_task: None,
            model_downloads,
            model_download_receiver: None,
            model_download_category: None,
            model_download_task: None,
            folder_task: None,
            pending_search_after_open: false,
            _subscriptions: vec![query_subscription, bounds_subscription],
            _poll_task: None,
            _index_task: None,
        }
    }

    #[cfg(feature = "test-support")]
    pub fn set_model_download_progress_for_test(&mut self, category_id: &str, progress: f32) {
        let Some((category, state)) = self
            .model_downloads
            .iter_mut()
            .find(|(category, _)| category.id() == category_id)
        else {
            return;
        };
        let total = category.total_bytes();
        *state = if progress >= 1.0 {
            ModelDownloadState::Installed
        } else if progress <= 0.0 {
            ModelDownloadState::NotInstalled
        } else {
            ModelDownloadState::Downloading {
                bytes: (total as f32 * progress.clamp(0.0, 1.0)) as u64,
                total,
            }
        };
    }

    #[cfg(feature = "test-support")]
    pub fn set_theme_preference_for_test(
        &mut self,
        preference: find_plus_core::ThemePreference,
        cx: &mut Context<Self>,
    ) {
        self.apply_theme_preference(preference, cx);
        cx.notify();
    }

    fn scanner_registry(&self) -> ScannerRegistry {
        ScannerRegistry::with_recognition_options(
            None,
            Some(self.config.ocr.languages.clone()),
            self.config.ocr.enabled,
            self.config.media.transcription,
            self.config.media.transcription_language,
        )
    }

    fn open_folder(&mut self, _: &OpenFolder, window: &mut Window, cx: &mut Context<Self>) {
        self.prompt_open_folder(window, cx);
    }

    /// Opens a workspace path without invoking the native picker.
    pub fn open_workspace_path(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let explorer_files = discover_supported_files(&path, 5000).unwrap_or_default();
        self.apply_workspace_path(path, explorer_files, cx);
    }

    fn apply_workspace_path(
        &mut self,
        path: PathBuf,
        explorer_files: Vec<DiscoveredFile>,
        cx: &mut Context<Self>,
    ) {
        self.cancel_active_search();
        self.stop_media_playback();
        self.root = Some(path);
        self.tabs.clear();
        self.active_tab = None;
        self.include_scopes.clear();
        self.exclude_scopes.clear();
        if let Some(cancelled) = self.index_cancel.take() {
            cancelled.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        self.index_search_receiver = None;
        self.index_phase = IndexPhase::NotBuilt;
        self.explorer_receiver = None;
        self.explorer_files = explorer_files;
        self.reset_results();
        self.screen = Screen::Search;
        self.sidebar_visible = true;
        self.phase = SearchPhase::Idle;
        self.refresh_index_status(cx);
        cx.notify();
    }

    fn prompt_open_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(tr!("search.open_folder").into()),
        });
        self.folder_task = Some(cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(mut paths))) = receiver.await else {
                let _ = this.update(cx, |this, cx| {
                    this.pending_search_after_open = false;
                    cx.notify();
                });
                return;
            };
            let Some(path) = paths.pop() else {
                let _ = this.update(cx, |this, cx| {
                    this.pending_search_after_open = false;
                    cx.notify();
                });
                return;
            };
            let scan_path = path.clone();
            let (sender, receiver) = std::sync::mpsc::channel();
            std::thread::Builder::new()
                .name("find-plus-workspace-discovery".to_owned())
                .spawn(move || {
                    let files = discover_supported_files(&scan_path, 5000).unwrap_or_default();
                    let _ = sender.send(files);
                })
                .ok();
            let _ = this.update_in(cx, |this, window, cx| {
                this.apply_workspace_path(path, Vec::new(), cx);
                this.explorer_receiver = Some(receiver);
                this.spawn_index_poll(cx);
                if this.pending_search_after_open {
                    this.pending_search_after_open = false;
                    this.start_search(window, cx);
                }
            });
        }));
    }

    fn focus_search(&mut self, _: &FocusSearch, window: &mut Window, cx: &mut Context<Self>) {
        self.query_input
            .update(cx, |input, cx| input.focus(window, cx));
    }

    fn run_search(&mut self, _: &RunSearch, window: &mut Window, cx: &mut Context<Self>) {
        self.start_search(window, cx);
    }

    fn cancel_search(&mut self, _: &CancelSearch, _window: &mut Window, cx: &mut Context<Self>) {
        if self.is_searching() {
            self.cancel_active_search();
            self.reset_results();
            self.phase = SearchPhase::Cancelled;
            cx.notify();
        }
    }

    fn close_active_tab(
        &mut self,
        _: &CloseActiveTab,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.stop_media_playback();
        if let Some(active_tab) = self.active_tab {
            self.tabs.remove(active_tab);
            self.active_tab = (!self.tabs.is_empty()).then_some(
                active_tab
                    .saturating_sub(1)
                    .min(self.tabs.len().saturating_sub(1)),
            );
        }
        self.ensure_active_page_rendered(cx);
        cx.notify();
    }

    fn activate_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.tabs.len() {
            self.active_tab = Some(index);
            self.tabs_scroll.scroll_to_item(index);
            self.ensure_active_page_rendered(cx);
            cx.notify();
        }
    }

    fn close_tabs_to_left(&mut self, index: usize, cx: &mut Context<Self>) {
        if index == 0 || index >= self.tabs.len() {
            return;
        }
        self.stop_media_playback();
        let active_id = self
            .active_tab
            .and_then(|active| self.tabs.get(active))
            .map(|tab| tab.document_id.clone());
        self.tabs.drain(..index);
        self.active_tab = active_id
            .and_then(|document_id| {
                self.tabs
                    .iter()
                    .position(|tab| tab.document_id == document_id)
            })
            .or_else(|| (!self.tabs.is_empty()).then_some(0));
        if let Some(active) = self.active_tab {
            self.tabs_scroll.scroll_to_item(active);
        }
        self.ensure_active_page_rendered(cx);
        cx.notify();
    }

    fn close_tabs_to_right(&mut self, index: usize, cx: &mut Context<Self>) {
        if index + 1 >= self.tabs.len() {
            return;
        }
        self.stop_media_playback();
        let active_id = self
            .active_tab
            .and_then(|active| self.tabs.get(active))
            .map(|tab| tab.document_id.clone());
        self.tabs.truncate(index + 1);
        self.active_tab = active_id
            .and_then(|document_id| {
                self.tabs
                    .iter()
                    .position(|tab| tab.document_id == document_id)
            })
            .or_else(|| Some(index.min(self.tabs.len().saturating_sub(1))));
        if let Some(active) = self.active_tab {
            self.tabs_scroll.scroll_to_item(active);
        }
        self.ensure_active_page_rendered(cx);
        cx.notify();
    }

    fn close_all_tabs(&mut self, cx: &mut Context<Self>) {
        self.stop_media_playback();
        self.tabs.clear();
        self.active_tab = None;
        cx.notify();
    }

    fn ensure_active_page_rendered(&mut self, cx: &mut Context<Self>) {
        let Some(index) = self.active_tab else {
            return;
        };
        let dark = theme::is_dark();
        let Some(tab) = self.tabs.get(index) else {
            return;
        };
        if matches!(tab.document.viewer, ViewerKind::Pdf | ViewerKind::Office)
            && !tab.has_current_rendered_page(dark)
        {
            self.start_page_render(Some(index), cx);
        }
    }

    fn stop_media_playback(&mut self) {
        self.media_poll_task = None;
        let Some(playback) = self.media_playback.take() else {
            return;
        };
        let position = playback.position_ms();
        if let Some(tab) = self
            .tabs
            .iter_mut()
            .find(|tab| tab.document_id == playback.document_id)
        {
            tab.media_position_ms = position;
            tab.media_playing = false;
        }
        playback.stop();
    }

    fn toggle_media_playback(&mut self, document_id: DocumentId, cx: &mut Context<Self>) {
        if self
            .media_playback
            .as_ref()
            .is_some_and(|playback| playback.document_id == document_id)
        {
            self.stop_media_playback();
            cx.notify();
            return;
        }
        self.start_media_playback(document_id, cx);
    }

    fn begin_media_seek(&mut self, document_id: DocumentId, ratio: f32, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.iter().find(|tab| tab.document_id == document_id) else {
            return;
        };
        let Some(duration_ms) = tab.media_duration_ms else {
            return;
        };
        let seek_state = tab.media_seek.clone();
        let resume_after_drag = self
            .media_playback
            .as_ref()
            .is_some_and(|playback| playback.document_id == document_id);
        self.stop_media_playback();
        if let Some(seek_state) = seek_state {
            seek_state.update(cx, |state, _| {
                state.dragging = true;
                state.resume_after_drag = resume_after_drag;
            });
        }
        self.set_media_position_from_ratio(&document_id, duration_ms, ratio);
        cx.notify();
    }

    fn update_media_seek(&mut self, document_id: &DocumentId, ratio: f32, cx: &mut Context<Self>) {
        let Some(duration_ms) = self
            .tabs
            .iter()
            .find(|tab| &tab.document_id == document_id)
            .and_then(|tab| tab.media_duration_ms)
        else {
            return;
        };
        let dragging = self
            .tabs
            .iter()
            .find(|tab| &tab.document_id == document_id)
            .and_then(|tab| tab.media_seek.as_ref())
            .is_some_and(|state| state.read(cx).dragging);
        if !dragging {
            return;
        }
        self.set_media_position_from_ratio(document_id, duration_ms, ratio);
        cx.notify();
    }

    fn finish_media_seek(&mut self, document_id: DocumentId, ratio: f32, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.iter().find(|tab| tab.document_id == document_id) else {
            return;
        };
        let Some(duration_ms) = tab.media_duration_ms else {
            return;
        };
        let resume_after_drag = tab
            .media_seek
            .as_ref()
            .is_some_and(|state| state.read(cx).resume_after_drag);
        if let Some(seek_state) = tab.media_seek.clone() {
            seek_state.update(cx, |state, _| {
                state.dragging = false;
                state.resume_after_drag = false;
            });
        }
        self.set_media_position_from_ratio(&document_id, duration_ms, ratio);
        if resume_after_drag {
            self.start_media_playback(document_id, cx);
        } else {
            cx.notify();
        }
    }

    fn set_media_position_from_ratio(
        &mut self,
        document_id: &DocumentId,
        duration_ms: u64,
        ratio: f32,
    ) {
        let position_ms = (duration_ms as f64 * f64::from(ratio.clamp(0.0, 1.0))).round() as u64;
        if let Some(tab) = self
            .tabs
            .iter_mut()
            .find(|tab| &tab.document_id == document_id)
        {
            tab.media_position_ms = position_ms.min(duration_ms);
        }
    }

    fn start_media_playback(&mut self, document_id: DocumentId, cx: &mut Context<Self>) {
        self.stop_media_playback();
        let Some(tab) = self.tabs.iter().find(|tab| tab.document_id == document_id) else {
            return;
        };
        let is_video = tab.document.viewer == ViewerKind::Video;
        let result = MediaPlayback::start(
            document_id.clone(),
            &tab.path,
            is_video,
            tab.media_position_ms,
            tab.media_duration_ms,
        );
        match result {
            Ok(playback) => {
                self.media_playback = Some(playback);
                if let Some(tab) = self
                    .tabs
                    .iter_mut()
                    .find(|tab| tab.document_id == document_id)
                {
                    tab.media_playing = true;
                    tab.media_error = None;
                }
                self.spawn_media_poll(cx);
            }
            Err(error) => {
                if let Some(tab) = self
                    .tabs
                    .iter_mut()
                    .find(|tab| tab.document_id == document_id)
                {
                    tab.media_playing = false;
                    tab.media_error = Some(error);
                }
            }
        }
        cx.notify();
    }

    fn seek_media_position(
        &mut self,
        document_id: DocumentId,
        position_ms: u64,
        cx: &mut Context<Self>,
    ) {
        let was_playing = self
            .media_playback
            .as_ref()
            .is_some_and(|playback| playback.document_id == document_id);
        self.stop_media_playback();
        if let Some(tab) = self
            .tabs
            .iter_mut()
            .find(|tab| tab.document_id == document_id)
        {
            tab.media_position_ms = tab
                .media_duration_ms
                .map_or(position_ms, |duration| position_ms.min(duration));
            tab.media_error = None;
        }
        if was_playing {
            self.start_media_playback(document_id, cx);
        } else {
            cx.notify();
        }
    }

    fn spawn_media_poll(&mut self, cx: &mut Context<Self>) {
        let workspace = cx.entity().downgrade();
        self.media_poll_task = Some(cx.spawn(async move |_, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(50))
                    .await;
                let keep_running = workspace
                    .update(cx, |this, cx| this.drain_media_playback(cx))
                    .unwrap_or(false);
                if !keep_running {
                    break;
                }
            }
        }));
    }

    fn drain_media_playback(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(playback) = self.media_playback.as_ref() else {
            return false;
        };
        let document_id = playback.document_id.clone();
        let position = playback.position_ms();
        let frame = playback.latest_frame();
        let duration = playback.duration_ms;
        let finished = self
            .media_playback
            .as_mut()
            .is_some_and(MediaPlayback::is_finished);
        if let Some(tab) = self
            .tabs
            .iter_mut()
            .find(|tab| tab.document_id == document_id)
        {
            tab.media_position_ms = position;
            tab.media_playing = !finished;
            if finished && duration.is_some_and(|duration| position.saturating_add(250) < duration)
            {
                tab.media_error = Some(tr!("status.media_playback_ended"));
            }
            if let Some(frame) = frame {
                tab.video_frame = Some(frame);
            }
        }
        if finished {
            if let Some(playback) = self.media_playback.take() {
                playback.stop();
            }
            cx.notify();
            false
        } else {
            cx.notify();
            true
        }
    }

    fn toggle_screen(&mut self, screen: Screen, cx: &mut Context<Self>) {
        if self.screen == screen && self.sidebar_visible {
            self.sidebar_visible = false;
        } else {
            self.screen = screen;
            self.sidebar_visible = true;
        }
        cx.notify();
    }

    fn show_screen(&mut self, screen: Screen, cx: &mut Context<Self>) {
        self.screen = screen;
        self.sidebar_visible = true;
        cx.notify();
    }

    fn show_search(&mut self, _: &ShowSearch, _: &mut Window, cx: &mut Context<Self>) {
        self.show_screen(Screen::Search, cx);
    }

    fn show_explorer(&mut self, _: &ShowExplorer, _: &mut Window, cx: &mut Context<Self>) {
        self.show_screen(Screen::Explorer, cx);
    }

    fn show_settings(&mut self, _: &ShowSettings, _: &mut Window, cx: &mut Context<Self>) {
        self.show_screen(Screen::Settings, cx);
    }

    fn toggle_theme(&mut self, _: &ToggleTheme, _: &mut Window, cx: &mut Context<Self>) {
        let dark = !theme::is_dark();
        theme::set_dark(dark);
        self.config.theme = if dark {
            find_plus_core::ThemePreference::Dark
        } else {
            find_plus_core::ThemePreference::Light
        };
        gpui_kit::component::Theme::change(
            if dark {
                gpui_kit::component::ThemeMode::Dark
            } else {
                gpui_kit::component::ThemeMode::Light
            },
            None,
            cx,
        );
        if let Err(error) = self.config.save(&config_path()) {
            self.config_error = Some(error.to_string());
        }
        self.refresh_page_images(cx);
        cx.notify();
    }

    fn copy_selection(&mut self, _: &CopySelection, window: &mut Window, cx: &mut Context<Self>) {
        self.copy_active_selection(window, cx);
    }

    fn select_all_viewer(
        &mut self,
        _: &SelectAllViewer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.select_all_active_viewer(window, cx);
    }

    fn select_all_active_viewer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab_index) = self.active_tab else {
            return;
        };
        let Some(tab) = self.tabs.get(tab_index) else {
            return;
        };
        let viewer = tab.document.viewer;
        if viewer == ViewerKind::Text {
            if let Some(text_view) = tab.text_view.clone() {
                let focus = text_view.read(cx).focus_handle().clone();
                window.focus(&focus, cx);
                text_view.update(cx, |state, cx| state.select_all(cx));
            }
            return;
        }
        let page = tab
            .document
            .pages
            .iter()
            .find(|page| page.page_number == tab.active_page)
            .or_else(|| tab.document.pages.first());
        let table_selection = match viewer {
            ViewerKind::Table => page.and_then(|page| {
                table_select_all(page, &tab.table_column_widths, &tab.table_row_heights)
            }),
            _ => None,
        };
        let object_count = match viewer {
            ViewerKind::Pdf | ViewerKind::Office => tab
                .page_objects
                .as_ref()
                .map_or(0, |page| page.objects().len()),
            _ => 0,
        };
        let Some(tab) = self.tabs.get_mut(tab_index) else {
            return;
        };
        match viewer {
            ViewerKind::Table => {
                tab.table_selection = table_selection;
                tab.table_anchor = table_selection.map(|_| TableSelectionAnchor::All);
            }
            ViewerKind::Pdf | ViewerKind::Office => {
                tab.selected_page_objects = (0..object_count).collect();
                tab.page_marquee = None;
            }
            _ => {}
        }
        cx.notify();
    }

    fn copy_active_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self
            .active_tab
            .and_then(|index| self.tabs.get(index))
            .cloned()
        else {
            return;
        };
        let bundle = {
            let app: &mut gpui_kit::App = cx.borrow_mut();
            clipboard_bundle_for_tab(&tab, window, app)
        };
        match bundle {
            Ok(bundle) => {
                let kind = bundle.kind();
                match write_bundle(&bundle, cx.borrow_mut()) {
                    Ok(()) => {
                        window.push_notification(
                            Notification::success(copy_success_message(kind)),
                            cx.borrow_mut(),
                        );
                    }
                    Err(error) => {
                        window.push_notification(
                            Notification::error(tr!("copy.failed", error = error.to_string())),
                            cx.borrow_mut(),
                        );
                    }
                }
            }
            Err(error) => {
                window.push_notification(
                    Notification::error(tr!("copy.failed", error = error.to_string())),
                    cx.borrow_mut(),
                );
            }
        }
        cx.notify();
    }

    fn schedule_text_reveal(
        &self,
        text_view: Entity<TextViewState>,
        range: Range<usize>,
        cx: &mut Context<Self>,
    ) {
        if range.start >= range.end {
            return;
        }
        cx.spawn(async move |_, cx| {
            for _ in 0..30 {
                let revealed = text_view.update(cx, |state, cx| {
                    state.reveal_range(range.clone(), cx).is_ok()
                });
                if revealed {
                    break;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(12))
                    .await;
            }
        })
        .detach();
    }

    fn begin_table_resize(&mut self, document_id: &DocumentId, origin: TableResizeOrigin) {
        let Some(tab) = self
            .tabs
            .iter_mut()
            .find(|tab| &tab.document_id == document_id)
        else {
            return;
        };
        tab.table_dragging = false;
        tab.table_resize_origin = Some(origin);
    }

    fn update_table_resize(
        &mut self,
        drag: &TableResizeDrag,
        position: gpui_kit::Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self
            .tabs
            .iter_mut()
            .find(|tab| tab.document_id == drag.document_id)
        else {
            return;
        };
        let Some(origin) = tab.table_resize_origin else {
            return;
        };
        if origin.page_number != drag.page_number
            || origin.axis != drag.axis
            || origin.index != drag.index
        {
            return;
        }
        let current = f32::from(match drag.axis {
            TableResizeAxis::Column => position.x,
            TableResizeAxis::Row => position.y,
        });
        let size = match drag.axis {
            TableResizeAxis::Column => {
                clamp_table_column_width(origin.start_size + current - origin.start_position)
            }
            TableResizeAxis::Row => {
                clamp_table_row_height(origin.start_size + current - origin.start_position)
            }
        };
        let key = (drag.page_number, drag.index);
        let sizes = match drag.axis {
            TableResizeAxis::Column => &mut tab.table_column_widths,
            TableResizeAxis::Row => &mut tab.table_row_heights,
        };
        let changed = sizes.get(&key).copied() != Some(size);
        sizes.insert(key, size);
        if changed {
            cx.notify();
        }
    }

    fn finish_table_resize(&mut self, document_id: &DocumentId, cx: &mut Context<Self>) {
        let Some(tab) = self
            .tabs
            .iter_mut()
            .find(|tab| &tab.document_id == document_id)
        else {
            return;
        };
        if tab.table_resize_origin.take().is_some() {
            cx.notify();
        }
    }

    fn table_pointer_down(
        &mut self,
        document_id: &DocumentId,
        x: f32,
        y: f32,
        additive: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(index) = self
            .tabs
            .iter()
            .position(|tab| &tab.document_id == document_id)
        else {
            return;
        };
        let geometry = {
            let tab = &self.tabs[index];
            let page = tab
                .document
                .pages
                .iter()
                .find(|page| page.page_number == tab.active_page)
                .or_else(|| tab.document.pages.first());
            table_hit_grid(page, &tab.table_column_widths, &tab.table_row_heights)
        };
        let Some(geometry) = geometry else {
            return;
        };
        let Some(hit) = geometry.hit(x, y) else {
            return;
        };
        let tab = &mut self.tabs[index];
        let selection = (if additive {
            if let Some(anchor) = tab.table_anchor {
                geometry.extend_selection(anchor, hit)
            } else {
                tab.table_anchor = Some(hit.into());
                geometry.select_hit(hit)
            }
        } else {
            tab.table_anchor = Some(hit.into());
            geometry.select_hit(hit)
        })
        .map(|selection| {
            expand_table_selection_for_merges(
                tab.document
                    .pages
                    .iter()
                    .find(|page| page.page_number == tab.active_page)
                    .or_else(|| tab.document.pages.first()),
                selection,
            )
        });
        tab.table_selection = selection;
        tab.table_dragging = true;
        cx.notify();
    }

    fn table_pointer_move(
        &mut self,
        document_id: &DocumentId,
        x: f32,
        y: f32,
        cx: &mut Context<Self>,
    ) {
        let Some(index) = self
            .tabs
            .iter()
            .position(|tab| &tab.document_id == document_id)
        else {
            return;
        };
        if !self.tabs[index].table_dragging {
            return;
        }
        let geometry = {
            let tab = &self.tabs[index];
            let page = tab
                .document
                .pages
                .iter()
                .find(|page| page.page_number == tab.active_page)
                .or_else(|| tab.document.pages.first());
            table_hit_grid(page, &tab.table_column_widths, &tab.table_row_heights)
        };
        let Some(geometry) = geometry else {
            return;
        };
        let Some(hit) = geometry.hit(x, y) else {
            return;
        };
        let tab = &mut self.tabs[index];
        let Some(anchor) = tab.table_anchor else {
            return;
        };
        if let Some(selection) = geometry.extend_selection(anchor, hit).map(|selection| {
            expand_table_selection_for_merges(
                tab.document
                    .pages
                    .iter()
                    .find(|page| page.page_number == tab.active_page)
                    .or_else(|| tab.document.pages.first()),
                selection,
            )
        }) {
            tab.table_selection = Some(selection);
            cx.notify();
        }
    }

    fn table_pointer_up(&mut self, document_id: &DocumentId, cx: &mut Context<Self>) {
        if let Some(tab) = self
            .tabs
            .iter_mut()
            .find(|tab| &tab.document_id == document_id)
        {
            tab.table_dragging = false;
            cx.notify();
        }
    }

    fn page_pointer_down(
        &mut self,
        document_id: &DocumentId,
        x: f32,
        y: f32,
        additive: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self
            .tabs
            .iter_mut()
            .find(|tab| &tab.document_id == document_id)
        else {
            return;
        };
        let x = x.clamp(0.0, 1.0);
        let y = y.clamp(0.0, 1.0);
        let hit = tab.page_objects.as_ref().and_then(|page| {
            page.objects()
                .iter()
                .enumerate()
                .rev()
                .find(|(_, object)| object.bounds().contains(x, y))
                .map(|(index, _)| index)
        });
        if let Some(index) = hit {
            if additive {
                if !tab.selected_page_objects.insert(index) {
                    tab.selected_page_objects.remove(&index);
                }
            } else {
                tab.selected_page_objects.clear();
                tab.selected_page_objects.insert(index);
            }
            tab.page_marquee = None;
        } else {
            if !additive {
                tab.selected_page_objects.clear();
            }
            tab.page_marquee = Some(PageMarquee {
                start_x: x,
                start_y: y,
                current_x: x,
                current_y: y,
                additive,
            });
        }
        cx.notify();
    }

    fn page_pointer_move(
        &mut self,
        document_id: &DocumentId,
        x: f32,
        y: f32,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self
            .tabs
            .iter_mut()
            .find(|tab| &tab.document_id == document_id)
        else {
            return;
        };
        if let Some(marquee) = &mut tab.page_marquee {
            marquee.current_x = x.clamp(0.0, 1.0);
            marquee.current_y = y.clamp(0.0, 1.0);
            cx.notify();
        }
    }

    fn page_pointer_up(&mut self, document_id: &DocumentId, cx: &mut Context<Self>) {
        let Some(tab) = self
            .tabs
            .iter_mut()
            .find(|tab| &tab.document_id == document_id)
        else {
            return;
        };
        let Some(marquee) = tab.page_marquee.take() else {
            return;
        };
        if marquee.is_drag()
            && let Some(page) = tab.page_objects.as_ref()
        {
            let bounds = marquee.bounds();
            if !marquee.additive {
                tab.selected_page_objects.clear();
            }
            for (index, object) in page.objects().iter().enumerate() {
                if object.bounds().intersects(bounds) {
                    tab.selected_page_objects.insert(index);
                }
            }
        }
        cx.notify();
    }

    fn refresh_text_highlighters(&mut self) {
        let dark = theme::is_dark();
        for tab in &mut self.tabs {
            if tab.text_view.is_some() && tab.text_theme_dark != dark {
                let selected_line = tab
                    .selected
                    .as_ref()
                    .map(|matched| matched.line_number as usize);
                tab.text_highlighter = Some(make_text_highlighter(
                    tab.syntax_mode,
                    tab.text_search_spans.clone(),
                    selected_line,
                ));
                tab.text_theme_dark = dark;
            }
        }
    }

    fn refresh_text_search_highlighters(&mut self) {
        let query = self.active_query.clone();
        for tab in &mut self.tabs {
            if tab.text_view.is_none() {
                continue;
            }
            let text = text_display_content(&tab.document);
            tab.text_search_spans = search_spans_snapshot(query.as_ref(), &text);
            let selected_line = tab
                .selected
                .as_ref()
                .map(|matched| matched.line_number as usize);
            tab.text_highlighter = Some(make_text_highlighter(
                tab.syntax_mode,
                tab.text_search_spans.clone(),
                selected_line,
            ));
            tab.text_theme_dark = theme::is_dark();
        }
    }

    fn refresh_page_images(&mut self, cx: &mut Context<Self>) {
        for tab in &mut self.tabs {
            tab.render_error = None;
        }
        self.refresh_text_highlighters();
        self.ensure_active_page_rendered(cx);
    }

    fn set_search_kind(&mut self, kind: SearchKind, cx: &mut Context<Self>) {
        self.search_kind = kind;
        cx.notify();
    }

    fn choose_image_query(&mut self, cx: &mut Context<Self>) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter(
                tr!("dialog.images"),
                &["png", "jpg", "jpeg", "webp", "bmp", "gif", "tif", "tiff"],
            )
            .pick_file()
        else {
            return;
        };
        self.set_query_media(QueryMedia::Image(path), cx);
    }

    fn choose_audio_query(&mut self, cx: &mut Context<Self>) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter(
                tr!("dialog.audio"),
                &["mp3", "wav", "flac", "aac", "m4a", "ogg", "opus", "wma"],
            )
            .pick_file()
        else {
            return;
        };
        self.set_query_media(QueryMedia::Audio(path), cx);
    }

    /// Sets the example image/audio used by a similarity query.
    pub fn set_query_media(&mut self, media: QueryMedia, cx: &mut Context<Self>) {
        self.search_kind = match &media {
            QueryMedia::Image(_) => SearchKind::SimilarImage,
            QueryMedia::Audio(_) | QueryMedia::Video(_) => SearchKind::SimilarAudio,
        };
        self.query_media = Some(media);
        cx.notify();
    }

    fn next_result(&mut self, _: &NextResult, _: &mut Window, cx: &mut Context<Self>) {
        if self.rows.is_empty() {
            return;
        }
        let next = self
            .selected_row
            .map_or(0, |selected| (selected + 1).min(self.rows.len() - 1));
        self.selected_row = Some(next);
        self.results_scroll
            .scroll_to_item(next, gpui_kit::ScrollStrategy::Center);
        cx.notify();
    }

    fn previous_result(&mut self, _: &PreviousResult, _: &mut Window, cx: &mut Context<Self>) {
        if self.rows.is_empty() {
            return;
        }
        let previous = self
            .selected_row
            .map_or(0, |selected| selected.saturating_sub(1));
        self.selected_row = Some(previous);
        self.results_scroll
            .scroll_to_item(previous, gpui_kit::ScrollStrategy::Center);
        cx.notify();
    }

    fn open_selected_match(
        &mut self,
        _: &OpenSelectedMatch,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(selected) = self.selected_row {
            self.activate_row(selected, cx);
        }
    }

    fn build_index(&mut self, _: &BuildIndex, _: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.root.clone() else {
            self.index_phase = IndexPhase::Failed(tr!("empty.no_workspace"));
            cx.notify();
            return;
        };
        if matches!(self.index_phase, IndexPhase::Building) {
            return;
        }

        self.index_phase = IndexPhase::Building;
        cx.notify();
        let (sender, receiver) = std::sync::mpsc::channel();
        self.index_receiver = Some(receiver);
        let index_path = workspace_index_path(&app_data_dir(), &root);
        let max_file_bytes = self.config.max_file_bytes;
        let persist_sensitive = self.config.privacy.persist_sensitive_content;
        let scanners = self.scanner_registry();
        let cancelled = Arc::new(AtomicBool::new(false));
        self.index_cancel = Some(cancelled.clone());
        std::thread::Builder::new()
            .name("find-plus-index".to_owned())
            .spawn(move || {
                let result = match WorkspaceIndex::open_or_recover_with_privacy(
                    &index_path,
                    scanners,
                    SensitiveFilePolicy::default().with_persist_sensitive(persist_sensitive),
                ) {
                    Ok(mut index) => {
                        let synced = index
                            .sync(&root, max_file_bytes, &cancelled)
                            .map_err(|error| error.to_string())
                            .and_then(|_report: SyncReport| {
                                let _ = PersistentVectorIndex::rebuild(
                                    index_path.join("vector-index.json"),
                                    &root,
                                    &cancelled,
                                );
                                index.stats().map_err(|error| error.to_string())
                            });
                        match synced {
                            Ok(stats) => IndexTaskOutcome::Ready(stats),
                            Err(error) => IndexTaskOutcome::Failed(error),
                        }
                    }
                    Err(error) => IndexTaskOutcome::Failed(error.to_string()),
                };
                let _ = sender.send(result);
            })
            .map_err(|error| error.to_string())
            .map_or_else(
                |error| {
                    self.index_phase = IndexPhase::Failed(error);
                },
                |_| {},
            );
        self.spawn_index_poll(cx);
    }

    fn refresh_index_status(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.root.clone() else {
            return;
        };
        let index_path = workspace_index_path(&app_data_dir(), &root);
        if !index_path.exists() {
            self.index_phase = IndexPhase::NotBuilt;
            return;
        }
        self.index_phase = IndexPhase::Building;
        let (sender, receiver) = std::sync::mpsc::channel();
        self.index_receiver = Some(receiver);
        let scanners = self.scanner_registry();
        std::thread::Builder::new()
            .name("find-plus-index-open".to_owned())
            .spawn(move || {
                let result = match WorkspaceIndex::open_or_create(&index_path, scanners)
                    .and_then(|index| index.stats())
                {
                    Ok(stats) => IndexTaskOutcome::Ready(stats),
                    Err(IndexError::RebuildRequired(_)) => IndexTaskOutcome::Stale,
                    Err(error) => IndexTaskOutcome::Failed(error.to_string()),
                };
                let _ = sender.send(result);
            })
            .ok();
        self.spawn_index_poll(cx);
    }

    fn pause_index(&mut self, _: &PauseIndex, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(cancelled) = self.index_cancel.take() {
            cancelled.store(true, std::sync::atomic::Ordering::Relaxed);
            self.index_receiver = None;
            self.index_phase = IndexPhase::NotBuilt;
            cx.notify();
        }
    }

    fn clear_index(&mut self, _: &ClearIndex, _: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.root.clone() else {
            return;
        };
        if matches!(self.index_phase, IndexPhase::Building) {
            return;
        }
        self.index_phase = IndexPhase::Building;
        let (sender, receiver) = std::sync::mpsc::channel();
        self.index_receiver = Some(receiver);
        let index_path = workspace_index_path(&app_data_dir(), &root);
        let scanners = self.scanner_registry();
        std::thread::Builder::new()
            .name("find-plus-index-clear".to_owned())
            .spawn(move || {
                let result = match WorkspaceIndex::open_or_recover_with_privacy(
                    &index_path,
                    scanners,
                    SensitiveFilePolicy::default(),
                )
                .and_then(|mut index| {
                    index.clear()?;
                    index.stats()
                }) {
                    Ok(stats) => IndexTaskOutcome::Ready(stats),
                    Err(error) => IndexTaskOutcome::Failed(error.to_string()),
                };
                let _ = sender.send(result);
            })
            .ok();
        self.spawn_index_poll(cx);
        cx.notify();
    }

    fn confirm_clear_index(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let workspace = cx.entity().downgrade();
        window.open_alert_dialog(cx, move |alert, _, _| {
            alert
                .title(tr!("dialog.delete_index_title"))
                .description(tr!("dialog.delete_index_description"))
                .confirm()
                .ok_text(tr!("common.delete"))
                .cancel_text(tr!("common.cancel"))
                .ok_variant(ButtonVariant::Danger)
                .on_ok({
                    let workspace = workspace.clone();
                    move |_, window, cx| {
                        let _ = workspace.update(cx, |this, cx| {
                            this.clear_index(&ClearIndex, window, cx);
                        });
                        true
                    }
                })
        });
    }

    fn spawn_index_poll(&mut self, cx: &mut Context<Self>) {
        let workspace = cx.entity().downgrade();
        self._index_task = Some(cx.spawn(async move |_, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                let keep_running = workspace
                    .update(cx, |this, cx| this.drain_index_events(cx))
                    .unwrap_or(false);
                if !keep_running {
                    break;
                }
            }
        }));
    }

    fn drain_index_events(&mut self, cx: &mut Context<Self>) -> bool {
        let mut pending = false;
        let mut changed = false;
        if let Some(receiver) = &self.explorer_receiver {
            match receiver.try_recv() {
                Ok(files) => {
                    self.explorer_files = files;
                    self.explorer_receiver = None;
                    changed = true;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => pending = true,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.explorer_receiver = None;
                    changed = true;
                }
            }
        }
        if let Some(receiver) = &self.index_receiver {
            match receiver.try_recv() {
                Ok(IndexTaskOutcome::Ready(stats)) => {
                    self.index_phase = IndexPhase::Ready(stats);
                    self.index_receiver = None;
                    self.index_cancel = None;
                    changed = true;
                }
                Ok(IndexTaskOutcome::Stale) => {
                    self.index_phase = IndexPhase::Stale;
                    self.index_receiver = None;
                    self.index_cancel = None;
                    changed = true;
                }
                Ok(IndexTaskOutcome::Failed(error)) => {
                    self.index_phase = IndexPhase::Failed(error);
                    self.index_receiver = None;
                    self.index_cancel = None;
                    changed = true;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => pending = true,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.index_phase = IndexPhase::Failed(tr!("status.index_worker_stopped"));
                    self.index_receiver = None;
                    self.index_cancel = None;
                    changed = true;
                }
            }
        }

        if let Some((query_id, receiver)) = &self.index_search_receiver {
            match receiver.try_recv() {
                Ok(Ok(files)) => {
                    if self.active_query_id == Some(*query_id) {
                        for file in files {
                            self.add_file_match(file);
                        }
                        self.rebuild_rows();
                    }
                    self.index_search_receiver = None;
                    self.index_search_cancel = None;
                    changed = true;
                }
                Ok(Err(error)) => {
                    if self.active_query_id == Some(*query_id) {
                        self.warning_count += 1;
                        self.config_error = Some(tr!("status.index_query_failed", error = error));
                    }
                    self.index_search_receiver = None;
                    self.index_search_cancel = None;
                    changed = true;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => pending = true,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.index_search_receiver = None;
                    self.index_search_cancel = None;
                    changed = true;
                }
            }
        }
        if let Some((query_id, receiver)) = &self.visual_receiver {
            match receiver.try_recv() {
                Ok(Ok(files)) => {
                    if self.active_query_id == Some(*query_id) {
                        let file_count = files.len() as u64;
                        let match_count = files.iter().map(|file| file.matches.len() as u64).sum();
                        for file in files {
                            self.add_file_match(file);
                        }
                        self.rebuild_rows();
                        self.phase = SearchPhase::Finished(SearchStats {
                            files_scanned: self.explorer_files.len() as u64,
                            files_matched: file_count,
                            matches: match_count,
                            warnings: self.warning_count,
                            elapsed: self
                                .visual_started
                                .take()
                                .map_or(Duration::ZERO, |start| start.elapsed()),
                            truncated: false,
                        });
                    }
                    self.visual_receiver = None;
                    self.visual_cancel = None;
                    changed = true;
                }
                Ok(Err(error)) => {
                    if self.active_query_id == Some(*query_id) {
                        self.phase = SearchPhase::Failed(error);
                    }
                    self.visual_receiver = None;
                    self.visual_cancel = None;
                    changed = true;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => pending = true,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.visual_receiver = None;
                    self.visual_cancel = None;
                    changed = true;
                }
            }
        }
        let follow_document_theme = self.config.follow_document_theme;
        if let Some((document_id, page_number, receiver)) = &self.page_render_receiver {
            match receiver.try_recv() {
                Ok(Ok(outcome)) => {
                    if let Some(tab) = self
                        .tabs
                        .iter_mut()
                        .find(|tab| &tab.document_id == document_id)
                        && tab.active_page == *page_number
                    {
                        let source = tab
                            .document
                            .pages
                            .iter()
                            .find(|page| page.page_number == *page_number)
                            .map(|page| page.source);
                        let adapt_to_theme = follow_document_theme
                            && matches!(
                                source,
                                Some(PageSource::TextLayer | PageSource::Converted)
                            );
                        let dark = theme::is_dark();
                        match load_render_image(&outcome.path, adapt_to_theme && dark) {
                            Some(frame) => {
                                tab.page_image = Some((*page_number, dark, frame));
                                tab.page_clipboard_image = std::fs::read(&outcome.path)
                                    .ok()
                                    .and_then(|bytes| ClipboardImage::from_png_bytes(&bytes).ok());
                                tab.page_objects = outcome.objects;
                                if let Some(page) = tab.page_objects.as_ref() {
                                    let count = page.objects().len();
                                    tab.selected_page_objects.retain(|index| *index < count);
                                } else {
                                    tab.selected_page_objects.clear();
                                }
                                tab.render_error = None;
                            }
                            None => {
                                tab.page_image = None;
                                tab.page_clipboard_image = None;
                                tab.page_objects = None;
                                tab.selected_page_objects.clear();
                                tab.render_error = Some(tr!("status.image_decode_fallback"));
                            }
                        }
                    }
                    self.page_render_receiver = None;
                    changed = true;
                }
                Ok(Err(error)) => {
                    if let Some(tab) = self
                        .tabs
                        .iter_mut()
                        .find(|tab| &tab.document_id == document_id)
                        && tab.active_page == *page_number
                    {
                        tab.page_image = None;
                        tab.page_clipboard_image = None;
                        tab.page_objects = None;
                        tab.selected_page_objects.clear();
                        tab.page_marquee = None;
                        tab.render_error = Some(error);
                    }
                    self.page_render_receiver = None;
                    changed = true;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => pending = true,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    if let Some(tab) = self
                        .tabs
                        .iter_mut()
                        .find(|tab| &tab.document_id == document_id)
                        && tab.active_page == *page_number
                        && tab.page_image.is_none()
                    {
                        tab.page_clipboard_image = None;
                        tab.page_objects = None;
                        tab.selected_page_objects.clear();
                        tab.render_error = Some(tr!("status.image_decode_fallback"));
                    }
                    self.page_render_receiver = None;
                    changed = true;
                }
            }
        }
        if pending || changed {
            cx.notify();
        }
        pending
    }

    fn start_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pattern = self.query_input.read(cx).value().trim().to_owned();
        let similar_image = self.search_kind == SearchKind::SimilarImage;
        let similar_audio = self.search_kind == SearchKind::SimilarAudio;
        let semantic_visual = matches!(
            self.search_kind,
            SearchKind::ImageDescription | SearchKind::VideoDescription
        ) && self.capabilities.visual_model.available;
        if pattern.is_empty() && !similar_image && !similar_audio {
            self.phase = SearchPhase::Failed(tr!("empty.no_query"));
            cx.notify();
            return;
        }
        if similar_image && self.query_media.is_none() {
            self.phase = SearchPhase::Failed(tr!("status.sample_image_required"));
            cx.notify();
            return;
        }
        if similar_audio && self.query_media.is_none() {
            self.phase = SearchPhase::Failed(tr!("status.sample_audio_required"));
            cx.notify();
            return;
        }

        if self.root.is_none() {
            self.pending_search_after_open = true;
            self.prompt_open_folder(window, cx);
            return;
        }

        let include = combine_search_rules(
            non_empty(self.include_input.read(cx).value().to_string()),
            &self.include_scopes,
        );
        let exclude = combine_search_rules(
            non_empty(self.exclude_input.read(cx).value().to_string()),
            &self.exclude_scopes,
        );
        let Some(root) = self.root.clone() else {
            self.phase = SearchPhase::Failed(tr!("empty.no_workspace"));
            cx.notify();
            return;
        };
        let query = SearchQuery::new(root, pattern)
            .with_mode(if self.regex {
                MatchMode::Regex
            } else {
                MatchMode::Literal
            })
            .with_kind(self.search_kind)
            .with_match_case(self.match_case)
            .with_whole_word(self.whole_word)
            .with_include(include)
            .with_exclude(exclude)
            .with_query_media(self.query_media.clone());

        if !similar_image
            && !similar_audio
            && let Err(error) = CompiledQuery::compile(query.clone())
        {
            self.phase = SearchPhase::Failed(error.to_string());
            cx.notify();
            return;
        }

        self.cancel_active_search();
        self.reset_results();
        self.active_query = Some(query.clone());
        self.refresh_text_search_highlighters();

        if similar_image {
            self.start_similar_image_search(query, cx);
            return;
        }
        if similar_audio {
            self.start_similar_audio_search(query, cx);
            return;
        }
        if semantic_visual {
            self.start_semantic_visual_search(query, cx);
            return;
        }

        let search_config = SearchConfig {
            max_file_bytes: self.config.max_file_bytes,
            max_results: self.config.max_results,
            worker_threads: self.config.search.search_workers.max(1),
        };
        let registry = self.scanner_registry();
        let index_query = query.clone();
        match SearchSession::start_with_registry(query, search_config, registry) {
            Ok(session) => {
                let query_id = session.query_id;
                self.active_query_id = Some(query_id);
                self.phase = SearchPhase::Running;
                self.session = Some(session);
                self.spawn_event_pump(cx);
                self.start_index_search(query_id, index_query, cx);
            }
            Err(error) => {
                self.phase = SearchPhase::Failed(error.to_string());
            }
        }

        cx.notify();
    }

    fn start_index_search(
        &mut self,
        query_id: QueryId,
        query: SearchQuery,
        cx: &mut Context<Self>,
    ) {
        if !matches!(self.index_phase, IndexPhase::Ready(_)) {
            return;
        }
        if !matches!(query.kind(), SearchKind::Text | SearchKind::Hybrid) {
            return;
        }
        let Some(root) = self.root.clone() else {
            return;
        };
        let index_path = workspace_index_path(&app_data_dir(), &root);
        let limit = self.config.max_results;
        let max_file_bytes = self.config.max_file_bytes;
        let persist_sensitive = self.config.privacy.persist_sensitive_content;
        let scanners = self.scanner_registry();
        let cancelled = Arc::new(AtomicBool::new(false));
        self.index_search_cancel = Some(cancelled.clone());
        let (sender, receiver) = std::sync::mpsc::channel();
        self.index_search_receiver = Some((query_id, receiver));
        std::thread::Builder::new()
            .name("find-plus-index-query".to_owned())
            .spawn(move || {
                let result = WorkspaceIndex::open_or_create_with_privacy(
                    &index_path,
                    scanners,
                    SensitiveFilePolicy::default().with_persist_sensitive(persist_sensitive),
                )
                .and_then(|mut index| {
                    index.sync(&root, max_file_bytes, &cancelled)?;
                    index.search(&query, limit)
                })
                .map_err(|error| error.to_string());
                let _ = sender.send(result);
            })
            .ok();
        self.spawn_index_poll(cx);
    }

    fn start_similar_image_search(&mut self, query: SearchQuery, cx: &mut Context<Self>) {
        let query_id = query.id();
        let (sender, receiver) = std::sync::mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        self.visual_cancel = Some(cancelled.clone());
        self.active_query_id = Some(query_id);
        self.visual_receiver = Some((query_id, receiver));
        self.visual_started = Some(Instant::now());
        self.phase = SearchPhase::Running;
        std::thread::Builder::new()
            .name("find-plus-similar-image".to_owned())
            .spawn(move || {
                let result = search_similar_images(&query, 500, &cancelled)
                    .map_err(|error| error.to_string());
                let _ = sender.send(result);
            })
            .ok();
        self.spawn_index_poll(cx);
        cx.notify();
    }

    fn start_similar_audio_search(&mut self, query: SearchQuery, cx: &mut Context<Self>) {
        let query_id = query.id();
        let (sender, receiver) = std::sync::mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        self.visual_cancel = Some(cancelled.clone());
        self.active_query_id = Some(query_id);
        self.visual_receiver = Some((query_id, receiver));
        self.visual_started = Some(Instant::now());
        self.phase = SearchPhase::Running;
        std::thread::Builder::new()
            .name("find-plus-similar-audio".to_owned())
            .spawn(move || {
                let result = search_similar_audio(&query, 500, &cancelled)
                    .map_err(|error| error.to_string());
                let _ = sender.send(result);
            })
            .ok();
        self.spawn_index_poll(cx);
        cx.notify();
    }

    fn start_semantic_visual_search(&mut self, query: SearchQuery, cx: &mut Context<Self>) {
        let query_id = query.id();
        let (sender, receiver) = std::sync::mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        self.visual_cancel = Some(cancelled.clone());
        self.active_query_id = Some(query_id);
        self.visual_receiver = Some((query_id, receiver));
        self.visual_started = Some(Instant::now());
        self.phase = SearchPhase::Running;
        std::thread::Builder::new()
            .name("find-plus-semantic-visual".to_owned())
            .spawn(move || {
                let result = search_semantic_visual(&query, 500, &cancelled)
                    .map_err(|error| error.to_string());
                let _ = sender.send(result);
            })
            .ok();
        self.spawn_index_poll(cx);
        cx.notify();
    }

    fn start_model_download(&mut self, category: ModelCategory, cx: &mut Context<Self>) {
        if self.model_download_receiver.is_some() {
            return;
        }
        let root = model_root();
        let (sender, receiver) = std::sync::mpsc::channel();
        self.model_download_receiver = Some(receiver);
        self.model_download_category = Some(category);
        self.set_model_download_state(
            category,
            ModelDownloadState::Downloading {
                bytes: 0,
                total: category.total_bytes(),
            },
        );
        let spawn_result = std::thread::Builder::new()
            .name(format!("find-plus-model-{}", category.id()))
            .spawn(move || download_model(&root, category, sender));
        if let Err(error) = spawn_result {
            self.model_download_receiver = None;
            self.model_download_category = None;
            self.set_model_download_state(category, ModelDownloadState::Failed(error.to_string()));
        } else {
            self.spawn_model_download_poll(cx);
        }
        cx.notify();
    }

    fn spawn_model_download_poll(&mut self, cx: &mut Context<Self>) {
        let workspace = cx.entity().downgrade();
        self.model_download_task = Some(cx.spawn(async move |_, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(120))
                    .await;
                let keep_running = workspace
                    .update(cx, |this, cx| this.drain_model_download_events(cx))
                    .unwrap_or(false);
                if !keep_running {
                    break;
                }
            }
        }));
    }

    fn drain_model_download_events(&mut self, cx: &mut Context<Self>) -> bool {
        let mut terminal = false;
        let mut disconnected = false;
        let mut events = Vec::new();
        if let Some(receiver) = &self.model_download_receiver {
            loop {
                match receiver.try_recv() {
                    Ok(event) => events.push(event),
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
        }
        for event in events {
            terminal |= matches!(
                &event.state,
                ModelDownloadState::Installed | ModelDownloadState::Failed(_)
            );
            self.set_model_download_state(event.category, event.state);
        }
        if terminal || disconnected {
            self.model_download_receiver = None;
            self.model_download_category = None;
            self.capabilities = RuntimeCapabilities::detect();
        }
        cx.notify();
        !(terminal || disconnected)
    }

    fn set_model_download_state(&mut self, category: ModelCategory, state: ModelDownloadState) {
        if let Some((_, existing)) = self
            .model_downloads
            .iter_mut()
            .find(|(candidate, _)| *candidate == category)
        {
            *existing = state;
        }
    }

    fn spawn_event_pump(&mut self, cx: &mut Context<Self>) {
        let workspace = cx.entity().downgrade();
        self._poll_task = Some(cx.spawn(async move |_, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(33))
                    .await;
                let keep_running = workspace
                    .update(cx, |this, cx| this.drain_search_events(cx))
                    .unwrap_or(false);
                if !keep_running {
                    break;
                }
            }
        }));
    }

    fn drain_search_events(&mut self, cx: &mut Context<Self>) -> bool {
        let mut events = Vec::new();
        if let Some(session) = &self.session {
            while let Ok(event) = session.events.try_recv() {
                events.push(event);
            }
        }
        let had_events = !events.is_empty();
        let mut matches_added = false;

        let mut terminal = false;
        for event in events {
            match event {
                SearchEvent::Started { query_id } => {
                    if self.accepts_query(query_id) {
                        self.phase = SearchPhase::Running;
                    }
                }
                SearchEvent::FileMatches { query_id, file } => {
                    if self.accepts_query(query_id) {
                        self.add_file_match(file);
                        matches_added = true;
                    }
                }
                SearchEvent::Warning { query_id, .. } => {
                    if self.accepts_query(query_id) {
                        self.warning_count += 1;
                    }
                }
                SearchEvent::Finished { query_id, stats } => {
                    if self.accepts_query(query_id) {
                        self.phase = SearchPhase::Finished(stats);
                        terminal = true;
                    }
                }
                SearchEvent::Cancelled { query_id } => {
                    if self.accepts_query(query_id) {
                        self.phase = SearchPhase::Cancelled;
                        terminal = true;
                    }
                }
                SearchEvent::Failed { query_id, message } => {
                    if self.accepts_query(query_id) {
                        self.phase = SearchPhase::Failed(message);
                        terminal = true;
                    }
                }
            }
        }

        if terminal {
            self.session = None;
        }
        if matches_added {
            self.rebuild_rows();
        }
        if had_events {
            cx.notify();
        }
        !terminal && self.session.is_some()
    }

    fn accepts_query(&self, query_id: QueryId) -> bool {
        self.active_query_id == Some(query_id)
    }

    fn add_file_match(&mut self, file_match: FileMatch) {
        let relative_path = file_match.relative_path.display().to_string();
        if let Some(group) = self
            .groups
            .iter_mut()
            .find(|group| group.path == file_match.path)
        {
            for file_match in file_match.matches {
                if !group
                    .matches
                    .iter()
                    .any(|existing| same_match(existing, &file_match))
                {
                    group.matches.push(file_match);
                }
            }
        } else {
            self.groups.push(FileGroup {
                document_id: file_match.document_id,
                path: file_match.path,
                relative_path,
                viewer: file_match.viewer,
                matches: file_match.matches,
                expanded: true,
            });
        }
    }

    fn rebuild_rows(&mut self) {
        self.rows.clear();
        for (group_index, group) in self.groups.iter().enumerate() {
            self.rows.push(ResultRow::File { group: group_index });
            if group.expanded {
                self.rows
                    .extend((0..group.matches.len()).map(|index| ResultRow::Match {
                        group: group_index,
                        index,
                    }));
            }
        }
    }

    fn activate_row(&mut self, row_index: usize, cx: &mut Context<Self>) {
        let Some(row) = self.rows.get(row_index).copied() else {
            return;
        };
        self.selected_row = Some(row_index);

        match row {
            ResultRow::File { group } => {
                if let Some(group) = self.groups.get_mut(group) {
                    group.expanded = !group.expanded;
                }
                self.rebuild_rows();
            }
            ResultRow::Match { group, index } => {
                let Some(group) = self.groups.get(group) else {
                    return;
                };
                let Some(file_match) = group.matches.get(index).cloned() else {
                    return;
                };
                let document_id = group.document_id.clone();
                let path = group.path.clone();
                let relative_path = group.relative_path.clone();
                let viewer = group.viewer;
                self.open_match(&document_id, &path, &relative_path, viewer, file_match, cx);
            }
        }

        cx.notify();
    }

    fn select_row(&mut self, row_index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if row_index < self.rows.len() {
            self.selected_row = Some(row_index);
            self.results_focus.focus(window, cx);
            cx.notify();
        }
    }

    fn open_match(
        &mut self,
        document_id: &DocumentId,
        path: &Path,
        relative_path: &str,
        viewer: ViewerKind,
        file_match: Match,
        cx: &mut Context<Self>,
    ) {
        self.stop_media_playback();
        let cancelled = Arc::new(AtomicBool::new(false));
        let extracted = self
            .scanner_registry()
            .extract(
                path,
                Path::new(relative_path),
                self.config.max_file_bytes,
                &cancelled,
            )
            .ok()
            .flatten();
        let document = extracted.unwrap_or_else(|| ExtractedDocument {
            document_id: document_id.clone(),
            path: path.to_path_buf(),
            relative_path: PathBuf::from(relative_path),
            viewer,
            pages: vec![DocumentPage {
                page_number: 1,
                width: 0.0,
                height: 0.0,
                text: format!("{}: {}", tr!("status.viewer_unavailable"), path.display()),
                source: find_plus_core::PageSource::TextLayer,
                table: None,
            }],
            media_segments: Vec::new(),
        });
        let viewer = document.viewer;
        let active_page = match file_match.location {
            MatchLocation::PdfPage { page, .. } | MatchLocation::OfficePage { page, .. } => {
                page.max(1)
            }
            MatchLocation::ImageRegion { .. }
            | MatchLocation::TextLine { .. }
            | MatchLocation::MediaRange { .. } => 1,
        };
        let selected_line = match file_match.location {
            MatchLocation::TextLine { line, .. } => line.saturating_sub(1) as usize,
            _ => 0,
        };
        let initial_media_position = match file_match.location {
            MatchLocation::MediaRange { start_ms, .. } => start_ms,
            _ => 0,
        };
        let media_metadata = if matches!(viewer, ViewerKind::Audio | ViewerKind::Video) {
            media::probe_media(path)
        } else {
            MediaMetadata::default()
        };
        let media_duration_ms = media_duration(&document, media_metadata);
        let media_seek = matches!(viewer, ViewerKind::Audio | ViewerKind::Video)
            .then(|| cx.new(|_| MediaSeekState::default()));
        let image_frame = (viewer == ViewerKind::Image)
            .then(|| load_image_frame(path))
            .flatten();
        let (syntax_mode, syntax_spans) = if viewer == ViewerKind::Text {
            syntax_snapshot(path, &document)
        } else {
            (SyntaxMode::Plain, Arc::new(Vec::new()))
        };
        let text_display = if viewer == ViewerKind::Text {
            text_display_content(&document)
        } else {
            String::new()
        };
        let search_spans = if viewer == ViewerKind::Text {
            search_spans_snapshot(self.active_query.as_ref(), &text_display)
        } else {
            Arc::new(Vec::new())
        };
        let text_view = (viewer == ViewerKind::Text).then(|| {
            let source = markdown_code_block(&text_display);
            cx.new(|cx| TextViewState::markdown(&source, cx))
        });
        let text_highlighter = text_view.as_ref().map(|_| {
            make_text_highlighter(
                syntax_mode,
                search_spans.clone(),
                Some(file_match.line_number as usize),
            )
        });
        let initial_zoom = initial_page_zoom(
            document.viewer,
            document.pages.first(),
            self.window_width,
            self.sidebar_visible,
            self.screen,
        );
        if let Some(tab_index) = self.tabs.iter().position(|tab| tab.path == path) {
            let tab = &mut self.tabs[tab_index];
            tab.document = document;
            tab.selected = Some(file_match);
            tab.active_page = active_page;
            tab.page_image = None;
            tab.page_clipboard_image = None;
            tab.page_objects = None;
            tab.selected_page_objects.clear();
            tab.page_marquee = None;
            tab.syntax_mode = syntax_mode;
            tab.syntax_spans = syntax_spans;
            tab.text_search_spans = search_spans;
            tab.text_view = text_view;
            tab.text_highlighter = text_highlighter;
            tab.text_theme_dark = theme::is_dark();
            tab.table_selection = None;
            tab.table_anchor = None;
            tab.table_dragging = false;
            tab.table_column_widths.clear();
            tab.table_row_heights.clear();
            tab.table_resize_origin = None;
            tab.media_position_ms = initial_media_position;
            tab.media_duration_ms = media_duration_ms;
            tab.media_playing = false;
            tab.media_seek = media_seek.or_else(|| tab.media_seek.clone());
            tab.image_frame = image_frame;
            tab.video_frame = None;
            tab.media_error = None;
            self.active_tab = Some(tab_index);
            self.tabs_scroll.scroll_to_item(tab_index);
            if let Some(text_view) = self.tabs[tab_index].text_view.clone() {
                let range = line_byte_range(&text_display, selected_line);
                self.schedule_text_reveal(text_view, range, cx);
            }
        } else {
            let text_view_for_reveal = text_view.clone();
            self.tabs.push(DocumentTab {
                document_id: document_id.clone(),
                path: path.to_path_buf(),
                relative_path: relative_path.to_owned(),
                document,
                selected: Some(file_match),
                active_page,
                zoom: initial_zoom,
                page_image: None,
                page_clipboard_image: None,
                page_objects: None,
                selected_page_objects: BTreeSet::new(),
                page_marquee: None,
                render_error: None,
                syntax_mode,
                syntax_spans,
                text_search_spans: search_spans,
                text_view,
                text_highlighter,
                text_theme_dark: theme::is_dark(),
                table_selection: None,
                table_anchor: None,
                table_dragging: false,
                table_column_widths: BTreeMap::new(),
                table_row_heights: BTreeMap::new(),
                table_resize_origin: None,
                media_position_ms: initial_media_position,
                media_duration_ms,
                media_playing: false,
                media_seek,
                image_frame,
                video_frame: None,
                media_error: None,
            });
            self.active_tab = Some(self.tabs.len() - 1);
            self.tabs_scroll.scroll_to_item(self.tabs.len() - 1);
            if let Some(text_view) = text_view_for_reveal {
                let range = line_byte_range(&text_display, selected_line);
                self.schedule_text_reveal(text_view, range, cx);
            }
        }
        self.screen = Screen::Search;
        self.start_page_render(self.active_tab, cx);
    }

    fn open_explorer_file(&mut self, file: &DiscoveredFile, cx: &mut Context<Self>) {
        self.stop_media_playback();
        let cancelled = Arc::new(AtomicBool::new(false));
        let document = self
            .scanner_registry()
            .extract(
                &file.path,
                &file.relative_path,
                self.config.max_file_bytes,
                &cancelled,
            )
            .ok()
            .flatten()
            .unwrap_or_else(|| ExtractedDocument {
                document_id: DocumentId::from_relative_path(&file.relative_path),
                path: file.path.clone(),
                relative_path: file.relative_path.clone(),
                viewer: file.viewer,
                pages: vec![DocumentPage {
                    page_number: 1,
                    width: 0.0,
                    height: 0.0,
                    text: tr!("status.viewer_unavailable"),
                    source: find_plus_core::PageSource::TextLayer,
                    table: None,
                }],
                media_segments: Vec::new(),
            });
        let viewer = document.viewer;
        let relative_path = file.relative_path.display().to_string();
        let media_metadata = if matches!(viewer, ViewerKind::Audio | ViewerKind::Video) {
            media::probe_media(&file.path)
        } else {
            MediaMetadata::default()
        };
        let media_duration_ms = media_duration(&document, media_metadata);
        let media_seek = matches!(viewer, ViewerKind::Audio | ViewerKind::Video)
            .then(|| cx.new(|_| MediaSeekState::default()));
        let image_frame = (viewer == ViewerKind::Image)
            .then(|| load_image_frame(&file.path))
            .flatten();
        let (syntax_mode, syntax_spans) = if viewer == ViewerKind::Text {
            syntax_snapshot(&file.path, &document)
        } else {
            (SyntaxMode::Plain, Arc::new(Vec::new()))
        };
        let text_display = if viewer == ViewerKind::Text {
            text_display_content(&document)
        } else {
            String::new()
        };
        let search_spans = if viewer == ViewerKind::Text {
            search_spans_snapshot(self.active_query.as_ref(), &text_display)
        } else {
            Arc::new(Vec::new())
        };
        let text_view = (viewer == ViewerKind::Text).then(|| {
            let source = markdown_code_block(&text_display);
            cx.new(|cx| TextViewState::markdown(&source, cx))
        });
        let text_highlighter = text_view
            .as_ref()
            .map(|_| make_text_highlighter(syntax_mode, search_spans.clone(), None));
        let initial_zoom = initial_page_zoom(
            document.viewer,
            document.pages.first(),
            self.window_width,
            self.sidebar_visible,
            self.screen,
        );
        if let Some(tab_index) = self.tabs.iter().position(|tab| tab.path == file.path) {
            self.active_tab = Some(tab_index);
            self.tabs_scroll.scroll_to_item(tab_index);
        } else {
            self.tabs.push(DocumentTab {
                document_id: document.document_id.clone(),
                path: file.path.clone(),
                relative_path,
                document,
                selected: None,
                active_page: 1,
                zoom: initial_zoom,
                page_image: None,
                page_clipboard_image: None,
                page_objects: None,
                selected_page_objects: BTreeSet::new(),
                page_marquee: None,
                render_error: None,
                syntax_mode,
                syntax_spans,
                text_search_spans: search_spans,
                text_view,
                text_highlighter,
                text_theme_dark: theme::is_dark(),
                table_selection: None,
                table_anchor: None,
                table_dragging: false,
                table_column_widths: BTreeMap::new(),
                table_row_heights: BTreeMap::new(),
                table_resize_origin: None,
                media_position_ms: 0,
                media_duration_ms,
                media_playing: false,
                media_seek,
                image_frame,
                video_frame: None,
                media_error: None,
            });
            self.active_tab = Some(self.tabs.len() - 1);
            self.tabs_scroll.scroll_to_item(self.tabs.len() - 1);
        }
        self.start_page_render(self.active_tab, cx);
        cx.notify();
    }

    fn save_config(&mut self) {
        if let Err(error) = self.config.save(&config_path()) {
            self.config_error = Some(error.to_string());
        }
    }

    fn apply_theme_preference(
        &mut self,
        preference: find_plus_core::ThemePreference,
        cx: &mut Context<Self>,
    ) {
        self.config.theme = preference;
        let mode = match preference {
            find_plus_core::ThemePreference::Light => {
                theme::set_dark(false);
                gpui_kit::component::ThemeMode::Light
            }
            find_plus_core::ThemePreference::Dark | find_plus_core::ThemePreference::System => {
                theme::set_dark(true);
                gpui_kit::component::ThemeMode::Dark
            }
        };
        gpui_kit::component::Theme::change(mode, None, cx);
        self.refresh_page_images(cx);
    }

    fn set_theme_preference(
        &mut self,
        preference: find_plus_core::ThemePreference,
        cx: &mut Context<Self>,
    ) {
        self.apply_theme_preference(preference, cx);
        #[cfg(not(feature = "test-support"))]
        self.save_config();
        cx.notify();
    }

    fn set_language(&mut self, language: Language, window: &mut Window, cx: &mut Context<Self>) {
        if self.config.language == language.code() {
            return;
        }
        self.config.language = language.code().to_owned();
        i18n::set_language(language);
        #[cfg(not(feature = "test-support"))]
        crate::shell_integration::install_in_background(language);
        self.query_input.update(cx, |input, cx| {
            input.set_placeholder(tr!("search.placeholder"), window, cx);
        });
        self.include_input.update(cx, |input, cx| {
            input.set_placeholder(tr!("search.include_placeholder"), window, cx);
        });
        self.exclude_input.update(cx, |input, cx| {
            input.set_placeholder(tr!("search.exclude_placeholder"), window, cx);
        });
        #[cfg(not(feature = "test-support"))]
        self.save_config();
        cx.notify();
    }

    fn mark_recognition_index_stale(&mut self) {
        let Some(root) = self.root.as_ref() else {
            return;
        };
        if !workspace_index_path(&app_data_dir(), root).exists() {
            return;
        }
        if let Some(cancelled) = self.index_cancel.take() {
            cancelled.store(true, std::sync::atomic::Ordering::Relaxed);
            self.index_receiver = None;
        }
        self.index_phase = IndexPhase::Stale;
    }

    fn set_ocr_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if self.config.ocr.enabled == enabled {
            return;
        }
        self.config.ocr.enabled = enabled;
        self.mark_recognition_index_stale();
        #[cfg(not(feature = "test-support"))]
        self.save_config();
        cx.notify();
    }

    fn set_ocr_language_enabled(
        &mut self,
        language: OcrLanguage,
        enabled: bool,
        cx: &mut Context<Self>,
    ) {
        let previous = self.config.ocr.languages.clone();
        let mut selected = self.config.ocr.selected_languages();
        if enabled {
            if selected.contains(&language) {
                return;
            }
            selected.push(language);
        } else {
            if selected.len() <= 1 || !selected.contains(&language) {
                return;
            }
            selected.retain(|selected| *selected != language);
        }
        self.config.ocr.set_selected_languages(&selected);
        if self.config.ocr.languages == previous {
            return;
        }
        self.mark_recognition_index_stale();
        #[cfg(not(feature = "test-support"))]
        self.save_config();
        cx.notify();
    }

    fn set_transcription_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if self.config.media.transcription == enabled {
            return;
        }
        self.config.media.transcription = enabled;
        self.mark_recognition_index_stale();
        #[cfg(not(feature = "test-support"))]
        self.save_config();
        cx.notify();
    }

    fn set_speech_language(&mut self, language: SpeechLanguage, cx: &mut Context<Self>) {
        if self.config.media.transcription_language == language {
            return;
        }
        self.config.media.transcription_language = language;
        self.mark_recognition_index_stale();
        #[cfg(not(feature = "test-support"))]
        self.save_config();
        cx.notify();
    }

    fn set_document_theme_follow(&mut self, follow: bool, cx: &mut Context<Self>) {
        self.config.follow_document_theme = follow;
        #[cfg(not(feature = "test-support"))]
        self.save_config();
        self.refresh_page_images(cx);
        cx.notify();
    }

    fn cancel_active_search(&mut self) {
        if let Some(session) = self.session.take() {
            session.cancel();
        }
        self.active_query_id = None;
        self.visual_started = None;
        self.index_search_receiver = None;
        if let Some(cancelled) = self.index_search_cancel.take() {
            cancelled.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        self.visual_receiver = None;
        if let Some(cancelled) = self.visual_cancel.take() {
            cancelled.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }

    fn reset_results(&mut self) {
        self.groups.clear();
        self.rows.clear();
        self.selected_row = None;
        self.warning_count = 0;
    }

    fn is_searching(&self) -> bool {
        matches!(self.phase, SearchPhase::Running)
            || self.session.is_some()
            || self.visual_receiver.is_some()
            || self.index_search_receiver.is_some()
    }

    fn result_summary(&self) -> SharedString {
        let matches = self
            .groups
            .iter()
            .map(|group| group.matches.len())
            .sum::<usize>();
        let files = self.groups.len();
        if matches == 0 {
            return tr!("empty.no_results").into();
        }

        let suffix = match &self.phase {
            SearchPhase::Running => format!(" · {}", tr!("status.searching")),
            SearchPhase::Finished(stats) if stats.truncated => {
                format!(" · {}", tr!("status.truncated"))
            }
            _ => String::new(),
        };
        format!(
            "{}{suffix}",
            tr!("status.results_in_files", matches = matches, files = files)
        )
        .into()
    }

    fn empty_results_message(&self) -> SharedString {
        if self.root.is_none() {
            return tr!("empty.no_workspace").into();
        }
        match &self.phase {
            SearchPhase::Idle => tr!("empty.open_hint").into(),
            SearchPhase::Running => tr!("status.searching").into(),
            SearchPhase::Finished(_) => tr!("empty.no_results").into(),
            SearchPhase::Cancelled => tr!("status.cancelled").into(),
            SearchPhase::Failed(message) => message.clone().into(),
        }
    }

    fn root_label(&self) -> SharedString {
        self.root
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| tr!("empty.no_workspace"))
            .into()
    }

    fn render_activity_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let search_workspace = cx.entity().downgrade();
        let explorer_workspace = cx.entity().downgrade();
        let settings_workspace = cx.entity().downgrade();
        let theme_workspace = cx.entity().downgrade();
        let language_menu_workspace = cx.entity().downgrade();
        let current_language = Language::from_config(&self.config.language);
        div()
            .w(px(48.))
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .pt_2()
            .gap_2()
            .bg(theme::activity_bar())
            .border_r_1()
            .border_color(theme::panel_border())
            .child(
                Button::new("activity-search")
                    .ghost()
                    .icon(IconName::Search)
                    .selected(self.screen == Screen::Search)
                    .tooltip(tr!("search.title"))
                    .on_click(move |_, _, cx| {
                        let _ = search_workspace.update(cx, |this, cx| {
                            this.toggle_screen(Screen::Search, cx);
                        });
                    }),
            )
            .child(
                Button::new("activity-explorer")
                    .ghost()
                    .icon(IconName::File)
                    .selected(self.screen == Screen::Explorer)
                    .tooltip(tr!("nav.explorer"))
                    .on_click(move |_, _, cx| {
                        let _ = explorer_workspace.update(cx, |this, cx| {
                            this.toggle_screen(Screen::Explorer, cx);
                        });
                    }),
            )
            .child(div().flex_1())
            .child(
                Button::new("activity-theme")
                    .ghost()
                    .icon(if theme::is_dark() {
                        IconName::Sun
                    } else {
                        IconName::Moon
                    })
                    .tooltip(tr!("tooltip.toggle_theme"))
                    .on_click(move |_, window, cx| {
                        let _ = theme_workspace.update(cx, |this, cx| {
                            this.toggle_theme(&ToggleTheme, window, cx);
                        });
                    }),
            )
            .child(
                Button::new("activity-language")
                    .ghost()
                    .icon(IconName::Globe)
                    .tooltip(tr!("tooltip.switch_language"))
                    .dropdown_menu_with_anchor(Anchor::BottomLeft, move |mut menu, _, _cx| {
                        for language in Language::ALL {
                            let workspace = language_menu_workspace.clone();
                            menu = menu.item(
                                PopupMenuItem::new(language.native_name())
                                    .checked(language == current_language)
                                    .on_click(move |_, window, cx| {
                                        let _ = workspace.update(cx, |this, cx| {
                                            this.set_language(language, window, cx);
                                        });
                                    }),
                            );
                        }
                        menu
                    }),
            )
            .child(
                Button::new("activity-settings")
                    .ghost()
                    .icon(IconName::Settings)
                    .selected(self.screen == Screen::Settings)
                    .tooltip(tr!("nav.settings"))
                    .on_click(move |_, _, cx| {
                        let _ = settings_workspace.update(cx, |this, cx| {
                            this.toggle_screen(Screen::Settings, cx);
                        });
                    }),
            )
            .pb_2()
    }

    fn open_scope_picker(
        &mut self,
        target: ScopePickerTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tree = workspace_scope_tree(&self.explorer_files);
        let selected = match target {
            ScopePickerTarget::Include => self.include_scopes.clone(),
            ScopePickerTarget::Exclude => self.exclude_scopes.clone(),
        };
        let workspace = cx.entity().downgrade();
        let picker = cx.new(|cx| {
            ScopePicker::new(
                window,
                cx,
                target.description(),
                tree,
                selected,
                move |selected, window, cx| {
                    let _ = workspace.update(cx, |this, cx| {
                        this.set_scope_selection(target, selected, window, cx);
                    });
                },
            )
        });
        let initial_focus = Cell::new(true);
        window.open_dialog(cx, move |dialog, window, cx| {
            if initial_focus.replace(false) {
                picker.update(cx, |picker, cx| picker.focus_filter(window, cx));
            }
            let content_picker = picker.clone();
            let ok_picker = picker.clone();
            dialog
                .centered()
                .overlay_closable(false)
                .width(rems(36.).to_pixels(window.rem_size()))
                .title(target.title())
                .content(move |content, _, _| content.child(content_picker.clone()))
                .on_ok(move |_, window, cx| {
                    ok_picker.update(cx, |picker, cx| picker.commit(window, cx));
                    true
                })
        });
    }

    fn set_scope_selection(
        &mut self,
        target: ScopePickerTarget,
        selected: Vec<ScopeSelection>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match target {
            ScopePickerTarget::Include => self.include_scopes = selected,
            ScopePickerTarget::Exclude => self.exclude_scopes = selected,
        }
        cx.notify();
    }

    fn remove_scope(
        &mut self,
        target: ScopePickerTarget,
        relative_path: &str,
        cx: &mut Context<Self>,
    ) {
        let scopes = match target {
            ScopePickerTarget::Include => &mut self.include_scopes,
            ScopePickerTarget::Exclude => &mut self.exclude_scopes,
        };
        scopes.retain(|scope| scope.relative_path != relative_path);
        cx.notify();
    }

    fn render_scope_group(
        &self,
        label: impl Into<SharedString>,
        input_id: &'static str,
        input: &Entity<InputState>,
        scopes: &[ScopeSelection],
        target: ScopePickerTarget,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let label = label.into();
        let input_aria_label = label.clone();
        let target_key = target.key();
        let picker_button_id = format!("select-{target_key}-scopes");
        let picker_tooltip = match target {
            ScopePickerTarget::Include => tr!("scope.choose_include_tooltip"),
            ScopePickerTarget::Exclude => tr!("scope.choose_exclude_tooltip"),
        };
        let picker_workspace = cx.entity().downgrade();
        let selected_summary = self.render_scope_selected_summary(target, scopes, cx);

        div()
            .v_flex()
            .gap_2()
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme::muted_foreground())
                            .child(label),
                    )
                    .child(
                        Button::new(picker_button_id)
                            .ghost()
                            .xsmall()
                            .icon(IconName::Folder)
                            .label(tr!("scope.choose"))
                            .tooltip(picker_tooltip)
                            .on_click(move |_, window, cx| {
                                let _ = picker_workspace.update(cx, |this, cx| {
                                    this.open_scope_picker(target, window, cx);
                                });
                            }),
                    ),
            )
            .child(
                Input::new(input)
                    .id(input_id)
                    .aria_label(input_aria_label)
                    .small()
                    .cleanable(true)
                    .bg(theme::input_background())
                    .border_color(theme::input_border()),
            )
            .when_some(selected_summary, |this, summary| this.child(summary))
            .into_any_element()
    }

    fn render_scope_selected_summary(
        &self,
        target: ScopePickerTarget,
        scopes: &[ScopeSelection],
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        if scopes.is_empty() {
            return None;
        }

        let target_key = target.key();
        let count_label = selected_scope_count_label(scopes.len());
        let (inline_scopes, overflow_count) = inline_scope_selection_summary(scopes);
        let inline_chips = inline_scopes
            .iter()
            .map(|scope| self.render_scope_token(target, scope, cx))
            .collect::<Vec<_>>();

        let popup_scopes = scopes.to_vec();
        let popup_count_label = count_label.clone();
        let popover_workspace = cx.entity().downgrade();
        let popup_scroll = match target {
            ScopePickerTarget::Include => self.include_scope_popup_scroll.clone(),
            ScopePickerTarget::Exclude => self.exclude_scope_popup_scroll.clone(),
        };
        let trigger = Button::new(format!("{target_key}-scope-selected-trigger"))
            .ghost()
            .small()
            .label(count_label.clone())
            .dropdown_caret(true)
            .tooltip(tr!("scope.view_selected_tooltip"));
        let popover = Popover::new(format!("{target_key}-scope-popover"))
            .trigger(trigger)
            .content(move |_, _, _| {
                let items = popup_scopes
                    .iter()
                    .map(|scope| {
                        let workspace = popover_workspace.clone();
                        let relative_path = scope.relative_path.clone();
                        let display_path = scope.display_path();
                        let remove_label = format!("{} {display_path}", tr!("scope.remove"));
                        Button::new(format!("{target_key}-scope-popup-item-{relative_path}"))
                            .ghost()
                            .small()
                            .w_full()
                            .h(rems(2.25))
                            .rounded_md()
                            .tooltip(display_path.clone())
                            .accessibility_label(remove_label)
                            .on_click(move |_, _, cx| {
                                let _ = workspace.update(cx, |this, cx| {
                                    this.remove_scope(target, &relative_path, cx);
                                });
                            })
                            .child(
                                div()
                                    .h_flex()
                                    .w_full()
                                    .min_w_0()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        Icon::new(scope_kind_icon(scope.is_directory))
                                            .xsmall()
                                            .text_color(theme::muted_foreground()),
                                    )
                                    .child(
                                        div()
                                            .min_w_0()
                                            .flex_1()
                                            .truncate()
                                            .text_sm()
                                            .text_color(theme::foreground())
                                            .child(display_path),
                                    )
                                    .child(
                                        Icon::new(IconName::Close)
                                            .xsmall()
                                            .text_color(theme::muted_foreground()),
                                    ),
                            )
                            .into_any_element()
                    })
                    .collect::<Vec<_>>();

                div()
                    .id(format!("{target_key}-scope-popup"))
                    .observe()
                    .aria_label(popup_count_label.clone())
                    .w(rems(19.))
                    .v_flex()
                    .gap_2()
                    .child(
                        div()
                            .text_xs()
                            .font_semibold()
                            .text_color(theme::muted_foreground())
                            .child(popup_count_label.clone()),
                    )
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .max_h(rems(14.))
                            .child(
                                div()
                                    .id(format!("{target_key}-scope-popup-list"))
                                    .w_full()
                                    .max_h(rems(14.))
                                    .track_scroll(&popup_scroll)
                                    .overflow_y_scroll()
                                    .child(div().v_flex().gap_1().pr_2().children(items)),
                            )
                            .child(
                                div().absolute().inset_0().child(
                                    Scrollbar::vertical(&popup_scroll)
                                        .id(format!("{target_key}-scope-popup-scrollbar"))
                                        .mode(ScrollbarMode::Always)
                                        .viewport_from_layout(),
                                ),
                            ),
                    )
            });

        Some(
            div()
                .id(format!("{target_key}-scope-selected-row"))
                .observe()
                .aria_label(count_label)
                .h_flex()
                .w_full()
                .h(rems(2.25))
                .items_center()
                .gap_1()
                .child(popover)
                .child(
                    div()
                        .h_flex()
                        .min_w_0()
                        .items_center()
                        .gap_1()
                        .overflow_hidden()
                        .children(inline_chips),
                )
                .when(overflow_count > 0, |this| {
                    this.child(
                        div()
                            .id(format!("{target_key}-scope-overflow"))
                            .observe()
                            .aria_label(format!("+{overflow_count}"))
                            .flex_shrink_0()
                            .text_xs()
                            .text_color(theme::muted_foreground())
                            .child(format!("+{overflow_count}")),
                    )
                })
                .into_any_element(),
        )
    }

    fn render_scope_token(
        &self,
        target: ScopePickerTarget,
        scope: &ScopeSelection,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let target_key = target.key();
        let workspace = cx.entity().downgrade();
        let relative_path = scope.relative_path.clone();
        let display_path = scope.display_path();
        let remove_label = format!("{} {display_path}", tr!("scope.remove"));
        Button::new(format!("remove-{target_key}-scope-{relative_path}"))
            .ghost()
            .xsmall()
            .h_6()
            .flex_shrink_1()
            .min_w_0()
            .max_w(rems(12.))
            .rounded_full()
            .border_1()
            .border_color(theme::panel_border())
            .bg(theme::hover())
            .tooltip(remove_label.clone())
            .accessibility_label(remove_label)
            .on_click(move |_, _, cx| {
                let _ = workspace.update(cx, |this, cx| {
                    this.remove_scope(target, &relative_path, cx);
                });
            })
            .child(
                div()
                    .h_flex()
                    .w_full()
                    .min_w_0()
                    .items_center()
                    .gap_1()
                    .child(
                        Icon::new(scope_kind_icon(scope.is_directory))
                            .xsmall()
                            .text_color(theme::muted_foreground()),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .truncate()
                            .text_xs()
                            .text_color(theme::foreground())
                            .child(display_path),
                    )
                    .child(
                        Icon::new(IconName::Close)
                            .xsmall()
                            .text_color(theme::muted_foreground()),
                    ),
            )
            .into_any_element()
    }

    fn render_search_panel(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let workspace = cx.entity().downgrade();
        let open_workspace = cx.entity().downgrade();
        let summary = self.result_summary();
        let rows_for_sizes = self.rows.clone();
        let rows_for_render = self.rows.clone();
        let groups = self.groups.clone();
        let selected_row = self.selected_row;
        let results_scroll = self.results_scroll.clone();
        let searching = self.is_searching();
        let summary_workspace = cx.entity().downgrade();

        div()
            .w_full()
            .h_full()
            .flex()
            .flex_col()
            .bg(theme::sidebar())
            .border_r_1()
            .border_color(theme::panel_border())
            .child(
                div()
                    .h(px(36.))
                    .px_3()
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_sm()
                    .text_color(theme::foreground())
                    .child(tr!("search.title"))
                    .child(
                        div()
                            .h_flex()
                            .gap_1()
                            .child(
                                Button::new("search-open-folder")
                                    .ghost()
                                    .xsmall()
                                    .icon(IconName::Folder)
                                    .tooltip(tr!("search.open_folder"))
                                    .on_click(move |_, window, cx| {
                                        let _ = open_workspace.update(cx, |this, cx| {
                                            this.open_folder(&OpenFolder, window, cx);
                                        });
                                    }),
                            )
                            .child(
                                if searching {
                                    Button::new("cancel-search")
                                        .ghost()
                                        .xsmall()
                                        .icon(IconName::Close)
                                        .tooltip(tr!("search.stop"))
                                        .on_click({
                                            let workspace = summary_workspace.clone();
                                            move |_, window, cx| {
                                                let _ = workspace.update(cx, |this, cx| {
                                                    this.cancel_search(
                                                        &CancelSearch,
                                                        window,
                                                        cx,
                                                    );
                                                });
                                            }
                                        })
                                } else {
                                    Button::new("run-search")
                                        .ghost()
                                        .xsmall()
                                        .icon(IconName::Search)
                                        .tooltip("Enter")
                                        .on_click({
                                            let workspace = workspace.clone();
                                            move |_, window, cx| {
                                                let _ = workspace.update(cx, |this, cx| {
                                                    this.start_search(window, cx);
                                                });
                                            }
                                        })
                                },
                            ),
                    ),
            )
            .child(
                div().px_3().pb_2().child(
                    Input::new(&self.query_input)
                        .id("query-input")
                        .aria_label(tr!("search.title"))
                        .cleanable(true)
                        .bg(theme::input_background())
                        .border_color(theme::input_border())
                        .prefix(Icon::new(IconName::Search).small())
                        .w_full(),
                ),
            )
            .child(div().px_3().pb_2().child(self.render_toggle_actions(cx)))
            .child(div().px_3().pb_2().child(self.render_search_kinds(cx)))
            .child(div().px_3().pb_2().child(self.render_index_status(cx)))
            .child(
                div()
                    .px_3()
                    .pb_2()
                    .v_flex()
                    .gap_3()
                    .child(self.render_scope_group(
                        tr!("search.include"),
                        "include-input",
                        &self.include_input,
                        &self.include_scopes,
                        ScopePickerTarget::Include,
                        cx,
                    ))
                    .child(self.render_scope_group(
                        tr!("search.exclude"),
                        "exclude-input",
                        &self.exclude_input,
                        &self.exclude_scopes,
                        ScopePickerTarget::Exclude,
                        cx,
                    )),
            )
            .child(
                div()
                    .px_3()
                    .py_1()
                    .id("search-summary")
                    .observe()
                    .aria_label(summary.clone())
                    .text_xs()
                    .text_color(theme::muted_foreground())
                    .h_flex()
                    .gap_2()
                    .when(searching, |this| this.child(Spinner::new().xsmall()))
                    .child(summary),
            )
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .track_focus(&self.results_focus)
                    .key_context("Results")
                    .child({
                        if self.rows.is_empty() {
                            div()
                                .p_3()
                                .text_sm()
                                .text_color(theme::muted_foreground())
                                .child(self.empty_results_message())
                                .into_any_element()
                        } else {
                            let row_sizes = Rc::new(
                                rows_for_sizes
                                    .iter()
                                    .map(|row| {
                                        let height = match row {
                                            ResultRow::File { .. } => 32.,
                                            _ => 30.,
                                        };
                                        size(px(312.), px(height))
                                    })
                                    .collect::<Vec<_>>(),
                            );
                            div()
                                .relative()
                                .size_full()
                                .child(v_virtual_list(
                                    cx.entity(),
                                    "results-list",
                                    row_sizes,
                                    move |_, visible_range, _, _| {
                                    let workspace = workspace.clone();
                                    visible_range
                                        .map(|index| {
                                            let Some(row) = rows_for_render.get(index).copied()
                                            else {
                                                return div().into_any_element();
                                            };
                                            let selected = selected_row == Some(index);
                                            let workspace = workspace.clone();
                                            match row {
                                                ResultRow::File { group } => {
                                                    let Some(group) = groups.get(group) else {
                                                        return div().into_any_element();
                                                    };
                                                    let file_name = file_name_label(&group.path);
                                                    div()
                                                        .w_full()
                                                        .h(px(32.))
                                                        .px_2()
                                                        .flex()
                                                        .items_center()
                                                        .gap_2()
                                                        .text_color(theme::foreground())
                                                        .bg(if selected {
                                                            theme::selected_row()
                                                        } else {
                                                            theme::sidebar()
                                                        })
                                                        .when(!selected, |this| {
                                                            this.hover(|hovered| {
                                                                hovered.bg(theme::hover())
                                                            })
                                                        })
                                                        .id(format!(
                                                            "result-file-{}",
                                                            group.document_id
                                                        ))
                                                        .tooltip({
                                                            let full_path =
                                                                group.path.display().to_string();
                                                            move |_, cx| {
                                                                cx.new(|_| {
                                                                    Tooltip::new(full_path.clone())
                                                                        .max_w(px(520.))
                                                                })
                                                                .into()
                                                            }
                                                        })
                                                        .cursor_pointer()
                                                        .on_click(move |_, window, cx| {
                                                            let _ =
                                                                workspace.update(cx, |this, cx| {
                                                                    this.select_row(index, window, cx);
                                                                    this.activate_row(index, cx);
                                                                });
                                                        })
                                                        .child(
                                                            div()
                                                                .w_3()
                                                                .flex_shrink_0()
                                                                .flex()
                                                                .justify_center()
                                                                .child(if group.expanded {
                                                                    "▾"
                                                                } else {
                                                                    "▸"
                                                                }),
                                                        )
                                                        .child(file_format_badge(&group.path))
                                                        .child(
                                                            div()
                                                                .flex_1()
                                                                .min_w(px(0.))
                                                                .h_flex()
                                                                .items_center()
                                                                .gap_2()
                                                                .child(
                                                                    div()
                                                                        .id(format!(
                                                                            "result-file-name-{}",
                                                                            group.document_id
                                                                        ))
                                                                        .observe()
                                                                        .aria_label(file_name.clone())
                                                                        .flex_shrink(1.)
                                                                        .truncate()
                                                                        .whitespace_nowrap()
                                                                        .text_sm()
                                                                        .child(file_name),
                                                                )
                                                                .when_some(
                                                                    relative_parent_label(
                                                                        &group.relative_path,
                                                                    ),
                                                                    |this, parent| {
                                                                        this.child(
                                                                            div()
                                                                                .id(format!(
                                                                                    "result-file-parent-{}",
                                                                                    group.document_id
                                                                                ))
                                                                                .observe()
                                                                                .aria_label(
                                                                                    parent.clone(),
                                                                                )
                                                                                .min_w(px(0.))
                                                                                .flex_1()
                                                                                .truncate()
                                                                                .whitespace_nowrap()
                                                                                .text_xs()
                                                                                .text_color(
                                                                                    theme::muted_foreground(),
                                                                                )
                                                                                .child(parent),
                                                                        )
                                                                    },
                                                                ),
                                                        )
                                                        .child(
                                                            div()
                                                                .ml_auto()
                                                                .flex_shrink_0()
                                                                .text_xs()
                                                                .text_color(
                                                                    theme::muted_foreground(),
                                                                )
                                                                .child(
                                                                    group.matches.len().to_string(),
                                                                ),
                                                        )
                                                        .observe()
                                                        .into_any_element()
                                                }
                                                ResultRow::Match {
                                                    group,
                                                    index: match_index,
                                                } => {
                                                    let Some(file_match) =
                                                        groups.get(group).and_then(|group| {
                                                            group.matches.get(match_index)
                                                        })
                                                    else {
                                                        return div().into_any_element();
                                                    };
                                                    let match_id = match_element_id(
                                                        &groups[group].document_id,
                                                        file_match,
                                                    );
                                                    let preview_id = format!("{match_id}-preview");
                                                    let thumbnail = (groups[group].viewer
                                                        == ViewerKind::Image)
                                                        .then(|| {
                                                            img(groups[group].path.clone())
                                                                .w(px(18.))
                                                                .h(px(18.))
                                                                .object_fit(ObjectFit::Cover)
                                                                .rounded_sm()
                                                                .into_any_element()
                                                        });
                                                    div()
                                                        .w_full()
                                                        .h(px(30.))
                                                        .px_2()
                                                        .flex()
                                                        .items_center()
                                                        .gap_2()
                                                        .text_xs()
                                                        .text_color(theme::foreground())
                                                        .bg(if selected {
                                                            theme::selected_row()
                                                        } else {
                                                            theme::sidebar()
                                                        })
                                                        .when(!selected, |this| {
                                                            this.hover(|hovered| {
                                                                hovered.bg(theme::hover())
                                                            })
                                                        })
                                                        .id(match_id)
                                                        .cursor_pointer()
                                                        .on_click(move |_, _, cx| {
                                                            let _ =
                                                                workspace.update(cx, |this, cx| {
                                                                    this.activate_row(index, cx);
                                                                });
                                                        })
                                                        .child(div().w_3().flex_shrink_0())
                                                        .child(
                                                            div()
                                                                .w_12()
                                                                .flex_shrink_0()
                                                                .text_color(
                                                                    theme::muted_foreground(),
                                                                )
                                                                .child(match_location_label(
                                                                    file_match.location,
                                                                )),
                                                        )
                                                        .child(
                                                            div()
                                                                .min_w(px(0.))
                                                                .flex_1()
                                                                .flex()
                                                                .items_center()
                                                                .gap_2()
                                                                .when_some(
                                                                    thumbnail,
                                                                    |this, thumbnail| {
                                                                        this.child(thumbnail)
                                                                    },
                                                                )
                                                                .child(
                                                                    div()
                                                                        .id(preview_id)
                                                                        .observe()
                                                                        .min_w(px(0.))
                                                                        .flex_1()
                                                                        .flex()
                                                                        .items_center()
                                                                        .overflow_hidden()
                                                                        .truncate()
                                                                        .whitespace_nowrap()
                                                                        .child(render_inline_highlight_text(
                                                                            &file_match.preview,
                                                                            &file_match.spans,
                                                                        )),
                                                                ),
                                                        )
                                                        .observe()
                                                        .into_any_element()
                                                }
                                            }
                                        })
                                        .collect::<Vec<_>>()
                                    },
                                )
                                .track_scroll(&results_scroll))
                                .child(Scrollbar::vertical(&results_scroll))
                                .into_any_element()
                        }
                    }),
            )
    }

    fn render_toggle_actions(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let match_case = cx.entity().downgrade();
        let whole_word = match_case.clone();
        let regex = match_case.clone();

        div()
            .flex()
            .gap_1()
            .child(
                Button::new("match-case-toggle")
                    .xsmall()
                    .label("Aa")
                    .accessibility_label(tr!("search.match_case"))
                    .tooltip(tr!("search.match_case"))
                    .selected(self.match_case)
                    .on_click(move |_, _, cx| {
                        let _ = match_case.update(cx, |this, cx| {
                            this.match_case = !this.match_case;
                            cx.notify();
                        });
                    }),
            )
            .child(
                Button::new("whole-word-toggle")
                    .xsmall()
                    .label("ab")
                    .accessibility_label(tr!("search.whole_word"))
                    .tooltip(tr!("search.whole_word"))
                    .selected(self.whole_word)
                    .on_click(move |_, _, cx| {
                        let _ = whole_word.update(cx, |this, cx| {
                            this.whole_word = !this.whole_word;
                            cx.notify();
                        });
                    }),
            )
            .child(
                Button::new("regex-toggle")
                    .xsmall()
                    .label(".*")
                    .accessibility_label(tr!("search.regex"))
                    .tooltip(tr!("search.regex"))
                    .selected(self.regex)
                    .on_click(move |_, _, cx| {
                        let _ = regex.update(cx, |this, cx| {
                            this.regex = !this.regex;
                            cx.notify();
                        });
                    }),
            )
    }

    fn render_search_kinds(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let buttons = [
            (SearchKind::Text, tr!("search.kind.text")),
            (SearchKind::ImageDescription, tr!("search.kind.image")),
            (SearchKind::SimilarImage, tr!("search.kind.similar_image")),
            (SearchKind::AudioDescription, tr!("search.kind.audio")),
            (SearchKind::SimilarAudio, tr!("search.kind.similar_audio")),
            (SearchKind::VideoDescription, tr!("search.kind.video")),
            (SearchKind::Hybrid, tr!("search.kind.mixed")),
        ]
        .into_iter()
        .map(|(kind, label)| {
            let workspace = cx.entity().downgrade();
            Button::new(format!("search-kind-{kind:?}"))
                .xsmall()
                .label(label)
                .selected(self.search_kind == kind)
                .on_click(move |_, _, cx| {
                    let _ = workspace.update(cx, |this, cx| {
                        this.set_search_kind(kind, cx);
                    });
                })
                .into_any_element()
        })
        .collect::<Vec<_>>();
        let choose_workspace = cx.entity().downgrade();
        let clear_workspace = cx.entity().downgrade();
        let audio_mode = matches!(
            self.search_kind,
            SearchKind::AudioDescription | SearchKind::SimilarAudio
        );
        let media_label = self.query_media.as_ref().map(|media| match media {
            QueryMedia::Image(path) | QueryMedia::Audio(path) | QueryMedia::Video(path) => path
                .file_name()
                .and_then(|name| name.to_str())
                .map_or_else(|| tr!("search.sample_media"), str::to_owned),
        });

        div()
            .v_flex()
            .gap_1()
            .child(div().h_flex().gap_1().children(buttons))
            .when(
                matches!(
                    self.search_kind,
                    SearchKind::ImageDescription
                        | SearchKind::SimilarImage
                        | SearchKind::AudioDescription
                        | SearchKind::SimilarAudio
                ),
                |this| {
                    this.child(
                        div()
                            .h_flex()
                            .gap_2()
                            .child(
                                Button::new("choose-image-query")
                                    .xsmall()
                                    .label(if audio_mode {
                                        tr!("search.choose_audio")
                                    } else {
                                        tr!("search.choose_image")
                                    })
                                    .on_click(move |_, _, cx| {
                                        let _ = choose_workspace.update(cx, |this, cx| {
                                            if audio_mode {
                                                this.choose_audio_query(cx);
                                            } else {
                                                this.choose_image_query(cx);
                                            }
                                        });
                                    }),
                            )
                            .when_some(media_label, |this, label| {
                                this.child(
                                    div()
                                        .flex_1()
                                        .truncate()
                                        .text_xs()
                                        .text_color(theme::muted_foreground())
                                        .child(label),
                                )
                                .child(
                                    Button::new("clear-image-query")
                                        .ghost()
                                        .xsmall()
                                        .label(tr!("common.clear"))
                                        .on_click(move |_, _, cx| {
                                            let _ = clear_workspace.update(cx, |this, cx| {
                                                this.query_media = None;
                                                cx.notify();
                                            });
                                        }),
                                )
                            }),
                    )
                },
            )
    }

    fn render_index_status(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let workspace = cx.entity().downgrade();
        let (label, color) = match &self.index_phase {
            IndexPhase::NotBuilt => (tr!("status.index_not_built"), theme::muted_foreground()),
            IndexPhase::Building => (tr!("status.index_building"), theme::warning()),
            IndexPhase::Ready(stats) => (
                tr!(
                    "status.index_summary",
                    state = tr!("status.index_ready"),
                    documents = stats.documents,
                    revision = stats.revision
                ),
                theme::success(),
            ),
            IndexPhase::Stale => (tr!("status.index_stale"), theme::warning()),
            IndexPhase::Failed(error) => (error.clone(), theme::danger()),
        };
        let build_label = if matches!(self.index_phase, IndexPhase::Ready(_) | IndexPhase::Stale) {
            tr!("status.rebuild_index")
        } else {
            tr!("status.build_index")
        };

        div()
            .h_flex()
            .gap_2()
            .child(
                div()
                    .flex_1()
                    .truncate()
                    .text_xs()
                    .text_color(color)
                    .child(label),
            )
            .child(
                Button::new("build-index")
                    .xsmall()
                    .label(build_label)
                    .disabled(matches!(self.index_phase, IndexPhase::Building))
                    .on_click(move |_, window, cx| {
                        let _ = workspace.update(cx, |this, cx| {
                            this.build_index(&BuildIndex, window, cx);
                        });
                    }),
            )
    }

    fn render_editor(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let tabs = self
            .tabs
            .iter()
            .enumerate()
            .map(|(index, tab)| {
                let workspace = cx.entity().downgrade();
                let close_workspace = workspace.clone();
                let left_workspace = workspace.clone();
                let right_workspace = workspace.clone();
                let all_workspace = workspace.clone();
                let tab_count = self.tabs.len();
                let active = self.active_tab == Some(index);
                let tab_id = format!("document-tab-{}", tab.document_id);
                let close_id = format!("close-tab-{}", tab.document_id);
                let full_path = tab.path.display().to_string();
                let file_name = tab
                    .path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("file")
                    .to_owned();
                div()
                    .h_full()
                    .min_w(px(168.))
                    .max_w(px(320.))
                    .flex_shrink_0()
                    .px_3()
                    .flex()
                    .items_center()
                    .gap_2()
                    .border_r_1()
                    .border_color(theme::panel_border())
                    .bg(if active {
                        theme::editor()
                    } else {
                        theme::titlebar()
                    })
                    .text_sm()
                    .font_family(theme::UI_FONT_FAMILY)
                    .text_color(if active {
                        theme::foreground()
                    } else {
                        theme::muted_foreground()
                    })
                    .id(tab_id)
                    .cursor_pointer()
                    .tooltip(move |_, cx| {
                        cx.new(|_| Tooltip::new(full_path.clone()).max_w(px(520.)))
                            .into()
                    })
                    .on_click(move |_, _, cx| {
                        let _ = workspace.update(cx, |this, cx| {
                            this.activate_tab(index, cx);
                        });
                    })
                    .child(div().flex_1().min_w(px(0.)).truncate().child(file_name))
                    .child(
                        Button::new(close_id)
                            .ghost()
                            .xsmall()
                            .icon(IconName::Close)
                            .tooltip(tr!("tooltip.close_tab"))
                            .on_click(move |_, _, cx| {
                                let _ = close_workspace.update(cx, |this, cx| {
                                    this.close_tab(index, cx);
                                });
                            }),
                    )
                    .observe()
                    .context_menu(move |menu, _, _| {
                        let left_workspace = left_workspace.clone();
                        let right_workspace = right_workspace.clone();
                        let all_workspace = all_workspace.clone();
                        menu.item(
                            PopupMenuItem::new(tr!("tabs.close_left"))
                                .disabled(index == 0)
                                .on_click(move |_, _, cx| {
                                    let _ = left_workspace.update(cx, |this, cx| {
                                        this.close_tabs_to_left(index, cx);
                                    });
                                }),
                        )
                        .item(
                            PopupMenuItem::new(tr!("tabs.close_right"))
                                .disabled(index + 1 >= tab_count)
                                .on_click(move |_, _, cx| {
                                    let _ = right_workspace.update(cx, |this, cx| {
                                        this.close_tabs_to_right(index, cx);
                                    });
                                }),
                        )
                        .separator()
                        .item(
                            PopupMenuItem::new(tr!("tabs.close_all")).on_click(move |_, _, cx| {
                                let _ = all_workspace.update(cx, |this, cx| {
                                    this.close_all_tabs(cx);
                                });
                            }),
                        )
                    })
                    .into_any_element()
            })
            .collect::<Vec<_>>();
        let content = self
            .active_tab
            .and_then(|index| self.tabs.get(index).cloned())
            .map_or_else(
                || self.render_empty_editor().into_any_element(),
                |tab| self.render_document_content(tab, cx),
            );

        div()
            .flex_1()
            .h_full()
            .min_w(px(0.))
            .flex()
            .flex_col()
            .bg(theme::editor())
            .child(
                div()
                    .id("tab-bar")
                    .h(px(34.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .track_scroll(&self.tabs_scroll)
                    .overflow_x_scroll()
                    .border_b_1()
                    .border_color(theme::panel_border())
                    .observe()
                    .on_scroll(
                        cx.listener(move |this, event: &gpui_kit::ScrollEvent, _, cx| {
                            let delta = event.delta.pixel_delta(px(24.));
                            if delta.x != px(0.) || delta.y == px(0.) {
                                return;
                            }
                            let current = this.tabs_scroll.offset();
                            let max_x = this.tabs_scroll.max_offset().x.min(px(0.));
                            this.tabs_scroll.set_offset(point(
                                (current.x + delta.y).clamp(max_x, px(0.)),
                                px(0.),
                            ));
                            cx.notify();
                        }),
                    )
                    .children(tabs),
            )
            .child(content)
    }

    fn render_empty_editor(&self) -> impl IntoElement {
        div()
            .size_full()
            .v_flex()
            .items_center()
            .justify_center()
            .gap_3()
            .text_color(theme::muted_foreground())
            .child(
                div()
                    .text_2xl()
                    .text_color(theme::foreground())
                    .child(i18n::APP_TITLE),
            )
            .child(tr!("empty.open_hint"))
            .child(
                div()
                    .h_flex()
                    .gap_2()
                    .text_xs()
                    .child(tr!("search.shortcut_search"))
                    .child(tr!("search.shortcut_open_folder")),
            )
    }

    fn render_document_content(
        &self,
        tab: DocumentTab,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let highlight_query = self
            .active_query
            .clone()
            .and_then(|query| CompiledQuery::compile(query).ok());
        let selected_page = match tab.selected.as_ref().map(|selected| selected.location) {
            Some(MatchLocation::PdfPage { page, .. })
            | Some(MatchLocation::OfficePage { page, .. }) => page,
            _ => tab.active_page,
        };
        let page = tab
            .document
            .pages
            .iter()
            .find(|page| page.page_number == selected_page)
            .or_else(|| tab.document.pages.first());

        match tab.document.viewer {
            ViewerKind::Image => {
                let selected = tab.selected.clone();
                let copy_workspace = cx.entity().downgrade();
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .v_flex()
                    .track_focus(&self.viewer_focus)
                    .key_context("DocumentViewer")
                    .on_action(cx.listener(Self::copy_selection))
                    .on_action(cx.listener(Self::select_all_viewer))
                    .bg(theme::editor())
                    .child(
                        div()
                            .h(px(36.))
                            .px_3()
                            .h_flex()
                            .gap_3()
                            .border_b_1()
                            .border_color(theme::panel_border())
                            .text_xs()
                            .text_color(theme::muted_foreground())
                            .child(tab.relative_path.clone())
                            .child("OCR")
                            .when_some(selected, |this, selected| {
                                this.child(tr!("status.line_number", line = selected.line_number))
                            })
                            .child(div().flex_1())
                            .child(
                                Button::new("copy-image")
                                    .ghost()
                                    .xsmall()
                                    .icon(IconName::Copy)
                                    .tooltip(tr!("tooltip.copy_image"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.copy_active_selection(window, cx);
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .id("image-viewer-image")
                            .observe()
                            .flex_1()
                            .min_h(px(0.))
                            .p_6()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, window, cx| {
                                    window.focus(&this.viewer_focus, cx);
                                    cx.notify();
                                }),
                            )
                            .child(tab.image_frame.clone().map_or_else(
                                || {
                                    img(tab.path.clone())
                                        .object_fit(ObjectFit::Contain)
                                        .size_full()
                                        .into_any_element()
                                },
                                |frame| {
                                    img(ImageSource::Render(frame))
                                        .object_fit(ObjectFit::Contain)
                                        .size_full()
                                        .into_any_element()
                                },
                            )),
                    )
                    .context_menu(move |menu, _, _| {
                        let copy_workspace = copy_workspace.clone();
                        menu.item(PopupMenuItem::new(tr!("copy.action")).on_click(
                            move |_, window, cx| {
                                let _ = copy_workspace.update(cx, |this, cx| {
                                    this.copy_active_selection(window, cx);
                                });
                            },
                        ))
                    })
                    .into_any_element()
            }
            ViewerKind::Audio | ViewerKind::Video => {
                self.render_media_viewer(tab, cx).into_any_element()
            }
            ViewerKind::Table => self.render_table_viewer(&tab, page, highlight_query.as_ref(), cx),
            ViewerKind::Pdf | ViewerKind::Office => {
                let page_number = page.map_or(1, |page| page.page_number);
                let total_pages = tab.document.pages.len().max(1);
                let (paper_width, paper_height) = page.map_or_else(
                    || page_display_size(612.0, 792.0, tab.zoom),
                    |page| page_display_size(page.width, page.height, tab.zoom),
                );
                let workspace_previous = cx.entity().downgrade();
                let workspace_next = cx.entity().downgrade();
                let workspace_zoom_out = cx.entity().downgrade();
                let workspace_zoom_in = cx.entity().downgrade();
                let copy_workspace = cx.entity().downgrade();
                let select_workspace = cx.entity().downgrade();
                let tab_index = self.active_tab;
                let external_path = tab.path.clone();
                let dark = theme::is_dark();
                let has_rendered_image =
                    tab.page_image
                        .as_ref()
                        .is_some_and(|(rendered_page, rendered_dark, _)| {
                            *rendered_page == page_number && *rendered_dark == dark
                        });
                let object_overlays =
                    render_page_selection_overlays(&tab, paper_width, paper_height);
                let page_interaction: Option<gpui_kit::AnyElement> =
                    has_rendered_image.then(|| {
                        let pointer_prepaint = self.page_pointer.clone();
                        let pointer_down = self.page_pointer.clone();
                        let pointer_move = self.page_pointer.clone();
                        let workspace_down = cx.entity().downgrade();
                        let workspace_move = cx.entity().downgrade();
                        let workspace_up = cx.entity().downgrade();
                        let focus_down = self.viewer_focus.clone();
                        let document_id_down = tab.document_id.clone();
                        let document_id_move = tab.document_id.clone();
                        let document_id_up = tab.document_id.clone();
                        div()
                            .id(format!(
                                "page-object-layer-{}-{page_number}",
                                tab.document_id
                            ))
                            .absolute()
                            .left_0()
                            .top_0()
                            .size_full()
                            .cursor_pointer()
                            .on_prepaint(move |bounds, _, cx| {
                                pointer_prepaint.update(cx, |state, _| state.bounds = bounds);
                            })
                            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                                window.focus(&focus_down, cx);
                                let Some((x, y)) =
                                    pointer_normalized(&pointer_down, event.position, cx)
                                else {
                                    return;
                                };
                                let additive = event.modifiers.shift
                                    || event.modifiers.control
                                    || event.modifiers.platform;
                                let _ = workspace_down.update(cx, |this, cx| {
                                    this.page_pointer_down(&document_id_down, x, y, additive, cx);
                                });
                            })
                            .on_mouse_move(move |event, _, cx| {
                                if event.pressed_button != Some(MouseButton::Left) {
                                    return;
                                }
                                let Some((x, y)) =
                                    pointer_normalized(&pointer_move, event.position, cx)
                                else {
                                    return;
                                };
                                let _ = workspace_move.update(cx, |this, cx| {
                                    this.page_pointer_move(&document_id_move, x, y, cx);
                                });
                            })
                            .on_mouse_up(MouseButton::Left, move |_, _, cx| {
                                let _ = workspace_up.update(cx, |this, cx| {
                                    this.page_pointer_up(&document_id_up, cx);
                                });
                            })
                            .observe()
                            .into_any_element()
                    });
                let paper_content: gpui_kit::AnyElement =
                    if let Some((rendered_page, rendered_dark, image)) = tab
                        .page_image
                        .as_ref()
                        .filter(|(rendered_page, rendered_dark, _)| {
                            *rendered_page == page_number && *rendered_dark == dark
                        })
                    {
                        let _ = (rendered_page, rendered_dark);
                        div()
                            .id(format!(
                                "rendered-page-image-{}-{page_number}",
                                tab.document_id
                            ))
                            .observe()
                            .size_full()
                            .child(
                                img(ImageSource::Render(image.clone()))
                                    .object_fit(ObjectFit::Contain)
                                    .size_full(),
                            )
                            .into_any_element()
                    } else if let Some(error) = tab.render_error.clone() {
                        let text = page.map(|page| page.text.clone()).unwrap_or_default();
                        let lines =
                            render_page_lines(&text, &tab, page_number, highlight_query.as_ref());
                        div()
                            .v_flex()
                            .child(
                                div()
                                    .pb_3()
                                    .text_xs()
                                    .text_color(theme::warning())
                                    .child(tr!("status.page_render_fallback", error = error)),
                            )
                            .children(lines)
                            .into_any_element()
                    } else {
                        div()
                            .size_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap_2()
                            .text_color(theme::muted_foreground())
                            .child(Spinner::new().xsmall())
                            .child(tr!("status.page_rendering"))
                            .into_any_element()
                    };
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .min_h(px(0.))
                    .v_flex()
                    .track_focus(&self.viewer_focus)
                    .key_context("DocumentViewer")
                    .on_action(cx.listener(Self::copy_selection))
                    .on_action(cx.listener(Self::select_all_viewer))
                    .child(
                        div()
                            .h(px(36.))
                            .px_3()
                            .h_flex()
                            .gap_2()
                            .border_b_1()
                            .border_color(theme::panel_border())
                            .text_xs()
                            .text_color(theme::muted_foreground())
                            .child(
                                Button::new("page-previous")
                                    .ghost()
                                    .xsmall()
                                    .label("−")
                                    .on_click(move |_, _, cx| {
                                        let _ = workspace_previous.update(cx, |this, cx| {
                                            this.change_page(tab_index, false, cx);
                                        });
                                    }),
                            )
                            .child(format!("{page_number} / {total_pages}"))
                            .child(
                                Button::new("page-next")
                                    .ghost()
                                    .xsmall()
                                    .label("+")
                                    .on_click(move |_, _, cx| {
                                        let _ = workspace_next.update(cx, |this, cx| {
                                            this.change_page(tab_index, true, cx);
                                        });
                                    }),
                            )
                            .child(
                                Button::new("zoom-out")
                                    .ghost()
                                    .xsmall()
                                    .label("−")
                                    .on_click(move |_, _, cx| {
                                        let _ = workspace_zoom_out.update(cx, |this, cx| {
                                            this.change_zoom(tab_index, -0.1, cx);
                                        });
                                    }),
                            )
                            .child(format!("{:.0}%", tab.zoom * 100.0))
                            .child(Button::new("zoom-in").ghost().xsmall().label("+").on_click(
                                move |_, _, cx| {
                                    let _ = workspace_zoom_in.update(cx, |this, cx| {
                                        this.change_zoom(tab_index, 0.1, cx);
                                    });
                                },
                            ))
                            .child(div().flex_1())
                            .when(!tab.selected_page_objects.is_empty(), |this| {
                                this.child(div().id("page-selection-count").observe().child(tr!(
                                    "viewer.selection_count",
                                    count = tab.selected_page_objects.len()
                                )))
                            })
                            .child(
                                Button::new("copy-page-selection")
                                    .ghost()
                                    .xsmall()
                                    .icon(IconName::Copy)
                                    .tooltip(tr!("tooltip.copy_selection"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.copy_active_selection(window, cx);
                                    })),
                            )
                            .child(if matches!(tab.document.viewer, ViewerKind::Pdf) {
                                tr!("viewer.pdf_page")
                            } else {
                                tr!("viewer.office_page")
                            })
                            .child(
                                Button::new("open-document-external")
                                    .ghost()
                                    .xsmall()
                                    .label(tr!("viewer.system_open"))
                                    .on_click(move |_, _, _| {
                                        let _ = open::that(&external_path);
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .id(format!("page-viewer-{}", tab.document_id))
                            .flex_1()
                            .min_w(px(0.))
                            .min_h(px(0.))
                            .w_full()
                            .self_start()
                            .overflow_scrollbar()
                            .id(format!("page-scroll-{}-{page_number}", tab.document_id))
                            .p_6()
                            .child(
                                div()
                                    .id(format!("page-paper-{}", tab.document_id))
                                    .observe()
                                    .mx_auto()
                                    .relative()
                                    .w(px(paper_width))
                                    .when(
                                        has_rendered_image || tab.render_error.is_none(),
                                        |this| this.h(px(paper_height)),
                                    )
                                    .when(
                                        !has_rendered_image && tab.render_error.is_some(),
                                        |this| this.min_h(px(paper_height)).p_8(),
                                    )
                                    .bg(theme::paper())
                                    .border_1()
                                    .border_color(theme::panel_border())
                                    .text_color(theme::paper_text())
                                    .font_family(theme::UI_FONT_FAMILY)
                                    .text_sm()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, window, cx| {
                                            window.focus(&this.viewer_focus, cx);
                                        }),
                                    )
                                    .child(paper_content)
                                    .children(object_overlays)
                                    .when_some(page_interaction, |this, layer| this.child(layer)),
                            ),
                    )
                    .context_menu(move |menu, _, _| {
                        let copy_workspace = copy_workspace.clone();
                        let select_workspace = select_workspace.clone();
                        menu.item(PopupMenuItem::new(tr!("copy.action")).on_click(
                            move |_, window, cx| {
                                let _ = copy_workspace.update(cx, |this, cx| {
                                    this.copy_active_selection(window, cx);
                                });
                            },
                        ))
                        .item(
                            PopupMenuItem::new(tr!("viewer.select_all")).on_click(
                                move |_, window, cx| {
                                    let _ = select_workspace.update(cx, |this, cx| {
                                        this.select_all_active_viewer(window, cx);
                                    });
                                },
                            ),
                        )
                    })
                    .into_any_element()
            }
            ViewerKind::Text => {
                let text = page.map(|page| page.text.clone()).unwrap_or_default();
                let copy_workspace = cx.entity().downgrade();
                let select_workspace = cx.entity().downgrade();
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .id(format!("text-viewer-{}", tab.document_id))
                    .v_flex()
                    .on_action(cx.listener(Self::copy_selection))
                    .bg(theme::editor())
                    .child(
                        div()
                            .h(px(36.))
                            .px_3()
                            .h_flex()
                            .gap_3()
                            .border_b_1()
                            .border_color(theme::panel_border())
                            .text_xs()
                            .text_color(theme::muted_foreground())
                            .child(tab.relative_path.clone())
                            .when_some(
                                tab.selected.as_ref().map(|selected| selected.line_number),
                                |this, line| this.child(tr!("status.line_number", line = line)),
                            )
                            .child(div().flex_1())
                            .child(
                                Button::new("copy-text")
                                    .ghost()
                                    .xsmall()
                                    .icon(IconName::Copy)
                                    .tooltip(tr!("tooltip.copy_text"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.copy_active_selection(window, cx);
                                    })),
                            ),
                    )
                    .child(if let Some(view) = tab.text_view.clone() {
                        if let Some(highlighter) = tab.text_highlighter.clone() {
                            div()
                                .id(format!("text-viewer-content-{}", tab.document_id))
                                .flex_1()
                                .min_h(px(0.))
                                .child(
                                    TextView::new(&view)
                                        .selectable(true)
                                        .scrollable(true)
                                        .shared_code_block_highlighter(highlighter)
                                        .size_full()
                                        .bg(theme::editor())
                                        .text_color(theme::foreground()),
                                )
                                .observe()
                                .into_any_element()
                        } else {
                            div()
                                .id(format!("text-viewer-content-{}", tab.document_id))
                                .flex_1()
                                .min_h(px(0.))
                                .child(
                                    TextView::new(&view)
                                        .selectable(true)
                                        .scrollable(true)
                                        .size_full()
                                        .bg(theme::editor())
                                        .text_color(theme::foreground()),
                                )
                                .observe()
                                .into_any_element()
                        }
                    } else {
                        let lines = render_text_lines(&text, &tab, highlight_query.as_ref());
                        div()
                            .flex_1()
                            .min_h(px(0.))
                            .overflow_y_scrollbar()
                            .font_family("monospace")
                            .text_sm()
                            .children(lines)
                            .into_any_element()
                    })
                    .context_menu(move |menu, _, _| {
                        let copy_workspace = copy_workspace.clone();
                        let select_workspace = select_workspace.clone();
                        menu.item(PopupMenuItem::new(tr!("copy.action")).on_click(
                            move |_, window, cx| {
                                let _ = copy_workspace.update(cx, |this, cx| {
                                    this.copy_active_selection(window, cx);
                                });
                            },
                        ))
                        .item(
                            PopupMenuItem::new(tr!("viewer.select_all")).on_click(
                                move |_, window, cx| {
                                    let _ = select_workspace.update(cx, |this, cx| {
                                        this.select_all_active_viewer(window, cx);
                                    });
                                },
                            ),
                        )
                    })
                    .into_any_element()
            }
            ViewerKind::Unsupported => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(theme::muted_foreground())
                .child(tr!("status.viewer_unavailable"))
                .into_any_element(),
        }
    }

    fn render_media_viewer(&self, tab: DocumentTab, cx: &mut Context<Self>) -> impl IntoElement {
        let selected_range = tab.selected.as_ref().and_then(|selected| {
            if let MatchLocation::MediaRange { start_ms, end_ms } = selected.location {
                Some((start_ms, end_ms))
            } else {
                None
            }
        });
        let title = if matches!(tab.document.viewer, ViewerKind::Audio) {
            tr!("viewer.audio_content")
        } else {
            tr!("viewer.video_content")
        };
        let external_path = tab.path.clone();
        let duration_ms = tab.media_duration_ms;
        let progress = duration_ms
            .filter(|duration| *duration > 0)
            .map_or(0.0, |duration| {
                (tab.media_position_ms as f32 / duration as f32).clamp(0.0, 1.0)
            });
        let is_video = tab.document.viewer == ViewerKind::Video;
        let toggle_document_id = tab.document_id.clone();
        let restart_document_id = tab.document_id.clone();
        let surface_document_id = tab.document_id.clone();
        let progress_document_id = tab.document_id.clone();
        let progress_state = tab.media_seek.clone();
        let toggle_workspace = cx.entity().downgrade();
        let restart_workspace = cx.entity().downgrade();
        let surface_workspace = cx.entity().downgrade();
        let progress_workspace = cx.entity().downgrade();
        let segments = tab.document.media_segments.clone();
        let segment_document_id = tab.document_id.clone();
        let current_position = tab.media_position_ms;
        let copy_workspace = cx.entity().downgrade();
        div()
            .flex_1()
            .min_h(px(0.))
            .v_flex()
            .track_focus(&self.viewer_focus)
            .key_context("DocumentViewer")
            .on_action(cx.listener(Self::copy_selection))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    window.focus(&this.viewer_focus, cx);
                }),
            )
            .child(
                div()
                    .h(px(36.))
                    .px_3()
                    .h_flex()
                    .gap_3()
                    .border_b_1()
                    .border_color(theme::panel_border())
                    .text_xs()
                    .text_color(theme::muted_foreground())
                    .child(title)
                    .child(tab.relative_path.clone())
                    .when_some(selected_range, |this, (start, end)| {
                        this.child(format!(
                            "{} - {}",
                            format_timecode(start),
                            format_timecode(end)
                        ))
                    })
                    .child(div().flex_1())
                    .child(
                        Button::new("copy-media")
                            .ghost()
                            .xsmall()
                            .icon(IconName::Copy)
                            .tooltip(tr!("tooltip.copy_selection"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.copy_active_selection(window, cx);
                            })),
                    )
                    .child(
                        Button::new("open-media-external")
                            .ghost()
                            .xsmall()
                            .label(tr!("viewer.system_player"))
                            .on_click(move |_, _, _| {
                                let _ = open::that(&external_path);
                            }),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .v_flex()
                    .items_center()
                    .gap_3()
                    .bg(theme::editor())
                    .p_4()
                    .child(
                        div()
                            .id(format!("media-surface-{}", tab.document_id))
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                let _ = surface_workspace.update(cx, |this, cx| {
                                    this.toggle_media_playback(surface_document_id.clone(), cx);
                                });
                            })
                            .flex_1()
                            .w_full()
                            .min_h(px(180.))
                            .max_h(px(460.))
                            .rounded_lg()
                            .border_1()
                            .border_color(theme::panel_border())
                            .flex()
                            .items_center()
                            .justify_center()
                            .overflow_hidden()
                            .text_3xl()
                            .text_color(theme::muted_foreground())
                            .child(if is_video {
                                tab.video_frame.clone().map_or_else(
                                    || {
                                        div()
                                            .id("video-frame")
                                            .observe()
                                            .aria_label("frame pending")
                                            .child("▶")
                                            .into_any_element()
                                    },
                                    |frame| {
                                        div()
                                            .id("video-frame")
                                            .observe()
                                            .aria_label("frame ready")
                                            .size_full()
                                            .child(
                                                img(ImageSource::Render(frame))
                                                    .object_fit(ObjectFit::Contain)
                                                    .size_full(),
                                            )
                                            .into_any_element()
                                    },
                                )
                            } else {
                                div()
                                    .v_flex()
                                    .items_center()
                                    .gap_2()
                                    .child("♫")
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_family(theme::UI_FONT_FAMILY)
                                            .child(tr!("viewer.local_audio_playback")),
                                    )
                                    .into_any_element()
                            })
                            .observe(),
                    )
                    .child(
                        div()
                            .w_full()
                            .max_w(px(900.))
                            .v_flex()
                            .gap_2()
                            .child(
                                div()
                                    .h_flex()
                                    .gap_2()
                                    .child(
                                        Button::new("media-toggle")
                                            .label(if tab.media_playing {
                                                tr!("common.pause")
                                            } else {
                                                tr!("common.play")
                                            })
                                            .on_click(move |_, _, cx| {
                                                let document_id = toggle_document_id.clone();
                                                let _ = toggle_workspace.update(cx, |this, cx| {
                                                    this.toggle_media_playback(document_id, cx);
                                                });
                                            }),
                                    )
                                    .child(
                                        Button::new("media-restart")
                                            .ghost()
                                            .label(tr!("common.restart"))
                                            .on_click(move |_, _, cx| {
                                                let document_id = restart_document_id.clone();
                                                let _ = restart_workspace.update(cx, |this, cx| {
                                                    this.seek_media_position(document_id, 0, cx);
                                                });
                                            }),
                                    )
                                    .child(div().flex_1())
                                    .child(
                                        div()
                                            .id("media-position")
                                            .observe()
                                            .aria_label(format!(
                                                "{} / {}",
                                                format_timecode(tab.media_position_ms),
                                                duration_ms.map_or_else(
                                                    || "--:--".to_owned(),
                                                    format_timecode
                                                )
                                            ))
                                            .child(format!(
                                                "{} / {}",
                                                format_timecode(tab.media_position_ms),
                                                duration_ms.map_or_else(
                                                    || "--:--".to_owned(),
                                                    format_timecode
                                                )
                                            )),
                                    ),
                            )
                            .child(
                                div()
                                    .id(format!("media-progress-{progress_document_id}"))
                                    .h(px(16.))
                                    .w_full()
                                    .flex()
                                    .items_center()
                                    .cursor_pointer()
                                    .when_some(progress_state.clone(), |this, seek_state| {
                                        let paint_state = seek_state.clone();
                                        let down_state = seek_state.clone();
                                        let move_state = seek_state.clone();
                                        let up_state = seek_state;
                                        let down_workspace = progress_workspace.clone();
                                        let move_workspace = progress_workspace.clone();
                                        let up_workspace = progress_workspace;
                                        let down_document_id = progress_document_id.clone();
                                        let move_document_id = progress_document_id.clone();
                                        let up_document_id = progress_document_id;
                                        this.on_prepaint(move |bounds, _, cx| {
                                            paint_state.update(cx, |state, _| {
                                                state.bounds = bounds;
                                            });
                                        })
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            move |event: &gpui_kit::MouseDownEvent,
                                                  _,
                                                  cx: &mut gpui_kit::App| {
                                                let Some(ratio) = media_pointer_ratio(
                                                    &down_state,
                                                    event.position,
                                                    cx,
                                                ) else {
                                                    return;
                                                };
                                                let document_id = down_document_id.clone();
                                                let _ = down_workspace.update(cx, |this, cx| {
                                                    this.begin_media_seek(
                                                        document_id,
                                                        ratio,
                                                        cx,
                                                    );
                                                });
                                            },
                                        )
                                        .on_mouse_move(
                                            move |event: &gpui_kit::MouseMoveEvent,
                                                  _,
                                                  cx: &mut gpui_kit::App| {
                                                if event.pressed_button != Some(MouseButton::Left) {
                                                    return;
                                                }
                                                let Some(ratio) = media_pointer_ratio(
                                                    &move_state,
                                                    event.position,
                                                    cx,
                                                ) else {
                                                    return;
                                                };
                                                let document_id = move_document_id.clone();
                                                let _ = move_workspace.update(cx, |this, cx| {
                                                    this.update_media_seek(
                                                        &document_id,
                                                        ratio,
                                                        cx,
                                                    );
                                                });
                                            },
                                        )
                                        .on_mouse_up(
                                            MouseButton::Left,
                                            move |event: &gpui_kit::MouseUpEvent,
                                                  _,
                                                  cx: &mut gpui_kit::App| {
                                                let Some(ratio) = media_pointer_ratio(
                                                    &up_state,
                                                    event.position,
                                                    cx,
                                                ) else {
                                                    return;
                                                };
                                                let document_id = up_document_id.clone();
                                                let _ = up_workspace.update(cx, |this, cx| {
                                                    this.finish_media_seek(
                                                        document_id,
                                                        ratio,
                                                        cx,
                                                    );
                                                });
                                            },
                                        )
                                    })
                                    .child(
                                        div()
                                            .h(px(5.))
                                            .w_full()
                                            .rounded_full()
                                            .overflow_hidden()
                                            .bg(theme::hover())
                                            .child(
                                                div()
                                                    .h_full()
                                                    .w(relative(progress))
                                                    .bg(theme::accent()),
                                            ),
                                    )
                                    .observe(),
                            )
                            .when_some(tab.media_error.clone(), |this, error| {
                                this.child(
                                    div()
                                        .id("media-error")
                                        .observe()
                                        .aria_label(error.clone())
                                        .rounded_md()
                                        .border_1()
                                        .border_color(theme::danger())
                                        .p_2()
                                        .text_xs()
                                        .text_color(theme::danger())
                                        .child(error),
                                )
                            }),
                    )
                    .child(
                        div()
                            .w_full()
                            .max_w(px(900.))
                            .flex_1()
                            .min_h(px(0.))
                            .v_flex()
                            .gap_1()
                            .overflow_y_scrollbar()
                            .children(segments.into_iter().map(|segment| {
                                let seek_workspace = cx.entity().downgrade();
                                let document_id = segment_document_id.clone();
                                let segment_start = segment.start_ms;
                                let segment_end = segment.end_ms;
                                let active = current_position >= segment_start
                                    && (current_position < segment_end || segment_end == 0)
                                    || selected_range
                                        .is_some_and(|(start, _)| segment_start == start);
                                div()
                                    .w_full()
                                    .px_3()
                                    .py_2()
                                    .rounded_md()
                                    .bg(if active {
                                        theme::current_match()
                                    } else {
                                        theme::sidebar()
                                    })
                                    .text_color(if active {
                                        theme::current_match_text()
                                    } else {
                                        theme::foreground()
                                    })
                                    .text_sm()
                                    .cursor_pointer()
                                    .id(format!("media-segment-{}-{segment_start}", document_id))
                                    .on_click(move |_, _, cx| {
                                        let document_id = document_id.clone();
                                        let _ = seek_workspace.update(cx, |this, cx| {
                                            this.seek_media_position(
                                                document_id,
                                                segment_start,
                                                cx,
                                            );
                                        });
                                    })
                                    .child(format!(
                                        "{}  {}",
                                        format_timecode(segment.start_ms),
                                        segment.text.replace('\n', " ")
                                    ))
                                    .into_any_element()
                            })),
                    ),
            )
            .context_menu(move |menu, _, _| {
                let copy_workspace = copy_workspace.clone();
                menu.item(
                    PopupMenuItem::new(tr!("copy.action")).on_click(move |_, window, cx| {
                        let _ = copy_workspace.update(cx, |this, cx| {
                            this.copy_active_selection(window, cx);
                        });
                    }),
                )
            })
    }

    fn render_table_viewer(
        &self,
        tab: &DocumentTab,
        page: Option<&DocumentPage>,
        highlight_query: Option<&CompiledQuery>,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let page_number = page.map_or(1, |page| page.page_number);
        let total_pages = tab.document.pages.len().max(1);
        let workspace_previous = cx.entity().downgrade();
        let workspace_next = cx.entity().downgrade();
        let copy_workspace = cx.entity().downgrade();
        let select_workspace = cx.entity().downgrade();
        let tab_index = self.active_tab;
        let title = table_viewer_label(&tab.path);
        let structured = page.and_then(|page| page.table.as_ref());
        let sheet_name = structured.map(|table| table.name().to_owned());
        let geometry = table_hit_grid(page, &tab.table_column_widths, &tab.table_row_heights);
        let table_size = geometry
            .as_ref()
            .map(|geometry| {
                (
                    geometry.column_edges.last().copied().unwrap_or(320.0),
                    geometry.row_edges.last().copied().unwrap_or(160.0),
                )
            })
            .unwrap_or((320.0, 160.0));
        let selection_overlay = geometry
            .as_ref()
            .and_then(|geometry| render_table_selection_overlay(tab, geometry));
        let interaction_layer: Option<gpui_kit::AnyElement> = geometry.as_ref().map(|_| {
            let pointer_prepaint = self.table_pointer.clone();
            let pointer_down = self.table_pointer.clone();
            let pointer_move = self.table_pointer.clone();
            let workspace_down = cx.entity().downgrade();
            let workspace_move = cx.entity().downgrade();
            let workspace_up = cx.entity().downgrade();
            let focus_down = self.viewer_focus.clone();
            let document_id_down = tab.document_id.clone();
            let document_id_move = tab.document_id.clone();
            let document_id_up = tab.document_id.clone();
            div()
                .id(format!(
                    "table-interaction-{}-{page_number}",
                    tab.document_id
                ))
                .absolute()
                .left_0()
                .top_0()
                .w(px(table_size.0))
                .h(px(table_size.1))
                .cursor_pointer()
                .on_prepaint(move |bounds, _, cx| {
                    pointer_prepaint.update(cx, |state, _| state.bounds = bounds);
                })
                .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                    window.focus(&focus_down, cx);
                    let Some((x, y)) = pointer_local(&pointer_down, event.position, cx) else {
                        return;
                    };
                    let additive = event.modifiers.shift
                        || event.modifiers.control
                        || event.modifiers.platform;
                    let _ = workspace_down.update(cx, |this, cx| {
                        this.table_pointer_down(&document_id_down, x, y, additive, cx);
                    });
                })
                .on_mouse_move(move |event, _, cx| {
                    if event.pressed_button != Some(MouseButton::Left) {
                        return;
                    }
                    let Some((x, y)) = pointer_local(&pointer_move, event.position, cx) else {
                        return;
                    };
                    let _ = workspace_move.update(cx, |this, cx| {
                        this.table_pointer_move(&document_id_move, x, y, cx);
                    });
                })
                .on_mouse_up(MouseButton::Left, move |_, _, cx| {
                    let _ = workspace_up.update(cx, |this, cx| {
                        this.table_pointer_up(&document_id_up, cx);
                    });
                })
                .observe()
                .into_any_element()
        });
        let mut overlays = Vec::new();
        if let Some(selection_overlay) = selection_overlay {
            overlays.push(selection_overlay);
        }
        if let Some(interaction_layer) = interaction_layer {
            overlays.push(interaction_layer);
        }
        let content = if let Some(table) = structured {
            let grid =
                render_styled_table(table, &tab.document_id, geometry.as_ref(), highlight_query);
            let resize_handles = geometry
                .as_ref()
                .map(|geometry| self.render_table_resize_handles(tab, page_number, geometry, cx))
                .unwrap_or_default();
            table_scroll_content(
                tab,
                page_number,
                grid,
                table_size,
                TableScrollLayers {
                    overlays,
                    resize_handles,
                    resize_workspace: cx.entity().downgrade(),
                },
            )
        } else {
            let rows = render_plain_table_rows(page, geometry.as_ref(), highlight_query);
            table_scroll_content(
                tab,
                page_number,
                div().children(rows).into_any_element(),
                table_size,
                TableScrollLayers {
                    overlays,
                    resize_handles: Vec::new(),
                    resize_workspace: cx.entity().downgrade(),
                },
            )
        };
        let selection_count = tab
            .table_selection
            .zip(geometry.as_ref())
            .map(|(selection, geometry)| selection_cell_count(selection, geometry))
            .unwrap_or(0);

        div()
            .flex_1()
            .min_w(px(0.))
            .min_h(px(0.))
            .v_flex()
            .track_focus(&self.viewer_focus)
            .key_context("DocumentViewer")
            .on_action(cx.listener(Self::copy_selection))
            .on_action(cx.listener(Self::select_all_viewer))
            .bg(theme::editor())
            .child(
                div()
                    .h(px(36.))
                    .px_3()
                    .h_flex()
                    .gap_2()
                    .border_b_1()
                    .border_color(theme::panel_border())
                    .text_xs()
                    .text_color(theme::muted_foreground())
                    .child(
                        Button::new("table-page-previous")
                            .ghost()
                            .xsmall()
                            .label("−")
                            .on_click(move |_, _, cx| {
                                let _ = workspace_previous.update(cx, |this, cx| {
                                    this.change_page(tab_index, false, cx);
                                });
                            }),
                    )
                    .child(format!("{page_number} / {total_pages}"))
                    .child(
                        Button::new("table-page-next")
                            .ghost()
                            .xsmall()
                            .label("+")
                            .on_click(move |_, _, cx| {
                                let _ = workspace_next.update(cx, |this, cx| {
                                    this.change_page(tab_index, true, cx);
                                });
                            }),
                    )
                    .child(title)
                    .when_some(sheet_name, |this, name| {
                        this.child(
                            div()
                                .px_2()
                                .h(px(20.))
                                .max_w(px(240.))
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .rounded_md()
                                .bg(theme::selected_row())
                                .text_color(theme::foreground())
                                .child(name),
                        )
                    })
                    .child(div().flex_1())
                    .when(selection_count > 0, |this| {
                        this.child(
                            div()
                                .id("table-selection-count")
                                .observe()
                                .child(tr!("viewer.selection_count", count = selection_count)),
                        )
                    })
                    .child(
                        Button::new("copy-table-selection")
                            .ghost()
                            .xsmall()
                            .icon(IconName::Copy)
                            .tooltip(tr!("tooltip.copy_selection"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.copy_active_selection(window, cx);
                            })),
                    )
                    .child(tab.relative_path.clone()),
            )
            .child(content)
            .context_menu(move |menu, _, _| {
                let copy_workspace = copy_workspace.clone();
                let select_workspace = select_workspace.clone();
                menu.item(
                    PopupMenuItem::new(tr!("copy.action")).on_click(move |_, window, cx| {
                        let _ = copy_workspace.update(cx, |this, cx| {
                            this.copy_active_selection(window, cx);
                        });
                    }),
                )
                .item(PopupMenuItem::new(tr!("viewer.select_all")).on_click(
                    move |_, window, cx| {
                        let _ = select_workspace.update(cx, |this, cx| {
                            this.select_all_active_viewer(window, cx);
                        });
                    },
                ))
            })
            .into_any_element()
    }

    fn render_table_resize_handles(
        &self,
        tab: &DocumentTab,
        page_number: u32,
        geometry: &TableHitGrid,
        cx: &mut Context<Self>,
    ) -> Vec<gpui_kit::AnyElement> {
        let mut handles = Vec::new();
        let active = tab
            .table_resize_origin
            .filter(|origin| origin.page_number == page_number);
        let table_width = geometry.column_edges.last().copied().unwrap_or(0.0);
        for (position, column_index) in geometry.column_indices.iter().copied().enumerate() {
            let Some(&right_edge) = geometry.column_edges.get(position + 1) else {
                continue;
            };
            let Some(width) = geometry.column_width_at(position) else {
                continue;
            };
            let left = if position + 1 == geometry.column_indices.len() {
                (right_edge - TABLE_RESIZE_HANDLE_SIZE).max(0.0)
            } else {
                right_edge - TABLE_RESIZE_HANDLE_SIZE / 2.0
            }
            .min((table_width - TABLE_RESIZE_HANDLE_SIZE).max(0.0));
            let is_active = active.is_some_and(|origin| {
                origin.axis == TableResizeAxis::Column && origin.index == column_index
            });
            let focus_up = self.viewer_focus.clone();
            let focus_up_out = self.viewer_focus.clone();
            let workspace_down = cx.entity().downgrade();
            let workspace_up = cx.entity().downgrade();
            let workspace_up_out = cx.entity().downgrade();
            let document_id_down = tab.document_id.clone();
            let document_id_up = tab.document_id.clone();
            let document_id_up_out = tab.document_id.clone();
            let drag = TableResizeDrag {
                document_id: tab.document_id.clone(),
                page_number,
                axis: TableResizeAxis::Column,
                index: column_index,
            };
            handles.push(
                div()
                    .id(format!(
                        "table-column-resize-{}-{column_index}",
                        tab.document_id
                    ))
                    .observe()
                    .occlude()
                    .cursor_col_resize()
                    .aria_label(tr!("viewer.resize_column"))
                    .absolute()
                    .top_0()
                    .left(px(left))
                    .w(px(TABLE_RESIZE_HANDLE_SIZE))
                    .h(px(TABLE_COLUMN_HEADER_HEIGHT))
                    .when(is_active, |this| this.bg(theme::accent().opacity(0.28)))
                    .when(!is_active, |this| {
                        this.hover(|style| style.bg(theme::accent().opacity(0.16)))
                    })
                    .on_mouse_down(MouseButton::Left, move |event, _, cx| {
                        let document_id = document_id_down.clone();
                        let origin = TableResizeOrigin {
                            page_number,
                            axis: TableResizeAxis::Column,
                            index: column_index,
                            start_position: f32::from(event.position.x),
                            start_size: width,
                        };
                        let _ = workspace_down.update(cx, |this, _| {
                            this.begin_table_resize(&document_id, origin);
                        });
                    })
                    .on_drag(drag, |drag, _, _, cx| {
                        cx.stop_propagation();
                        cx.new(|_| drag.clone())
                    })
                    .on_mouse_up(MouseButton::Left, move |_, window, cx| {
                        window.focus(&focus_up, cx);
                        let document_id = document_id_up.clone();
                        let _ = workspace_up.update(cx, |this, cx| {
                            this.finish_table_resize(&document_id, cx);
                        });
                    })
                    .on_mouse_up_out(MouseButton::Left, move |_, window, cx| {
                        window.focus(&focus_up_out, cx);
                        let document_id = document_id_up_out.clone();
                        let _ = workspace_up_out.update(cx, |this, cx| {
                            this.finish_table_resize(&document_id, cx);
                        });
                    })
                    .into_any_element(),
            );
        }

        let table_height = geometry.row_edges.last().copied().unwrap_or(0.0);
        for (position, row_index) in geometry.row_indices.iter().copied().enumerate() {
            let Some(&bottom_edge) = geometry.row_edges.get(position + 1) else {
                continue;
            };
            let Some(height) = geometry.row_height_at(position) else {
                continue;
            };
            let top = if position + 1 == geometry.row_indices.len() {
                (bottom_edge - TABLE_RESIZE_HANDLE_SIZE).max(0.0)
            } else {
                bottom_edge - TABLE_RESIZE_HANDLE_SIZE / 2.0
            }
            .min((table_height - TABLE_RESIZE_HANDLE_SIZE).max(0.0));
            let is_active = active.is_some_and(|origin| {
                origin.axis == TableResizeAxis::Row && origin.index == row_index
            });
            let focus_up = self.viewer_focus.clone();
            let focus_up_out = self.viewer_focus.clone();
            let workspace_down = cx.entity().downgrade();
            let workspace_up = cx.entity().downgrade();
            let workspace_up_out = cx.entity().downgrade();
            let document_id_down = tab.document_id.clone();
            let document_id_up = tab.document_id.clone();
            let document_id_up_out = tab.document_id.clone();
            let drag = TableResizeDrag {
                document_id: tab.document_id.clone(),
                page_number,
                axis: TableResizeAxis::Row,
                index: row_index,
            };
            handles.push(
                div()
                    .id(format!("table-row-resize-{}-{row_index}", tab.document_id))
                    .observe()
                    .occlude()
                    .cursor_row_resize()
                    .aria_label(tr!("viewer.resize_row"))
                    .absolute()
                    .left_0()
                    .top(px(top))
                    .w(px(geometry.row_header_width))
                    .h(px(TABLE_RESIZE_HANDLE_SIZE))
                    .when(is_active, |this| this.bg(theme::accent().opacity(0.28)))
                    .when(!is_active, |this| {
                        this.hover(|style| style.bg(theme::accent().opacity(0.16)))
                    })
                    .on_mouse_down(MouseButton::Left, move |event, _, cx| {
                        let document_id = document_id_down.clone();
                        let origin = TableResizeOrigin {
                            page_number,
                            axis: TableResizeAxis::Row,
                            index: row_index,
                            start_position: f32::from(event.position.y),
                            start_size: height,
                        };
                        let _ = workspace_down.update(cx, |this, _| {
                            this.begin_table_resize(&document_id, origin);
                        });
                    })
                    .on_drag(drag, |drag, _, _, cx| {
                        cx.stop_propagation();
                        cx.new(|_| drag.clone())
                    })
                    .on_mouse_up(MouseButton::Left, move |_, window, cx| {
                        window.focus(&focus_up, cx);
                        let document_id = document_id_up.clone();
                        let _ = workspace_up.update(cx, |this, cx| {
                            this.finish_table_resize(&document_id, cx);
                        });
                    })
                    .on_mouse_up_out(MouseButton::Left, move |_, window, cx| {
                        window.focus(&focus_up_out, cx);
                        let document_id = document_id_up_out.clone();
                        let _ = workspace_up_out.update(cx, |this, cx| {
                            this.finish_table_resize(&document_id, cx);
                        });
                    })
                    .into_any_element(),
            );
        }
        handles
    }

    fn start_page_render(&mut self, tab_index: Option<usize>, cx: &mut Context<Self>) {
        let Some(tab_index) = tab_index else {
            return;
        };
        let Some(tab) = self.tabs.get_mut(tab_index) else {
            return;
        };
        if !matches!(tab.document.viewer, ViewerKind::Pdf | ViewerKind::Office) {
            return;
        }
        let document_id = tab.document_id.clone();
        let pdf_path = tab.path.clone();
        let page_number = tab.active_page.max(1);
        let dpi = (144.0 * tab.zoom).round().clamp(72.0, 360.0) as u32;
        let viewer = tab.document.viewer;
        tab.render_error = None;
        let cache_dir = app_data_dir().join("cache").join("pages");
        let (sender, receiver) = std::sync::mpsc::channel();
        self.page_render_receiver = Some((document_id, page_number, receiver));
        std::thread::Builder::new()
            .name("find-plus-pdf-page".to_owned())
            .spawn(move || {
                let result = match viewer {
                    ViewerKind::Pdf => render_pdf_page(&pdf_path, page_number, dpi, &cache_dir)
                        .map_err(|error| error.to_string())
                        .map(|path| PageRenderOutcome {
                            objects: extract_pdf_page_objects(&path, page_number).ok(),
                            path,
                        }),
                    ViewerKind::Office => {
                        render_office_page(&pdf_path, page_number, dpi, &cache_dir)
                            .map_err(|error| error.to_string())
                            .map(|path| PageRenderOutcome {
                                objects: extract_office_page_objects(
                                    &pdf_path,
                                    page_number,
                                    &cache_dir,
                                )
                                .ok(),
                                path,
                            })
                    }
                    _ => unreachable!("page rendering is limited to PDF and Office"),
                };
                let _ = sender.send(result);
            })
            .ok();
        self.spawn_index_poll(cx);
    }

    fn change_page(&mut self, tab_index: Option<usize>, forward: bool, cx: &mut Context<Self>) {
        let Some(tab_index) = tab_index else {
            return;
        };
        let Some(tab) = self.tabs.get_mut(tab_index) else {
            return;
        };
        let max = tab.document.pages.len().max(1) as u32;
        tab.active_page = if forward {
            (tab.active_page + 1).min(max)
        } else {
            tab.active_page.saturating_sub(1).max(1)
        };
        let should_render = matches!(tab.document.viewer, ViewerKind::Pdf | ViewerKind::Office);
        if should_render {
            tab.render_error = None;
            tab.page_image = None;
            tab.page_clipboard_image = None;
            tab.page_objects = None;
            tab.selected_page_objects.clear();
            tab.page_marquee = None;
        }
        if tab.document.viewer == ViewerKind::Table {
            tab.table_selection = None;
            tab.table_anchor = None;
            tab.table_dragging = false;
            tab.table_resize_origin = None;
        }
        if should_render {
            self.start_page_render(Some(tab_index), cx);
        }
        cx.notify();
    }

    fn change_zoom(&mut self, tab_index: Option<usize>, delta: f32, cx: &mut Context<Self>) {
        let Some(tab_index) = tab_index else {
            return;
        };
        let Some(tab) = self.tabs.get_mut(tab_index) else {
            return;
        };
        tab.zoom = (tab.zoom + delta).clamp(0.5, 3.0);
        if matches!(tab.document.viewer, ViewerKind::Pdf | ViewerKind::Office) {
            tab.render_error = None;
            self.start_page_render(Some(tab_index), cx);
        }
        cx.notify();
    }

    fn close_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.tabs.len() {
            return;
        }
        self.stop_media_playback();
        self.tabs.remove(index);
        self.active_tab = if self.tabs.is_empty() {
            None
        } else {
            Some(index.min(self.tabs.len() - 1))
        };
        cx.notify();
    }

    fn render_explorer_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let open_workspace = cx.entity().downgrade();
        let files = self.explorer_files.clone();
        let root_label = self
            .root
            .as_ref()
            .map(|root| root.display().to_string())
            .unwrap_or_else(|| tr!("empty.no_workspace"));

        div()
            .w_full()
            .h_full()
            .v_flex()
            .bg(theme::sidebar())
            .border_r_1()
            .border_color(theme::panel_border())
            .child(
                div()
                    .h(px(36.))
                    .px_3()
                    .h_flex()
                    .justify_between()
                    .text_sm()
                    .text_color(theme::foreground())
                    .child(tr!("nav.explorer"))
                    .child(
                        Button::new("explorer-open-folder")
                            .ghost()
                            .xsmall()
                            .icon(IconName::Folder)
                            .tooltip(tr!("search.open_folder"))
                            .on_click(move |_, window, cx| {
                                let _ = open_workspace.update(cx, |this, cx| {
                                    this.open_folder(&OpenFolder, window, cx);
                                });
                            }),
                    ),
            )
            .child(
                div()
                    .px_3()
                    .pb_2()
                    .truncate()
                    .text_xs()
                    .text_color(theme::muted_foreground())
                    .child(root_label),
            )
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_y_scrollbar()
                    .children(if files.is_empty() {
                        vec![
                            div()
                                .p_3()
                                .text_sm()
                                .text_color(theme::muted_foreground())
                                .child(tr!("empty.no_workspace"))
                                .into_any_element(),
                        ]
                    } else {
                        files
                            .into_iter()
                            .map(|file| {
                                let workspace = cx.entity().downgrade();
                                let file_for_click = file.clone();
                                div()
                                    .h(px(24.))
                                    .px_3()
                                    .h_flex()
                                    .gap_2()
                                    .text_xs()
                                    .text_color(theme::foreground())
                                    .hover(|this| this.bg(theme::hover()))
                                    .id(format!("explorer-{}", file.relative_path.display()))
                                    .cursor_pointer()
                                    .on_click(move |_, _, cx| {
                                        let _ = workspace.update(cx, |this, cx| {
                                            this.open_explorer_file(&file_for_click, cx);
                                        });
                                    })
                                    .child(Icon::new(IconName::File).xsmall())
                                    .child(
                                        div()
                                            .flex_1()
                                            .truncate()
                                            .child(file.relative_path.display().to_string()),
                                    )
                                    .child(
                                        div()
                                            .text_color(theme::muted_foreground())
                                            .child(viewer_label(file.viewer)),
                                    )
                                    .observe()
                                    .into_any_element()
                            })
                            .collect::<Vec<_>>()
                    }),
            )
    }

    fn render_settings_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let sections = [
            (SettingsSection::Appearance, tr!("settings.appearance")),
            (SettingsSection::Search, tr!("settings.search")),
            (SettingsSection::Index, tr!("settings.index")),
            (SettingsSection::Recognition, tr!("settings.recognition")),
            (SettingsSection::Engines, tr!("settings.engines")),
            (SettingsSection::Privacy, tr!("settings.privacy")),
        ];
        div()
            .w_full()
            .h_full()
            .v_flex()
            .bg(theme::sidebar())
            .border_r_1()
            .border_color(theme::panel_border())
            .child(
                div()
                    .h(px(36.))
                    .px_3()
                    .h_flex()
                    .text_sm()
                    .text_color(theme::foreground())
                    .child(tr!("nav.settings")),
            )
            .child(
                div().p_2().v_flex().gap_1().children(
                    sections
                        .into_iter()
                        .map(|(section, label)| {
                            let workspace = cx.entity().downgrade();
                            Button::new(format!("settings-section-{section:?}"))
                                .ghost()
                                .w_full()
                                .justify_start()
                                .selected(self.settings_section == section)
                                .label(label)
                                .on_click(move |_, _, cx| {
                                    let _ = workspace.update(cx, |this, cx| {
                                        this.settings_section = section;
                                        cx.notify();
                                    });
                                })
                                .into_any_element()
                        })
                        .collect::<Vec<_>>(),
                ),
            )
    }

    fn render_model_downloads(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let active_download = self.model_download_receiver.is_some();
        let rows = self
            .model_downloads
            .iter()
            .map(|(category, state)| {
                let workspace = cx.entity().downgrade();
                let progress = state.progress();
                let status = match state {
                    ModelDownloadState::NotInstalled => tr!(
                        "model.not_installed",
                        size = format_bytes(category.total_bytes())
                    ),
                    ModelDownloadState::Downloading { bytes, total } => tr!(
                        "model.downloading_status",
                        percent = format!(
                            "{:.0}",
                            (*bytes as f32 / *total as f32).clamp(0.0, 1.0) * 100.0
                        ),
                        downloaded = format_bytes(*bytes),
                        total = format_bytes(*total)
                    ),
                    ModelDownloadState::Installed => tr!("model.installed_offline"),
                    ModelDownloadState::Failed(error) => {
                        tr!("model.download_failed", error = error)
                    }
                };
                let button_label = match state {
                    ModelDownloadState::NotInstalled => tr!("common.download"),
                    ModelDownloadState::Downloading { .. } => tr!("common.downloading"),
                    ModelDownloadState::Installed => tr!("common.installed"),
                    ModelDownloadState::Failed(_) => tr!("common.retry"),
                };
                let disabled = active_download
                    || matches!(
                        state,
                        ModelDownloadState::Installed | ModelDownloadState::Downloading { .. }
                    );
                let category = *category;
                div()
                    .v_flex()
                    .gap_2()
                    .rounded_md()
                    .border_1()
                    .border_color(theme::panel_border())
                    .p_3()
                    .child(
                        div()
                            .h_flex()
                            .gap_3()
                            .child(
                                div()
                                    .flex_1()
                                    .v_flex()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_sm()
                                            .text_color(theme::foreground())
                                            .child(category.label()),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme::muted_foreground())
                                            .child(category.description()),
                                    ),
                            )
                            .child(
                                Button::new(format!("model-download-{}", category.id()))
                                    .xsmall()
                                    .label(button_label)
                                    .disabled(disabled)
                                    .on_click(move |_, _, cx| {
                                        let _ = workspace.update(cx, |this, cx| {
                                            this.start_model_download(category, cx);
                                        });
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .id(format!("model-progress-{}", category.id()))
                            .observe()
                            .aria_label(format!("{} {:.0}%", category.label(), progress * 100.0))
                            .h(px(6.))
                            .w_full()
                            .rounded_full()
                            .overflow_hidden()
                            .bg(theme::hover())
                            .child(div().h_full().w(relative(progress)).bg(
                                if matches!(state, ModelDownloadState::Failed(_)) {
                                    theme::danger()
                                } else {
                                    theme::accent()
                                },
                            )),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(if matches!(state, ModelDownloadState::Failed(_)) {
                                theme::danger()
                            } else {
                                theme::muted_foreground()
                            })
                            .child(status),
                    )
                    .into_any_element()
            })
            .collect::<Vec<_>>();
        settings_card(
            tr!("settings.models"),
            tr!("settings.models_description"),
            div().v_flex().gap_2().children(rows),
        )
    }

    fn render_settings_content(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (title, description) = match self.settings_section {
            SettingsSection::Appearance => (
                tr!("settings.appearance"),
                tr!("settings.appearance_description"),
            ),
            SettingsSection::Search => (tr!("settings.search"), tr!("settings.search_description")),
            SettingsSection::Index => (tr!("settings.index"), tr!("settings.index_description")),
            SettingsSection::Recognition => (
                tr!("settings.recognition"),
                tr!("settings.recognition_description"),
            ),
            SettingsSection::Engines => {
                (tr!("settings.engines"), tr!("settings.engines_description"))
            }
            SettingsSection::Privacy => {
                (tr!("settings.privacy"), tr!("settings.privacy_description"))
            }
        };
        let title_label = title.clone();

        div()
            .flex_1()
            .h_full()
            .min_w(px(0.))
            .overflow_y_scrollbar()
            .bg(theme::editor())
            .p_8()
            .v_flex()
            .gap_6()
            .child(
                div()
                    .v_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_2xl()
                            .font_semibold()
                            .text_color(theme::foreground())
                            .id("settings-page-title")
                            .observe()
                            .aria_label(title_label)
                            .child(title),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme::muted_foreground())
                            .child(description),
                    ),
            )
            .when_some(self.config_error.clone(), |this, error| {
                this.child(
                    div()
                        .rounded_md()
                        .border_1()
                        .border_color(theme::danger())
                        .p_3()
                        .text_sm()
                        .text_color(theme::danger())
                        .child(error),
                )
            })
            .child(self.render_settings_section(cx))
    }

    fn render_settings_section(&self, cx: &mut Context<Self>) -> impl IntoElement {
        match self.settings_section {
            SettingsSection::Appearance => {
                let current_language = Language::from_config(&self.config.language);
                let language_index = Language::ALL
                    .iter()
                    .position(|language| *language == current_language);
                let language_options = Language::ALL.into_iter().map(|language| {
                    Radio::new(format!("language-preference-{}", language.code()))
                        .label(language.native_name())
                        .checked(current_language == language)
                });
                let language_workspace = cx.entity().downgrade();
                let document_theme_workspace = cx.entity().downgrade();
                let sections = [
                    (
                        find_plus_core::ThemePreference::System,
                        tr!("settings.theme.system"),
                    ),
                    (
                        find_plus_core::ThemePreference::Light,
                        tr!("settings.theme.light"),
                    ),
                    (
                        find_plus_core::ThemePreference::Dark,
                        tr!("settings.theme.dark"),
                    ),
                ]
                .into_iter()
                .map(|(preference, label)| {
                    let workspace = cx.entity().downgrade();
                    let selected = self.config.theme == preference;
                    Button::new(format!("theme-preference-{preference:?}"))
                        .label(label)
                        .selected(selected)
                        .toggled(selected)
                        .on_click(move |_, _, cx| {
                            let _ = workspace.update(cx, |this, cx| {
                                this.set_theme_preference(preference, cx);
                            });
                        })
                        .into_any_element()
                })
                .collect::<Vec<_>>();
                div()
                    .v_flex()
                    .gap_4()
                    .child(settings_card(
                        tr!("settings.language"),
                        tr!("settings.language_description"),
                        RadioGroup::horizontal("language-preference-group")
                            .selected_index(language_index)
                            .children(language_options)
                            .on_change(move |index, window, cx| {
                                let Some(language) = Language::ALL.get(*index).copied() else {
                                    return;
                                };
                                let _ = language_workspace.update(cx, |this, cx| {
                                    this.set_language(language, window, cx);
                                });
                            }),
                    ))
                    .child(settings_card(
                        tr!("settings.theme"),
                        tr!("settings.theme_description"),
                        div().h_flex().gap_2().children(sections),
                    ))
                    .child(settings_card(
                        tr!("settings.document_body"),
                        tr!("settings.document_body_description"),
                        setting_row(
                            tr!("settings.follow_theme"),
                            tr!("settings.follow_theme_description"),
                            Switch::new("document-theme-follow")
                                .checked(self.config.follow_document_theme)
                                .on_change(move |value, _, cx| {
                                    let _ = document_theme_workspace.update(cx, |this, cx| {
                                        this.set_document_theme_follow(*value, cx);
                                    });
                                }),
                        ),
                    ))
                    .child(settings_card(
                        tr!("settings.density"),
                        tr!("settings.density_description"),
                        div()
                            .text_sm()
                            .text_color(theme::foreground())
                            .child(tr!("settings.compact")),
                    ))
                    .into_any_element()
            }
            SettingsSection::Search => {
                let case_workspace = cx.entity().downgrade();
                let word_workspace = cx.entity().downgrade();
                let regex_workspace = cx.entity().downgrade();
                let group_workspace = cx.entity().downgrade();
                div()
                    .v_flex()
                    .gap_4()
                    .child(settings_card(
                        tr!("search.defaults"),
                        tr!("search.defaults_description"),
                        div()
                            .v_flex()
                            .gap_3()
                            .child(setting_row(
                                tr!("search.match_case"),
                                tr!("search.match_case_description"),
                                Switch::new("default-match-case")
                                    .checked(self.config.search.match_case)
                                    .on_change(move |value, _, cx| {
                                        let _ = case_workspace.update(cx, |this, cx| {
                                            this.config.search.match_case = *value;
                                            this.match_case = *value;
                                            this.save_config();
                                            cx.notify();
                                        });
                                    }),
                            ))
                            .child(setting_row(
                                tr!("search.whole_word"),
                                tr!("search.whole_word_description"),
                                Switch::new("default-whole-word")
                                    .checked(self.config.search.whole_word)
                                    .on_change(move |value, _, cx| {
                                        let _ = word_workspace.update(cx, |this, cx| {
                                            this.config.search.whole_word = *value;
                                            this.whole_word = *value;
                                            this.save_config();
                                            cx.notify();
                                        });
                                    }),
                            ))
                            .child(setting_row(
                                tr!("search.regex"),
                                tr!("search.regex_description"),
                                Switch::new("default-regex")
                                    .checked(self.config.search.regex)
                                    .on_change(move |value, _, cx| {
                                        let _ = regex_workspace.update(cx, |this, cx| {
                                            this.config.search.regex = *value;
                                            this.regex = *value;
                                            this.save_config();
                                            cx.notify();
                                        });
                                    }),
                            ))
                            .child(setting_row(
                                tr!("search.group_by_file"),
                                tr!("search.group_by_file_description"),
                                Switch::new("default-group")
                                    .checked(self.config.search.group_by_file)
                                    .on_change(move |value, _, cx| {
                                        let _ = group_workspace.update(cx, |this, cx| {
                                            this.config.search.group_by_file = *value;
                                            this.save_config();
                                            cx.notify();
                                        });
                                    }),
                            )),
                    ))
                    .into_any_element()
            }
            SettingsSection::Index => {
                let build_workspace = cx.entity().downgrade();
                let pause_workspace = cx.entity().downgrade();
                let clear_workspace = cx.entity().downgrade();
                let build_label =
                    if matches!(self.index_phase, IndexPhase::Ready(_) | IndexPhase::Stale) {
                        tr!("status.rebuild_index")
                    } else {
                        tr!("status.build_index")
                    };
                let status = match &self.index_phase {
                    IndexPhase::NotBuilt => tr!("status.index_not_built"),
                    IndexPhase::Building => tr!("status.index_building"),
                    IndexPhase::Ready(stats) => tr!(
                        "settings.index_documents",
                        documents = stats.documents,
                        revision = stats.revision,
                        size = format!("{:.1}", stats.index_bytes as f64 / 1_048_576.0)
                    ),
                    IndexPhase::Stale => tr!("status.index_stale_description"),
                    IndexPhase::Failed(error) => error.clone(),
                };
                div()
                    .v_flex()
                    .gap_4()
                    .child(settings_card(
                        tr!("settings.index"),
                        &status,
                        div()
                            .h_flex()
                            .gap_2()
                            .child(
                                Button::new("settings-build-index")
                                    .label(build_label)
                                    .disabled(matches!(self.index_phase, IndexPhase::Building))
                                    .on_click(move |_, window, cx| {
                                        let _ = build_workspace.update(cx, |this, cx| {
                                            this.build_index(&BuildIndex, window, cx);
                                        });
                                    }),
                            )
                            .child(
                                Button::new("settings-pause-index")
                                    .ghost()
                                    .label(tr!("status.pause_index"))
                                    .disabled(!matches!(self.index_phase, IndexPhase::Building))
                                    .on_click(move |_, window, cx| {
                                        let _ = pause_workspace.update(cx, |this, cx| {
                                            this.pause_index(&PauseIndex, window, cx);
                                        });
                                    }),
                            )
                            .child(
                                Button::new("settings-clear-index")
                                    .danger()
                                    .label(tr!("status.clear_index"))
                                    .disabled(matches!(
                                        self.index_phase,
                                        IndexPhase::Building | IndexPhase::NotBuilt
                                    ))
                                    .on_click(move |_, window, cx| {
                                        let _ = clear_workspace.update(cx, |this, cx| {
                                            this.confirm_clear_index(window, cx);
                                        });
                                    }),
                            ),
                    ))
                    .into_any_element()
            }
            SettingsSection::Recognition => {
                let index_building = matches!(self.index_phase, IndexPhase::Building);
                let selected_ocr = self.config.ocr.selected_languages();
                let ocr_options = OcrLanguage::ALL.into_iter().skip(1).map(|language| {
                    let checked = selected_ocr.contains(&language);
                    let workspace = cx.entity().downgrade();
                    Checkbox::new(format!("ocr-language-{}", language.code()))
                        .label(ocr_language_label(language))
                        .checked(checked)
                        .disabled(index_building || (checked && selected_ocr.len() == 1))
                        .on_change(move |value, _, cx| {
                            let _ = workspace.update(cx, |this, cx| {
                                this.set_ocr_language_enabled(language, *value, cx);
                            });
                        })
                });
                let ocr_workspace = cx.entity().downgrade();
                let current_speech = self.config.media.transcription_language;
                let speech_index = SpeechLanguage::ALL
                    .iter()
                    .position(|language| *language == current_speech);
                let speech_options = SpeechLanguage::ALL.into_iter().map(|language| {
                    Radio::new(format!("speech-language-{}", language.code()))
                        .label(speech_language_label(language))
                        .checked(current_speech == language)
                });
                let transcription_workspace = cx.entity().downgrade();
                let speech_language_workspace = cx.entity().downgrade();
                div()
                    .v_flex()
                    .gap_4()
                    .child(settings_card(
                        tr!("settings.visual_text"),
                        tr!("settings.visual_text_description"),
                        div()
                            .v_flex()
                            .gap_3()
                            .child(setting_row(
                                tr!("settings.enable_ocr"),
                                tr!("settings.enable_ocr_description"),
                                Switch::new("ocr-enabled")
                                    .checked(self.config.ocr.enabled)
                                    .on_change(move |value, _, cx| {
                                        let _ = ocr_workspace.update(cx, |this, cx| {
                                            this.set_ocr_enabled(*value, cx);
                                        });
                                    }),
                            ))
                            .child(setting_row(
                                tr!("settings.ocr_languages"),
                                tr!("settings.ocr_languages_description"),
                                div().h_flex().flex_wrap().gap_4().children(ocr_options),
                            ))
                            .child(setting_row(
                                tr!("settings.max_dpi"),
                                tr!("settings.max_dpi_description"),
                                div()
                                    .text_sm()
                                    .text_color(theme::foreground())
                                    .child(self.config.ocr.max_dpi.to_string()),
                            ))
                            .child(setting_row(
                                tr!("settings.language_pack"),
                                tr!("settings.language_pack_description"),
                                div()
                                    .text_sm()
                                    .text_color(theme::muted_foreground())
                                    .child(self.config.ocr.languages.clone()),
                            )),
                    ))
                    .child(settings_card(
                        tr!("settings.speech_search"),
                        tr!("settings.speech_search_description"),
                        div()
                            .v_flex()
                            .gap_3()
                            .child(setting_row(
                                tr!("settings.transcription"),
                                tr!("settings.transcription_description"),
                                Switch::new("transcription-enabled")
                                    .checked(self.config.media.transcription)
                                    .on_change(move |value, _, cx| {
                                        let _ = transcription_workspace.update(cx, |this, cx| {
                                            this.set_transcription_enabled(*value, cx);
                                        });
                                    }),
                            ))
                            .child(setting_row(
                                tr!("settings.speech_languages"),
                                tr!("settings.speech_languages_description"),
                                RadioGroup::horizontal("speech-language-group")
                                    .selected_index(speech_index)
                                    .disabled(index_building)
                                    .children(speech_options)
                                    .on_change(move |index, _, cx| {
                                        let Some(language) =
                                            SpeechLanguage::ALL.get(*index).copied()
                                        else {
                                            return;
                                        };
                                        let _ = speech_language_workspace.update(cx, |this, cx| {
                                            this.set_speech_language(language, cx);
                                        });
                                    }),
                            )),
                    ))
                    .child(
                        div()
                            .rounded_md()
                            .border_1()
                            .border_color(theme::warning())
                            .p_3()
                            .text_xs()
                            .text_color(theme::warning())
                            .child(tr!("settings.recognition_rebuild_notice")),
                    )
                    .into_any_element()
            }
            SettingsSection::Engines => {
                let engines = [
                    &self.capabilities.pdf_renderer,
                    &self.capabilities.office_converter,
                    &self.capabilities.ocr,
                    &self.capabilities.media,
                    &self.capabilities.visual_model,
                    &self.capabilities.audio_model,
                    &self.capabilities.speech_model,
                ];
                div()
                    .v_flex()
                    .gap_4()
                    .child(self.render_model_downloads(cx))
                    .child(settings_card(
                        tr!("settings.engines"),
                        tr!("settings.engines_card_description"),
                        div()
                            .v_flex()
                            .gap_2()
                            .children(engines.into_iter().map(|engine| {
                                div()
                                    .h_flex()
                                    .gap_3()
                                    .rounded_md()
                                    .border_1()
                                    .border_color(theme::panel_border())
                                    .p_3()
                                    .child(div().w(px(8.)).h(px(8.)).rounded_full().bg(
                                        if engine.available {
                                            theme::success()
                                        } else {
                                            theme::danger()
                                        },
                                    ))
                                    .child(
                                        div()
                                            .flex_1()
                                            .v_flex()
                                            .gap_1()
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .text_color(theme::foreground())
                                                    .child(engine.name),
                                            )
                                            .child(
                                                div()
                                                    .id(format!("engine-detail-{}", engine.name))
                                                    .min_w(px(0.))
                                                    .truncate()
                                                    .text_xs()
                                                    .text_color(theme::muted_foreground())
                                                    .tooltip({
                                                        let detail = engine.detail.clone();
                                                        move |_, cx| {
                                                            cx.new(|_| {
                                                                Tooltip::new(detail.clone())
                                                                    .max_w(px(520.))
                                                            })
                                                            .into()
                                                        }
                                                    })
                                                    .child(engine.detail.clone()),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .text_xs()
                                            .text_color(if engine.available {
                                                theme::success()
                                            } else {
                                                theme::danger()
                                            })
                                            .child(if engine.available {
                                                tr!("status.available")
                                            } else {
                                                tr!("status.unavailable")
                                            }),
                                    )
                                    .into_any_element()
                            })),
                    ))
                    .into_any_element()
            }
            SettingsSection::Privacy => {
                let privacy_workspace = cx.entity().downgrade();
                div()
                    .v_flex()
                    .gap_4()
                    .child(settings_card(
                        tr!("settings.privacy"),
                        tr!("settings.privacy_runs_locally"),
                        div()
                            .v_flex()
                            .gap_3()
                            .child(setting_row(
                                tr!("settings.persist_sensitive"),
                                tr!("settings.persist_sensitive_description"),
                                Switch::new("persist-sensitive")
                                    .checked(self.config.privacy.persist_sensitive_content)
                                    .on_change(move |value, _, cx| {
                                        let _ = privacy_workspace.update(cx, |this, cx| {
                                            this.config.privacy.persist_sensitive_content = *value;
                                            this.save_config();
                                            cx.notify();
                                        });
                                    }),
                            ))
                            .child(
                                div()
                                    .rounded_md()
                                    .border_1()
                                    .border_color(theme::warning())
                                    .p_3()
                                    .text_xs()
                                    .text_color(theme::warning())
                                    .child(tr!("settings.rebuild_warning")),
                            ),
                    ))
                    .into_any_element()
            }
        }
    }

    fn render_status_bar(&self, _cx: &mut Context<Self>) -> impl IntoElement {
        let status = match &self.phase {
            SearchPhase::Idle => tr!("status.ready"),
            SearchPhase::Running => tr!("status.searching"),
            SearchPhase::Finished(stats) => format!("{:.0} ms", stats.elapsed.as_millis()),
            SearchPhase::Cancelled => tr!("status.cancelled"),
            SearchPhase::Failed(message) => message.clone(),
        };
        let index_status = match &self.index_phase {
            IndexPhase::NotBuilt => tr!("status.index_not_built"),
            IndexPhase::Building => tr!("status.index_building"),
            IndexPhase::Ready(stats) => tr!(
                "status.index_revision",
                revision = stats.revision,
                documents = stats.documents
            ),
            IndexPhase::Stale => tr!("status.index_stale"),
            IndexPhase::Failed(error) => tr!("status.index_error", error = error),
        };
        let result_count = self
            .groups
            .iter()
            .map(|group| group.matches.len())
            .sum::<usize>();

        div()
            .h(px(24.))
            .px_2()
            .flex()
            .items_center()
            .gap_3()
            .bg(theme::status_bar())
            .border_t_1()
            .border_color(theme::panel_border())
            .text_xs()
            .text_color(theme::muted_foreground())
            .child(status)
            .child(tr!("status.results_count", count = result_count))
            .child(index_status)
            .child(tr!("status.warnings", count = self.warning_count))
    }
}

impl Render for Workspace {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .key_context("Workspace")
            .bg(theme::editor())
            .text_color(theme::foreground())
            .on_action(cx.listener(Self::open_folder))
            .on_action(cx.listener(Self::focus_search))
            .on_action(cx.listener(Self::run_search))
            .on_action(cx.listener(Self::cancel_search))
            .on_action(cx.listener(Self::close_active_tab))
            .on_action(cx.listener(Self::build_index))
            .on_action(cx.listener(Self::pause_index))
            .on_action(cx.listener(Self::clear_index))
            .on_action(cx.listener(Self::next_result))
            .on_action(cx.listener(Self::previous_result))
            .on_action(cx.listener(Self::open_selected_match))
            .on_action(cx.listener(Self::show_search))
            .on_action(cx.listener(Self::show_explorer))
            .on_action(cx.listener(Self::show_settings))
            .on_action(cx.listener(Self::toggle_theme))
            .child(
                div()
                    .id("custom-title-bar")
                    .h(px(36.))
                    .w_full()
                    .flex_shrink_0()
                    .h_flex()
                    .items_center()
                    .bg(theme::titlebar())
                    .border_b_1()
                    .border_color(theme::panel_border())
                    .font_family(theme::UI_FONT_FAMILY)
                    .child(
                        div()
                            .id("titlebar-drag-region")
                            .h_full()
                            .flex_1()
                            .min_w(px(0.))
                            .h_flex()
                            .window_control_area(WindowControlArea::Drag)
                            .on_double_click(|_, window, _| window.zoom_window())
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, window, _| {
                                    this.titlebar_move_armed = !window.default_prevented();
                                }),
                            )
                            .on_mouse_up(
                                MouseButton::Left,
                                cx.listener(|this, _, _, _| {
                                    this.titlebar_move_armed = false;
                                }),
                            )
                            .on_mouse_move(cx.listener(
                                |this, event: &gpui_kit::MouseMoveEvent, window, _| {
                                    if event.pressed_button != Some(MouseButton::Left) {
                                        this.titlebar_move_armed = false;
                                        return;
                                    }
                                    if this.titlebar_move_armed {
                                        this.titlebar_move_armed = false;
                                        window.start_window_move();
                                    }
                                },
                            ))
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .px_3()
                                    .text_sm()
                                    .font_semibold()
                                    .child(i18n::APP_TITLE),
                            )
                            .child(
                                div()
                                    .min_w(px(0.))
                                    .flex_1()
                                    .px_2()
                                    .truncate()
                                    .text_xs()
                                    .text_color(theme::muted_foreground())
                                    .child(self.root_label()),
                            ),
                    )
                    .child(
                        div()
                            .h_full()
                            .flex_shrink_0()
                            .h_flex()
                            .items_center()
                            .child(
                                div()
                                    .w(px(44.))
                                    .h_full()
                                    .h_flex()
                                    .justify_center()
                                    .when(cfg!(target_os = "windows"), |this| {
                                        this.window_control_area(WindowControlArea::Min)
                                    })
                                    .child(
                                        Button::new("window-minimize")
                                            .ghost()
                                            .xsmall()
                                            .icon(IconName::WindowMinimize)
                                            .tooltip(tr!("window.minimize"))
                                            .when(cfg!(not(target_os = "windows")), |this| {
                                                this.on_click(|_, window, _| {
                                                    window.minimize_window()
                                                })
                                            }),
                                    ),
                            )
                            .child(
                                div()
                                    .w(px(44.))
                                    .h_full()
                                    .h_flex()
                                    .justify_center()
                                    .when(cfg!(target_os = "windows"), |this| {
                                        this.window_control_area(WindowControlArea::Max)
                                    })
                                    .child(
                                        Button::new("window-maximize")
                                            .ghost()
                                            .xsmall()
                                            .icon(if self.window_maximized {
                                                IconName::WindowRestore
                                            } else {
                                                IconName::WindowMaximize
                                            })
                                            .tooltip(if self.window_maximized {
                                                tr!("window.restore")
                                            } else {
                                                tr!("window.maximize")
                                            })
                                            .when(cfg!(not(target_os = "windows")), |this| {
                                                this.on_click(|_, window, _| window.zoom_window())
                                            }),
                                    ),
                            )
                            .child(
                                div()
                                    .w(px(44.))
                                    .h_full()
                                    .h_flex()
                                    .justify_center()
                                    .when(cfg!(target_os = "windows"), |this| {
                                        this.window_control_area(WindowControlArea::Close)
                                    })
                                    .child(
                                        Button::new("window-close")
                                            .ghost()
                                            .xsmall()
                                            .icon(IconName::WindowClose)
                                            .tooltip(tr!("window.close"))
                                            .when(cfg!(not(target_os = "windows")), |this| {
                                                this.on_click(|_, window, _| window.remove_window())
                                            }),
                                    ),
                            ),
                    ),
            )
            .child({
                let sidebar: gpui_kit::AnyElement = match self.screen {
                    Screen::Search => self.render_search_panel(cx).into_any_element(),
                    Screen::Explorer => self.render_explorer_panel(cx).into_any_element(),
                    Screen::Settings => self.render_settings_sidebar(cx).into_any_element(),
                };
                let content: gpui_kit::AnyElement = match self.screen {
                    Screen::Settings => self.render_settings_content(cx).into_any_element(),
                    Screen::Search | Screen::Explorer => self.render_editor(cx).into_any_element(),
                };
                let (default_width, min_width, max_width) = match self.screen {
                    Screen::Search => (360., 280., 520.),
                    Screen::Explorer => (300., 240., 440.),
                    Screen::Settings => (240., 200., 340.),
                };
                let workspace_body = div()
                    .flex_1()
                    .min_h(px(0.))
                    .h_flex()
                    .items_stretch()
                    .child(self.render_activity_bar(cx));
                if self.sidebar_visible {
                    workspace_body.child(
                        h_resizable("workspace-sidebar-resize")
                            .child(
                                resizable_panel()
                                    .size(px(default_width))
                                    .size_range(px(min_width)..px(max_width))
                                    .child(
                                        div()
                                            .id("sidebar-panel")
                                            .size_full()
                                            .observe()
                                            .child(sidebar),
                                    ),
                            )
                            .child(
                                resizable_panel().child(
                                    div()
                                        .id("main-content")
                                        .size_full()
                                        .observe()
                                        .child(content),
                                ),
                            ),
                    )
                } else {
                    workspace_body.child(
                        div()
                            .id("main-content")
                            .flex_1()
                            .min_w(px(0.))
                            .min_h(px(0.))
                            .observe()
                            .child(content),
                    )
                }
            })
            .child(self.render_status_bar(cx))
    }
}

fn non_empty(value: String) -> Option<String> {
    (!value.trim().is_empty()).then_some(value)
}

fn same_match(left: &Match, right: &Match) -> bool {
    left.location == right.location && left.preview == right.preview && left.kind == right.kind
}

fn syntax_snapshot(
    path: &Path,
    document: &ExtractedDocument,
) -> (SyntaxMode, Arc<Vec<Vec<SyntaxSpan>>>) {
    let mode = SyntaxMode::from_path(path);
    let text = document
        .pages
        .first()
        .map(|page| page.text.as_str())
        .unwrap_or_default();
    let limited = text.lines().take(5000).collect::<Vec<_>>().join("\n");
    (mode, Arc::new(syntax::highlight_lines(&limited, mode)))
}

fn text_display_content(document: &ExtractedDocument) -> String {
    document
        .pages
        .first()
        .map(|page| page.text.lines().take(5000).collect::<Vec<_>>().join("\n"))
        .unwrap_or_default()
}

fn markdown_code_block(text: &str) -> String {
    let text = text.trim_end_matches('\n');
    let mut longest = 0_usize;
    let mut current = 0_usize;
    for character in text.chars() {
        if character == '`' {
            current += 1;
            longest = longest.max(current);
        } else {
            current = 0;
        }
    }
    let fence = "`".repeat((longest + 1).max(3));
    format!("{fence}\n{text}\n{fence}")
}

fn search_spans_snapshot(query: Option<&SearchQuery>, text: &str) -> Arc<Vec<Vec<HighlightSpan>>> {
    let compiled = query.and_then(|query| CompiledQuery::compile(query.clone()).ok());
    Arc::new(
        text.split('\n')
            .map(|line| {
                compiled
                    .as_ref()
                    .map(|query| query.highlight_spans(line))
                    .unwrap_or_default()
            })
            .collect(),
    )
}

fn make_text_highlighter(
    mode: SyntaxMode,
    search_spans: Arc<Vec<Vec<HighlightSpan>>>,
    selected_line: Option<usize>,
) -> TextHighlighter {
    Arc::new(move |block: &CodeBlock| {
        let code = block.code();
        let code = code.as_ref();
        let syntax_lines = syntax::highlight_lines(code, mode);
        let mut highlights = Vec::new();
        let mut offset = 0_usize;
        for (line_index, raw_line) in code.split('\n').enumerate() {
            let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
            let start = offset;
            let active_line = selected_line == Some(line_index + 1);
            let syntax = syntax_lines
                .get(line_index)
                .map(Vec::as_slice)
                .unwrap_or_default();
            let search = search_spans
                .get(line_index)
                .map(Vec::as_slice)
                .unwrap_or_default();
            let mut boundaries = vec![0, line.len()];
            boundaries.extend(
                syntax
                    .iter()
                    .flat_map(|span| [span.start.min(line.len()), span.end.min(line.len())]),
            );
            boundaries.extend(
                search
                    .iter()
                    .flat_map(|span| [span.start.min(line.len()), span.end.min(line.len())]),
            );
            boundaries.sort_unstable();
            boundaries.dedup();
            for window in boundaries.windows(2) {
                let (segment_start, segment_end) = (window[0], window[1]);
                if segment_start >= segment_end
                    || !line.is_char_boundary(segment_start)
                    || !line.is_char_boundary(segment_end)
                {
                    continue;
                }
                let matched = search
                    .iter()
                    .any(|span| span.start < segment_end && span.end > segment_start);
                let syntax_kind = syntax
                    .iter()
                    .rev()
                    .find(|span| span.start <= segment_start && span.end >= segment_end)
                    .map_or(SyntaxKind::Plain, |span| span.kind);
                let style = if matched {
                    HighlightStyle {
                        color: Some(theme::current_match_text()),
                        background_color: Some(theme::current_match()),
                        font_weight: Some(gpui_kit::FontWeight::BOLD),
                        ..Default::default()
                    }
                } else {
                    HighlightStyle {
                        color: Some(syntax_color(syntax_kind)),
                        background_color: active_line.then(theme::current_match),
                        font_weight: matches!(syntax_kind, SyntaxKind::Heading)
                            .then_some(gpui_kit::FontWeight::BOLD),
                        ..Default::default()
                    }
                };
                highlights.push((start + segment_start..start + segment_end, style));
            }
            offset = offset.saturating_add(raw_line.len()).saturating_add(1);
        }
        highlights
    })
}

fn line_byte_range(text: &str, zero_based_line: usize) -> Range<usize> {
    let mut offset = 0_usize;
    for (index, line) in text.split('\n').enumerate() {
        let end = offset.saturating_add(line.len());
        if index == zero_based_line {
            return offset..end.max(offset.saturating_add(1).min(text.len()));
        }
        offset = end.saturating_add(1);
    }
    text.len()..text.len()
}

fn hsla_to_rgba(color: gpui_kit::Hsla) -> RgbaColor {
    let rgba = color.to_rgb();
    RgbaColor::new(
        (rgba.r.clamp(0.0, 1.0) * 255.0).round() as u8,
        (rgba.g.clamp(0.0, 1.0) * 255.0).round() as u8,
        (rgba.b.clamp(0.0, 1.0) * 255.0).round() as u8,
        (rgba.a.clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}

fn document_text_body(tab: &DocumentTab) -> ClipboardTextBody {
    let text = tab
        .document
        .pages
        .first()
        .map(|page| page.text.as_str())
        .unwrap_or_default();
    if text.is_empty() {
        return ClipboardTextBody::default();
    }
    let font_family = if tab.syntax_mode.uses_monospace() {
        theme::MONO_FONT_FAMILY
    } else {
        theme::UI_FONT_FAMILY
    };
    if text.lines().count() > 5000 {
        return ClipboardTextBody::styled(text, font_family, 11.0);
    }
    let selected_line = match tab.selected.as_ref().map(|matched| matched.location) {
        Some(MatchLocation::TextLine { line, .. }) => Some(line as usize),
        _ => None,
    };
    let paragraphs = text
        .lines()
        .enumerate()
        .map(|(line_index, line)| {
            let syntax_spans = tab
                .syntax_spans
                .get(line_index)
                .map(Vec::as_slice)
                .unwrap_or_default();
            let search_spans = tab
                .text_search_spans
                .get(line_index)
                .map(Vec::as_slice)
                .unwrap_or_default();
            let mut boundaries = vec![0, line.len()];
            boundaries.extend(
                syntax_spans
                    .iter()
                    .flat_map(|span| [span.start.min(line.len()), span.end.min(line.len())]),
            );
            boundaries.extend(
                search_spans
                    .iter()
                    .flat_map(|span| [span.start.min(line.len()), span.end.min(line.len())]),
            );
            boundaries.sort_unstable();
            boundaries.dedup();
            let active_line = selected_line == Some(line_index + 1);
            let runs = boundaries
                .windows(2)
                .filter_map(|range| {
                    let (start, end) = (range[0], range[1]);
                    if start >= end || !line.is_char_boundary(start) || !line.is_char_boundary(end)
                    {
                        return None;
                    }
                    let syntax_kind = syntax_spans
                        .iter()
                        .rev()
                        .find(|span| span.start <= start && span.end >= end)
                        .map_or(SyntaxKind::Plain, |span| span.kind);
                    let matched = search_spans
                        .iter()
                        .any(|span| span.start < end && span.end > start);
                    let mut run = ClipboardTextRun::new(&line[start..end])
                        .with_font_family(font_family)
                        .with_font_size_pt(11.0);
                    if matched {
                        run = run
                            .color(hsla_to_rgba(theme::current_match_text()))
                            .background(hsla_to_rgba(theme::current_match()))
                            .bold();
                    } else {
                        run = run.color(hsla_to_rgba(syntax_color(syntax_kind)));
                        if active_line {
                            run = run.background(hsla_to_rgba(theme::current_match()));
                        }
                        if matches!(syntax_kind, SyntaxKind::Heading) {
                            run = run.bold();
                        }
                    }
                    Some(run)
                })
                .collect::<Vec<_>>();
            if runs.is_empty() {
                ClipboardTextParagraph::new([ClipboardTextRun::new("")
                    .with_font_family(font_family)
                    .with_font_size_pt(11.0)])
            } else {
                ClipboardTextParagraph::new(runs)
            }
        })
        .collect::<Vec<_>>();
    ClipboardTextBody::new(paragraphs)
}

fn table_hit_grid(
    page: Option<&DocumentPage>,
    column_overrides: &BTreeMap<(u32, u32), f32>,
    row_overrides: &BTreeMap<(u32, u32), f32>,
) -> Option<TableHitGrid> {
    let page = page?;
    if let Some(table) = page.table.as_ref() {
        return structured_table_hit_grid(table, page.page_number, column_overrides, row_overrides);
    }
    plain_table_hit_grid(page, column_overrides, row_overrides)
}

fn structured_table_hit_grid(
    table: &TablePage,
    page_number: u32,
    column_overrides: &BTreeMap<(u32, u32), f32>,
    row_overrides: &BTreeMap<(u32, u32), f32>,
) -> Option<TableHitGrid> {
    let columns = table.columns();
    let rows = table.rows();
    if columns.is_empty() || rows.is_empty() {
        return None;
    }
    let mut column_widths = columns
        .iter()
        .map(|column| clamp_table_column_width(column.width_px()))
        .collect::<Vec<_>>();
    let mut row_heights = rows
        .iter()
        .map(|row| clamp_table_row_height(row.height_px()))
        .collect::<Vec<_>>();
    let origin_row = table.origin_row();
    let origin_column = table.origin_column();

    for cell in table.cells() {
        let font_size = table_cell_font_size(cell);
        let line_height = table_text_line_height(font_size);
        if let Some(row_position) = table_axis_position(cell.row(), origin_row, rows.len()) {
            let row_span = usize::try_from(cell.row_span()).unwrap_or(1).max(1);
            ensure_table_span_size(
                &mut row_heights,
                row_position,
                row_span,
                line_height + TABLE_CELL_VERTICAL_PADDING + 2.0,
                TABLE_MAX_ROW_HEIGHT,
            );
        }
        if cell.style().wraps_text() || cell.text().trim().is_empty() {
            continue;
        }
        let required_width = table_text_width_px(cell.text(), font_size, cell.style().is_bold())
            + TABLE_CELL_HORIZONTAL_PADDING
            + 2.0;
        if let Some(column_position) =
            table_axis_position(cell.column(), origin_column, columns.len())
        {
            let column_span = usize::try_from(cell.column_span()).unwrap_or(1).max(1);
            ensure_table_span_size(
                &mut column_widths,
                column_position,
                column_span,
                required_width,
                TABLE_AUTO_COLUMN_WIDTH_MAX,
            );
        }
    }
    for (position, column) in columns.iter().enumerate() {
        if let Some(width) = column_overrides.get(&(page_number, column.index())) {
            column_widths[position] = clamp_table_column_width(*width);
        }
    }

    for cell in table.cells() {
        if !cell.style().wraps_text() || cell.text().trim().is_empty() {
            continue;
        }
        let Some(column_position) =
            table_axis_position(cell.column(), origin_column, columns.len())
        else {
            continue;
        };
        let column_span = usize::try_from(cell.column_span()).unwrap_or(1).max(1);
        let column_end = column_position
            .saturating_add(column_span)
            .min(column_widths.len());
        if column_end <= column_position {
            continue;
        }
        let available_width = (column_widths[column_position..column_end]
            .iter()
            .sum::<f32>()
            - TABLE_CELL_HORIZONTAL_PADDING)
            .max(1.0);
        let font_size = table_cell_font_size(cell);
        let line_count = table_wrapped_line_count(
            cell.text(),
            available_width,
            font_size,
            cell.style().is_bold(),
        );
        let required_height = line_count as f32 * table_text_line_height(font_size)
            + TABLE_CELL_VERTICAL_PADDING
            + 2.0;
        if let Some(row_position) = table_axis_position(cell.row(), origin_row, rows.len()) {
            let row_span = usize::try_from(cell.row_span()).unwrap_or(1).max(1);
            ensure_table_span_size(
                &mut row_heights,
                row_position,
                row_span,
                required_height,
                TABLE_MAX_ROW_HEIGHT,
            );
        }
    }
    for (position, row) in rows.iter().enumerate() {
        if let Some(height) = row_overrides.get(&(page_number, row.index())) {
            row_heights[position] = clamp_table_row_height(*height);
        }
    }

    Some(TableHitGrid {
        column_edges: table_axis_edges(TABLE_ROW_HEADER_WIDTH, &column_widths),
        row_edges: table_axis_edges(TABLE_COLUMN_HEADER_HEIGHT, &row_heights),
        column_indices: columns.iter().map(|column| column.index()).collect(),
        row_indices: rows.iter().map(|row| row.index()).collect(),
        row_header_width: TABLE_ROW_HEADER_WIDTH,
        column_header_height: TABLE_COLUMN_HEADER_HEIGHT,
    })
}

fn plain_table_hit_grid(
    page: &DocumentPage,
    column_overrides: &BTreeMap<(u32, u32), f32>,
    row_overrides: &BTreeMap<(u32, u32), f32>,
) -> Option<TableHitGrid> {
    let mut row_count = 0_usize;
    let mut column_count = 1_usize;
    let mut column_widths = Vec::<f32>::new();
    for line in page.text.lines().take(4000) {
        row_count += 1;
        let fields = line.split('\t').collect::<Vec<_>>();
        column_count = column_count.max(fields.len());
        if column_widths.len() < fields.len() {
            column_widths.resize(fields.len(), 180.0);
        }
        for (index, field) in fields.iter().enumerate() {
            let required = table_text_width_px(field, TABLE_DEFAULT_FONT_SIZE_PX, false)
                + TABLE_CELL_HORIZONTAL_PADDING
                + 2.0;
            column_widths[index] =
                column_widths[index].max(required.min(TABLE_AUTO_COLUMN_WIDTH_MAX));
        }
    }
    if row_count == 0 {
        return None;
    }
    column_widths.resize(column_count, 180.0);
    for (position, width) in column_widths.iter_mut().enumerate() {
        let index = u32::try_from(position).unwrap_or(u32::MAX);
        if let Some(override_width) = column_overrides.get(&(page.page_number, index)) {
            *width = clamp_table_column_width(*override_width);
        }
    }
    let mut row_heights = vec![24.0; row_count];
    for (position, height) in row_heights.iter_mut().enumerate() {
        let index = u32::try_from(position).unwrap_or(u32::MAX);
        if let Some(override_height) = row_overrides.get(&(page.page_number, index)) {
            *height = clamp_table_row_height(*override_height);
        }
    }
    Some(TableHitGrid {
        column_edges: table_axis_edges(TABLE_ROW_HEADER_WIDTH, &column_widths),
        row_edges: table_axis_edges(0.0, &row_heights),
        column_indices: (0..u32::try_from(column_count).unwrap_or(u32::MAX)).collect(),
        row_indices: (0..u32::try_from(row_count).unwrap_or(u32::MAX)).collect(),
        row_header_width: TABLE_ROW_HEADER_WIDTH,
        column_header_height: 0.0,
    })
}

fn table_axis_position(index: u32, origin: u32, length: usize) -> Option<usize> {
    index
        .checked_sub(origin)
        .and_then(|position| usize::try_from(position).ok())
        .filter(|position| *position < length)
}

fn table_axis_edges(start: f32, sizes: &[f32]) -> Vec<f32> {
    let mut edges = Vec::with_capacity(sizes.len() + 1);
    edges.push(start);
    let mut cursor = start;
    for size in sizes {
        cursor += *size;
        edges.push(cursor);
    }
    edges
}

fn ensure_table_span_size(
    sizes: &mut [f32],
    start: usize,
    span: usize,
    required: f32,
    maximum: f32,
) {
    let end = start.saturating_add(span.max(1)).min(sizes.len());
    if start >= end {
        return;
    }
    let current = sizes[start..end].iter().sum::<f32>();
    if current >= required {
        return;
    }
    let last = end - 1;
    let allowed = (maximum - sizes[last]).max(0.0);
    sizes[last] += (required - current).min(allowed);
}

fn clamp_table_column_width(width: f32) -> f32 {
    if width.is_finite() {
        width.clamp(TABLE_MIN_COLUMN_WIDTH, TABLE_MAX_COLUMN_WIDTH)
    } else {
        TABLE_MIN_COLUMN_WIDTH
    }
}

fn clamp_table_row_height(height: f32) -> f32 {
    if height.is_finite() {
        height.clamp(TABLE_MIN_ROW_HEIGHT, TABLE_MAX_ROW_HEIGHT)
    } else {
        TABLE_MIN_ROW_HEIGHT
    }
}

fn table_cell_font_size(cell: &TableCell) -> f32 {
    cell.style()
        .font_size_px()
        .unwrap_or(TABLE_DEFAULT_FONT_SIZE_PX)
        .clamp(6.0, 96.0)
}

fn table_text_line_height(font_size_px: f32) -> f32 {
    font_size_px * TABLE_TEXT_LINE_HEIGHT
}

fn table_text_width_px(text: &str, font_size_px: f32, bold: bool) -> f32 {
    let width = text
        .split('\n')
        .map(|line| table_single_line_text_width_px(line, font_size_px))
        .fold(0.0_f32, f32::max);
    if bold { width * 1.04 } else { width }
}

fn table_single_line_text_width_px(line: &str, font_size_px: f32) -> f32 {
    line.chars().map(table_character_width_factor).sum::<f32>() * font_size_px
}

fn table_character_width_factor(character: char) -> f32 {
    if character.is_whitespace() {
        0.32
    } else if character.is_ascii_uppercase()
        || matches!(character, 'M' | 'W' | '@' | '#' | '%' | '&')
    {
        0.72
    } else if character.is_ascii() {
        0.58
    } else if table_is_wide_character(character) {
        1.0
    } else {
        0.9
    }
}

fn table_is_wide_character(character: char) -> bool {
    matches!(
        character as u32,
        0x1100..=0x115F
            | 0x2E80..=0xA4CF
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFE30..=0xFE6F
            | 0xFF00..=0xFF60
            | 0xFFE0..=0xFFE6
            | 0x1F300..=0x1FAFF
    )
}

fn table_wrapped_line_count(
    text: &str,
    available_width: f32,
    font_size_px: f32,
    bold: bool,
) -> usize {
    let bold_factor = if bold { 1.04 } else { 1.0 };
    text.split('\n')
        .map(|line| {
            let width = table_single_line_text_width_px(line, font_size_px) * bold_factor;
            if width <= available_width {
                1
            } else {
                (width / available_width).ceil().max(1.0) as usize
            }
        })
        .sum::<usize>()
        .max(1)
}

fn table_page_with_geometry(table: &TablePage, geometry: &TableHitGrid) -> TablePage {
    table
        .clone()
        .with_columns(
            table
                .columns()
                .iter()
                .enumerate()
                .filter_map(|(position, column)| {
                    geometry
                        .column_width_at(position)
                        .map(|width| TableColumn::new(column.index(), width))
                })
                .collect(),
        )
        .with_rows(
            table
                .rows()
                .iter()
                .enumerate()
                .filter_map(|(position, row)| {
                    geometry
                        .row_height_at(position)
                        .map(|height| TableRow::new(row.index(), height))
                })
                .collect(),
        )
}

fn table_select_all(
    page: &DocumentPage,
    column_overrides: &BTreeMap<(u32, u32), f32>,
    row_overrides: &BTreeMap<(u32, u32), f32>,
) -> Option<TableSelection> {
    if let Some(table) = page.table.as_ref() {
        if table.rows().is_empty() || table.columns().is_empty() {
            return None;
        }
        return Some(TableSelection::all(table));
    }
    let grid = table_hit_grid(Some(page), column_overrides, row_overrides)?;
    grid.select_hit(TableHit::All)
}

fn expand_table_selection_for_merges(
    page: Option<&DocumentPage>,
    selection: TableSelection,
) -> TableSelection {
    let Some(table) = page.and_then(|page| page.table.as_ref()) else {
        return selection;
    };
    let mut output = selection;
    loop {
        let mut changed = false;
        for cell in table.cells() {
            let cell_end_row = cell.row().saturating_add(cell.row_span().saturating_sub(1));
            let cell_end_column = cell
                .column()
                .saturating_add(cell.column_span().saturating_sub(1));
            let overlaps = cell.row() <= output.last_row()
                && cell_end_row >= output.first_row()
                && cell.column() <= output.last_column()
                && cell_end_column >= output.first_column();
            if !overlaps {
                continue;
            }
            let first_row = output.first_row().min(cell.row());
            let last_row = output.last_row().max(cell_end_row);
            let first_column = output.first_column().min(cell.column());
            let last_column = output.last_column().max(cell_end_column);
            let expanded = TableSelection::between(first_row, first_column, last_row, last_column);
            if expanded != output {
                output = expanded;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    output
}

fn plain_table_clipboard(
    page: &DocumentPage,
    selection: Option<TableSelection>,
) -> Result<ClipboardTable, ClipboardError> {
    let rows = page.text.lines().take(4000).collect::<Vec<_>>();
    if rows.is_empty() {
        return Err(ClipboardError::EmptySelection);
    }
    let column_count = rows
        .iter()
        .map(|line| line.split('\t').count())
        .max()
        .unwrap_or(1)
        .max(1);
    let selection = selection.unwrap_or_else(|| {
        TableSelection::between(
            0,
            0,
            u32::try_from(rows.len() - 1).unwrap_or(0),
            u32::try_from(column_count - 1).unwrap_or(0),
        )
    });
    let first_row = usize::try_from(selection.first_row())
        .unwrap_or(0)
        .min(rows.len() - 1);
    let last_row = usize::try_from(selection.last_row())
        .unwrap_or(rows.len() - 1)
        .min(rows.len() - 1);
    let first_column = usize::try_from(selection.first_column())
        .unwrap_or(0)
        .min(column_count - 1);
    let last_column = usize::try_from(selection.last_column())
        .unwrap_or(column_count - 1)
        .min(column_count - 1);
    let row_count = last_row.saturating_sub(first_row).saturating_add(1);
    let column_count = last_column.saturating_sub(first_column).saturating_add(1);
    let columns = (0..column_count)
        .map(|index| TableColumn::new(index as u32, 180.0))
        .collect::<Vec<_>>();
    let row_layout = (0..row_count)
        .map(|index| TableRow::new(index as u32, 24.0))
        .collect::<Vec<_>>();
    let mut cells = Vec::new();
    for relative_row in 0..row_count {
        let line = rows[first_row + relative_row];
        let fields = line.split('\t').collect::<Vec<_>>();
        for relative_column in 0..column_count {
            let text = fields
                .get(first_column + relative_column)
                .copied()
                .unwrap_or_default();
            if text.is_empty() {
                continue;
            }
            cells.push(ClipboardTableCell::new(
                relative_row as u32,
                relative_column as u32,
                text,
                TableCellKind::Text,
                TableCellStyle::default(),
            ));
        }
    }
    Ok(ClipboardTable::new(None)
        .with_columns(columns)
        .with_rows(row_layout)
        .with_cells(cells))
}

fn table_bundle_for_tab(tab: &DocumentTab) -> Result<ClipboardBundle, ClipboardError> {
    let page = tab
        .document
        .pages
        .iter()
        .find(|page| page.page_number == tab.active_page)
        .or_else(|| tab.document.pages.first())
        .ok_or(ClipboardError::EmptySelection)?;
    let table = if let Some(table) = page.table.as_ref() {
        let geometry = table_hit_grid(Some(page), &tab.table_column_widths, &tab.table_row_heights);
        let effective = geometry
            .as_ref()
            .map(|geometry| table_page_with_geometry(table, geometry));
        let source = effective.as_ref().unwrap_or(table);
        let selection = tab
            .table_selection
            .unwrap_or_else(|| TableSelection::all(source));
        ClipboardTable::from_table_page(source, selection)
    } else {
        plain_table_clipboard(page, tab.table_selection)?
    };
    ClipboardBundle::from_table(&table)
}

fn image_clipboard_bundle(path: &Path) -> Result<ClipboardBundle, ClipboardError> {
    let is_svg = path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("svg"));
    if is_svg {
        let svg = std::fs::read_to_string(path)
            .map_err(|error| ClipboardError::ImageEncoding(error.to_string()))?;
        return Ok(ClipboardBundle::from_svg(svg));
    }
    let image = image::open(path)
        .map_err(|error| ClipboardError::ImageEncoding(error.to_string()))?
        .into_rgba8();
    let (width, height) = image.dimensions();
    if u64::from(width).saturating_mul(u64::from(height)) > 40_000_000 {
        return Err(ClipboardError::ImageEncoding(
            "image is too large to place on the clipboard".to_owned(),
        ));
    }
    ClipboardImage::from_rgba(width, height, image.into_raw()).map(ClipboardBundle::from_image)
}

fn clipboard_bundle_for_tab(
    tab: &DocumentTab,
    window: &mut Window,
    app: &mut gpui_kit::App,
) -> Result<ClipboardBundle, ClipboardError> {
    match tab.document.viewer {
        ViewerKind::Text => {
            let selected = tab
                .text_view
                .as_ref()
                .map(|view| view.read(app).selected_text())
                .filter(|text| !text.is_empty())
                .or_else(|| {
                    let text = gpui_kit::base::TextSelection::selected_text(window, app);
                    (!text.is_empty()).then_some(text)
                });
            if let Some(selected) = selected {
                return Ok(ClipboardBundle::text(
                    &selected,
                    tab.syntax_mode.uses_monospace(),
                ));
            }
            let body = document_text_body(tab);
            if body.is_empty() {
                Err(ClipboardError::EmptySelection)
            } else {
                Ok(ClipboardBundle::from_text_body(body))
            }
        }
        ViewerKind::Table => table_bundle_for_tab(tab),
        ViewerKind::Image => image_clipboard_bundle(&tab.path),
        ViewerKind::Pdf | ViewerKind::Office => {
            if let Some(page) = tab.page_objects.as_ref() {
                let selected = tab
                    .selected_page_objects
                    .iter()
                    .copied()
                    .collect::<Vec<_>>();
                page.clipboard_bundle(&selected, tab.page_clipboard_image.as_ref())
            } else if let Some(image) = tab.page_clipboard_image.as_ref() {
                Ok(ClipboardBundle::from_image(image.clone()))
            } else {
                let text = tab
                    .document
                    .pages
                    .iter()
                    .find(|page| page.page_number == tab.active_page)
                    .or_else(|| tab.document.pages.first())
                    .map(|page| page.text.clone())
                    .unwrap_or_default();
                (!text.is_empty())
                    .then(|| ClipboardBundle::text(&text, false))
                    .ok_or(ClipboardError::EmptySelection)
            }
        }
        ViewerKind::Audio | ViewerKind::Video => {
            let mut text = String::new();
            if let Some(MatchLocation::MediaRange { start_ms, end_ms }) =
                tab.selected.as_ref().map(|matched| matched.location)
            {
                for segment in &tab.document.media_segments {
                    if segment.end_ms >= start_ms && segment.start_ms <= end_ms {
                        if !text.is_empty() {
                            text.push('\n');
                        }
                        text.push_str(&segment.text);
                    }
                }
            }
            if text.is_empty() {
                text = tab
                    .document
                    .pages
                    .first()
                    .map(|page| page.text.clone())
                    .unwrap_or_default();
            }
            if text.is_empty() {
                text = tab.path.display().to_string();
            }
            Ok(ClipboardBundle::text(&text, false))
        }
        ViewerKind::Unsupported => Err(ClipboardError::EmptySelection),
    }
}

fn copy_success_message(kind: ClipboardContentKind) -> String {
    match kind {
        ClipboardContentKind::Text => tr!("copy.success_text"),
        ClipboardContentKind::Table => tr!("copy.success_table"),
        ClipboardContentKind::Image => tr!("copy.success_image"),
        ClipboardContentKind::Shape => tr!("copy.success_shape"),
        ClipboardContentKind::Mixed => tr!("copy.success_mixed"),
    }
}

fn render_table_selection_overlay(
    tab: &DocumentTab,
    geometry: &TableHitGrid,
) -> Option<gpui_kit::AnyElement> {
    let selection = tab.table_selection?;
    let first_column = geometry
        .column_indices
        .iter()
        .position(|index| *index == selection.first_column())?;
    let last_column = geometry
        .column_indices
        .iter()
        .position(|index| *index == selection.last_column())?;
    let first_row = geometry
        .row_indices
        .iter()
        .position(|index| *index == selection.first_row())?;
    let last_row = geometry
        .row_indices
        .iter()
        .position(|index| *index == selection.last_row())?;
    let left = *geometry.column_edges.get(first_column)?;
    let right = *geometry.column_edges.get(last_column + 1)?;
    let top = *geometry.row_edges.get(first_row)?;
    let bottom = *geometry.row_edges.get(last_row + 1)?;
    Some(
        div()
            .id(format!("table-selection-{}", tab.document_id))
            .observe()
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px((right - left).max(1.0)))
            .h(px((bottom - top).max(1.0)))
            .bg(theme::accent().opacity(0.16))
            .border_1()
            .border_color(theme::accent())
            .into_any_element(),
    )
}

fn selection_cell_count(selection: TableSelection, geometry: &TableHitGrid) -> usize {
    let Some(first_row) = geometry
        .row_indices
        .iter()
        .position(|index| *index == selection.first_row())
    else {
        return 0;
    };
    let Some(last_row) = geometry
        .row_indices
        .iter()
        .position(|index| *index == selection.last_row())
    else {
        return 0;
    };
    let Some(first_column) = geometry
        .column_indices
        .iter()
        .position(|index| *index == selection.first_column())
    else {
        return 0;
    };
    let Some(last_column) = geometry
        .column_indices
        .iter()
        .position(|index| *index == selection.last_column())
    else {
        return 0;
    };
    let rows = last_row.saturating_sub(first_row).saturating_add(1);
    let columns = last_column.saturating_sub(first_column).saturating_add(1);
    rows.saturating_mul(columns)
}

fn table_scroll_content(
    tab: &DocumentTab,
    page_number: u32,
    content: gpui_kit::AnyElement,
    table_size: (f32, f32),
    layers: TableScrollLayers,
) -> gpui_kit::AnyElement {
    let TableScrollLayers {
        overlays,
        resize_handles,
        resize_workspace,
    } = layers;
    div()
        .id(format!("table-viewer-{}", tab.document_id))
        .observe()
        .flex_1()
        .min_w(px(0.))
        .min_h(px(0.))
        .v_flex()
        .child(
            div()
                .id(format!(
                    "table-scroll-area-{}-{page_number}",
                    tab.document_id
                ))
                .observe()
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .child(
                    div()
                        .size_full()
                        .self_start()
                        .overflow_scrollbar()
                        .id(format!("table-scroll-{}-{page_number}", tab.document_id))
                        .child(
                            div().p_4().child(
                                div()
                                    .relative()
                                    .w(px(table_size.0))
                                    .h(px(table_size.1))
                                    .child(content)
                                    .children(overlays)
                                    .children(resize_handles)
                                    .on_drag_move(
                                        move |event: &DragMoveEvent<TableResizeDrag>, _, cx| {
                                            let drag = event.drag(cx).clone();
                                            let _ = resize_workspace.update(cx, |this, cx| {
                                                this.update_table_resize(
                                                    &drag,
                                                    event.event.position,
                                                    cx,
                                                );
                                            });
                                        },
                                    ),
                            ),
                        ),
                ),
        )
        .into_any_element()
}

fn render_page_selection_overlays(
    tab: &DocumentTab,
    paper_width: f32,
    paper_height: f32,
) -> Vec<gpui_kit::AnyElement> {
    let mut overlays = Vec::new();
    if let Some(page) = tab.page_objects.as_ref() {
        for index in &tab.selected_page_objects {
            let Some(object) = page.objects().get(*index) else {
                continue;
            };
            let bounds = object.bounds();
            overlays.push(
                div()
                    .id(format!("page-object-selection-{}-{index}", tab.document_id))
                    .observe()
                    .absolute()
                    .left(px(bounds.x() * paper_width))
                    .top(px(bounds.y() * paper_height))
                    .w(px((bounds.width() * paper_width).max(1.0)))
                    .h(px((bounds.height() * paper_height).max(1.0)))
                    .bg(theme::accent().opacity(0.16))
                    .border_1()
                    .border_color(theme::accent())
                    .rounded_sm()
                    .into_any_element(),
            );
        }
    }
    if let Some(marquee) = tab.page_marquee {
        let bounds = marquee.bounds();
        overlays.push(
            div()
                .id(format!("page-marquee-{}", tab.document_id))
                .observe()
                .absolute()
                .left(px(bounds.x() * paper_width))
                .top(px(bounds.y() * paper_height))
                .w(px((bounds.width() * paper_width).max(1.0)))
                .h(px((bounds.height() * paper_height).max(1.0)))
                .bg(theme::accent().opacity(0.08))
                .border_1()
                .border_color(theme::accent())
                .into_any_element(),
        );
    }
    overlays
}

fn pointer_local(
    state: &Entity<ViewerPointerState>,
    position: gpui_kit::Point<Pixels>,
    cx: &gpui_kit::App,
) -> Option<(f32, f32)> {
    let bounds = state.read(cx).bounds;
    let width = f32::from(bounds.size.width);
    let height = f32::from(bounds.size.height);
    if width <= 0.0 || height <= 0.0 {
        return None;
    }
    Some((
        f32::from(position.x - bounds.left()),
        f32::from(position.y - bounds.top()),
    ))
}

fn pointer_normalized(
    state: &Entity<ViewerPointerState>,
    position: gpui_kit::Point<Pixels>,
    cx: &gpui_kit::App,
) -> Option<(f32, f32)> {
    let bounds = state.read(cx).bounds;
    let width = f32::from(bounds.size.width);
    let height = f32::from(bounds.size.height);
    if width <= 0.0 || height <= 0.0 {
        return None;
    }
    Some((
        (f32::from(position.x - bounds.left()) / width).clamp(0.0, 1.0),
        (f32::from(position.y - bounds.top()) / height).clamp(0.0, 1.0),
    ))
}

fn media_duration(document: &ExtractedDocument, metadata: MediaMetadata) -> Option<u64> {
    metadata.duration_ms.or_else(|| {
        document
            .media_segments
            .iter()
            .map(|segment| segment.end_ms)
            .max()
            .filter(|duration| *duration > 0)
    })
}

fn format_bytes(bytes: u64) -> String {
    const MIB: f64 = 1024.0 * 1024.0;
    format!("{:.0} MB", bytes as f64 / MIB)
}

fn media_pointer_ratio(
    state: &Entity<MediaSeekState>,
    position: gpui_kit::Point<Pixels>,
    cx: &gpui_kit::App,
) -> Option<f32> {
    let bounds = state.read(cx).bounds;
    let width = f32::from(bounds.size.width);
    if width <= 0.0 {
        return None;
    }
    Some((f32::from(position.x - bounds.left()) / width).clamp(0.0, 1.0))
}

fn load_image_frame(path: &Path) -> Option<Arc<RenderImage>> {
    if !path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("ico"))
    {
        return None;
    }
    load_render_image(path, false)
}

fn load_render_image(path: &Path, adapt_document: bool) -> Option<Arc<RenderImage>> {
    let mut image = image::open(path).ok()?.into_rgba8();
    if adapt_document {
        document_theme::adapt_document_page(
            &mut image,
            theme::paper().into(),
            theme::paper_text().into(),
        );
    }
    Some(crate::render_image::from_rgba(image))
}

fn settings_card(
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
    control: impl IntoElement,
) -> gpui_kit::AnyElement {
    let title = title.into();
    let description = description.into();
    div()
        .v_flex()
        .gap_4()
        .rounded_lg()
        .border_1()
        .border_color(theme::panel_border())
        .bg(theme::sidebar())
        .p_5()
        .child(
            div()
                .v_flex()
                .gap_1()
                .child(
                    div()
                        .text_base()
                        .font_semibold()
                        .text_color(theme::foreground())
                        .child(title),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::muted_foreground())
                        .child(description),
                ),
        )
        .child(control)
        .into_any_element()
}

fn ocr_language_label(language: OcrLanguage) -> SharedString {
    match language {
        OcrLanguage::Auto => tr!("language.auto"),
        OcrLanguage::SimplifiedChinese => tr!("language.simplified_chinese"),
        OcrLanguage::TraditionalChinese => tr!("language.traditional_chinese"),
        OcrLanguage::English => tr!("language.english"),
        OcrLanguage::Spanish => tr!("language.spanish"),
        OcrLanguage::Japanese => tr!("language.japanese"),
    }
    .into()
}

fn speech_language_label(language: SpeechLanguage) -> SharedString {
    match language {
        SpeechLanguage::Auto => tr!("language.auto_detect"),
        SpeechLanguage::Chinese => tr!("language.chinese"),
        SpeechLanguage::English => tr!("language.english"),
        SpeechLanguage::Spanish => tr!("language.spanish"),
        SpeechLanguage::Japanese => tr!("language.japanese"),
    }
    .into()
}

fn setting_row(
    label: impl Into<SharedString>,
    description: impl Into<SharedString>,
    control: impl IntoElement,
) -> gpui_kit::AnyElement {
    let label = label.into();
    let description = description.into();
    div()
        .h_flex()
        .gap_4()
        .child(
            div()
                .flex_1()
                .v_flex()
                .gap_1()
                .child(div().text_sm().text_color(theme::foreground()).child(label))
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::muted_foreground())
                        .child(description),
                ),
        )
        .child(control)
        .into_any_element()
}

const PAGE_BASE_SCALE: f32 = 1.2;
const PAGE_MIN_WIDTH: f32 = 320.0;
const PAGE_MIN_HEIGHT: f32 = 180.0;
const PAGE_MAX_WIDTH: f32 = 2400.0;
const PAGE_MAX_HEIGHT: f32 = 3200.0;
const ACTIVITY_BAR_WIDTH: f32 = 48.0;
const PAGE_VIEWER_PADDING: f32 = 48.0;
const PAGE_SCROLLBAR_ALLOWANCE: f32 = 16.0;

fn sidebar_width_for_screen(screen: Screen) -> f32 {
    match screen {
        Screen::Search => 360.0,
        Screen::Explorer => 300.0,
        Screen::Settings => 240.0,
    }
}

fn initial_page_zoom(
    viewer: ViewerKind,
    page: Option<&DocumentPage>,
    window_width: f32,
    sidebar_visible: bool,
    screen: Screen,
) -> f32 {
    if !matches!(viewer, ViewerKind::Pdf | ViewerKind::Office) {
        return 1.0;
    }
    let Some(page) = page else {
        return 1.0;
    };
    let sidebar = if sidebar_visible {
        sidebar_width_for_screen(screen)
    } else {
        0.0
    };
    let available = (window_width
        - ACTIVITY_BAR_WIDTH
        - sidebar
        - PAGE_VIEWER_PADDING
        - PAGE_SCROLLBAR_ALLOWANCE)
        .max(240.0);
    let page_width = page.width.max(1.0) * PAGE_BASE_SCALE;
    let fit = (available / page_width).clamp(0.5, 1.0);
    if fit >= 0.999 {
        1.0
    } else {
        (fit * 20.0).floor() / 20.0
    }
}

fn page_display_size(page_width: f32, page_height: f32, zoom: f32) -> (f32, f32) {
    let zoom = zoom.clamp(0.5, 3.0);
    let width = page_width.max(1.0) * PAGE_BASE_SCALE * zoom;
    let height = page_height.max(1.0) * PAGE_BASE_SCALE * zoom;
    let upscale = (PAGE_MIN_WIDTH / width)
        .max(PAGE_MIN_HEIGHT / height)
        .max(1.0);
    let width = width * upscale;
    let height = height * upscale;
    let downscale = (PAGE_MAX_WIDTH / width)
        .min(PAGE_MAX_HEIGHT / height)
        .min(1.0);
    (width * downscale, height * downscale)
}

fn viewer_label(viewer: ViewerKind) -> String {
    match viewer {
        ViewerKind::Text => tr!("viewer.text"),
        ViewerKind::Pdf => "PDF".to_owned(),
        ViewerKind::Office => "Office".to_owned(),
        ViewerKind::Table => tr!("viewer.table"),
        ViewerKind::Image => tr!("viewer.image"),
        ViewerKind::Audio => tr!("viewer.audio"),
        ViewerKind::Video => tr!("viewer.video"),
        ViewerKind::Unsupported => tr!("viewer.unsupported"),
    }
}

fn file_name_label(path: &Path) -> String {
    path.file_name()
        .and_then(|name| name.to_str())
        .map(str::to_owned)
        .unwrap_or_else(|| path.display().to_string())
}

fn relative_parent_label(relative_path: &str) -> Option<String> {
    Path::new(relative_path)
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .map(|parent| parent.display().to_string())
}

fn file_format_badge(path: &Path) -> gpui_kit::AnyElement {
    div()
        .w_12()
        .h_5()
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded_sm()
        .bg(theme::hover())
        .font_family(theme::MONO_FONT_FAMILY)
        .text_xs()
        .text_color(theme::muted_foreground())
        .child(file_extension_label(path))
        .into_any_element()
}

fn file_extension_label(path: &Path) -> String {
    path.extension()
        .and_then(|extension| extension.to_str())
        .filter(|extension| !extension.is_empty())
        .map_or_else(
            || "FILE".to_owned(),
            |extension| extension.to_ascii_uppercase(),
        )
}

fn table_viewer_label(path: &Path) -> String {
    match path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("xls" | "xlsx" | "xlsm" | "xlsb") => tr!("viewer.excel_worksheet"),
        Some("mdb" | "accdb") => tr!("viewer.access_table"),
        Some("mpp") => tr!("viewer.project_tasks"),
        _ => tr!("viewer.data_table"),
    }
}

fn match_location_label(location: MatchLocation) -> String {
    match location {
        MatchLocation::TextLine { line, .. } => line.to_string(),
        MatchLocation::PdfPage { page, .. } | MatchLocation::OfficePage { page, .. } => {
            format!("P{page}")
        }
        MatchLocation::ImageRegion { .. } => "IMG".to_owned(),
        MatchLocation::MediaRange { start_ms, .. } => format_timecode(start_ms),
    }
}

fn match_element_id(document_id: &DocumentId, matched: &Match) -> String {
    let location = match matched.location {
        MatchLocation::TextLine { line, column } => format!("line-{line}-{column}"),
        MatchLocation::PdfPage { page, .. } => format!("pdf-{page}-{}", matched.line_number),
        MatchLocation::OfficePage { page, .. } => {
            format!("office-{page}-{}", matched.line_number)
        }
        MatchLocation::ImageRegion { .. } => format!("image-{}", matched.line_number),
        MatchLocation::MediaRange { start_ms, .. } => format!("media-{start_ms}"),
    };
    format!("result-match-{document_id}-{location}")
}

fn render_text_lines(
    text: &str,
    tab: &DocumentTab,
    highlight_query: Option<&CompiledQuery>,
) -> Vec<gpui_kit::AnyElement> {
    const MAX_RENDERED_LINES: usize = 5000;
    let font_family = if tab.syntax_mode.uses_monospace() {
        theme::MONO_FONT_FAMILY
    } else {
        theme::UI_FONT_FAMILY
    };
    let selected_line = match tab.selected.as_ref().map(|selected| selected.location) {
        Some(MatchLocation::TextLine { line, .. }) => Some(line as usize),
        _ => None,
    };
    let mut lines = text
        .lines()
        .take(MAX_RENDERED_LINES)
        .enumerate()
        .map(|(index, line)| {
            let line_number = index + 1;
            let active = selected_line == Some(line_number);
            let syntax_spans = tab
                .syntax_spans
                .get(index)
                .map(Vec::as_slice)
                .unwrap_or_default();
            let search_spans = highlight_query
                .map(|query| query.highlight_spans(line))
                .unwrap_or_default();
            let heading = syntax_spans
                .first()
                .is_some_and(|span| span.kind == SyntaxKind::Heading);
            let content = render_syntax_line(line, syntax_spans, &search_spans);
            div()
                .min_h(px(if heading { 26. } else { 20. }))
                .h_flex()
                .bg(if active {
                    theme::current_match()
                } else {
                    theme::editor()
                })
                .child(
                    div()
                        .w(px(52.))
                        .pr_3()
                        .text_right()
                        .text_color(theme::muted_foreground())
                        .child(line_number.to_string()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .h_flex()
                        .items_center()
                        .whitespace_nowrap()
                        .font_family(font_family)
                        .children(content),
                )
                .into_any_element()
        })
        .collect::<Vec<_>>();
    if text.lines().count() > MAX_RENDERED_LINES {
        lines.push(
            div()
                .p_3()
                .text_color(theme::warning())
                .child(tr!("status.text_truncated", lines = MAX_RENDERED_LINES))
                .into_any_element(),
        );
    }
    lines
}

fn render_syntax_line(
    line: &str,
    syntax_spans: &[SyntaxSpan],
    search_spans: &[HighlightSpan],
) -> Vec<gpui_kit::AnyElement> {
    if line.is_empty() {
        return vec![div().child(" ").into_any_element()];
    }

    let mut boundaries = Vec::with_capacity(syntax_spans.len() * 2 + search_spans.len() * 2 + 2);
    boundaries.push(0);
    boundaries.push(line.len());
    boundaries.extend(
        syntax_spans
            .iter()
            .flat_map(|span| [span.start.min(line.len()), span.end.min(line.len())]),
    );
    boundaries.extend(
        search_spans
            .iter()
            .flat_map(|span| [span.start.min(line.len()), span.end.min(line.len())]),
    );
    boundaries.sort_unstable();
    boundaries.dedup();

    boundaries
        .windows(2)
        .filter_map(|range| {
            let (start, end) = (range[0], range[1]);
            if start >= end || !line.is_char_boundary(start) || !line.is_char_boundary(end) {
                return None;
            }
            let syntax = syntax_spans
                .iter()
                .rev()
                .find(|span| span.start <= start && span.end >= end)
                .map_or(SyntaxKind::Plain, |span| span.kind);
            let matched = search_spans
                .iter()
                .any(|span| span.start < end && span.end > start);
            let mut fragment = div().flex_shrink_0().child(line[start..end].to_owned());
            if matched {
                fragment = fragment
                    .bg(theme::current_match_text())
                    .text_color(theme::editor())
                    .font_semibold();
            } else {
                fragment = fragment.text_color(syntax_color(syntax));
            }
            if matches!(syntax, SyntaxKind::Heading) {
                fragment = fragment.font_semibold();
            } else if matches!(
                syntax,
                SyntaxKind::Keyword | SyntaxKind::TypeName | SyntaxKind::Function
            ) {
                fragment = fragment.font_medium();
            }
            Some(fragment.into_any_element())
        })
        .collect()
}

fn syntax_color(kind: SyntaxKind) -> gpui_kit::Hsla {
    match kind {
        SyntaxKind::Plain => theme::foreground(),
        SyntaxKind::Keyword => theme::syntax_keyword(),
        SyntaxKind::String => theme::syntax_string(),
        SyntaxKind::Number => theme::syntax_number(),
        SyntaxKind::Comment => theme::syntax_comment(),
        SyntaxKind::TypeName => theme::syntax_type(),
        SyntaxKind::Function => theme::syntax_function(),
        SyntaxKind::Macro => theme::syntax_meta(),
        SyntaxKind::Tag => theme::syntax_tag(),
        SyntaxKind::Attribute => theme::syntax_attribute(),
        SyntaxKind::Heading => theme::syntax_heading(),
        SyntaxKind::Link => theme::syntax_link(),
        SyntaxKind::Punctuation => theme::syntax_punctuation(),
        SyntaxKind::Meta => theme::syntax_meta(),
    }
}

const TABLE_ROW_HEADER_WIDTH: f32 = 56.0;
const TABLE_COLUMN_HEADER_HEIGHT: f32 = 28.0;
const TABLE_MIN_COLUMN_WIDTH: f32 = 24.0;
const TABLE_MAX_COLUMN_WIDTH: f32 = 800.0;
const TABLE_AUTO_COLUMN_WIDTH_MAX: f32 = 480.0;
const TABLE_MIN_ROW_HEIGHT: f32 = 16.0;
const TABLE_MAX_ROW_HEIGHT: f32 = 400.0;
const TABLE_DEFAULT_FONT_SIZE_PX: f32 = 14.0;
const TABLE_TEXT_LINE_HEIGHT: f32 = 1.2;
const TABLE_CELL_HORIZONTAL_PADDING: f32 = 16.0;
const TABLE_CELL_VERTICAL_PADDING: f32 = 4.0;
const TABLE_RESIZE_HANDLE_SIZE: f32 = 8.0;

#[derive(Debug, Clone, Copy)]
enum CellBorderSide {
    Left,
    Right,
    Top,
    Bottom,
}

fn render_plain_table_rows(
    page: Option<&DocumentPage>,
    geometry: Option<&TableHitGrid>,
    highlight_query: Option<&CompiledQuery>,
) -> Vec<gpui_kit::AnyElement> {
    let table = page.map_or("", |page| page.text.as_str());
    let Some(geometry) = geometry else {
        return Vec::new();
    };
    table
        .lines()
        .take(4000)
        .enumerate()
        .map(|(row_index, line)| {
            let height = geometry.row_height_at(row_index).unwrap_or(24.0);
            let spans = highlight_query
                .map(|query| query.highlight_spans(line))
                .unwrap_or_default();
            let is_header = row_index == 0;
            let fields = line.split('\t').collect::<Vec<_>>();
            div()
                .h(px(height))
                .h_flex()
                .items_center()
                .bg(if is_header {
                    theme::selected_row()
                } else {
                    theme::editor()
                })
                .border_b_1()
                .border_color(theme::panel_border())
                .when(is_header, |this| this.font_medium())
                .child(
                    div()
                        .w(px(geometry.row_header_width))
                        .px_2()
                        .text_right()
                        .text_xs()
                        .text_color(theme::muted_foreground())
                        .child((row_index + 1).to_string()),
                )
                .children({
                    let mut cell_offset = 0_usize;
                    (0..geometry.column_indices.len())
                        .map(|position| {
                            let cell = fields.get(position).copied().unwrap_or_default();
                            let cell_end = cell_offset.saturating_add(cell.len());
                            let local_spans = spans
                                .iter()
                                .filter(|span| span.start < cell_end && span.end > cell_offset)
                                .map(|span| HighlightSpan {
                                    start: span.start.saturating_sub(cell_offset),
                                    end: span.end.min(cell_end).saturating_sub(cell_offset),
                                })
                                .collect::<Vec<_>>();
                            cell_offset = cell_end.saturating_add(1);
                            let width = geometry.column_width_at(position).unwrap_or(180.0);
                            div()
                                .w(px(width))
                                .min_w(px(width))
                                .px_2()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .line_height(relative(TABLE_TEXT_LINE_HEIGHT))
                                .text_ellipsis()
                                .children(render_line_matches(cell, &local_spans))
                                .into_any_element()
                        })
                        .collect::<Vec<_>>()
                })
                .into_any_element()
        })
        .collect()
}

fn render_styled_table(
    table: &TablePage,
    document_id: &DocumentId,
    geometry: Option<&TableHitGrid>,
    highlight_query: Option<&CompiledQuery>,
) -> gpui_kit::AnyElement {
    let columns = table.columns();
    let rows = table.rows();
    let Some(geometry) = geometry else {
        return render_empty_table();
    };
    if columns.is_empty() || rows.is_empty() {
        return render_empty_table();
    }

    let column_edges = &geometry.column_edges;
    let row_edges = &geometry.row_edges;
    let table_width = column_edges
        .last()
        .copied()
        .unwrap_or(TABLE_ROW_HEADER_WIDTH);
    let table_height = row_edges
        .last()
        .copied()
        .unwrap_or(TABLE_COLUMN_HEADER_HEIGHT);

    let mut grid_lines = Vec::new();
    for &x in column_edges.iter().skip(1) {
        grid_lines.push(
            div()
                .absolute()
                .left(px(x))
                .top(px(TABLE_COLUMN_HEADER_HEIGHT))
                .w(px(1.))
                .h(px((table_height - TABLE_COLUMN_HEADER_HEIGHT).max(0.)))
                .bg(theme::panel_border())
                .into_any_element(),
        );
    }
    for &y in row_edges.iter().skip(1) {
        grid_lines.push(
            div()
                .absolute()
                .left(px(TABLE_ROW_HEADER_WIDTH))
                .top(px(y))
                .w(px((table_width - TABLE_ROW_HEADER_WIDTH).max(0.)))
                .h(px(1.))
                .bg(theme::panel_border())
                .into_any_element(),
        );
    }

    let mut cell_elements = Vec::with_capacity(table.cells().len());
    for cell in table.cells() {
        let Some(row_index) = geometry.row_position(cell.row()) else {
            continue;
        };
        let Some(column_index) = geometry.column_position(cell.column()) else {
            continue;
        };
        let row_end = row_index
            .saturating_add(usize::try_from(cell.row_span()).unwrap_or(1))
            .min(geometry.row_indices.len());
        let column_end = column_index
            .saturating_add(usize::try_from(cell.column_span()).unwrap_or(1))
            .min(geometry.column_indices.len());
        let Some(&x) = column_edges.get(column_index) else {
            continue;
        };
        let Some(&right) = column_edges.get(column_end) else {
            continue;
        };
        let Some(&y) = row_edges.get(row_index) else {
            continue;
        };
        let Some(&bottom) = row_edges.get(row_end) else {
            continue;
        };
        cell_elements.push(render_styled_table_cell(
            cell,
            document_id,
            x,
            y,
            (right - x).max(TABLE_MIN_COLUMN_WIDTH),
            (bottom - y).max(TABLE_MIN_ROW_HEIGHT),
            highlight_query,
        ));
    }

    let mut headers = Vec::new();
    headers.push(
        div()
            .absolute()
            .left(px(TABLE_ROW_HEADER_WIDTH))
            .top_0()
            .w(px((table_width - TABLE_ROW_HEADER_WIDTH).max(0.)))
            .h(px(TABLE_COLUMN_HEADER_HEIGHT))
            .bg(theme::sidebar())
            .border_b_1()
            .border_color(theme::panel_border())
            .into_any_element(),
    );
    headers.push(
        div()
            .absolute()
            .left_0()
            .top(px(TABLE_COLUMN_HEADER_HEIGHT))
            .w(px(TABLE_ROW_HEADER_WIDTH))
            .h(px((table_height - TABLE_COLUMN_HEADER_HEIGHT).max(0.)))
            .bg(theme::sidebar())
            .border_r_1()
            .border_color(theme::panel_border())
            .into_any_element(),
    );
    headers.push(
        div()
            .absolute()
            .left_0()
            .top_0()
            .w(px(TABLE_ROW_HEADER_WIDTH))
            .h(px(TABLE_COLUMN_HEADER_HEIGHT))
            .bg(theme::sidebar())
            .border_r_1()
            .border_b_1()
            .border_color(theme::panel_border())
            .into_any_element(),
    );
    for (position, column_index) in geometry.column_indices.iter().copied().enumerate() {
        let Some(&left) = column_edges.get(position) else {
            continue;
        };
        let Some(&right) = column_edges.get(position + 1) else {
            continue;
        };
        headers.push(
            div()
                .id(format!("table-column-header-{document_id}-{column_index}"))
                .observe()
                .absolute()
                .left(px(left))
                .top_0()
                .w(px(right - left))
                .h(px(TABLE_COLUMN_HEADER_HEIGHT))
                .h_flex()
                .justify_center()
                .border_r_1()
                .border_color(theme::panel_border())
                .text_xs()
                .text_color(theme::muted_foreground())
                .child(spreadsheet_column_label(column_index))
                .into_any_element(),
        );
    }
    for (position, row_index) in geometry.row_indices.iter().copied().enumerate() {
        let Some(&top) = row_edges.get(position) else {
            continue;
        };
        let Some(&bottom) = row_edges.get(position + 1) else {
            continue;
        };
        headers.push(
            div()
                .id(format!("table-row-header-{document_id}-{row_index}"))
                .observe()
                .absolute()
                .left_0()
                .top(px(top))
                .w(px(TABLE_ROW_HEADER_WIDTH))
                .h(px(bottom - top))
                .h_flex()
                .justify_end()
                .pr_2()
                .border_b_1()
                .border_color(theme::panel_border())
                .text_xs()
                .text_color(theme::muted_foreground())
                .child((row_index + 1).to_string())
                .into_any_element(),
        );
    }

    div()
        .id(format!("table-grid-{document_id}"))
        .observe()
        .relative()
        .w(px(table_width))
        .h(px(table_height))
        .bg(theme::editor())
        .children(grid_lines)
        .children(cell_elements)
        .children(headers)
        .into_any_element()
}

fn render_empty_table() -> gpui_kit::AnyElement {
    div()
        .min_w(px(320.))
        .min_h(px(160.))
        .flex()
        .items_center()
        .justify_center()
        .text_color(theme::muted_foreground())
        .child(tr!("viewer.empty_sheet"))
        .into_any_element()
}

fn render_styled_table_cell(
    cell: &TableCell,
    document_id: &DocumentId,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    highlight_query: Option<&CompiledQuery>,
) -> gpui_kit::AnyElement {
    let style = cell.style();
    let fill = style.fill();
    let background = fill
        .map(table_rgba_to_hsla)
        .or_else(|| (cell.row_span() > 1 || cell.column_span() > 1).then(theme::editor));
    let foreground = table_cell_text_color(style, fill);
    let spans = highlight_query
        .map(|query| query.highlight_spans(cell.text()))
        .unwrap_or_default();
    let horizontal = match style.horizontal_alignment() {
        TableHorizontalAlignment::General => match cell.kind() {
            TableCellKind::Number | TableCellKind::Date => TableHorizontalAlignment::Right,
            TableCellKind::Boolean | TableCellKind::Error => TableHorizontalAlignment::Center,
            TableCellKind::Text => TableHorizontalAlignment::Left,
        },
        alignment => alignment,
    };
    let vertical = style.vertical_alignment();
    let borders = style.borders();
    let content = div()
        .w_full()
        .min_w(px(0.))
        .when(style.wraps_text(), |this| this.whitespace_normal())
        .when(!style.wraps_text(), |this| {
            this.whitespace_nowrap().text_ellipsis()
        })
        .line_height(relative(TABLE_TEXT_LINE_HEIGHT))
        .when(
            matches!(horizontal, TableHorizontalAlignment::Center),
            |this| this.text_center(),
        )
        .when(
            matches!(horizontal, TableHorizontalAlignment::Right),
            |this| this.text_right(),
        )
        .when(
            matches!(
                horizontal,
                TableHorizontalAlignment::Left
                    | TableHorizontalAlignment::General
                    | TableHorizontalAlignment::Justify
                    | TableHorizontalAlignment::Distributed
            ),
            |this| this.text_left(),
        )
        .child(render_inline_highlight_text(cell.text(), &spans));
    div()
        .id(format!(
            "table-cell-{document_id}-{}-{}",
            cell.row(),
            cell.column()
        ))
        .observe()
        .aria_label(cell.text().to_owned())
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(width))
        .h(px(height))
        .flex()
        .px_2()
        .py_0p5()
        .overflow_hidden()
        .when_some(background, |this, background| this.bg(background))
        .text_color(foreground)
        .font_family(theme::UI_FONT_FAMILY)
        .text_size(px(style
            .font_size_px()
            .unwrap_or(TABLE_DEFAULT_FONT_SIZE_PX)))
        .line_height(relative(TABLE_TEXT_LINE_HEIGHT))
        .when(style.wraps_text(), |this| this.whitespace_normal())
        .when(!style.wraps_text(), |this| this.text_ellipsis())
        .when(style.is_bold(), |this| {
            this.font_weight(gpui_kit::FontWeight::BOLD)
        })
        .when(style.is_italic(), |this| this.italic())
        .when(style.is_underlined(), |this| this.underline())
        .when(style.is_struck_through(), |this| this.line_through())
        .when(
            matches!(
                horizontal,
                TableHorizontalAlignment::Left
                    | TableHorizontalAlignment::Justify
                    | TableHorizontalAlignment::Distributed
            ),
            |this| this.justify_start(),
        )
        .when(
            matches!(horizontal, TableHorizontalAlignment::Center),
            |this| this.justify_center(),
        )
        .when(
            matches!(horizontal, TableHorizontalAlignment::Right),
            |this| this.justify_end(),
        )
        .when(
            matches!(
                vertical,
                TableVerticalAlignment::Top
                    | TableVerticalAlignment::Justify
                    | TableVerticalAlignment::Distributed
            ),
            |this| this.items_start(),
        )
        .when(matches!(vertical, TableVerticalAlignment::Center), |this| {
            this.items_center()
        })
        .when(matches!(vertical, TableVerticalAlignment::Bottom), |this| {
            this.items_end()
        })
        .when_some(borders.left(), |this, border| {
            this.child(border_overlay(border, CellBorderSide::Left))
        })
        .when_some(borders.right(), |this, border| {
            this.child(border_overlay(border, CellBorderSide::Right))
        })
        .when_some(borders.top(), |this, border| {
            this.child(border_overlay(border, CellBorderSide::Top))
        })
        .when_some(borders.bottom(), |this, border| {
            this.child(border_overlay(border, CellBorderSide::Bottom))
        })
        .child(content)
        .into_any_element()
}

fn render_inline_highlight_text(text: &str, spans: &[HighlightSpan]) -> gpui_kit::AnyElement {
    let text = gpui_kit::SharedString::from(text.to_owned());
    if spans.is_empty() {
        return gpui_kit::StyledText::new(text).into_any_element();
    }
    let highlights = spans
        .iter()
        .filter(|span| {
            span.start < span.end
                && span.end <= text.len()
                && text.is_char_boundary(span.start)
                && text.is_char_boundary(span.end)
        })
        .map(|span| {
            (
                span.start..span.end,
                gpui_kit::HighlightStyle {
                    color: Some(theme::current_match_text()),
                    background_color: Some(theme::current_match()),
                    ..Default::default()
                },
            )
        })
        .collect::<Vec<_>>();
    gpui_kit::StyledText::new(text)
        .with_highlights(highlights)
        .into_any_element()
}

fn border_overlay(border: TableBorder, side: CellBorderSide) -> gpui_kit::AnyElement {
    let color = table_rgba_to_hsla(border.color());
    let width = px(border.width_px().max(1.0));
    match side {
        CellBorderSide::Left => div()
            .absolute()
            .left_0()
            .top_0()
            .w(width)
            .h_full()
            .bg(color)
            .into_any_element(),
        CellBorderSide::Right => div()
            .absolute()
            .right_0()
            .top_0()
            .w(width)
            .h_full()
            .bg(color)
            .into_any_element(),
        CellBorderSide::Top => div()
            .absolute()
            .left_0()
            .top_0()
            .w_full()
            .h(width)
            .bg(color)
            .into_any_element(),
        CellBorderSide::Bottom => div()
            .absolute()
            .left_0()
            .bottom_0()
            .w_full()
            .h(width)
            .bg(color)
            .into_any_element(),
    }
}

fn table_rgba_to_hsla(color: RgbaColor) -> gpui_kit::Hsla {
    gpui_kit::Rgba {
        r: f32::from(color.red()) / 255.0,
        g: f32::from(color.green()) / 255.0,
        b: f32::from(color.blue()) / 255.0,
        a: f32::from(color.alpha()) / 255.0,
    }
    .into()
}

fn table_cell_text_color(style: &TableCellStyle, fill: Option<RgbaColor>) -> gpui_kit::Hsla {
    if let Some(color) = style.text_color() {
        if fill.is_none() && color.is_neutral() {
            return theme::foreground();
        }
        return table_rgba_to_hsla(color);
    }
    if let Some(fill) = fill {
        return if table_relative_luma(fill) < 0.45 {
            table_rgba_to_hsla(RgbaColor::rgb(250, 250, 250))
        } else {
            table_rgba_to_hsla(RgbaColor::rgb(20, 20, 20))
        };
    }
    theme::foreground()
}

fn table_relative_luma(color: RgbaColor) -> f32 {
    let channel = |value: u8| {
        let value = f32::from(value) / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(color.red()) + 0.7152 * channel(color.green()) + 0.0722 * channel(color.blue())
}

fn spreadsheet_column_label(index: u32) -> String {
    let mut value = u64::from(index) + 1;
    let mut label = Vec::new();
    while value > 0 {
        let remainder = (value - 1) % 26;
        label.push(char::from(
            b'A'.saturating_add(u8::try_from(remainder).unwrap_or_default()),
        ));
        value = (value - 1) / 26;
    }
    label.into_iter().rev().collect()
}

fn render_page_lines(
    text: &str,
    tab: &DocumentTab,
    page_number: u32,
    highlight_query: Option<&CompiledQuery>,
) -> Vec<gpui_kit::AnyElement> {
    let selected_on_page = tab
        .selected
        .as_ref()
        .is_some_and(|selected| match selected.location {
            MatchLocation::PdfPage { page, .. } | MatchLocation::OfficePage { page, .. } => {
                page == page_number
            }
            _ => false,
        });
    let selected_line = if selected_on_page {
        tab.selected
            .as_ref()
            .map(|selected| selected.line_number as usize)
    } else {
        None
    };
    text.lines()
        .take(3000)
        .enumerate()
        .map(|(index, line)| {
            let active = selected_line == Some(index + 1);
            let spans = highlight_query
                .map(|query| query.highlight_spans(line))
                .unwrap_or_default();
            div()
                .min_h(px(22.))
                .h_flex()
                .child(
                    div()
                        .w(px(40.))
                        .pr_3()
                        .text_right()
                        .opacity(0.55)
                        .child((index + 1).to_string()),
                )
                .child(
                    div()
                        .flex_1()
                        .whitespace_nowrap()
                        .when(active, |this| {
                            this.bg(theme::current_match())
                                .text_color(theme::current_match_text())
                        })
                        .children(render_line_matches(line, &spans)),
                )
                .into_any_element()
        })
        .collect()
}

fn render_line_matches(line: &str, spans: &[HighlightSpan]) -> Vec<gpui_kit::AnyElement> {
    if spans.is_empty() {
        return vec![div().child(line.to_owned()).into_any_element()];
    }
    let mut elements = Vec::new();
    let mut cursor = 0;
    for span in spans {
        if span.start < cursor || span.end > line.len() {
            continue;
        }
        if span.start > cursor {
            elements.push(
                div()
                    .child(line[cursor..span.start].to_owned())
                    .into_any_element(),
            );
        }
        elements.push(
            div()
                .bg(theme::current_match())
                .text_color(theme::current_match_text())
                .child(line[span.start..span.end].to_owned())
                .into_any_element(),
        );
        cursor = span.end;
    }
    if cursor < line.len() {
        elements.push(div().child(line[cursor..].to_owned()).into_any_element());
    }
    elements
}

fn format_timecode(milliseconds: u64) -> String {
    let total_seconds = milliseconds / 1_000;
    let hours = total_seconds / 3_600;
    let minutes = (total_seconds % 3_600) / 60;
    let seconds = total_seconds % 60;
    let millis = milliseconds % 1_000;
    if hours > 0 {
        format!("{hours:02}:{minutes:02}:{seconds:02}.{millis:03}")
    } else {
        format!("{minutes:02}:{seconds:02}.{millis:03}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(width: f32, height: f32) -> DocumentPage {
        DocumentPage {
            page_number: 1,
            width,
            height,
            text: String::new(),
            source: PageSource::Converted,
            table: None,
        }
    }

    #[test]
    fn page_display_size_preserves_source_aspect_ratio() {
        let (width, height) = page_display_size(960.0, 540.0, 1.0);
        assert!((width - 1152.0).abs() < 0.01);
        assert!((height - 648.0).abs() < 0.01);

        let (width, height) = page_display_size(450.0, 400.0, 1.0);
        assert!((width - 540.0).abs() < 0.01);
        assert!((height - 480.0).abs() < 0.01);
    }

    #[test]
    fn initial_zoom_fits_sixteen_by_nine_page_with_explorer_sidebar_open() {
        let slide = page(960.0, 540.0);
        let zoom = initial_page_zoom(
            ViewerKind::Office,
            Some(&slide),
            1440.0,
            true,
            Screen::Explorer,
        );
        let (width, _) = page_display_size(slide.width, slide.height, zoom);

        assert!((zoom - 0.85).abs() < 0.001);
        assert!(width <= 1028.0);
    }

    #[test]
    fn initial_zoom_keeps_portrait_word_page_at_full_scale() {
        let document_page = page(595.0, 842.0);
        let zoom = initial_page_zoom(
            ViewerKind::Office,
            Some(&document_page),
            1440.0,
            true,
            Screen::Explorer,
        );

        assert_eq!(zoom, 1.0);
    }

    #[test]
    fn table_viewer_does_not_compute_page_fit_zoom() {
        let sheet = page(1200.0, 800.0);
        assert_eq!(
            initial_page_zoom(
                ViewerKind::Table,
                Some(&sheet),
                1440.0,
                true,
                Screen::Explorer
            ),
            1.0
        );
    }

    #[test]
    fn table_geometry_auto_fits_text_and_applies_resize_overrides() {
        let table = TablePage::new("Sheet")
            .with_columns(vec![TableColumn::new(0, 48.0), TableColumn::new(1, 48.0)])
            .with_rows(vec![TableRow::new(0, 17.0)])
            .with_cells(vec![
                TableCell::new(
                    0,
                    0,
                    "EXCELNEEDLE",
                    TableCellKind::Text,
                    TableCellStyle::default().with_font_size_px(14.67),
                ),
                TableCell::new(
                    0,
                    1,
                    "local spreadsheet search",
                    TableCellKind::Text,
                    TableCellStyle::default(),
                ),
            ]);
        let mut document_page = page(1200.0, 800.0);
        document_page.table = Some(table);

        let geometry = table_hit_grid(Some(&document_page), &BTreeMap::new(), &BTreeMap::new())
            .expect("table geometry");
        let first_width = geometry.column_width_at(0).expect("first column");
        let second_width = geometry.column_width_at(1).expect("second column");
        let row_height = geometry.row_height_at(0).expect("first row");
        assert!(first_width >= table_text_width_px("EXCELNEEDLE", 14.67, false));
        assert!(second_width >= table_text_width_px("local spreadsheet search", 14.0, false));
        assert!(row_height >= table_text_line_height(14.67));

        let mut column_overrides = BTreeMap::new();
        column_overrides.insert((1, 0), 240.0);
        let mut row_overrides = BTreeMap::new();
        row_overrides.insert((1, 0), 38.0);
        let resized = table_hit_grid(Some(&document_page), &column_overrides, &row_overrides)
            .expect("resized geometry");
        assert!((resized.column_width_at(0).expect("column") - 240.0).abs() < 0.01);
        assert!((resized.row_height_at(0).expect("row") - 38.0).abs() < 0.01);
        let clipboard_table =
            table_page_with_geometry(document_page.table.as_ref().expect("table"), &resized);
        assert!((clipboard_table.columns()[0].width_px() - 240.0).abs() < 0.01);
        assert!((clipboard_table.rows()[0].height_px() - 38.0).abs() < 0.01);
    }

    #[test]
    fn table_geometry_clamps_dragged_dimensions() {
        let table = TablePage::new("Sheet")
            .with_columns(vec![TableColumn::new(0, 80.0)])
            .with_rows(vec![TableRow::new(0, 24.0)])
            .with_cells(Vec::new());
        let mut document_page = page(1200.0, 800.0);
        document_page.table = Some(table);
        let mut column_overrides = BTreeMap::new();
        column_overrides.insert((1, 0), 1.0);
        let mut row_overrides = BTreeMap::new();
        row_overrides.insert((1, 0), 10_000.0);

        let geometry = table_hit_grid(Some(&document_page), &column_overrides, &row_overrides)
            .expect("clamped geometry");
        assert!(
            (geometry.column_width_at(0).expect("column") - TABLE_MIN_COLUMN_WIDTH).abs() < 0.01
        );
        assert!((geometry.row_height_at(0).expect("row") - TABLE_MAX_ROW_HEIGHT).abs() < 0.01);
    }
}
