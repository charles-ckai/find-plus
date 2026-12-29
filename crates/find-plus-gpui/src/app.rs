use std::borrow::BorrowMut as _;
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::ops::{Range, RangeInclusive};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use find_plus_core::{
    AppConfig, ClipboardBundle, ClipboardContentKind, ClipboardError, ClipboardImage,
    ClipboardTable, ClipboardTextBody, ClipboardTextParagraph, ClipboardTextRun, CompiledQuery,
    DiscoveredDirectoryEntry, DiscoveredFile, DocumentHeading, DocumentId, DocumentPage,
    ExtractedDocument, FileMatch, HighlightSpan, IndexError, IndexStats, Match, MatchLocation,
    MatchMode, OcrLanguage, PageLinkTarget, PageObjectBounds, PageObjectContent, PageObjectPage,
    PageSource, PersistentVectorIndex, QueryId, QueryMedia, RgbaColor, RuntimeCapabilities,
    ScannerRegistry, SearchConfig, SearchEvent, SearchKind, SearchQuery, SearchSession,
    SearchStats, SensitiveFilePolicy, SpeechLanguage, SyncReport, TableBorder, TableCell,
    TableCellKind, TableCellStyle, TableHorizontalAlignment, TablePage, TableSelection,
    TableVerticalAlignment, ViewerKind, WorkspaceIndex, app_data_dir, config_path,
    discover_directory_entries, discover_supported_files, extract_office_page_objects,
    extract_pdf_page_objects, render_office_page, render_pdf_page, search_semantic_visual,
    search_similar_audio, search_similar_images, workspace_index_path,
};
use gpui_kit::base::text::{TextView, TextViewState, TextViewStyle};
use gpui_kit::base::{ElementExt as _, InteractiveElementExt as _, StyledExt as _};
use gpui_kit::{
    Anchor, AppContext as _, Bounds, ClipboardItem, Context, DragMoveEvent, Entity, FocusHandle,
    Focusable as _, ImageSource, InteractiveElement, IntoElement, MouseButton, ObjectFit,
    ParentElement, PathPromptOptions, Pixels, Render, RenderImage, ScrollHandle, SharedString,
    StatefulInteractiveElement, StyleRefinement, Styled, StyledImage, Subscription, Task, Window,
    WindowBounds, WindowControlArea,
    component::{
        ActiveTheme as _, Disableable, Icon, IconName, Selectable, Sizable,
        VirtualListScrollHandle, WindowExt,
        button::{Button, ButtonGroup, ButtonVariant, ButtonVariants},
        checkbox::Checkbox,
        h_resizable,
        input::{Input, InputEvent, InputState},
        list::ListItem,
        menu::{ContextMenuExt as _, DropdownMenu, PopupMenu, PopupMenuItem},
        notification::Notification,
        popover::Popover,
        radio::{Radio, RadioGroup},
        resizable_panel,
        scroll::{ScrollableElement, Scrollbar, ScrollbarAxis, ScrollbarMode},
        spinner::Spinner,
        switch::Switch,
        tooltip::Tooltip,
        tree::{Tree, TreeEvent, TreeItem, TreeState},
        v_virtual_list,
    },
    container_query, div, img, point,
    prelude::FluentBuilder as _,
    px, relative, rems, size,
};

use crate::actions::{
    ActivateExplorerItem, BuildIndex, CancelSearch, ClearIndex, CloseActiveTab, CopySelection,
    FocusSearch, NextResult, OpenFolder, OpenSelectedMatch, PauseIndex, PreviousResult, RunSearch,
    SelectAllViewer, ShowExplorer, ShowSearch, ShowSettings, ToggleTheme,
};
#[cfg(not(all(windows, not(feature = "test-support"))))]
use crate::clipboard::write_bundle;
#[cfg(all(windows, not(feature = "test-support")))]
use crate::clipboard::write_bundle_worker;
use crate::document_theme;
use crate::i18n::{self, Language, tr};
use crate::media::{self, MediaMetadata, MediaPlayback};
use crate::model_download::{
    ModelCategory, ModelDownloadEvent, ModelDownloadState, download_model,
    installed_state_in_environment, model_root, uninstall_model, user_model_installed,
};
use crate::scope_picker::{
    ScopePicker, ScopeSelection, combine_search_rules, inline_scope_selection_summary,
};
use crate::syntax::{SyntaxKind, SyntaxMode, SyntaxSpan};
use crate::theme;
use crate::viewer::session::{
    ImageSession, MediaSeekState, MediaSession, PageMarquee, PagedSession, RenderedDocumentPage,
    TextSession, ViewerSession,
};
use crate::viewer::table::geometry::{
    TABLE_COLUMN_HEADER_HEIGHT, TABLE_DEFAULT_FONT_SIZE_PX, TABLE_MIN_COLUMN_WIDTH,
    TABLE_MIN_ROW_HEIGHT, TABLE_RESIZE_HANDLE_SIZE, TABLE_ROW_HEADER_WIDTH, TABLE_TEXT_LINE_HEIGHT,
    TableHitGrid, plain_table_clipboard, structured_table_match_cell, table_hit_grid,
    table_page_with_geometry, table_select_all,
};
use crate::viewer::table::state::{
    TableResizeAxis, TableResizeDrag, TableResizeOrigin, TableSession,
};
use crate::viewer::text::{
    hsla_to_rgba, line_byte_range, make_text_highlighter, markdown_code_blocks,
    render_inline_highlight_text, render_line_matches, render_syntax_line, search_spans_snapshot,
    syntax_color, syntax_snapshot, text_display_content,
};
use crate::workspace_tree::{WorkspaceTree, normalize_relative_path, workspace_tree};

type FileBatchReceiver = Receiver<Result<Vec<FileMatch>, String>>;
type QueryBatchReceiver = Option<(QueryId, FileBatchReceiver)>;
struct PageRenderOutcome {
    page_number: u32,
    dark: bool,
    dpi: u32,
    image: Arc<RenderImage>,
    clipboard_image: Option<ClipboardImage>,
}
enum PageRenderMessage {
    Image(PageRenderOutcome),
    Objects {
        page_number: u32,
        dark: bool,
        dpi: u32,
        objects: Option<PageObjectPage>,
    },
    Failed {
        page_number: u32,
        dark: bool,
        dpi: u32,
        error: String,
    },
}
struct PageRenderRequest {
    document_id: DocumentId,
    page_number: u32,
    dark: bool,
    dpi: u32,
    generation: u64,
    receiver: Receiver<PageRenderMessage>,
}
type PageRenderReceiver = Option<PageRenderRequest>;
struct DocumentLoadOutcome {
    document: ExtractedDocument,
    syntax_mode: SyntaxMode,
    syntax_spans: Arc<Vec<Vec<SyntaxSpan>>>,
    text_display: String,
    text_source: Option<String>,
    search_query: Option<SearchQuery>,
    search_spans: Arc<Vec<Vec<HighlightSpan>>>,
    media_metadata: MediaMetadata,
    image_frame: Option<Arc<RenderImage>>,
    page_navigation_rows: Vec<(u32, String)>,
    table_geometry: Option<(u32, TableHitGrid)>,
}
struct DocumentLoadRequest {
    request_id: u64,
    receiver: Receiver<Result<DocumentLoadOutcome, String>>,
}
type IndexTaskReceiver = Receiver<IndexTaskOutcome>;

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
    loading: bool,
    load_id: Option<u64>,
    load_error: Option<String>,
    selected: Option<Match>,
    active_page: u32,
    reveal_page_match: bool,
    viewer_scroll: ScrollHandle,
    session: ViewerSession,
}

impl DocumentTab {
    fn text(&self) -> &TextSession {
        self.session
            .text()
            .expect("text session must match TextViewer")
    }

    fn paged(&self) -> &PagedSession {
        self.session
            .paged()
            .expect("paged session must match Pdf/Office viewer")
    }

    fn paged_mut(&mut self) -> &mut PagedSession {
        self.session
            .paged_mut()
            .expect("paged session must match Pdf/Office viewer")
    }

    fn image(&self) -> &ImageSession {
        self.session
            .image()
            .expect("image session must match Image viewer")
    }

    fn table_geometry(&self) -> Option<TableHitGrid> {
        let ViewerSession::Table(table) = &self.session else {
            return None;
        };
        let page = active_document_page(&self.document, self.active_page)?;
        table.geometry(Some(page))
    }
}

#[derive(Debug, Default)]
struct ViewerPointerState {
    bounds: Bounds<Pixels>,
}

struct TableScrollLayers {
    overlays: Vec<gpui_kit::AnyElement>,
    resize_handles: Vec<gpui_kit::AnyElement>,
    resize_workspace: gpui_kit::WeakEntity<Workspace>,
}

impl DocumentTab {
    fn has_current_rendered_page(&self, dark: bool) -> bool {
        let ViewerSession::Paged(paged) = &self.session else {
            return false;
        };
        paged
            .rendered_pages
            .get(&self.active_page)
            .is_some_and(|page| page.dark == dark && page.dpi == document_page_dpi(paged.zoom))
    }
}

#[derive(Debug, Clone)]
enum SearchPhase {
    Idle,
    Running,
    WaitingForModel(ModelCategory),
    Finished(SearchStats),
    Cancelled,
    Failed(String),
}

fn search_model_category(kind: SearchKind) -> Option<ModelCategory> {
    match kind {
        SearchKind::ImageDescription | SearchKind::VideoDescription => Some(ModelCategory::Image),
        SearchKind::AudioDescription => Some(ModelCategory::Audio),
        SearchKind::Text
        | SearchKind::SimilarImage
        | SearchKind::SimilarAudio
        | SearchKind::Hybrid => None,
    }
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
    FileBrowser,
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

fn selected_control_button(button: Button, selected: bool) -> Button {
    button.toggled(selected).when(selected, |button| {
        button
            .bg(theme::selected_control())
            .border_color(theme::selected_control())
            .text_color(theme::selected_control_foreground())
    })
}

#[derive(Debug)]
enum IndexTaskOutcome {
    Ready(IndexStats),
    Stale,
    NotBuilt,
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
    match_mode: MatchMode,
    search_kind: SearchKind,
    screen: Screen,
    sidebar_visible: bool,
    sidebar_width: f32,
    window_maximized: bool,
    titlebar_move_armed: bool,
    settings_section: SettingsSection,
    groups: Arc<Vec<FileGroup>>,
    rows: Vec<ResultRow>,
    results_scroll: VirtualListScrollHandle,
    results_focus: FocusHandle,
    selected_row: Option<usize>,
    session: Option<SearchSession>,
    active_query_id: Option<QueryId>,
    active_query: Option<SearchQuery>,
    active_compiled_query: Option<CompiledQuery>,
    phase: SearchPhase,
    warning_count: u64,
    tabs: Vec<DocumentTab>,
    active_tab: Option<usize>,
    tabs_scroll: ScrollHandle,
    viewer_focus: FocusHandle,
    table_pointer: Entity<ViewerPointerState>,
    config: AppConfig,
    config_error: Option<String>,
    shell_integration_error: Option<String>,
    #[cfg(not(feature = "test-support"))]
    shell_integration_generation: Arc<AtomicU64>,
    #[cfg(not(feature = "test-support"))]
    shell_integration_lock: Arc<Mutex<()>>,
    _shell_integration_task: Option<Task<()>>,
    config_save_generation: Arc<AtomicU64>,
    config_save_lock: Arc<Mutex<()>>,
    #[cfg(all(windows, not(feature = "test-support")))]
    clipboard_write_generation: Arc<AtomicU64>,
    #[cfg(all(windows, not(feature = "test-support")))]
    clipboard_write_lock: Arc<Mutex<()>>,
    capabilities: RuntimeCapabilities,
    explorer_directories: BTreeMap<String, Vec<DiscoveredDirectoryEntry>>,
    explorer_expanded: BTreeSet<String>,
    explorer_loading: BTreeSet<String>,
    explorer_load_generation: u64,
    explorer_file_index: Arc<BTreeMap<String, DiscoveredFile>>,
    explorer_tree: Entity<TreeState>,
    _scope_picker_task: Option<Task<()>>,
    index_action_sequence: u64,
    index_poll_active: bool,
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
    page_render_queue: VecDeque<(DocumentId, u32, u64)>,
    document_page_scroll_sequence: u64,
    document_load_sequence: u64,
    document_load_requests: Vec<DocumentLoadRequest>,
    text_highlight_generation: u64,
    media_playback_sequence: u64,
    media_start_document: Option<DocumentId>,
    media_playback: Option<MediaPlayback>,
    media_poll_task: Option<Task<()>>,
    model_downloads: Vec<(ModelCategory, ModelDownloadState)>,
    model_user_installed: Vec<(ModelCategory, bool)>,
    model_download_receiver: Option<Receiver<ModelDownloadEvent>>,
    model_download_category: Option<ModelCategory>,
    model_download_task: Option<Task<()>>,
    _model_probe_task: Option<Task<()>>,
    pending_model_probe_search: Option<ModelCategory>,
    pending_model_search: Option<ModelCategory>,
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
        Self::new_with_config(window, config, config_error, cx)
    }

    /// Creates the workspace with configuration loaded before the UI loop starts.
    pub fn new_with_config(
        window: &mut Window,
        config: AppConfig,
        config_error: Option<String>,
        cx: &mut Context<Self>,
    ) -> Self {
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
        let explorer_tree = cx.new(|cx| TreeState::new(cx));
        let model_downloads = ModelCategory::ALL
            .into_iter()
            .map(|category| (category, ModelDownloadState::Checking))
            .collect();
        let model_user_installed = ModelCategory::ALL
            .into_iter()
            .map(|category| (category, false))
            .collect();

        let query_subscription =
            cx.subscribe_in(&query_input, window, |this, _, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.start_search(window, cx);
                }
            });
        let explorer_subscription = cx.subscribe_in(
            &explorer_tree,
            window,
            |this, _, event: &TreeEvent, window, cx| {
                this.handle_explorer_tree_event(event, window, cx);
            },
        );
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

        let match_mode = if config.search.regex {
            MatchMode::Regex
        } else if config.search.tokenized {
            MatchMode::Tokenized
        } else {
            MatchMode::Literal
        };
        let mut workspace = Self {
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
            match_mode,
            search_kind: SearchKind::Text,
            screen: Screen::Search,
            sidebar_visible: true,
            sidebar_width: WORKSPACE_SIDEBAR_DEFAULT_WIDTH,
            window_maximized: matches!(
                window.window_bounds(),
                WindowBounds::Maximized(_) | WindowBounds::Fullscreen(_)
            ),
            titlebar_move_armed: false,
            settings_section: SettingsSection::Appearance,
            groups: Arc::new(Vec::new()),
            rows: Vec::new(),
            results_scroll: VirtualListScrollHandle::new(),
            results_focus: cx.focus_handle().tab_stop(true),
            selected_row: None,
            session: None,
            active_query_id: None,
            active_query: None,
            active_compiled_query: None,
            phase: SearchPhase::Idle,
            warning_count: 0,
            tabs: Vec::new(),
            active_tab: None,
            tabs_scroll: ScrollHandle::new(),
            viewer_focus: cx.focus_handle().tab_stop(true),
            table_pointer: cx.new(|_| ViewerPointerState::default()),
            config,
            config_error,
            shell_integration_error: None,
            #[cfg(not(feature = "test-support"))]
            shell_integration_generation: Arc::new(AtomicU64::new(0)),
            #[cfg(not(feature = "test-support"))]
            shell_integration_lock: Arc::new(Mutex::new(())),
            _shell_integration_task: None,
            config_save_generation: Arc::new(AtomicU64::new(0)),
            config_save_lock: Arc::new(Mutex::new(())),
            #[cfg(all(windows, not(feature = "test-support")))]
            clipboard_write_generation: Arc::new(AtomicU64::new(0)),
            #[cfg(all(windows, not(feature = "test-support")))]
            clipboard_write_lock: Arc::new(Mutex::new(())),
            capabilities: RuntimeCapabilities::pending(),
            explorer_directories: BTreeMap::new(),
            explorer_expanded: BTreeSet::new(),
            explorer_loading: BTreeSet::new(),
            explorer_load_generation: 0,
            explorer_file_index: Arc::new(BTreeMap::new()),
            explorer_tree,
            _scope_picker_task: None,
            index_action_sequence: 0,
            index_poll_active: false,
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
            page_render_queue: VecDeque::new(),
            document_page_scroll_sequence: 0,
            document_load_sequence: 0,
            document_load_requests: Vec::new(),
            text_highlight_generation: 0,
            media_playback_sequence: 0,
            media_start_document: None,
            media_playback: None,
            media_poll_task: None,
            model_downloads,
            model_user_installed,
            model_download_receiver: None,
            model_download_category: None,
            model_download_task: None,
            _model_probe_task: None,
            pending_model_probe_search: None,
            pending_model_search: None,
            folder_task: None,
            pending_search_after_open: false,
            _subscriptions: vec![
                query_subscription,
                explorer_subscription,
                bounds_subscription,
            ],
            _poll_task: None,
            _index_task: None,
        };
        Self::spawn_capabilities_probe(cx);
        workspace.spawn_model_state_probe(window, cx);
        workspace
    }

    fn spawn_capabilities_probe(cx: &mut Context<Self>) {
        let workspace = cx.entity().downgrade();
        cx.spawn(async move |_, cx| {
            let capabilities = cx
                .background_executor()
                .spawn(async { RuntimeCapabilities::detect() })
                .await;
            let _ = workspace.update(cx, |this, cx| {
                this.capabilities = capabilities;
                cx.notify();
            });
        })
        .detach();
    }

    fn spawn_model_state_probe(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self._model_probe_task = Some(cx.spawn_in(window, async move |this, cx| {
            let states = cx
                .background_executor()
                .spawn(async {
                    ModelCategory::ALL
                        .into_iter()
                        .map(|category| {
                            (
                                category,
                                installed_state_in_environment(category),
                                user_model_installed(category),
                            )
                        })
                        .collect::<Vec<_>>()
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                for (category, state, user_installed) in states {
                    if matches!(
                        this.model_download_state(category),
                        Some(ModelDownloadState::Checking)
                    ) {
                        this.set_model_download_state(category, state);
                    }
                    this.set_model_user_files_installed(category, user_installed);
                }
                let pending = this.pending_model_probe_search.take();
                if let Some(category) = pending
                    && this.model_download_receiver.is_none()
                    && search_model_category(this.search_kind) == Some(category)
                {
                    this.begin_search(Some(window), cx);
                } else {
                    cx.notify();
                }
            });
        }));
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
    pub fn set_engine_detail_for_test(&mut self, engine: &str, detail: String) {
        let status = match engine {
            "pdf" => &mut self.capabilities.pdf_renderer,
            "office" => &mut self.capabilities.office_converter,
            "ocr" => &mut self.capabilities.ocr,
            "media" => &mut self.capabilities.media,
            "visual" => &mut self.capabilities.visual_model,
            "audio" => &mut self.capabilities.audio_model,
            "speech" => &mut self.capabilities.speech_model,
            _ => return,
        };
        status.detail = detail;
    }

    #[cfg(feature = "test-support")]
    pub fn set_model_error_for_test(&mut self, category_id: &str, error: String) {
        if let Some((_, state)) = self
            .model_downloads
            .iter_mut()
            .find(|(category, _)| category.id() == category_id)
        {
            *state = ModelDownloadState::Failed(error);
        }
    }

    #[cfg(feature = "test-support")]
    pub fn document_load_count_for_test(&self) -> u64 {
        self.document_load_sequence
    }

    #[cfg(feature = "test-support")]
    pub fn active_tab_loading_for_test(&self) -> bool {
        self.active_tab
            .and_then(|index| self.tabs.get(index))
            .is_some_and(|tab| tab.loading)
    }

    #[cfg(feature = "test-support")]
    pub fn tab_count_for_test(&self) -> usize {
        self.tabs.len()
    }

    #[cfg(feature = "test-support")]
    pub fn set_search_running_for_test(&mut self, cx: &mut Context<Self>) {
        self.phase = SearchPhase::Running;
        cx.notify();
    }

    #[cfg(feature = "test-support")]
    pub fn explorer_loaded_directory_count_for_test(&self) -> usize {
        self.explorer_directories.len()
    }

    #[cfg(feature = "test-support")]
    pub fn active_selected_line_for_test(&self) -> Option<u64> {
        self.active_tab
            .and_then(|index| self.tabs.get(index))
            .and_then(|tab| tab.selected.as_ref())
            .map(|selected| selected.line_number)
    }

    #[cfg(feature = "test-support")]
    pub fn active_text_search_span_count_for_test(&self) -> usize {
        self.active_tab
            .and_then(|index| self.tabs.get(index))
            .map_or(0, |tab| {
                tab.session
                    .text()
                    .map_or(0, |text| text.text_search_spans.iter().map(Vec::len).sum())
            })
    }

    #[cfg(feature = "test-support")]
    pub fn active_page_for_test(&self) -> Option<u32> {
        self.active_tab
            .and_then(|index| self.tabs.get(index))
            .map(|tab| tab.active_page)
    }

    #[cfg(feature = "test-support")]
    pub fn active_page_zoom_for_test(&self) -> Option<f32> {
        self.active_tab
            .and_then(|index| self.tabs.get(index))
            .and_then(|tab| tab.session.paged().map(|paged| paged.zoom))
    }

    #[cfg(feature = "test-support")]
    pub fn active_page_error_for_test(&self) -> Option<String> {
        self.active_tab
            .and_then(|index| self.tabs.get(index))
            .and_then(|tab| {
                tab.session
                    .paged()
                    .and_then(|paged| paged.page_errors.get(&tab.active_page))
            })
            .cloned()
    }

    #[cfg(feature = "test-support")]
    pub fn active_page_scroll_extent_for_test(&self) -> Option<(f32, f32)> {
        self.active_tab
            .and_then(|index| self.tabs.get(index))
            .map(|tab| {
                let extent = tab.viewer_scroll.max_offset();
                (
                    f32::from(extent.x.max(px(0.))),
                    f32::from(extent.y.max(px(0.))),
                )
            })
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

    /// Returns whether the folder context menu is enabled for tests and diagnostics.
    pub fn folder_context_menu_enabled_for_test(&self) -> bool {
        self.config.folder_context_menu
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
        self.apply_workspace_path(path, cx);
    }

    fn apply_workspace_path(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.cancel_active_search();
        self.stop_media_playback();
        self.document_load_requests.clear();
        self.page_render_receiver = None;
        self.page_render_queue.clear();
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
        self._scope_picker_task = None;
        self.reset_explorer(cx);
        self.reset_results();
        self.screen = Screen::Search;
        self.sidebar_visible = true;
        self.phase = SearchPhase::Idle;
        self.refresh_index_status(cx);
        cx.notify();
    }

    fn reset_explorer(&mut self, cx: &mut Context<Self>) {
        self.explorer_load_generation = self.explorer_load_generation.wrapping_add(1);
        self.explorer_directories.clear();
        self.explorer_expanded.clear();
        self.explorer_loading.clear();
        self.explorer_file_index = Arc::new(BTreeMap::new());
        self.rebuild_explorer_tree(cx);
        self.spawn_explorer_directory_load(String::new(), cx);
    }

    fn spawn_explorer_directory_load(&mut self, relative_path: String, cx: &mut Context<Self>) {
        let Some(root) = self.root.clone() else {
            return;
        };
        if !self.explorer_loading.insert(relative_path.clone()) {
            return;
        }
        let generation = self.explorer_load_generation;
        let workspace = cx.entity().downgrade();
        cx.spawn(async move |_, cx| {
            let scan_path = relative_path.clone();
            let entries = cx
                .background_executor()
                .spawn(async move {
                    discover_directory_entries(&root, Path::new(&scan_path)).unwrap_or_default()
                })
                .await;
            let _ = workspace.update(cx, |this, cx| {
                if this.explorer_load_generation != generation {
                    return;
                }
                this.explorer_loading.remove(&relative_path);
                let file_index = Arc::make_mut(&mut this.explorer_file_index);
                for entry in &entries {
                    if let DiscoveredDirectoryEntry::File(file) = entry {
                        file_index.insert(
                            explorer_file_id(&normalize_relative_path(&file.relative_path)),
                            file.clone(),
                        );
                    }
                }
                this.explorer_directories.insert(relative_path, entries);
                this.rebuild_explorer_tree(cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn handle_explorer_tree_event(
        &mut self,
        event: &TreeEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            TreeEvent::Expanded(id) => {
                let Some(relative_path) = explorer_folder_relative_path(id.as_str()) else {
                    return;
                };
                let relative_path = relative_path.to_owned();
                let needs_load = !self.explorer_directories.contains_key(&relative_path)
                    && !self.explorer_loading.contains(&relative_path);
                self.explorer_expanded.insert(relative_path.clone());
                if needs_load {
                    self.spawn_explorer_directory_load(relative_path, cx);
                    cx.defer_in(window, |this, _, cx| this.rebuild_explorer_tree(cx));
                }
            }
            TreeEvent::Collapsed(id) => {
                if let Some(relative_path) = explorer_folder_relative_path(id.as_str()) {
                    self.explorer_expanded.remove(relative_path);
                }
            }
        }
    }

    fn rebuild_explorer_tree(&mut self, cx: &mut Context<Self>) {
        let selected_id = self
            .explorer_tree
            .read(cx)
            .selected_item()
            .map(|item| item.id.clone());
        let items = explorer_tree_items(&self.explorer_directories, &self.explorer_expanded);
        self.explorer_tree.update(cx, |tree, cx| {
            tree.set_items(items, cx);
            if let Some(selected_id) = selected_id
                && let Some(selected_ix) = tree.index_of(&selected_id)
            {
                tree.set_selected_index(Some(selected_ix), cx);
            }
        });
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
            let _ = this.update_in(cx, |this, window, cx| {
                this.apply_workspace_path(path, cx);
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
        if !tab.loading
            && matches!(tab.document.viewer, ViewerKind::Pdf | ViewerKind::Office)
            && !tab.has_current_rendered_page(dark)
        {
            self.start_page_render(Some(index), cx);
        }
    }

    fn stop_media_playback(&mut self) {
        self.media_playback_sequence = self.media_playback_sequence.wrapping_add(1);
        self.media_poll_task = None;
        if let Some(document_id) = self.media_start_document.take()
            && let Some(tab) = self
                .tabs
                .iter_mut()
                .find(|tab| tab.document_id == document_id)
            && let Some(media) = tab.session.media_mut()
        {
            media.media_playing = false;
        }
        let Some(playback) = self.media_playback.take() else {
            return;
        };
        let position = playback.position_ms();
        if let Some(tab) = self
            .tabs
            .iter_mut()
            .find(|tab| tab.document_id == playback.document_id)
            && let Some(media) = tab.session.media_mut()
        {
            media.media_position_ms = position;
            media.media_playing = false;
        }
        playback.stop();
    }

    fn toggle_media_playback(&mut self, document_id: DocumentId, cx: &mut Context<Self>) {
        let is_playing = self
            .media_playback
            .as_ref()
            .is_some_and(|playback| playback.document_id == document_id)
            || self.media_start_document.as_ref() == Some(&document_id)
            || self
                .tabs
                .iter()
                .find(|tab| tab.document_id == document_id)
                .and_then(|tab| tab.session.media())
                .is_some_and(|media| media.media_playing);
        if is_playing {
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
        let Some(media) = tab.session.media() else {
            return;
        };
        let Some(duration_ms) = media.media_duration_ms else {
            return;
        };
        let seek_state = media.media_seek.clone();
        let resume_after_drag = self
            .media_playback
            .as_ref()
            .is_some_and(|playback| playback.document_id == document_id)
            || self.media_start_document.as_ref() == Some(&document_id)
            || media.media_playing;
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
            .and_then(|tab| tab.session.media())
            .and_then(|media| media.media_duration_ms)
        else {
            return;
        };
        let dragging = self
            .tabs
            .iter()
            .find(|tab| &tab.document_id == document_id)
            .and_then(|tab| tab.session.media())
            .and_then(|media| media.media_seek.as_ref())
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
        let Some(media) = tab.session.media() else {
            return;
        };
        let Some(duration_ms) = media.media_duration_ms else {
            return;
        };
        let resume_after_drag = media
            .media_seek
            .as_ref()
            .is_some_and(|state| state.read(cx).resume_after_drag);
        if let Some(seek_state) = media.media_seek.clone() {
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
            && let Some(media) = tab.session.media_mut()
        {
            media.media_position_ms = position_ms.min(duration_ms);
        }
    }

    fn start_media_playback(&mut self, document_id: DocumentId, cx: &mut Context<Self>) {
        self.stop_media_playback();
        let Some(tab) = self.tabs.iter().find(|tab| tab.document_id == document_id) else {
            return;
        };
        let Some(media) = tab.session.media() else {
            return;
        };
        let path = tab.path.clone();
        let is_video = tab.document.viewer == ViewerKind::Video;
        let position_ms = media.media_position_ms;
        let duration_ms = media.media_duration_ms;
        let task_document_id = document_id.clone();
        if let Some(tab) = self
            .tabs
            .iter_mut()
            .find(|tab| tab.document_id == document_id)
            && let Some(media) = tab.session.media_mut()
        {
            media.media_playing = true;
            media.media_error = None;
        }
        self.media_start_document = Some(document_id.clone());
        let sequence = self.media_playback_sequence;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    MediaPlayback::start(
                        task_document_id,
                        &path,
                        is_video,
                        position_ms,
                        duration_ms,
                    )
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.media_playback_sequence != sequence {
                    if let Ok(playback) = result {
                        playback.stop();
                    }
                    return;
                }
                this.media_start_document = None;
                match result {
                    Ok(playback) => {
                        this.media_playback = Some(playback);
                        if let Some(tab) = this
                            .tabs
                            .iter_mut()
                            .find(|tab| tab.document_id == document_id)
                            && let Some(media) = tab.session.media_mut()
                        {
                            media.media_playing = true;
                            media.media_error = None;
                        }
                        this.spawn_media_poll(cx);
                    }
                    Err(error) => {
                        if let Some(tab) = this
                            .tabs
                            .iter_mut()
                            .find(|tab| tab.document_id == document_id)
                            && let Some(media) = tab.session.media_mut()
                        {
                            media.media_playing = false;
                            media.media_error = Some(error);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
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
            .is_some_and(|playback| playback.document_id == document_id)
            || self.media_start_document.as_ref() == Some(&document_id)
            || self
                .tabs
                .iter()
                .find(|tab| tab.document_id == document_id)
                .and_then(|tab| tab.session.media())
                .is_some_and(|media| media.media_playing);
        self.stop_media_playback();
        if let Some(tab) = self
            .tabs
            .iter_mut()
            .find(|tab| tab.document_id == document_id)
            && let Some(media) = tab.session.media_mut()
        {
            media.media_position_ms = media
                .media_duration_ms
                .map_or(position_ms, |duration| position_ms.min(duration));
            media.media_error = None;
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
            && let Some(media) = tab.session.media_mut()
        {
            media.media_position_ms = position;
            media.media_playing = !finished;
            if finished && duration.is_some_and(|duration| position.saturating_add(250) < duration)
            {
                media.media_error = Some(tr!("status.media_playback_ended"));
            }
            if let Some(frame) = frame {
                media.video_frame = Some(frame);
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

    fn toggle_screen(&mut self, screen: Screen, window: &mut Window, cx: &mut Context<Self>) {
        let focus_explorer = screen == Screen::Explorer
            && (self.screen != Screen::Explorer || !self.sidebar_visible);
        if self.screen == screen && self.sidebar_visible {
            self.sidebar_visible = false;
        } else {
            self.screen = screen;
            self.sidebar_visible = true;
        }
        if focus_explorer {
            self.explorer_tree
                .update(cx, |tree, cx| tree.focus(window, cx));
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

    fn show_explorer(&mut self, _: &ShowExplorer, window: &mut Window, cx: &mut Context<Self>) {
        self.show_screen(Screen::Explorer, cx);
        self.explorer_tree
            .update(cx, |tree, cx| tree.focus(window, cx));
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
        self.refresh_page_images(cx);
        self.save_config(cx);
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
            if let Some(text_view) = tab.text().text_view.clone() {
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
        let table = tab.session.table();
        let table_selection = match viewer {
            ViewerKind::Table => page.and_then(|page| {
                let table = table?;
                table_select_all(page, table.column_widths(), table.row_heights())
            }),
            _ => None,
        };
        let object_count = match viewer {
            ViewerKind::Pdf | ViewerKind::Office => tab.session.paged().map_or(0, |paged| {
                paged
                    .page_objects
                    .as_ref()
                    .map_or(0, |page| page.objects().len())
            }),
            _ => 0,
        };
        let text_glyph_count = match viewer {
            ViewerKind::Pdf | ViewerKind::Office => tab.session.paged().map_or(0, |paged| {
                paged
                    .page_objects
                    .as_ref()
                    .map_or(0, |page| page.text_glyphs().len())
            }),
            _ => 0,
        };
        let Some(tab) = self.tabs.get_mut(tab_index) else {
            return;
        };
        match viewer {
            ViewerKind::Table => {
                let Some(table) = tab.session.table_mut() else {
                    return;
                };
                table.select_all(table_selection);
            }
            ViewerKind::Pdf | ViewerKind::Office => {
                let Some(paged) = tab.session.paged_mut() else {
                    return;
                };
                if text_glyph_count > 0 {
                    paged.page_text_anchor = Some(0);
                    paged.page_text_selection = Some(0..text_glyph_count);
                    paged.page_text_dragging = false;
                    paged.selected_page_objects.clear();
                } else {
                    paged.selected_page_objects = (0..object_count).collect();
                    paged.page_text_anchor = None;
                    paged.page_text_selection = None;
                }
                paged.page_marquee = None;
            }
            _ => {}
        }
        cx.notify();
    }

    fn copy_active_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab.and_then(|index| self.tabs.get(index)) else {
            return;
        };
        let source = {
            let app: &mut gpui_kit::App = cx.borrow_mut();
            clipboard_source_for_tab(tab, window, app)
        };
        match source {
            Ok(source) => {
                cx.spawn_in(window, async move |this, cx| {
                    let bundle = cx
                        .background_executor()
                        .spawn(async move { source.into_bundle() })
                        .await;
                    let _ = this.update_in(cx, |this, window, cx| {
                        this.finish_clipboard_bundle(bundle, window, cx);
                    });
                })
                .detach();
            }
            Err(error) => self.finish_clipboard_bundle(Err(error), window, cx),
        }
    }

    fn finish_clipboard_bundle(
        &mut self,
        bundle: Result<ClipboardBundle, ClipboardError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match bundle {
            Ok(bundle) => {
                let kind = bundle.kind();
                #[cfg(all(windows, not(feature = "test-support")))]
                {
                    let generation = self
                        .clipboard_write_generation
                        .fetch_add(1, Ordering::AcqRel)
                        .wrapping_add(1);
                    let current_generation = Arc::clone(&self.clipboard_write_generation);
                    let write_lock = Arc::clone(&self.clipboard_write_lock);
                    cx.spawn_in(window, async move |this, cx| {
                        let result = cx
                            .background_executor()
                            .spawn(async move {
                                let _guard = write_lock
                                    .lock()
                                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                                if current_generation.load(Ordering::Acquire) != generation {
                                    return Ok(());
                                }
                                write_bundle_worker(bundle)
                            })
                            .await;
                        let _ = this.update_in(cx, |this, window, cx| {
                            if this.clipboard_write_generation.load(Ordering::Acquire) == generation
                            {
                                this.show_clipboard_notification(result, kind, window, cx);
                            }
                        });
                    })
                    .detach();
                    return;
                }
                #[cfg(not(all(windows, not(feature = "test-support"))))]
                {
                    let result = write_bundle(&bundle, cx.borrow_mut());
                    self.show_clipboard_notification(result, kind, window, cx);
                }
            }
            Err(error) => {
                window.push_notification(
                    Notification::error(tr!("copy.failed", error = error.to_string())),
                    cx.borrow_mut(),
                );
                cx.notify();
            }
        }
    }

    fn show_clipboard_notification(
        &mut self,
        result: Result<(), crate::clipboard::ClipboardWriteError>,
        kind: ClipboardContentKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match result {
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
            for _ in 0..60 {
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

    fn schedule_viewer_scroll(
        &self,
        scroll: ScrollHandle,
        target_x: f32,
        target_y: f32,
        cx: &mut Context<Self>,
    ) {
        let workspace = cx.entity().downgrade();
        cx.spawn(async move |_, cx| {
            for attempt in 0..120 {
                let bounds = scroll.bounds();
                let viewport_width = f32::from(bounds.size.width);
                let viewport_height = f32::from(bounds.size.height);
                if viewport_width > 0.0 && viewport_height > 0.0 {
                    let max_offset = scroll.max_offset();
                    let desired_x = (target_x - viewport_width * 0.18).max(0.0);
                    let desired_y = (target_y - viewport_height * 0.30).max(0.0);
                    let max_x = f32::from(max_offset.x.max(px(0.)));
                    let max_y = f32::from(max_offset.y.max(px(0.)));
                    let next_x = (-desired_x).max(-max_x).min(0.0);
                    let next_y = (-desired_y).max(-max_y).min(0.0);
                    let current = scroll.offset();
                    let changed = current.x != px(next_x) || current.y != px(next_y);
                    if changed {
                        scroll.set_offset(point(px(next_x), px(next_y)));
                        let _ = workspace.update(cx, |_, cx| cx.notify());
                    }
                    if attempt >= 4 && !changed {
                        break;
                    }
                }
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
            }
        })
        .detach();
    }

    fn schedule_document_page_scroll(
        &mut self,
        tab_index: usize,
        page_number: u32,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.tabs.get(tab_index) else {
            return;
        };
        let Some(slot) = document_page_slot(tab, page_number) else {
            return;
        };
        let target_y = (slot.top - PAGE_SCROLL_PADDING).max(0.0);
        let scroll = tab.viewer_scroll.clone();
        let workspace = cx.entity().downgrade();
        self.document_page_scroll_sequence = self.document_page_scroll_sequence.wrapping_add(1);
        let sequence = self.document_page_scroll_sequence;
        cx.spawn(async move |_, cx| {
            for attempt in 0..120 {
                let scroll_is_current = workspace
                    .update(cx, |this, _| this.document_page_scroll_sequence == sequence)
                    .unwrap_or(false);
                if !scroll_is_current {
                    break;
                }
                let bounds = scroll.bounds();
                let viewport_height = f32::from(bounds.size.height);
                if viewport_height > 0.0 {
                    let max_y = f32::from(scroll.max_offset().y.max(px(0.)));
                    let desired_y = target_y.min(max_y).max(0.0);
                    let current = scroll.offset();
                    if current.y != px(-desired_y) {
                        scroll.set_offset(point(current.x, px(-desired_y)));
                        let _ = workspace.update(cx, |_, cx| cx.notify());
                    }
                    if attempt >= 4 && (max_y <= 0.01 || desired_y <= 0.01 || target_y <= max_y) {
                        break;
                    }
                }
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
            }
        })
        .detach();
    }

    fn schedule_page_match_reveal(&mut self, tab_index: usize, cx: &mut Context<Self>) {
        let query = self.active_compiled_query.as_ref();
        let Some(tab) = self.tabs.get_mut(tab_index) else {
            return;
        };
        if tab.paged().page_objects.is_none() {
            return;
        }
        let Some(page) = tab
            .document
            .pages
            .iter()
            .find(|page| page.page_number == tab.active_page)
            .or_else(|| tab.document.pages.first())
        else {
            return;
        };
        let (paper_width, paper_height) =
            page_display_size(page.width, page.height, tab.paged().zoom);
        let Some(bounds) = page_match_reveal_bounds(tab, query) else {
            tab.reveal_page_match = false;
            return;
        };
        tab.reveal_page_match = false;
        let scroll = tab.viewer_scroll.clone();
        let target_x = bounds.x() * paper_width;
        let page_top = document_page_slot(tab, page.page_number).map_or(0.0, |slot| slot.top);
        let target_y = page_top + bounds.y() * paper_height;
        self.schedule_viewer_scroll(scroll, target_x, target_y, cx);
    }

    fn schedule_table_match_reveal(&mut self, tab_index: usize, cx: &mut Context<Self>) {
        let query = self.active_compiled_query.as_ref();
        let Some(tab) = self.tabs.get_mut(tab_index) else {
            return;
        };
        tab.reveal_page_match = false;
        let page = tab
            .document
            .pages
            .iter()
            .find(|page| page.page_number == tab.active_page)
            .or_else(|| tab.document.pages.first());
        let Some(geometry) = tab.table_geometry() else {
            return;
        };
        let Some((column, row)) = selected_table_match_cell(tab, page, &geometry, query) else {
            return;
        };
        let scroll = tab.viewer_scroll.clone();
        let target_x = column + PAGE_SCROLL_PADDING;
        let target_y = row + PAGE_SCROLL_PADDING;
        self.schedule_viewer_scroll(scroll, target_x, target_y, cx);
    }

    fn begin_table_resize(&mut self, document_id: &DocumentId, origin: TableResizeOrigin) {
        let Some(tab) = self
            .tabs
            .iter_mut()
            .find(|tab| &tab.document_id == document_id)
        else {
            return;
        };
        let Some(table) = tab.session.table_mut() else {
            return;
        };
        table.begin_resize(origin);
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
            .find(|tab| &tab.document_id == drag.document_id())
        else {
            return;
        };
        let current = f32::from(match drag.axis() {
            TableResizeAxis::Column => position.x,
            TableResizeAxis::Row => position.y,
        });
        let Some(table) = tab.session.table_mut() else {
            return;
        };
        if table.update_resize(drag, current) {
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
        let Some(table) = tab.session.table_mut() else {
            return;
        };
        if table.finish_resize() {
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
        let geometry = self.tabs[index].table_geometry();
        let Some(geometry) = geometry else {
            return;
        };
        let Some(hit) = geometry.hit(x, y) else {
            return;
        };
        let tab = &mut self.tabs[index];
        let page = tab
            .document
            .pages
            .iter()
            .find(|page| page.page_number == tab.active_page)
            .or_else(|| tab.document.pages.first());
        let Some(table) = tab.session.table_mut() else {
            return;
        };
        table.pointer_down(&geometry, hit, additive, page);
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
        if !self.tabs[index]
            .session
            .table()
            .is_some_and(TableSession::is_dragging)
        {
            return;
        }
        let geometry = self.tabs[index].table_geometry();
        let Some(geometry) = geometry else {
            return;
        };
        let Some(hit) = geometry.hit(x, y) else {
            return;
        };
        let tab = &mut self.tabs[index];
        let page = tab
            .document
            .pages
            .iter()
            .find(|page| page.page_number == tab.active_page)
            .or_else(|| tab.document.pages.first());
        let Some(table) = tab.session.table_mut() else {
            return;
        };
        if table.extend_pointer_selection(&geometry, hit, page) {
            cx.notify();
        }
    }

    fn table_pointer_up(&mut self, document_id: &DocumentId, cx: &mut Context<Self>) {
        if let Some(tab) = self
            .tabs
            .iter_mut()
            .find(|tab| &tab.document_id == document_id)
        {
            let Some(table) = tab.session.table_mut() else {
                return;
            };
            table.finish_pointer_selection();
            cx.notify();
        }
    }

    fn activate_document_page(
        &mut self,
        document_id: &DocumentId,
        page_number: u32,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self
            .tabs
            .iter_mut()
            .find(|tab| &tab.document_id == document_id)
        else {
            return;
        };
        if tab.active_page == page_number {
            return;
        }
        set_active_document_page(tab, page_number, theme::is_dark());
        cx.notify();
    }

    fn page_pointer_down(
        &mut self,
        document_id: &DocumentId,
        page_number: u32,
        position: (f32, f32),
        additive: bool,
        follow_links: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(tab_index) = self
            .tabs
            .iter()
            .position(|tab| &tab.document_id == document_id)
        else {
            return;
        };
        {
            let tab = &mut self.tabs[tab_index];
            if tab.active_page != page_number {
                set_active_document_page(tab, page_number, theme::is_dark());
            }
        }
        let (x, y) = position;
        let x = x.clamp(0.0, 1.0);
        let y = y.clamp(0.0, 1.0);
        let tab = &mut self.tabs[tab_index];
        let paged = tab.paged_mut();
        if follow_links
            && paged
                .page_objects
                .as_ref()
                .is_some_and(|page| page.link_at(x, y).is_some())
        {
            paged.page_text_dragging = false;
            paged.page_marquee = None;
            cx.notify();
            return;
        }
        if let Some(index) = paged
            .page_objects
            .as_ref()
            .and_then(|page| nearest_page_text_glyph(page, x, y))
        {
            paged.page_text_selection = Some(if additive {
                paged.page_text_anchor.map_or(index..index + 1, |anchor| {
                    anchor.min(index)..anchor.max(index).saturating_add(1)
                })
            } else {
                index..index + 1
            });
            if !additive || paged.page_text_anchor.is_none() {
                paged.page_text_anchor = Some(index);
            }
            paged.page_text_dragging = true;
            paged.selected_page_objects.clear();
            paged.page_marquee = None;
            cx.notify();
            return;
        }
        paged.page_text_dragging = false;
        if !additive {
            paged.page_text_anchor = None;
            paged.page_text_selection = None;
        }
        let hit = paged.page_objects.as_ref().and_then(|page| {
            page.objects()
                .iter()
                .enumerate()
                .rev()
                .find(|(_, object)| object.bounds().contains(x, y))
                .map(|(index, _)| index)
        });
        if let Some(index) = hit {
            if !additive {
                paged.page_text_anchor = None;
                paged.page_text_selection = None;
            }
            if additive {
                if !paged.selected_page_objects.insert(index) {
                    paged.selected_page_objects.remove(&index);
                }
            } else {
                paged.selected_page_objects.clear();
                paged.selected_page_objects.insert(index);
            }
            paged.page_marquee = None;
        } else {
            if !additive {
                paged.selected_page_objects.clear();
            }
            paged.page_marquee = Some(PageMarquee {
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
        page_number: u32,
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
        if tab.active_page != page_number {
            set_active_document_page(tab, page_number, theme::is_dark());
        }
        let paged = tab.paged_mut();
        if paged.page_text_dragging {
            let Some(anchor) = paged.page_text_anchor else {
                return;
            };
            let Some(index) = paged
                .page_objects
                .as_ref()
                .and_then(|page| nearest_page_text_glyph(page, x, y))
            else {
                return;
            };
            let selection = anchor.min(index)..anchor.max(index).saturating_add(1);
            if paged.page_text_selection.as_ref() != Some(&selection) {
                paged.page_text_selection = Some(selection);
                cx.notify();
            }
            return;
        }
        if let Some(marquee) = &mut paged.page_marquee {
            marquee.current_x = x.clamp(0.0, 1.0);
            marquee.current_y = y.clamp(0.0, 1.0);
            cx.notify();
        }
    }

    fn page_pointer_up(
        &mut self,
        document_id: &DocumentId,
        page_number: u32,
        x: f32,
        y: f32,
        follow_links: bool,
        cx: &mut Context<Self>,
    ) {
        if follow_links {
            let x = x.clamp(0.0, 1.0);
            let y = y.clamp(0.0, 1.0);
            let Some(tab_index) = self
                .tabs
                .iter()
                .position(|tab| &tab.document_id == document_id)
            else {
                return;
            };
            let paged = self.tabs[tab_index].session.paged();
            let followed_link = if paged.is_some_and(|paged| paged.page_text_dragging) {
                None
            } else {
                paged
                    .and_then(|paged| paged.page_objects.as_ref())
                    .and_then(|page| page.link_at(x, y))
                    .map(|link| link.target().clone())
            };
            if let Some(target) = followed_link {
                match target {
                    PageLinkTarget::Page(page_number) => {
                        self.go_to_document_page(tab_index, page_number, cx);
                    }
                    PageLinkTarget::Uri(uri) => {
                        cx.open_url(&uri);
                    }
                }
                return;
            }
        }
        let Some(tab) = self
            .tabs
            .iter_mut()
            .find(|tab| &tab.document_id == document_id)
        else {
            return;
        };
        if tab.active_page != page_number {
            set_active_document_page(tab, page_number, theme::is_dark());
        }
        let paged = tab.paged_mut();
        if paged.page_text_dragging {
            paged.page_text_dragging = false;
            cx.notify();
            return;
        }
        let Some(marquee) = paged.page_marquee.take() else {
            return;
        };
        if marquee.is_drag()
            && let Some(page) = paged.page_objects.as_ref()
        {
            let bounds = marquee.bounds();
            if !marquee.additive {
                paged.selected_page_objects.clear();
            }
            for (index, object) in page.objects().iter().enumerate() {
                if object.bounds().intersects(bounds) {
                    paged.selected_page_objects.insert(index);
                }
            }
        }
        cx.notify();
    }

    fn refresh_text_highlighters(&mut self) {
        let dark = theme::is_dark();
        for tab in &mut self.tabs {
            let Some(text) = tab.session.text_mut() else {
                continue;
            };
            if text.text_view.is_some() && text.text_theme_dark != dark {
                let selected_line = tab
                    .selected
                    .as_ref()
                    .map(|matched| matched.line_number.saturating_sub(1) as usize);
                text.text_highlighter = Some(make_text_highlighter(
                    text.syntax_spans.clone(),
                    text.text_search_spans.clone(),
                    selected_line,
                ));
                text.text_theme_dark = dark;
            }
        }
    }

    fn refresh_text_search_highlighters(&mut self, cx: &mut Context<Self>) {
        self.spawn_text_search_highlights(None, cx);
    }

    fn refresh_text_search_highlights_for_document(
        &mut self,
        document_id: DocumentId,
        cx: &mut Context<Self>,
    ) {
        self.spawn_text_search_highlights(Some(document_id), cx);
    }

    fn spawn_text_search_highlights(
        &mut self,
        document_id: Option<DocumentId>,
        cx: &mut Context<Self>,
    ) {
        let query = self.active_query.clone();
        let jobs = self
            .tabs
            .iter()
            .filter(|tab| {
                document_id
                    .as_ref()
                    .is_none_or(|expected| &tab.document_id == expected)
            })
            .filter_map(|tab| {
                let text = tab.session.text()?;
                text.text_view.as_ref()?;
                Some((tab.document_id.clone(), text.text_display.clone()))
            })
            .collect::<Vec<_>>();
        if jobs.is_empty() {
            return;
        }

        let generation = self.text_highlight_generation.wrapping_add(1);
        self.text_highlight_generation = generation;
        let query_id = query.as_ref().map(SearchQuery::id);
        let workspace = cx.entity().downgrade();
        cx.spawn(async move |_, cx| {
            let results = cx
                .background_executor()
                .spawn(async move {
                    jobs.into_iter()
                        .map(|(document_id, text_display)| {
                            let spans = search_spans_snapshot(query.as_ref(), &text_display);
                            (document_id, text_display, spans)
                        })
                        .collect::<Vec<_>>()
                })
                .await;
            let _ = workspace.update(cx, |this, cx| {
                if this.text_highlight_generation != generation
                    || this.active_query.as_ref().map(SearchQuery::id) != query_id
                {
                    return;
                }
                let dark = theme::is_dark();
                let mut changed = false;
                for (document_id, text_display, search_spans) in results {
                    let Some(tab) = this
                        .tabs
                        .iter_mut()
                        .find(|tab| tab.document_id == document_id)
                    else {
                        continue;
                    };
                    let selected_line = tab
                        .selected
                        .as_ref()
                        .map(|matched| matched.line_number.saturating_sub(1) as usize);
                    let Some(text) = tab.session.text_mut() else {
                        continue;
                    };
                    if text.text_view.is_none() || text.text_display != text_display {
                        continue;
                    }
                    text.text_search_spans = search_spans;
                    text.text_highlighter = Some(make_text_highlighter(
                        text.syntax_spans.clone(),
                        text.text_search_spans.clone(),
                        selected_line,
                    ));
                    text.text_theme_dark = dark;
                    changed = true;
                }
                if changed {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn refresh_page_images(&mut self, cx: &mut Context<Self>) {
        for tab in &mut self.tabs {
            let Some(paged) = tab.session.paged_mut() else {
                continue;
            };
            paged.page_render_generation = paged.page_render_generation.wrapping_add(1);
            paged.rendered_pages.clear();
            paged.page_errors.clear();
            paged.page_clipboard_image = None;
            paged.page_objects = None;
            paged.selected_page_objects.clear();
            paged.page_text_anchor = None;
            paged.page_text_selection = None;
            paged.page_text_dragging = false;
            paged.page_marquee = None;
        }
        self.page_render_queue.clear();
        self.refresh_text_highlighters();
        self.ensure_active_page_rendered(cx);
    }

    fn set_search_kind(&mut self, kind: SearchKind, cx: &mut Context<Self>) {
        self.search_kind = kind;
        self.clear_stale_waiting_for_model();
        cx.notify();
    }

    fn clear_stale_waiting_for_model(&mut self) {
        let category = match &self.phase {
            SearchPhase::WaitingForModel(category) => *category,
            _ => return,
        };
        if search_model_category(self.search_kind) != Some(category) {
            self.pending_model_search = None;
            self.pending_model_probe_search = None;
            self.phase = SearchPhase::Idle;
        }
    }

    fn set_search_mode(&mut self, mode: MatchMode, cx: &mut Context<Self>) {
        if self.match_mode == mode {
            return;
        }
        self.match_mode = mode;
        cx.notify();
    }

    fn choose_image_query(&mut self, cx: &mut Context<Self>) {
        let dialog = rfd::AsyncFileDialog::new().add_filter(
            tr!("dialog.images"),
            &["png", "jpg", "jpeg", "webp", "bmp", "gif", "tif", "tiff"],
        );
        let workspace = cx.entity().downgrade();
        cx.spawn(async move |_, cx| {
            let Some(file) = dialog.pick_file().await else {
                return;
            };
            let path = file.path().to_path_buf();
            let _ = workspace.update(cx, |this, cx| {
                this.set_query_media(QueryMedia::Image(path), cx);
            });
        })
        .detach();
    }

    fn choose_audio_query(&mut self, cx: &mut Context<Self>) {
        let dialog = rfd::AsyncFileDialog::new().add_filter(
            tr!("dialog.audio"),
            &["mp3", "wav", "flac", "aac", "m4a", "ogg", "opus", "wma"],
        );
        let workspace = cx.entity().downgrade();
        cx.spawn(async move |_, cx| {
            let Some(file) = dialog.pick_file().await else {
                return;
            };
            let path = file.path().to_path_buf();
            let _ = workspace.update(cx, |this, cx| {
                this.set_query_media(QueryMedia::Audio(path), cx);
            });
        })
        .detach();
    }

    /// Sets the example image/audio used by a similarity query.
    pub fn set_query_media(&mut self, media: QueryMedia, cx: &mut Context<Self>) {
        self.search_kind = match &media {
            QueryMedia::Image(_) => SearchKind::SimilarImage,
            QueryMedia::Audio(_) | QueryMedia::Video(_) => SearchKind::SimilarAudio,
        };
        self.clear_stale_waiting_for_model();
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

    fn activate_explorer_item(
        &mut self,
        _: &ActivateExplorerItem,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.screen != Screen::Explorer {
            cx.propagate();
            return;
        }
        let selected_file = self
            .explorer_tree
            .read(cx)
            .selected_entry()
            .and_then(|entry| self.explorer_file_index.get(entry.item().id.as_str()))
            .cloned();
        if let Some(file) = selected_file {
            self.open_explorer_file(&file, cx);
        } else {
            let focus_handle = self.explorer_tree.read(cx).focus_handle(cx);
            focus_handle.dispatch_action(
                &gpui_kit::base::actions::Confirm { secondary: false },
                window,
                cx,
            );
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

        self.index_action_sequence = self.index_action_sequence.wrapping_add(1);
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
        self.index_action_sequence = self.index_action_sequence.wrapping_add(1);
        let index_path = workspace_index_path(&app_data_dir(), &root);
        self.index_phase = IndexPhase::Building;
        let (sender, receiver) = std::sync::mpsc::channel();
        self.index_receiver = Some(receiver);
        let scanners = self.scanner_registry();
        std::thread::Builder::new()
            .name("find-plus-index-open".to_owned())
            .spawn(move || {
                let result = if index_path.exists() {
                    match WorkspaceIndex::open_or_create(&index_path, scanners)
                        .and_then(|index| index.stats())
                    {
                        Ok(stats) => IndexTaskOutcome::Ready(stats),
                        Err(IndexError::RebuildRequired(_)) => IndexTaskOutcome::Stale,
                        Err(error) => IndexTaskOutcome::Failed(error.to_string()),
                    }
                } else {
                    IndexTaskOutcome::NotBuilt
                };
                let _ = sender.send(result);
            })
            .ok();
        self.spawn_index_poll(cx);
    }

    fn pause_index(&mut self, _: &PauseIndex, _: &mut Window, cx: &mut Context<Self>) {
        self.index_action_sequence = self.index_action_sequence.wrapping_add(1);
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
        self.index_action_sequence = self.index_action_sequence.wrapping_add(1);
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
        if self.index_poll_active {
            return;
        }
        self.index_poll_active = true;
        let workspace = cx.entity().downgrade();
        let cleanup_workspace = workspace.clone();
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
            let _ = cleanup_workspace.update(cx, |this, _| {
                this.index_poll_active = false;
            });
        }));
    }

    fn drain_index_events(&mut self, cx: &mut Context<Self>) -> bool {
        let mut pending = false;
        let mut changed = false;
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
                Ok(IndexTaskOutcome::NotBuilt) => {
                    self.index_phase = IndexPhase::NotBuilt;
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
                            files_scanned: self.explorer_file_index.len() as u64,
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
        if !self.document_load_requests.is_empty() {
            let requests = std::mem::take(&mut self.document_load_requests);
            for request in requests {
                match request.receiver.try_recv() {
                    Ok(result) => {
                        self.finish_document_load(request.request_id, result, cx);
                        changed = true;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        self.document_load_requests.push(request);
                        pending = true;
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        self.finish_document_load(
                            request.request_id,
                            Err(tr!("status.viewer_unavailable")),
                            cx,
                        );
                        changed = true;
                    }
                }
            }
        }

        let mut page_render_finished = false;
        let mut reveal_page_for = None;
        let page_request = self.page_render_receiver.as_ref().map(|request| {
            (
                request.document_id.clone(),
                request.page_number,
                request.dark,
                request.dpi,
                request.generation,
            )
        });
        if let Some((
            document_id,
            requested_page,
            requested_dark,
            requested_dpi,
            requested_generation,
        )) = page_request
        {
            let received = self
                .page_render_receiver
                .as_ref()
                .expect("page render request exists")
                .receiver
                .try_recv();
            match received {
                Ok(PageRenderMessage::Image(outcome)) => {
                    let dark = theme::is_dark();
                    if let Some(tab) = self
                        .tabs
                        .iter_mut()
                        .find(|tab| tab.document_id == document_id)
                        && !tab.loading
                        && tab.session.paged().is_some_and(|paged| {
                            paged.page_render_generation == requested_generation
                                && outcome.dark == dark
                                && outcome.dpi == document_page_dpi(paged.zoom)
                        })
                    {
                        let active_page = tab.active_page;
                        let paged = tab.paged_mut();
                        let preserved_objects = paged
                            .rendered_pages
                            .get(&outcome.page_number)
                            .filter(|page| page.dark == dark && page.dpi == outcome.dpi)
                            .and_then(|page| page.objects.clone());
                        paged.rendered_pages.insert(
                            outcome.page_number,
                            RenderedDocumentPage {
                                dark: outcome.dark,
                                dpi: outcome.dpi,
                                image: outcome.image,
                                clipboard_image: outcome.clipboard_image.clone(),
                                objects: preserved_objects.clone(),
                            },
                        );
                        trim_rendered_document_pages(paged, active_page);
                        paged.page_errors.remove(&outcome.page_number);
                        if active_page == outcome.page_number {
                            paged.page_clipboard_image = outcome.clipboard_image;
                            paged.page_objects = preserved_objects;
                        }
                    }
                    changed = true;
                }
                Ok(PageRenderMessage::Objects {
                    page_number,
                    dark,
                    dpi,
                    objects,
                }) => {
                    if let Some(tab_index) = self.tabs.iter().position(|tab| {
                        tab.document_id == document_id
                            && !tab.loading
                            && tab.session.paged().is_some_and(|paged| {
                                paged.page_render_generation == requested_generation
                                    && dpi == document_page_dpi(paged.zoom)
                            })
                            && dark == theme::is_dark()
                    }) {
                        let tab = &mut self.tabs[tab_index];
                        let active_page = tab.active_page;
                        let paged = tab.paged_mut();
                        if let Some(rendered) = paged.rendered_pages.get_mut(&page_number) {
                            rendered.objects = objects.clone();
                        }
                        if active_page == page_number {
                            paged.page_objects = objects;
                            constrain_document_page_selection(paged);
                            if tab.reveal_page_match
                                && tab.selected.as_ref().is_some_and(|selected| {
                                    match_file_page(selected.location) == active_page
                                })
                            {
                                reveal_page_for = Some(tab_index);
                            }
                        }
                    }
                    changed = true;
                }
                Ok(PageRenderMessage::Failed {
                    page_number,
                    dark,
                    dpi,
                    error,
                }) => {
                    if let Some(tab) = self.tabs.iter_mut().find(|tab| {
                        tab.document_id == document_id
                            && tab.session.paged().is_some_and(|paged| {
                                paged.page_render_generation == requested_generation
                                    && dpi == document_page_dpi(paged.zoom)
                            })
                            && dark == theme::is_dark()
                    }) {
                        let active_page = tab.active_page;
                        let paged = tab.paged_mut();
                        paged.rendered_pages.remove(&page_number);
                        paged.page_errors.insert(page_number, error);
                        if active_page == page_number {
                            paged.page_clipboard_image = None;
                            paged.page_objects = None;
                            clear_document_page_selection(paged);
                        }
                    }
                    changed = true;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    pending = true;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.page_render_receiver = None;
                    page_render_finished = true;
                    if let Some(tab) = self.tabs.iter_mut().find(|tab| {
                        tab.document_id == document_id
                            && !tab.loading
                            && tab.session.paged().is_some_and(|paged| {
                                paged.page_render_generation == requested_generation
                                    && requested_dpi == document_page_dpi(paged.zoom)
                            })
                            && requested_dark == theme::is_dark()
                    }) && let Some(paged) = tab.session.paged_mut()
                        && !paged.rendered_pages.contains_key(&requested_page)
                        && !paged.page_errors.contains_key(&requested_page)
                    {
                        paged
                            .page_errors
                            .insert(requested_page, tr!("status.image_decode_fallback"));
                        changed = true;
                    }
                }
            }
        }
        if page_render_finished {
            self.spawn_next_page_render(cx);
        }
        if let Some(tab_index) = reveal_page_for {
            self.schedule_page_match_reveal(tab_index, cx);
        }
        if pending || changed {
            cx.notify();
        }
        pending || self.page_render_receiver.is_some() || !self.document_load_requests.is_empty()
    }

    fn start_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.begin_search(Some(window), cx);
    }

    fn begin_search(&mut self, mut window: Option<&mut Window>, cx: &mut Context<Self>) {
        let pattern = self.query_input.read(cx).value().trim().to_owned();
        self.cancel_active_search();
        let similar_image = self.search_kind == SearchKind::SimilarImage;
        let similar_audio = self.search_kind == SearchKind::SimilarAudio;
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
            if let Some(window) = window.as_deref_mut() {
                self.prompt_open_folder(window, cx);
            } else {
                self.phase = SearchPhase::Failed(tr!("empty.no_workspace"));
                cx.notify();
            }
            return;
        }

        if let Some(category) = search_model_category(self.search_kind) {
            let state = self
                .model_download_state(category)
                .cloned()
                .unwrap_or(ModelDownloadState::Checking);
            match state {
                ModelDownloadState::Installed => {}
                ModelDownloadState::Checking => {
                    self.pending_model_probe_search = Some(category);
                    self.phase = SearchPhase::WaitingForModel(category);
                    cx.notify();
                    return;
                }
                ModelDownloadState::Downloading { .. } => {
                    self.pending_model_search = Some(category);
                    self.phase = SearchPhase::WaitingForModel(category);
                    cx.notify();
                    return;
                }
                _ if self.model_download_receiver.is_some() => {
                    let active = self.model_download_category.unwrap_or(category);
                    self.phase = SearchPhase::Failed(tr!(
                        "model.other_download_in_progress",
                        model = active.label()
                    ));
                    cx.notify();
                    return;
                }
                _ => {
                    if let Some(window) = window {
                        self.prompt_model_install(category, window, cx);
                    } else {
                        self.phase = SearchPhase::Failed(tr!(
                            "model.install_required_status",
                            model = category.label()
                        ));
                    }
                    cx.notify();
                    return;
                }
            }
        }

        let semantic_visual = matches!(
            self.search_kind,
            SearchKind::ImageDescription | SearchKind::VideoDescription
        );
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
            .with_mode(self.match_mode)
            .with_kind(self.search_kind)
            .with_match_case(self.match_case)
            .with_whole_word(self.whole_word)
            .with_include(include)
            .with_exclude(exclude)
            .with_query_media(self.query_media.clone());

        let query_id = query.id();
        self.reset_results();
        self.active_query = Some(query.clone());
        self.active_query_id = Some(query_id);
        self.active_compiled_query = None;
        self.phase = SearchPhase::Running;
        self.refresh_text_search_highlighters(cx);

        if similar_image {
            self.start_similar_image_search(query, cx);
            return;
        }
        if similar_audio {
            self.start_similar_audio_search(query, cx);
            return;
        }

        if semantic_visual {
            let workspace = cx.entity().downgrade();
            cx.spawn(async move |_, cx| {
                let compiled = cx
                    .background_executor()
                    .spawn(async move {
                        CompiledQuery::compile(query).map_err(|error| error.to_string())
                    })
                    .await;
                let _ = workspace.update(cx, |this, cx| {
                    if this.active_query_id != Some(query_id) {
                        return;
                    }
                    match compiled {
                        Ok(compiled) => {
                            this.active_compiled_query = Some(compiled);
                            if let Some(query) = this.active_query.clone() {
                                this.start_semantic_visual_search(query, cx);
                            }
                        }
                        Err(error) => {
                            this.active_query_id = None;
                            this.phase = SearchPhase::Failed(error);
                            cx.notify();
                        }
                    }
                });
            })
            .detach();
            cx.notify();
            return;
        }

        let search_config = SearchConfig {
            max_file_bytes: self.config.max_file_bytes,
            max_results: self.config.max_results,
            worker_threads: self.config.search.search_workers.max(1),
        };
        let registry = self.scanner_registry();
        let index_query = query.clone();
        let workspace = cx.entity().downgrade();
        cx.spawn(async move |_, cx| {
            let started = cx
                .background_executor()
                .spawn(async move {
                    let compiled =
                        CompiledQuery::compile(query.clone()).map_err(|error| error.to_string())?;
                    let session =
                        SearchSession::start_with_registry(query, search_config, registry)
                            .map_err(|error| error.to_string())?;
                    Ok((compiled, session))
                })
                .await;
            let _ = workspace.update(cx, |this, cx| {
                if this.active_query_id != Some(query_id) {
                    if let Ok((_, session)) = started {
                        session.cancel();
                    }
                    return;
                }
                match started {
                    Ok((compiled, session)) => {
                        this.active_compiled_query = Some(compiled);
                        this.phase = SearchPhase::Running;
                        this.session = Some(session);
                        this.spawn_event_pump(cx);
                        this.start_index_search(query_id, index_query, cx);
                    }
                    Err(error) => {
                        this.active_query_id = None;
                        this.phase = SearchPhase::Failed(error);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn prompt_model_install(
        &mut self,
        category: ModelCategory,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let workspace = cx.entity().downgrade();
        window.open_alert_dialog(cx, move |alert, _, _| {
            let workspace = workspace.clone();
            let cancel_workspace = workspace.clone();
            let title = tr!("model.install_title", model = category.label());
            let description = tr!(
                "model.install_description",
                size = format_bytes(category.total_bytes())
            );
            alert
                .centered()
                .title(title)
                .description(description)
                .confirm()
                .ok_text(tr!("model.install_and_search"))
                .cancel_text(tr!("common.cancel"))
                .on_cancel(move |_, _, cx| {
                    let _ = cancel_workspace.update(cx, |this, cx| {
                        this.phase = SearchPhase::Failed(tr!(
                            "model.install_required_status",
                            model = category.label()
                        ));
                        cx.notify();
                    });
                    true
                })
                .on_ok(move |_, _, cx| {
                    let _ = workspace.update(cx, |this, cx| {
                        this.pending_model_search = Some(category);
                        this.start_model_download(category, cx);
                        match this.model_download_state(category) {
                            Some(ModelDownloadState::Downloading { .. }) => {
                                this.phase = SearchPhase::WaitingForModel(category);
                            }
                            Some(ModelDownloadState::Failed(error)) => {
                                let error = error.clone();
                                this.pending_model_search = None;
                                this.phase = SearchPhase::Failed(tr!(
                                    "model.download_failed",
                                    error = error
                                ));
                            }
                            _ => {
                                this.pending_model_search = None;
                                this.phase = SearchPhase::Failed(tr!(
                                    "model.download_failed",
                                    error = tr!("model.download_interrupted")
                                ));
                            }
                        }
                        cx.notify();
                    });
                    true
                })
        });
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

    fn start_model_uninstall(&mut self, category: ModelCategory, cx: &mut Context<Self>) {
        if self.model_download_receiver.is_some() || !self.model_user_files_installed(category) {
            return;
        }
        let root = model_root();
        let (sender, receiver) = std::sync::mpsc::channel();
        self.model_download_receiver = Some(receiver);
        self.model_download_category = Some(category);
        self.set_model_download_state(category, ModelDownloadState::Uninstalling);
        let spawn_result = std::thread::Builder::new()
            .name(format!("find-plus-model-uninstall-{}", category.id()))
            .spawn(move || {
                let state = match uninstall_model(&root, category) {
                    Ok(()) => installed_state_in_environment(category),
                    Err(error) => ModelDownloadState::UninstallFailed(error),
                };
                let _ = sender.send(ModelDownloadEvent { category, state });
            });
        if let Err(error) = spawn_result {
            self.model_download_receiver = None;
            self.model_download_category = None;
            self.set_model_download_state(
                category,
                ModelDownloadState::UninstallFailed(error.to_string()),
            );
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
        let mut completed_model = None;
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
            let was_uninstalling = matches!(
                self.model_download_state(event.category),
                Some(ModelDownloadState::Uninstalling)
            );
            let uninstalled = matches!(&event.state, ModelDownloadState::NotInstalled)
                && self.model_download_category == Some(event.category);
            terminal |= matches!(
                &event.state,
                ModelDownloadState::Installed
                    | ModelDownloadState::Failed(_)
                    | ModelDownloadState::UninstallFailed(_)
            ) || uninstalled;
            let state = event.state;
            match &state {
                ModelDownloadState::Installed => {
                    self.set_model_user_files_installed(event.category, !was_uninstalling);
                }
                ModelDownloadState::NotInstalled if was_uninstalling || uninstalled => {
                    self.set_model_user_files_installed(event.category, false);
                }
                _ => {}
            }
            let pending = self.pending_model_search == Some(event.category);
            let installed = matches!(&state, ModelDownloadState::Installed);
            let not_installed = matches!(&state, ModelDownloadState::NotInstalled);
            let failure = match &state {
                ModelDownloadState::Failed(error) | ModelDownloadState::UninstallFailed(error) => {
                    Some(error.clone())
                }
                _ => None,
            };
            self.set_model_download_state(event.category, state);
            if pending {
                self.pending_model_search = None;
                if installed {
                    completed_model = Some(event.category);
                } else if let Some(error) = failure {
                    self.phase = SearchPhase::Failed(tr!("model.download_failed", error = error));
                } else if not_installed {
                    self.phase = SearchPhase::Failed(tr!(
                        "model.install_required_status",
                        model = event.category.label()
                    ));
                }
            }
        }
        if terminal || disconnected {
            self.model_download_receiver = None;
            self.model_download_category = None;
            Self::spawn_capabilities_probe(cx);
            if completed_model.is_none() && self.pending_model_search.take().is_some() {
                self.phase = SearchPhase::Failed(tr!(
                    "model.download_failed",
                    error = tr!("model.download_interrupted")
                ));
            }
        }
        if let Some(category) = completed_model
            && search_model_category(self.search_kind) == Some(category)
        {
            self.begin_search(None, cx);
        } else {
            cx.notify();
        }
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

    fn model_download_state(&self, category: ModelCategory) -> Option<&ModelDownloadState> {
        self.model_downloads
            .iter()
            .find_map(|(candidate, state)| (*candidate == category).then_some(state))
    }

    fn set_model_user_files_installed(&mut self, category: ModelCategory, installed: bool) {
        if let Some((_, existing)) = self
            .model_user_installed
            .iter_mut()
            .find(|(candidate, _)| *candidate == category)
        {
            *existing = installed;
        }
    }

    fn model_user_files_installed(&self, category: ModelCategory) -> bool {
        self.model_user_installed
            .iter()
            .find_map(|(candidate, installed)| (*candidate == category).then_some(*installed))
            .unwrap_or(false)
    }

    fn model_download_percent(&self, category: ModelCategory) -> u32 {
        self.model_download_state(category)
            .map_or(0, |state| (state.progress() * 100.0).round() as u32)
    }

    fn waiting_for_model_message(&self, category: ModelCategory) -> String {
        tr!(
            "model.downloading_search_status",
            model = category.label(),
            percent = self.model_download_percent(category)
        )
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
        let groups = Arc::make_mut(&mut self.groups);
        if let Some(group) = groups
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
            groups.push(FileGroup {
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
                if let Some(group) = Arc::make_mut(&mut self.groups).get_mut(group) {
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
        if let Some(tab_index) = self.tabs.iter().position(|tab| tab.path == path) {
            self.reveal_existing_tab(tab_index, Some(file_match), cx);
            return;
        }
        self.start_document_load(
            document_id.clone(),
            path.to_path_buf(),
            relative_path.to_owned(),
            viewer,
            Some(file_match),
            cx,
        );
    }

    fn open_explorer_file(&mut self, file: &DiscoveredFile, cx: &mut Context<Self>) {
        self.stop_media_playback();
        let previous_screen = self.screen;
        if let Some(tab_index) = self.tabs.iter().position(|tab| tab.path == file.path) {
            self.reveal_existing_tab(tab_index, None, cx);
            self.screen = previous_screen;
            cx.notify();
            return;
        }
        self.start_document_load(
            DocumentId::from_relative_path(&file.relative_path),
            file.path.clone(),
            file.relative_path.display().to_string(),
            file.viewer,
            None,
            cx,
        );
        self.screen = previous_screen;
        cx.notify();
    }

    fn start_document_load(
        &mut self,
        document_id: DocumentId,
        path: PathBuf,
        relative_path: String,
        viewer: ViewerKind,
        file_match: Option<Match>,
        cx: &mut Context<Self>,
    ) {
        let request_id = self.document_load_sequence.wrapping_add(1);
        self.document_load_sequence = request_id;
        let target_page = file_match
            .as_ref()
            .map_or(1, |matched| match_file_page(matched.location));
        let placeholder = ExtractedDocument {
            document_id: document_id.clone(),
            path: path.clone(),
            relative_path: PathBuf::from(&relative_path),
            viewer,
            pages: Vec::new(),
            outline: Vec::new(),
            media_segments: Vec::new(),
        };
        let session = match viewer {
            ViewerKind::Text => ViewerSession::Text(TextSession::new(theme::is_dark())),
            ViewerKind::Pdf | ViewerKind::Office => ViewerSession::Paged(PagedSession::new(
                target_page.max(1),
                cx.new(|cx| TreeState::new(cx)),
                document_supports_continuous_pages(viewer),
            )),
            ViewerKind::Table => ViewerSession::Table(TableSession::default()),
            ViewerKind::Image => ViewerSession::Image(ImageSession::default()),
            ViewerKind::Audio | ViewerKind::Video => ViewerSession::Media(MediaSession::default()),
            ViewerKind::Unsupported => ViewerSession::Unsupported,
        };
        let load_document_id = document_id.clone();
        self.tabs.push(DocumentTab {
            document_id,
            path: path.clone(),
            relative_path: relative_path.clone(),
            document: placeholder,
            loading: true,
            load_id: Some(request_id),
            load_error: None,
            selected: file_match,
            active_page: target_page.max(1),
            reveal_page_match: false,
            viewer_scroll: ScrollHandle::new(),
            session,
        });
        self.active_tab = Some(self.tabs.len() - 1);
        self.tabs_scroll.scroll_to_item(self.tabs.len() - 1);
        self.screen = Screen::Search;

        let scanners = self.scanner_registry();
        let max_file_bytes = self.config.max_file_bytes;
        let active_query = self.active_query.clone();
        let unavailable = tr!("status.viewer_unavailable");
        let (sender, receiver) = std::sync::mpsc::channel();
        let load_path = path.clone();
        let load_relative = PathBuf::from(relative_path);
        let spawn_result = std::thread::Builder::new()
            .name("find-plus-document-open".to_owned())
            .spawn(move || {
                let cancelled = Arc::new(AtomicBool::new(false));
                let document = match scanners.extract_preview(
                    &load_path,
                    &load_relative,
                    max_file_bytes,
                    &cancelled,
                ) {
                    Ok(Some(document)) => document,
                    Ok(None) => fallback_document(
                        load_document_id,
                        &load_path,
                        &load_relative,
                        viewer,
                        unavailable.clone(),
                    ),
                    Err(error) => fallback_document(
                        load_document_id,
                        &load_path,
                        &load_relative,
                        viewer,
                        format!("{unavailable}: {error}"),
                    ),
                };
                let result: Result<DocumentLoadOutcome, String> = Ok({
                    let viewer = document.viewer;
                    let (syntax_mode, syntax_spans) = if viewer == ViewerKind::Text {
                        syntax_snapshot(&load_path, &document)
                    } else {
                        (SyntaxMode::Plain, Arc::new(Vec::new()))
                    };
                    let text_display = if viewer == ViewerKind::Text {
                        text_display_content(&document)
                    } else {
                        String::new()
                    };
                    let text_source =
                        (viewer == ViewerKind::Text).then(|| markdown_code_blocks(&text_display));
                    let search_spans = if viewer == ViewerKind::Text {
                        search_spans_snapshot(active_query.as_ref(), &text_display)
                    } else {
                        Arc::new(Vec::new())
                    };
                    let media_metadata = if matches!(viewer, ViewerKind::Audio | ViewerKind::Video)
                    {
                        media::probe_media(&load_path)
                    } else {
                        MediaMetadata::default()
                    };
                    let image_frame = (viewer == ViewerKind::Image)
                        .then(|| load_image_frame(&load_path))
                        .flatten();
                    let page_navigation_rows = document
                        .pages
                        .iter()
                        .map(|page| (page.page_number, document_page_preview(page)))
                        .collect::<Vec<_>>();
                    let table_geometry = (viewer == ViewerKind::Table)
                        .then(|| {
                            document
                                .pages
                                .iter()
                                .find(|page| page.page_number == target_page)
                                .or_else(|| document.pages.first())
                                .and_then(|page| {
                                    table_hit_grid(Some(page), &BTreeMap::new(), &BTreeMap::new())
                                        .map(|geometry| (page.page_number, geometry))
                                })
                        })
                        .flatten();
                    DocumentLoadOutcome {
                        document,
                        syntax_mode,
                        syntax_spans,
                        text_display,
                        text_source,
                        search_query: active_query,
                        search_spans,
                        media_metadata,
                        image_frame,
                        page_navigation_rows,
                        table_geometry,
                    }
                });
                let _ = sender.send(result);
            });
        match spawn_result {
            Ok(_) => {
                self.document_load_requests.push(DocumentLoadRequest {
                    request_id,
                    receiver,
                });
                self.spawn_index_poll(cx);
            }
            Err(error) => {
                if let Some(tab) = self
                    .tabs
                    .iter_mut()
                    .find(|tab| tab.load_id == Some(request_id))
                {
                    tab.loading = false;
                    tab.load_id = None;
                    tab.load_error = Some(tr!("status.document_open_failed", error = error));
                }
            }
        }
        cx.notify();
    }

    fn reveal_existing_tab(
        &mut self,
        tab_index: usize,
        file_match: Option<Match>,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.tabs.get(tab_index) else {
            return;
        };
        let viewer = tab.document.viewer;
        let loading = tab.loading;
        let reveal_target = file_match.is_some();
        if let Some(matched) = file_match {
            let target_page = match_file_page(matched.location);
            let selected_line = match matched.location {
                MatchLocation::TextLine { line, .. } => Some(line.saturating_sub(1) as usize),
                _ => None,
            };
            if let Some(tab) = self.tabs.get_mut(tab_index) {
                tab.selected = Some(matched);
                tab.active_page = target_page.max(1);
                if viewer == ViewerKind::Text
                    && !loading
                    && let Some(text) = tab.session.text_mut()
                {
                    text.text_highlighter = Some(make_text_highlighter(
                        text.syntax_spans.clone(),
                        text.text_search_spans.clone(),
                        selected_line,
                    ));
                    text.text_theme_dark = theme::is_dark();
                }
                if matches!(viewer, ViewerKind::Pdf | ViewerKind::Office) && !loading {
                    let dark = theme::is_dark();
                    let active_page = tab.active_page;
                    if !tab.has_current_rendered_page(dark) {
                        let paged = tab.paged_mut();
                        clear_document_page_selection(paged);
                        paged.page_errors.remove(&active_page);
                        sync_document_page_fields(tab);
                    }
                    if let Some(paged) = tab.session.paged_mut() {
                        paged.visible_pages = active_page..=active_page;
                    }
                    tab.reveal_page_match = true;
                }
                if viewer == ViewerKind::Table && !loading {
                    if let Some(table) = tab.session.table_mut() {
                        table.clear_interaction();
                    }
                    tab.reveal_page_match = true;
                }
                if let Some(media) = tab.session.media_mut() {
                    media.media_error = None;
                }
            }
        }
        self.active_tab = Some(tab_index);
        self.tabs_scroll.scroll_to_item(tab_index);
        self.screen = Screen::Search;
        if loading {
            cx.notify();
            return;
        }

        match viewer {
            ViewerKind::Text => {
                if reveal_target
                    && let (Some(text_view), Some(matched)) = (
                        self.tabs[tab_index]
                            .session
                            .text()
                            .and_then(|text| text.text_view.clone()),
                        self.tabs[tab_index].selected.as_ref(),
                    )
                {
                    let selected_line = match matched.location {
                        MatchLocation::TextLine { line, .. } => line.saturating_sub(1) as usize,
                        _ => 0,
                    };
                    let range = self.tabs[tab_index]
                        .session
                        .text()
                        .map(|text| line_byte_range(&text.text_display, selected_line));
                    let Some(range) = range else {
                        return;
                    };
                    self.schedule_text_reveal(text_view, range, cx);
                }
            }
            ViewerKind::Pdf | ViewerKind::Office => {
                if self.tabs[tab_index].has_current_rendered_page(theme::is_dark()) {
                    if self.tabs[tab_index].reveal_page_match {
                        self.schedule_page_match_reveal(tab_index, cx);
                    }
                } else {
                    self.start_page_render(Some(tab_index), cx);
                }
            }
            ViewerKind::Table if self.tabs[tab_index].reveal_page_match => {
                self.schedule_table_match_reveal(tab_index, cx);
            }
            ViewerKind::Table => {}
            _ => {}
        }
        cx.notify();
    }

    fn finish_document_load(
        &mut self,
        request_id: u64,
        result: Result<DocumentLoadOutcome, String>,
        cx: &mut Context<Self>,
    ) {
        let Some(tab_index) = self
            .tabs
            .iter()
            .position(|tab| tab.load_id == Some(request_id))
        else {
            return;
        };
        let outcome = match result {
            Ok(outcome) => outcome,
            Err(error) => {
                if let Some(tab) = self.tabs.get_mut(tab_index) {
                    tab.loading = false;
                    tab.load_id = None;
                    tab.load_error = Some(tr!("status.document_open_failed", error = error));
                }
                cx.notify();
                return;
            }
        };
        let DocumentLoadOutcome {
            document,
            syntax_mode,
            syntax_spans,
            text_display,
            text_source,
            search_query,
            search_spans,
            media_metadata,
            image_frame,
            page_navigation_rows,
            table_geometry,
        } = outcome;
        if document.pages.is_empty() {
            if let Some(tab) = self.tabs.get_mut(tab_index) {
                tab.loading = false;
                tab.load_id = None;
                tab.load_error = Some(tr!(
                    "status.document_open_failed",
                    error = tr!("status.viewer_unavailable")
                ));
            }
            cx.notify();
            return;
        }
        let viewer = document.viewer;
        let navigation_tree_items =
            document_navigation_tree_items(&document, &page_navigation_rows);
        let refresh_text_search_highlights =
            viewer == ViewerKind::Text && search_query != self.active_query;
        let search_spans = if !refresh_text_search_highlights {
            search_spans
        } else {
            Arc::new(Vec::new())
        };
        let selected_line =
            self.tabs[tab_index]
                .selected
                .as_ref()
                .and_then(|matched| match matched.location {
                    MatchLocation::TextLine { line, .. } => Some(line.saturating_sub(1) as usize),
                    _ => None,
                });
        let text_view = text_source
            .as_deref()
            .map(|source| cx.new(|cx| TextViewState::markdown(source, cx)));
        let text_highlighter = text_view.as_ref().map(|_| {
            make_text_highlighter(syntax_spans.clone(), search_spans.clone(), selected_line)
        });
        let media_duration_ms = media_duration(&document, media_metadata);
        let media_seek = matches!(viewer, ViewerKind::Audio | ViewerKind::Video)
            .then(|| cx.new(|_| MediaSeekState::default()));
        let supports_document_navigation = document_supports_continuous_pages(viewer);
        let sidebar_width = if self.sidebar_visible {
            self.sidebar_width
        } else {
            0.0
        };
        let document_navigation_visible = supports_document_navigation
            && self.window_width - ACTIVITY_BAR_WIDTH - sidebar_width
                >= DOCUMENT_NAVIGATION_MIN_VIEWER_WIDTH;
        let initial_zoom = initial_page_zoom_with_sidebar_width(
            viewer,
            document.pages.first(),
            self.window_width,
            sidebar_width
                + if document_navigation_visible {
                    DOCUMENT_NAVIGATION_WIDTH
                } else {
                    0.0
                },
        );
        let page_count = u32::try_from(document.pages.len())
            .unwrap_or(u32::MAX)
            .max(1);
        let selected_page = self.tabs[tab_index]
            .selected
            .as_ref()
            .map_or(self.tabs[tab_index].active_page, |matched| {
                match_file_page(matched.location)
            })
            .clamp(1, page_count);
        let reveal_text = viewer == ViewerKind::Text
            && self.tabs[tab_index].selected.is_some()
            && text_view.is_some();
        let reveal_page = matches!(viewer, ViewerKind::Pdf | ViewerKind::Office)
            && self.tabs[tab_index].selected.is_some();
        let reveal_table = viewer == ViewerKind::Table && self.tabs[tab_index].selected.is_some();
        if let Some(tab) = self.tabs.get_mut(tab_index) {
            tab.loading = false;
            tab.load_id = None;
            tab.load_error = None;
            tab.document = document;
            tab.active_page = selected_page;
            tab.reveal_page_match = reveal_page || reveal_table;
            tab.viewer_scroll = ScrollHandle::new();
            match &mut tab.session {
                ViewerSession::Text(text) => {
                    text.syntax_mode = syntax_mode;
                    text.syntax_spans = syntax_spans;
                    text.text_display = text_display;
                    text.text_search_spans = search_spans;
                    text.text_view = text_view.clone();
                    text.text_highlighter = text_highlighter;
                    text.text_theme_dark = theme::is_dark();
                }
                ViewerSession::Paged(paged) => {
                    paged.zoom = initial_zoom;
                    paged.page_render_generation = paged.page_render_generation.wrapping_add(1);
                    paged.rendered_pages.clear();
                    paged.page_clipboard_image = None;
                    paged.page_objects = None;
                    paged.selected_page_objects.clear();
                    paged.page_text_anchor = None;
                    paged.page_text_selection = None;
                    paged.page_text_dragging = false;
                    paged.page_marquee = None;
                    paged.page_errors.clear();
                    paged.document_navigation_visible = document_navigation_visible;
                    paged
                        .document_navigation_tree
                        .update(cx, |tree, cx| tree.set_items(navigation_tree_items, cx));
                    paged.visible_pages = selected_page..=selected_page;
                }
                ViewerSession::Table(table) => {
                    table.reset_for_loaded_document();
                    if let Some((page_number, geometry)) = table_geometry {
                        table.prime_geometry(page_number, geometry);
                    }
                }
                ViewerSession::Image(image) => {
                    image.image_frame = image_frame;
                }
                ViewerSession::Media(media) => {
                    media.media_duration_ms = media_duration_ms;
                    media.media_playing = false;
                    if media_seek.is_some() {
                        media.media_seek = media_seek;
                    }
                    media.video_frame = None;
                    media.media_error = None;
                }
                ViewerSession::Unsupported => {}
            }
        }
        if reveal_text
            && let (Some(text_view), Some(selected)) = (
                self.tabs[tab_index]
                    .session
                    .text()
                    .and_then(|text| text.text_view.clone()),
                self.tabs[tab_index].selected.as_ref(),
            )
        {
            let selected_line = match selected.location {
                MatchLocation::TextLine { line, .. } => line.saturating_sub(1) as usize,
                _ => 0,
            };
            if let Some(text) = self.tabs[tab_index].session.text() {
                let range = line_byte_range(&text.text_display, selected_line);
                self.schedule_text_reveal(text_view, range, cx);
            }
        }
        if matches!(viewer, ViewerKind::Pdf | ViewerKind::Office) {
            self.start_page_render(Some(tab_index), cx);
        } else if reveal_table {
            self.schedule_table_match_reveal(tab_index, cx);
        }
        if refresh_text_search_highlights {
            let document_id = self.tabs[tab_index].document_id.clone();
            self.refresh_text_search_highlights_for_document(document_id, cx);
        }
        cx.notify();
    }

    fn save_config(&mut self, cx: &mut Context<Self>) {
        let generation = self
            .config_save_generation
            .fetch_add(1, Ordering::AcqRel)
            .wrapping_add(1);
        let current_generation = Arc::clone(&self.config_save_generation);
        let save_lock = Arc::clone(&self.config_save_lock);
        let config = self.config.clone();
        let path = config_path();
        let workspace = cx.entity().downgrade();
        cx.spawn(async move |_, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let _guard = save_lock
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    if current_generation.load(Ordering::Acquire) != generation {
                        return Ok(());
                    }
                    config.save(&path)
                })
                .await;
            if let Err(error) = result {
                let _ = workspace.update(cx, |this, cx| {
                    this.config_error = Some(error.to_string());
                    cx.notify();
                });
            }
        })
        .detach();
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
        self.save_config(cx);
        cx.notify();
    }

    fn set_language(&mut self, language: Language, window: &mut Window, cx: &mut Context<Self>) {
        if self.config.language == language.code() {
            return;
        }
        self.config.language = language.code().to_owned();
        i18n::set_language(language);
        #[cfg(not(feature = "test-support"))]
        self.sync_shell_integration(cx);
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
        self.save_config(cx);
        cx.notify();
    }

    fn mark_recognition_index_stale(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.root.clone() else {
            return;
        };
        self.index_action_sequence = self.index_action_sequence.wrapping_add(1);
        let sequence = self.index_action_sequence;
        if let Some(cancelled) = self.index_cancel.take() {
            cancelled.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        self.index_receiver = None;
        let index_path = workspace_index_path(&app_data_dir(), &root);
        let workspace = cx.entity().downgrade();
        cx.spawn(async move |_, cx| {
            let exists = cx
                .background_executor()
                .spawn(async move { index_path.exists() })
                .await;
            let _ = workspace.update(cx, |this, cx| {
                if this.index_action_sequence != sequence
                    || this.root.as_deref() != Some(root.as_path())
                {
                    return;
                }
                this.index_phase = if exists {
                    IndexPhase::Stale
                } else {
                    IndexPhase::NotBuilt
                };
                cx.notify();
            });
        })
        .detach();
    }

    fn set_ocr_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if self.config.ocr.enabled == enabled {
            return;
        }
        self.config.ocr.enabled = enabled;
        self.mark_recognition_index_stale(cx);
        #[cfg(not(feature = "test-support"))]
        self.save_config(cx);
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
        self.mark_recognition_index_stale(cx);
        #[cfg(not(feature = "test-support"))]
        self.save_config(cx);
        cx.notify();
    }

    fn set_transcription_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if self.config.media.transcription == enabled {
            return;
        }
        self.config.media.transcription = enabled;
        self.mark_recognition_index_stale(cx);
        #[cfg(not(feature = "test-support"))]
        self.save_config(cx);
        cx.notify();
    }

    fn set_speech_language(&mut self, language: SpeechLanguage, cx: &mut Context<Self>) {
        if self.config.media.transcription_language == language {
            return;
        }
        self.config.media.transcription_language = language;
        self.mark_recognition_index_stale(cx);
        #[cfg(not(feature = "test-support"))]
        self.save_config(cx);
        cx.notify();
    }

    fn set_document_theme_follow(&mut self, follow: bool, cx: &mut Context<Self>) {
        self.config.follow_document_theme = follow;
        #[cfg(not(feature = "test-support"))]
        self.save_config(cx);
        self.refresh_page_images(cx);
        cx.notify();
    }

    fn set_folder_context_menu(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if self.config.folder_context_menu == enabled {
            return;
        }
        self.config.folder_context_menu = enabled;
        self.shell_integration_error = None;
        #[cfg(not(feature = "test-support"))]
        {
            self.save_config(cx);
            self.sync_shell_integration(cx);
        }
        cx.notify();
    }

    #[cfg(not(feature = "test-support"))]
    fn sync_shell_integration(&mut self, cx: &mut Context<Self>) {
        let enabled = self.config.folder_context_menu;
        let language = Language::from_config(&self.config.language);
        let generation = self
            .shell_integration_generation
            .fetch_add(1, Ordering::AcqRel)
            .wrapping_add(1);
        let task_generation = Arc::clone(&self.shell_integration_generation);
        let ui_generation = Arc::clone(&self.shell_integration_generation);
        let shell_lock = Arc::clone(&self.shell_integration_lock);
        let workspace = cx.entity().downgrade();
        self._shell_integration_task = Some(cx.spawn(async move |_, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let _guard = shell_lock
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    if task_generation.load(Ordering::Acquire) != generation {
                        return None;
                    }
                    Some(crate::shell_integration::apply(enabled, language))
                })
                .await;
            let Some(result) = result else {
                return;
            };
            let _ = workspace.update(cx, |this, cx| {
                if ui_generation.load(Ordering::Acquire) == generation {
                    this.shell_integration_error = result.err();
                    cx.notify();
                }
            });
        }));
    }

    fn cancel_active_search(&mut self) {
        if let Some(session) = self.session.take() {
            session.cancel();
        }
        self.pending_model_search = None;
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
        self.groups = Arc::new(Vec::new());
        self.rows.clear();
        self.selected_row = None;
        self.warning_count = 0;
    }

    fn is_searching(&self) -> bool {
        matches!(
            &self.phase,
            SearchPhase::Running | SearchPhase::WaitingForModel(_)
        ) || self.session.is_some()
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
            SearchPhase::WaitingForModel(category) => {
                self.waiting_for_model_message(*category).into()
            }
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
            .w(px(ACTIVITY_BAR_WIDTH))
            .flex_shrink_0()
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
                    .on_click(move |_, window, cx| {
                        let _ = search_workspace.update(cx, |this, cx| {
                            this.toggle_screen(Screen::Search, window, cx);
                        });
                    }),
            )
            .child(
                Button::new("activity-explorer")
                    .ghost()
                    .icon(IconName::File)
                    .selected(self.screen == Screen::Explorer)
                    .tooltip(tr!("nav.explorer"))
                    .on_click(move |_, window, cx| {
                        let _ = explorer_workspace.update(cx, |this, cx| {
                            this.toggle_screen(Screen::Explorer, window, cx);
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
                    .on_click(move |_, window, cx| {
                        let _ = settings_workspace.update(cx, |this, cx| {
                            this.toggle_screen(Screen::Settings, window, cx);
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
        let Some(root) = self.root.clone() else {
            self.present_scope_picker(target, workspace_tree(&[]), window, cx);
            return;
        };
        let scan_root = root.clone();
        self._scope_picker_task = Some(cx.spawn_in(window, async move |this, cx| {
            let tree = cx
                .background_executor()
                .spawn(async move {
                    let files = discover_supported_files(&scan_root, 5000).unwrap_or_default();
                    workspace_tree(&files)
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.root.as_ref() == Some(&root) {
                    this.present_scope_picker(target, tree, window, cx);
                }
            });
        }));
    }

    fn present_scope_picker(
        &mut self,
        target: ScopePickerTarget,
        tree: WorkspaceTree,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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
        let rows_for_render = Rc::new(self.rows.clone());
        let groups = Arc::clone(&self.groups);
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
                                        .label(tr!("search.stop"))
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
                                rows_for_render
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
                                        let rows_for_render = Rc::clone(&rows_for_render);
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
                                                    let menu_path = group.path.clone();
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
                                                        .context_menu(move |menu, _, _| {
                                                            file_context_menu(
                                                                menu,
                                                                menu_path.clone(),
                                                            )
                                                        })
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
                                                    let menu_path = groups[group].path.clone();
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
                                                        .context_menu(move |menu, _, _| {
                                                            file_context_menu(
                                                                menu,
                                                                menu_path.clone(),
                                                            )
                                                        })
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

    fn render_search_mode_switch(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let modes = [
            (
                MatchMode::Literal,
                "search-mode-literal",
                tr!("search.literal_short"),
                tr!("search.literal"),
            ),
            (
                MatchMode::Tokenized,
                "search-mode-tokenized",
                tr!("search.tokenized_short"),
                tr!("search.tokenized"),
            ),
            (
                MatchMode::Regex,
                "search-mode-regex",
                tr!("search.regex_short"),
                tr!("search.regex"),
            ),
        ]
        .into_iter()
        .map(|(mode, id, label, description)| {
            let selected = self.match_mode == mode;
            selected_control_button(
                Button::new(id)
                    .label(label)
                    .accessibility_label(description.clone())
                    .tooltip(description)
                    .selected(selected),
                selected,
            )
        });
        let workspace = cx.entity().downgrade();

        ButtonGroup::new("search-mode-group")
            .xsmall()
            .outline()
            .children(modes)
            .on_click(move |clicked, _, cx| {
                let Some(index) = clicked.first().copied() else {
                    return;
                };
                let mode = match index {
                    0 => MatchMode::Literal,
                    1 => MatchMode::Tokenized,
                    2 => MatchMode::Regex,
                    _ => return,
                };
                let _ = workspace.update(cx, |this, cx| {
                    this.set_search_mode(mode, cx);
                });
            })
    }

    fn render_toggle_actions(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let match_case = cx.entity().downgrade();
        let whole_word = match_case.clone();
        let match_case_selected = self.match_case;
        let whole_word_selected = self.whole_word;

        div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .flex_shrink_0()
                    .text_xs()
                    .text_color(theme::muted_foreground())
                    .child(tr!("search.mode")),
            )
            .child(self.render_search_mode_switch(cx))
            .child(
                div()
                    .flex()
                    .gap_1()
                    .child(selected_control_button(
                        Button::new("match-case-toggle")
                            .xsmall()
                            .label("Aa")
                            .accessibility_label(tr!("search.match_case"))
                            .tooltip(tr!("search.match_case"))
                            .selected(match_case_selected)
                            .on_click(move |_, _, cx| {
                                let _ = match_case.update(cx, |this, cx| {
                                    this.match_case = !this.match_case;
                                    cx.notify();
                                });
                            }),
                        match_case_selected,
                    ))
                    .child(selected_control_button(
                        Button::new("whole-word-toggle")
                            .xsmall()
                            .label("ab")
                            .accessibility_label(tr!("search.whole_word"))
                            .tooltip(tr!("search.whole_word"))
                            .selected(whole_word_selected)
                            .on_click(move |_, _, cx| {
                                let _ = whole_word.update(cx, |this, cx| {
                                    this.whole_word = !this.whole_word;
                                    cx.notify();
                                });
                            }),
                        whole_word_selected,
                    )),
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
            let selected = self.search_kind == kind;
            selected_control_button(
                Button::new(format!("search-kind-{kind:?}"))
                    .xsmall()
                    .label(label)
                    .selected(selected)
                    .on_click(move |_, _, cx| {
                        let _ = workspace.update(cx, |this, cx| {
                            this.set_search_kind(kind, cx);
                        });
                    }),
                selected,
            )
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
            .and_then(|index| self.tabs.get(index))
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
                    .w_full()
                    .h(px(34.))
                    .min_w(px(0.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .track_scroll(&self.tabs_scroll)
                    .overflow_x_scroll()
                    .border_b_1()
                    .border_color(theme::panel_border())
                    .observe()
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
        tab: &DocumentTab,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        if tab.loading {
            return render_document_loading(tab, None);
        }
        if let Some(error) = tab.load_error.as_deref() {
            return render_document_loading(tab, Some(error));
        }
        let highlight_query = self.active_compiled_query.as_ref();
        let page = active_document_page(&tab.document, tab.active_page);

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
                            .child(tab.image().image_frame.clone().map_or_else(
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
            ViewerKind::Audio | ViewerKind::Video => match &tab.session {
                ViewerSession::Media(media) => {
                    self.render_media_viewer(tab, media, cx).into_any_element()
                }
                _ => div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(theme::muted_foreground())
                    .child(tr!("status.viewer_unavailable"))
                    .into_any_element(),
            },
            ViewerKind::Table => self.render_table_viewer(tab, page, highlight_query, cx),
            ViewerKind::Pdf | ViewerKind::Office => {
                self.render_paged_document_viewer(tab, highlight_query, cx)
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
                    .child(if let Some(view) = tab.text().text_view.clone() {
                        let mut text_view = TextView::new(&view)
                            .selectable(true)
                            .scrollable(true)
                            .size_full()
                            .bg(theme::editor())
                            .text_color(theme::foreground());
                        if let Some(highlighter) = tab.text().text_highlighter.clone() {
                            text_view = text_view.shared_code_block_highlighter(highlighter);
                        }
                        let component_theme = cx.theme();
                        let style = TextViewStyle::from_theme(&gpui_kit::base::Theme::global(cx))
                            .with_foreground(component_theme.foreground)
                            .with_muted_foreground(component_theme.muted_foreground)
                            .with_link(component_theme.link)
                            .with_link_hover(component_theme.link_hover)
                            .with_selection(component_theme.selection)
                            .with_code_background(theme::editor())
                            .with_border(component_theme.border)
                            .with_dark(component_theme.is_dark())
                            .with_paragraph_gap(rems(0.))
                            .with_code_block(
                                StyleRefinement::default()
                                    .px_4()
                                    .py_0()
                                    .border_0()
                                    .rounded_none(),
                            );
                        text_view = text_view
                            .style(style)
                            .code_block_actions(|_, _, _| gpui_kit::Empty)
                            .py_3();
                        div()
                            .id(format!("text-viewer-content-{}", tab.document_id))
                            .flex_1()
                            .min_h(px(0.))
                            .child(text_view)
                            .observe()
                            .into_any_element()
                    } else {
                        let lines = render_text_lines(&text, tab, highlight_query);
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

    fn render_paged_document_viewer(
        &self,
        tab: &DocumentTab,
        highlight_query: Option<&CompiledQuery>,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let tab_index = self.active_tab;
        let active_page = active_document_page(&tab.document, tab.active_page)
            .map_or(tab.active_page.max(1), |page| page.page_number);
        let total_pages = tab.document.pages.len().max(1);
        let continuous = document_uses_continuous_pages(tab);
        let navigation_visible = continuous && tab.paged().document_navigation_visible;
        let (slots, stream_extent) = document_page_layout(tab);
        let visible_range = if continuous {
            document_visible_page_range(tab)
        } else {
            active_page..=active_page
        };
        let render_start = if continuous {
            visible_range.start().saturating_sub(1).max(1)
        } else {
            active_page
        };
        let render_end = if continuous {
            visible_range
                .end()
                .saturating_add(1)
                .min(u32::try_from(total_pages).unwrap_or(u32::MAX))
        } else {
            active_page
        };
        let page_elements = slots
            .iter()
            .filter(|slot| slot.page_number >= render_start && slot.page_number <= render_end)
            .map(|slot| self.render_document_page_slot(tab, slot, highlight_query, cx))
            .collect::<Vec<_>>();
        let first_top = slots
            .iter()
            .find(|slot| slot.page_number == render_start)
            .map_or(0.0, |slot| slot.top);
        let last_bottom = slots
            .iter()
            .find(|slot| slot.page_number == render_end)
            .map_or(first_top, |slot| slot.top + slot.height + DOCUMENT_PAGE_GAP);
        let bottom_spacer = (stream_extent - last_bottom).max(0.0);
        let workspace_previous = cx.entity().downgrade();
        let workspace_next = cx.entity().downgrade();
        let workspace_zoom_out = cx.entity().downgrade();
        let workspace_zoom_in = cx.entity().downgrade();
        let workspace_toggle_navigation = cx.entity().downgrade();
        let workspace_open_navigation = cx.entity().downgrade();
        let copy_workspace = cx.entity().downgrade();
        let toolbar_copy_workspace = cx.entity().downgrade();
        let select_workspace = cx.entity().downgrade();
        let external_path = tab.path.clone();
        let zoom_label = format!("{:.0}%", tab.paged().zoom * 100.0);
        let paged = tab.paged();
        let selection_count = paged
            .page_text_selection
            .as_ref()
            .map(|selection| selection.end.saturating_sub(selection.start))
            .unwrap_or(paged.selected_page_objects.len());
        let selection_label =
            (selection_count > 0).then(|| tr!("viewer.selection_count", count = selection_count));
        let scroll_document_id = tab.document_id.clone();
        let scroll_workspace = cx.entity().downgrade();
        let wheel_workspace = cx.entity().downgrade();

        let viewer_body = div()
            .flex_1()
            .min_w(px(0.))
            .min_h(px(0.))
            .w_full()
            .h_full()
            .h_flex()
            .items_stretch()
            .when(navigation_visible, |this| {
                this.child(self.render_document_navigation(tab, cx))
            })
            .when(continuous && !navigation_visible, |this| {
                let open_label = tr!("viewer.open_page_navigation");
                this.child(
                    div()
                        .id(format!("collapsed-document-navigation-{}", tab.document_id))
                        .observe()
                        .w(rems(2.25))
                        .h_full()
                        .flex_shrink_0()
                        .v_flex()
                        .items_center()
                        .pt_2()
                        .bg(theme::sidebar())
                        .border_r_1()
                        .border_color(theme::panel_border())
                        .child(
                            Button::new("open-document-navigation")
                                .outline()
                                .small()
                                .icon(IconName::PanelLeft)
                                .tooltip(open_label.clone())
                                .accessibility_label(open_label)
                                .on_click(move |_, _, cx| {
                                    let _ = workspace_open_navigation.update(cx, |this, cx| {
                                        this.toggle_document_navigation(tab_index, cx);
                                    });
                                }),
                        ),
                )
            })
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w(px(0.))
                    .min_h(px(0.))
                    .child(
                        div()
                            .id(format!("page-viewer-{}", tab.document_id))
                            .observe()
                            .size_full()
                            .track_scroll(&tab.viewer_scroll)
                            .overflow_scroll()
                            .on_scroll(move |event, window, cx| {
                                if event.modifiers.control {
                                    let vertical_delta =
                                        event.delta.pixel_delta(window.line_height()).y;
                                    let delta = if vertical_delta > px(0.) {
                                        DOCUMENT_ZOOM_STEP
                                    } else if vertical_delta < px(0.) {
                                        -DOCUMENT_ZOOM_STEP
                                    } else {
                                        return;
                                    };
                                    let _ = wheel_workspace.update(cx, |this, cx| {
                                        this.change_zoom(tab_index, delta, cx);
                                    });
                                    window.prevent_default();
                                    cx.stop_propagation();
                                    return;
                                }
                                let document_id = scroll_document_id.clone();
                                let _ = scroll_workspace.update(cx, |this, cx| {
                                    this.sync_document_scroll(&document_id, cx);
                                });
                            })
                            .child(
                                div()
                                    .v_flex()
                                    .w_full()
                                    .child(div().w_full().h(px(first_top)))
                                    .children(page_elements)
                                    .child(div().w_full().h(px(bottom_spacer))),
                            ),
                    )
                    .child(
                        div()
                            .id(format!("page-scrollbar-{}", tab.document_id))
                            .observe()
                            .absolute()
                            .inset_0()
                            .child(
                                Scrollbar::new(&tab.viewer_scroll)
                                    .id(format!("page-scrollbar-core-{}", tab.document_id))
                                    .axis(ScrollbarAxis::Both)
                                    .mode(ScrollbarMode::Scrolling),
                            ),
                    ),
            );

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
                    .w_full()
                    .flex_shrink_0()
                    .border_b_1()
                    .border_color(theme::panel_border())
                    .child(container_query(move |size, window, _| {
                        let compact = size.width < rems(40.).to_pixels(window.rem_size());
                        let external_label = tr!("viewer.system_open");
                        let open_external = if compact {
                            Button::new("open-document-external")
                                .ghost()
                                .xsmall()
                                .flex_shrink_0()
                                .icon(IconName::ExternalLink)
                                .tooltip(external_label.clone())
                                .accessibility_label(external_label)
                        } else {
                            Button::new("open-document-external")
                                .ghost()
                                .xsmall()
                                .flex_shrink_0()
                                .label(external_label)
                        };
                        let navigation_action_label = if navigation_visible {
                            tr!("viewer.page_navigation")
                        } else {
                            tr!("viewer.open_page_navigation")
                        };
                        let navigation_label = tr!("viewer.navigation");
                        let toggle_navigation = Button::new("toggle-document-navigation")
                            .ghost()
                            .xsmall()
                            .flex_shrink_0()
                            .selected(navigation_visible)
                            .tooltip(navigation_action_label.clone())
                            .accessibility_label(navigation_action_label.clone())
                            .on_click(move |_, _, cx| {
                                let _ = workspace_toggle_navigation.update(cx, |this, cx| {
                                    this.toggle_document_navigation(tab_index, cx);
                                });
                            });
                        let toggle_navigation = if compact {
                            toggle_navigation.icon(IconName::PanelLeft)
                        } else {
                            toggle_navigation.label(navigation_label)
                        };

                        div()
                            .size_full()
                            .px_3()
                            .h_flex()
                            .gap_2()
                            .text_xs()
                            .text_color(theme::muted_foreground())
                            .when(continuous, |this| this.child(toggle_navigation))
                            .child(
                                Button::new("page-previous")
                                    .ghost()
                                    .xsmall()
                                    .flex_shrink_0()
                                    .label("−")
                                    .disabled(active_page <= 1)
                                    .on_click(move |_, _, cx| {
                                        let _ = workspace_previous.update(cx, |this, cx| {
                                            this.change_page(tab_index, false, cx);
                                        });
                                    }),
                            )
                            .child(
                                div()
                                    .id("page-position-label")
                                    .observe()
                                    .flex_shrink_0()
                                    .aria_label(format!("{active_page} / {total_pages}"))
                                    .child(format!("{active_page} / {total_pages}")),
                            )
                            .child(
                                Button::new("page-next")
                                    .ghost()
                                    .xsmall()
                                    .flex_shrink_0()
                                    .label("+")
                                    .disabled(
                                        active_page
                                            >= u32::try_from(total_pages).unwrap_or(u32::MAX),
                                    )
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
                                    .flex_shrink_0()
                                    .label("−")
                                    .on_click(move |_, _, cx| {
                                        let _ = workspace_zoom_out.update(cx, |this, cx| {
                                            this.change_zoom(tab_index, -DOCUMENT_ZOOM_STEP, cx);
                                        });
                                    }),
                            )
                            .child(div().flex_shrink_0().child(zoom_label))
                            .child(
                                Button::new("zoom-in")
                                    .ghost()
                                    .xsmall()
                                    .flex_shrink_0()
                                    .label("+")
                                    .on_click(move |_, _, cx| {
                                        let _ = workspace_zoom_in.update(cx, |this, cx| {
                                            this.change_zoom(tab_index, DOCUMENT_ZOOM_STEP, cx);
                                        });
                                    }),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .h_flex()
                                    .justify_end()
                                    .when_some(selection_label, |this, label| {
                                        this.child(
                                            div()
                                                .id("page-selection-count")
                                                .observe()
                                                .min_w(px(0.))
                                                .truncate()
                                                .child(label),
                                        )
                                    }),
                            )
                            .child(
                                Button::new("copy-page-selection")
                                    .ghost()
                                    .xsmall()
                                    .flex_shrink_0()
                                    .icon(IconName::Copy)
                                    .tooltip(tr!("tooltip.copy_selection"))
                                    .on_click(move |_, window, cx| {
                                        let _ = toolbar_copy_workspace.update(cx, |this, cx| {
                                            this.copy_active_selection(window, cx);
                                        });
                                    }),
                            )
                            .child(open_external.on_click(move |_, _, cx| {
                                cx.open_with_system(&external_path);
                            }))
                    })),
            )
            .child(viewer_body)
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

    fn render_document_navigation(
        &self,
        tab: &DocumentTab,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let tab_index = self.active_tab;
        let navigation_workspace = cx.entity().downgrade();
        let navigation_tree = tab.paged().document_navigation_tree.clone();
        let navigation_list = Tree::new(
            &tab.paged().document_navigation_tree,
            move |_, entry, _, _, _| {
                let is_folder = entry.is_folder();
                let expanded = entry.is_expanded();
                let depth = entry.depth().min(12);
                let item_id = entry.item().id.clone();
                let label = entry.item().label.clone();
                let page = document_navigation_page_from_id(item_id.as_ref());
                let workspace = navigation_workspace.clone();
                let focus_tree = navigation_tree.clone();
                let disclosure = if is_folder {
                    div()
                        .size(rems(1.))
                        .flex_shrink_0()
                        .h_flex()
                        .items_center()
                        .justify_center()
                        .child(
                            Icon::new(if expanded {
                                IconName::ChevronDown
                            } else {
                                IconName::ChevronRight
                            })
                            .xsmall()
                            .text_color(theme::muted_foreground()),
                        )
                } else {
                    div().size(rems(1.)).flex_shrink_0()
                };
                ListItem::new(item_id.clone())
                    .h(rems(1.75))
                    .py_0()
                    .pl(rems(0.5 + depth as f32 * 0.75))
                    .pr(rems(0.75))
                    .child(
                        div()
                            .h_flex()
                            .w_full()
                            .min_w_0()
                            .items_center()
                            .gap_1()
                            .child(disclosure)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_xs()
                                    .text_color(theme::foreground())
                                    .child(label),
                            )
                            .when_some(page, |row, page_number| {
                                row.child(
                                    div()
                                        .flex_shrink_0()
                                        .text_xs()
                                        .text_color(theme::muted_foreground())
                                        .child(page_number.to_string()),
                                )
                            }),
                    )
                    .on_click(move |_, window, cx| {
                        focus_tree.update(cx, |tree, cx| tree.focus(window, cx));
                        let Some(page_number) = page else {
                            return;
                        };
                        let _ = workspace.update(cx, |this, cx| {
                            if let Some(tab_index) = tab_index {
                                this.go_to_document_page(tab_index, page_number, cx);
                            }
                        });
                    })
            },
        )
        .size_full();
        let toggle_workspace = cx.entity().downgrade();
        let navigation_label = tr!("viewer.page_navigation");

        div()
            .id(format!("document-navigation-{}", tab.document_id))
            .observe()
            .w(px(DOCUMENT_NAVIGATION_WIDTH))
            .h_full()
            .min_h(px(0.))
            .flex_shrink_0()
            .v_flex()
            .bg(theme::sidebar())
            .border_r_1()
            .border_color(theme::panel_border())
            .child(
                div()
                    .h(px(36.))
                    .flex_shrink_0()
                    .h_flex()
                    .justify_between()
                    .px_3()
                    .border_b_1()
                    .border_color(theme::panel_border())
                    .text_xs()
                    .text_color(theme::foreground())
                    .child(navigation_label)
                    .child(
                        Button::new("close-document-navigation")
                            .ghost()
                            .xsmall()
                            .icon(IconName::Close)
                            .tooltip(tr!("viewer.hide_page_navigation"))
                            .accessibility_label(tr!("viewer.hide_page_navigation"))
                            .on_click(move |_, _, cx| {
                                let _ = toggle_workspace.update(cx, |this, cx| {
                                    this.toggle_document_navigation(tab_index, cx);
                                });
                            }),
                    ),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h(px(0.))
                    .w_full()
                    .child(navigation_list),
            )
            .into_any_element()
    }

    fn render_document_page_slot(
        &self,
        tab: &DocumentTab,
        slot: &DocumentPageSlot,
        highlight_query: Option<&CompiledQuery>,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let page_number = slot.page_number;
        let page = tab
            .document
            .pages
            .iter()
            .find(|page| page.page_number == page_number);
        let dark = theme::is_dark();
        let dpi = document_page_dpi(tab.paged().zoom);
        let current_rendered = tab
            .paged()
            .rendered_pages
            .get(&page_number)
            .filter(|rendered| rendered.dark == dark && rendered.dpi == dpi);
        let rendered_preview = current_rendered.or_else(|| {
            tab.paged()
                .rendered_pages
                .get(&page_number)
                .filter(|rendered| rendered.dark == dark)
        });
        let active = tab.active_page == page_number;
        let highlight_overlays = if active {
            highlight_query.map_or_else(Vec::new, |query| {
                render_page_highlight_overlays(tab, query, slot.width, slot.height)
            })
        } else {
            Vec::new()
        };
        let object_overlays = if active {
            render_page_selection_overlays(tab, slot.width, slot.height)
        } else {
            Vec::new()
        };
        let focus_workspace = cx.entity().downgrade();
        let paper_focus = self.viewer_focus.clone();
        let document_id = tab.document_id.clone();
        let page_object_layer = current_rendered
            .filter(|rendered| rendered.objects.is_some())
            .map(|_| {
                let pointer_bounds = Rc::new(Cell::new(Bounds::default()));
                let bounds_prepaint = pointer_bounds.clone();
                let pointer_down = pointer_bounds.clone();
                let pointer_move = pointer_bounds.clone();
                let pointer_up = pointer_bounds.clone();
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
                    .on_prepaint(move |bounds, _, _| {
                        bounds_prepaint.set(bounds);
                    })
                    .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                        window.focus(&focus_down, cx);
                        let Some((x, y)) = pointer_normalized_bounds(&pointer_down, event.position)
                        else {
                            return;
                        };
                        let additive = event.modifiers.shift
                            || event.modifiers.control
                            || event.modifiers.platform;
                        let follow_links = event.modifiers.control || event.modifiers.platform;
                        let _ = workspace_down.update(cx, |this, cx| {
                            this.page_pointer_down(
                                &document_id_down,
                                page_number,
                                (x, y),
                                additive,
                                follow_links,
                                cx,
                            );
                        });
                    })
                    .on_mouse_move(move |event, _, cx| {
                        if event.pressed_button != Some(MouseButton::Left) {
                            return;
                        }
                        let Some((x, y)) = pointer_normalized_bounds(&pointer_move, event.position)
                        else {
                            return;
                        };
                        let _ = workspace_move.update(cx, |this, cx| {
                            this.page_pointer_move(&document_id_move, page_number, x, y, cx);
                        });
                    })
                    .on_mouse_up(MouseButton::Left, move |event, _, cx| {
                        let Some((x, y)) = pointer_normalized_bounds(&pointer_up, event.position)
                        else {
                            return;
                        };
                        let follow_links = event.modifiers.control || event.modifiers.platform;
                        let _ = workspace_up.update(cx, |this, cx| {
                            this.page_pointer_up(
                                &document_id_up,
                                page_number,
                                x,
                                y,
                                follow_links,
                                cx,
                            );
                        });
                    })
                    .observe()
                    .into_any_element()
            });
        // Keep the previous DPI raster visible while the replacement renders so
        // every Ctrl+wheel notch does not swap the whole page for a spinner.
        let paper_content: gpui_kit::AnyElement = if let Some(rendered) = rendered_preview {
            div()
                .id(format!(
                    "rendered-page-image-{}-{page_number}",
                    tab.document_id
                ))
                .observe()
                .size_full()
                .child(
                    img(ImageSource::Render(rendered.image.clone()))
                        .object_fit(ObjectFit::Contain)
                        .size_full(),
                )
                .into_any_element()
        } else if let Some(error) = tab.paged().page_errors.get(&page_number) {
            let text = page.map(|page| page.text.clone()).unwrap_or_default();
            let lines = render_page_lines(&text, tab, page_number, highlight_query);
            div()
                .id(format!(
                    "page-render-fallback-{}-{page_number}",
                    tab.document_id
                ))
                .observe()
                .v_flex()
                .p_8()
                .child(
                    div()
                        .pb_3()
                        .text_xs()
                        .text_color(theme::warning())
                        .child(tr!("status.page_render_fallback", error = error.clone())),
                )
                .children(lines)
                .into_any_element()
        } else {
            div()
                .id(format!(
                    "page-render-placeholder-{}-{page_number}",
                    tab.document_id
                ))
                .observe()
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
        let paper_id = if page_number == 1 {
            format!("page-paper-{}", tab.document_id)
        } else {
            format!("page-paper-{}-{page_number}", tab.document_id)
        };

        div()
            .id(format!("page-slot-{}-{page_number}", tab.document_id))
            .w(px(slot.width + DOCUMENT_PAGE_SIDE_PADDING * 2.0))
            .px(px(DOCUMENT_PAGE_SIDE_PADDING))
            .mx_auto()
            .pb(px(DOCUMENT_PAGE_GAP))
            .child(
                div()
                    .id(paper_id)
                    .observe()
                    .relative()
                    .w(px(slot.width))
                    .h(px(slot.height))
                    .overflow_hidden()
                    .bg(theme::paper())
                    .border_1()
                    .border_color(theme::panel_border())
                    .text_color(theme::paper_text())
                    .font_family(theme::UI_FONT_FAMILY)
                    .text_sm()
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        window.focus(&paper_focus, cx);
                        let document_id = document_id.clone();
                        let _ = focus_workspace.update(cx, |this, cx| {
                            this.activate_document_page(&document_id, page_number, cx);
                        });
                    })
                    .child(paper_content)
                    .children(highlight_overlays)
                    .children(object_overlays)
                    .when_some(page_object_layer, |this, layer| this.child(layer)),
            )
            .into_any_element()
    }

    fn render_media_viewer(
        &self,
        tab: &DocumentTab,
        media: &MediaSession,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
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
        let duration_ms = media.media_duration_ms;
        let progress = duration_ms
            .filter(|duration| *duration > 0)
            .map_or(0.0, |duration| {
                (media.media_position_ms as f32 / duration as f32).clamp(0.0, 1.0)
            });
        let is_video = tab.document.viewer == ViewerKind::Video;
        let toggle_document_id = tab.document_id.clone();
        let restart_document_id = tab.document_id.clone();
        let surface_document_id = tab.document_id.clone();
        let progress_document_id = tab.document_id.clone();
        let progress_state = media.media_seek.clone();
        let toggle_workspace = cx.entity().downgrade();
        let restart_workspace = cx.entity().downgrade();
        let surface_workspace = cx.entity().downgrade();
        let progress_workspace = cx.entity().downgrade();
        let segments = tab.document.media_segments.clone();
        let segment_document_id = tab.document_id.clone();
        let current_position = media.media_position_ms;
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
                            .on_click(move |_, _, cx| {
                                cx.open_with_system(&external_path);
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
                                media.video_frame.clone().map_or_else(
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
                                            .label(if media.media_playing {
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
                                                format_timecode(media.media_position_ms),
                                                duration_ms.map_or_else(
                                                    || "--:--".to_owned(),
                                                    format_timecode
                                                )
                                            ))
                                            .child(format!(
                                                "{} / {}",
                                                format_timecode(media.media_position_ms),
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
                            .when_some(media.media_error.clone(), |this, error| {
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
        let geometry = tab.table_geometry();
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
            .session
            .table()
            .and_then(TableSession::selection)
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
            .session
            .table()
            .and_then(TableSession::resize_origin)
            .filter(|origin| origin.page_number() == page_number);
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
                origin.axis() == TableResizeAxis::Column && origin.index() == column_index
            });
            let focus_up = self.viewer_focus.clone();
            let focus_up_out = self.viewer_focus.clone();
            let workspace_down = cx.entity().downgrade();
            let workspace_up = cx.entity().downgrade();
            let workspace_up_out = cx.entity().downgrade();
            let document_id_down = tab.document_id.clone();
            let document_id_up = tab.document_id.clone();
            let document_id_up_out = tab.document_id.clone();
            let drag = TableResizeDrag::new(
                tab.document_id.clone(),
                page_number,
                TableResizeAxis::Column,
                column_index,
            );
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
                        let origin = TableResizeOrigin::new(
                            page_number,
                            TableResizeAxis::Column,
                            column_index,
                            f32::from(event.position.x),
                            width,
                        );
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
                origin.axis() == TableResizeAxis::Row && origin.index() == row_index
            });
            let focus_up = self.viewer_focus.clone();
            let focus_up_out = self.viewer_focus.clone();
            let workspace_down = cx.entity().downgrade();
            let workspace_up = cx.entity().downgrade();
            let workspace_up_out = cx.entity().downgrade();
            let document_id_down = tab.document_id.clone();
            let document_id_up = tab.document_id.clone();
            let document_id_up_out = tab.document_id.clone();
            let drag = TableResizeDrag::new(
                tab.document_id.clone(),
                page_number,
                TableResizeAxis::Row,
                row_index,
            );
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
                        let origin = TableResizeOrigin::new(
                            page_number,
                            TableResizeAxis::Row,
                            row_index,
                            f32::from(event.position.y),
                            height,
                        );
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
        let Some(tab) = self.tabs.get(tab_index) else {
            return;
        };
        if !matches!(tab.document.viewer, ViewerKind::Pdf | ViewerKind::Office) {
            return;
        }
        let dark = theme::is_dark();
        let dpi = document_page_dpi(tab.paged().zoom);
        let generation = tab.paged().page_render_generation;
        let mut pages = vec![tab.active_page.max(1)];
        if document_uses_continuous_pages(tab) {
            let visible = document_visible_page_range(tab);
            pages.extend(visible);
        }
        let valid_pages = tab
            .document
            .pages
            .iter()
            .map(|page| page.page_number)
            .collect::<BTreeSet<_>>();
        let wanted_pages = pages.iter().copied().collect::<BTreeSet<_>>();
        self.page_render_queue
            .retain(|(queued_document, page_number, queued_generation)| {
                queued_document != &tab.document_id
                    || (*queued_generation == generation && wanted_pages.contains(page_number))
            });
        let mut queued = BTreeSet::new();
        for page_number in pages {
            if !valid_pages.contains(&page_number)
                || tab.paged().page_errors.contains_key(&page_number)
                || self.page_render_queue.contains(&(
                    tab.document_id.clone(),
                    page_number,
                    generation,
                ))
                || self.page_render_receiver.as_ref().is_some_and(|request| {
                    request.document_id == tab.document_id
                        && request.page_number == page_number
                        && request.generation == generation
                        && request.dark == dark
                        && request.dpi == dpi
                })
                || !queued.insert(page_number)
            {
                continue;
            }
            let rendered = tab
                .paged()
                .rendered_pages
                .get(&page_number)
                .is_some_and(|rendered| rendered.dark == dark && rendered.dpi == dpi);
            if rendered {
                continue;
            }
            self.page_render_queue
                .push_back((tab.document_id.clone(), page_number, generation));
        }
        self.spawn_next_page_render(cx);
    }

    fn sync_document_scroll(&mut self, document_id: &DocumentId, cx: &mut Context<Self>) {
        self.document_page_scroll_sequence = self.document_page_scroll_sequence.wrapping_add(1);
        let Some(tab_index) = self
            .tabs
            .iter()
            .position(|tab| &tab.document_id == document_id)
        else {
            return;
        };
        let dark = theme::is_dark();
        let mut changed = false;
        let continuous = document_uses_continuous_pages(&self.tabs[tab_index]);
        if !continuous {
            return;
        }
        let (visible, active) = {
            let tab = &self.tabs[tab_index];
            (
                document_visible_page_range(tab),
                document_active_page_at_viewport(tab),
            )
        };
        if let Some(tab) = self.tabs.get_mut(tab_index) {
            let paged = tab.paged_mut();
            if paged.visible_pages != visible {
                paged.visible_pages = visible;
                changed = true;
            }
            if tab.active_page != active {
                set_active_document_page(tab, active, dark);
                changed = true;
            }
        }
        let queued_before = self.page_render_queue.len();
        self.start_page_render(Some(tab_index), cx);
        if self.page_render_queue.len() != queued_before {
            changed = true;
        }
        if changed {
            cx.notify();
        }
    }

    fn spawn_next_page_render(&mut self, cx: &mut Context<Self>) {
        if self.page_render_receiver.is_some() {
            return;
        }
        let cache_dir = app_data_dir().join("cache").join("pages");
        while let Some((document_id, page_number, generation)) = self.page_render_queue.pop_front()
        {
            let Some(tab_index) = self
                .tabs
                .iter()
                .position(|tab| tab.document_id == document_id)
            else {
                continue;
            };
            let dark = theme::is_dark();
            let dpi = document_page_dpi(self.tabs[tab_index].paged().zoom);
            let Some((pdf_path, viewer, page_source)) = ({
                let tab = &self.tabs[tab_index];
                let rendered = tab
                    .paged()
                    .rendered_pages
                    .get(&page_number)
                    .is_some_and(|page| page.dark == dark && page.dpi == dpi);
                if tab.loading
                    || tab.paged().page_render_generation != generation
                    || rendered
                    || tab.paged().page_errors.contains_key(&page_number)
                    || !matches!(tab.document.viewer, ViewerKind::Pdf | ViewerKind::Office)
                    || !tab
                        .document
                        .pages
                        .iter()
                        .any(|page| page.page_number == page_number)
                {
                    None
                } else {
                    Some((
                        tab.path.clone(),
                        tab.document.viewer,
                        tab.document
                            .pages
                            .iter()
                            .find(|page| page.page_number == page_number)
                            .or_else(|| tab.document.pages.first())
                            .map(|page| page.source),
                    ))
                }
            }) else {
                continue;
            };
            let adapt_to_theme = self.config.follow_document_theme
                && matches!(
                    page_source,
                    Some(PageSource::TextLayer | PageSource::Converted)
                );
            let paper: gpui_kit::Rgba = theme::paper().into();
            let paper_text: gpui_kit::Rgba = theme::paper_text().into();
            let (sender, receiver) = std::sync::mpsc::channel();
            let render_cache_dir = cache_dir.clone();
            let spawn_result = std::thread::Builder::new()
                .name("find-plus-document-page".to_owned())
                .spawn(move || {
                    let render_path = match viewer {
                        ViewerKind::Pdf => {
                            render_pdf_page(&pdf_path, page_number, dpi, &render_cache_dir)
                        }
                        ViewerKind::Office => {
                            render_office_page(&pdf_path, page_number, dpi, &render_cache_dir)
                        }
                        _ => unreachable!("page rendering is limited to PDF and Office"),
                    };
                    let path = match render_path {
                        Ok(path) => path,
                        Err(error) => {
                            let _ = sender.send(PageRenderMessage::Failed {
                                page_number,
                                dark,
                                dpi,
                                error: error.to_string(),
                            });
                            return;
                        }
                    };
                    let (image, clipboard_image) =
                        match decode_render_page(&path, adapt_to_theme, paper, paper_text) {
                            Ok(rendered) => rendered,
                            Err(error) => {
                                let _ = sender.send(PageRenderMessage::Failed {
                                    page_number,
                                    dark,
                                    dpi,
                                    error: error.to_string(),
                                });
                                return;
                            }
                        };
                    if sender
                        .send(PageRenderMessage::Image(PageRenderOutcome {
                            page_number,
                            dark,
                            dpi,
                            image,
                            clipboard_image,
                        }))
                        .is_err()
                    {
                        return;
                    }
                    let objects = match viewer {
                        ViewerKind::Pdf => extract_pdf_page_objects(&pdf_path, page_number).ok(),
                        ViewerKind::Office => {
                            extract_office_page_objects(&pdf_path, page_number, &render_cache_dir)
                                .ok()
                        }
                        _ => None,
                    };
                    let _ = sender.send(PageRenderMessage::Objects {
                        page_number,
                        dark,
                        dpi,
                        objects,
                    });
                });
            match spawn_result {
                Ok(_) => {
                    self.page_render_receiver = Some(PageRenderRequest {
                        document_id,
                        page_number,
                        dark,
                        dpi,
                        generation,
                        receiver,
                    });
                    self.spawn_index_poll(cx);
                    return;
                }
                Err(error) => {
                    if let Some(tab) = self.tabs.get_mut(tab_index) {
                        tab.paged_mut()
                            .page_errors
                            .insert(page_number, error.to_string());
                    }
                }
            }
        }
    }

    fn change_page(&mut self, tab_index: Option<usize>, forward: bool, cx: &mut Context<Self>) {
        let Some(tab_index) = tab_index else {
            return;
        };
        let Some(tab) = self.tabs.get(tab_index) else {
            return;
        };
        let max = tab.document.pages.len().max(1) as u32;
        let target = if forward {
            (tab.active_page + 1).min(max)
        } else {
            tab.active_page.saturating_sub(1).max(1)
        };
        if document_uses_continuous_pages(tab) {
            self.go_to_document_page(tab_index, target, cx);
            return;
        }
        let Some(tab) = self.tabs.get_mut(tab_index) else {
            return;
        };
        tab.active_page = target;
        let should_render = matches!(tab.document.viewer, ViewerKind::Pdf | ViewerKind::Office);
        if should_render {
            let active_page = tab.active_page;
            let paged = tab.paged_mut();
            clear_document_page_selection(paged);
            paged.page_errors.remove(&active_page);
            sync_document_page_fields(tab);
            tab.reveal_page_match = false;
            tab.viewer_scroll.set_offset(point(px(0.), px(0.)));
        }
        if tab.document.viewer == ViewerKind::Table {
            if let Some(table) = tab.session.table_mut() {
                table.clear_interaction();
            }
            tab.reveal_page_match = false;
            tab.viewer_scroll.set_offset(point(px(0.), px(0.)));
        }
        if should_render {
            self.start_page_render(Some(tab_index), cx);
        }
        cx.notify();
    }

    fn go_to_document_page(&mut self, tab_index: usize, page_number: u32, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get_mut(tab_index) else {
            return;
        };
        if !matches!(tab.document.viewer, ViewerKind::Pdf | ViewerKind::Office) {
            return;
        }
        let max = tab.document.pages.len().max(1) as u32;
        let page_number = page_number.clamp(1, max);
        set_active_document_page(tab, page_number, theme::is_dark());
        tab.paged_mut().visible_pages = page_number..=page_number;
        tab.reveal_page_match = false;
        if !document_uses_continuous_pages(tab) {
            tab.viewer_scroll.set_offset(point(px(0.), px(0.)));
        }
        self.schedule_document_page_scroll(tab_index, page_number, cx);
        self.start_page_render(Some(tab_index), cx);
        cx.notify();
    }

    fn toggle_document_navigation(&mut self, tab_index: Option<usize>, cx: &mut Context<Self>) {
        let Some(tab) = tab_index.and_then(|index| self.tabs.get_mut(index)) else {
            return;
        };
        if !document_uses_continuous_pages(tab) {
            return;
        }
        let paged = tab.paged_mut();
        paged.document_navigation_visible = !paged.document_navigation_visible;
        cx.notify();
    }

    fn change_zoom(&mut self, tab_index: Option<usize>, delta: f32, cx: &mut Context<Self>) {
        let Some(tab_index) = tab_index else {
            return;
        };
        let Some(tab) = self.tabs.get_mut(tab_index) else {
            return;
        };
        let next_zoom = (tab.paged().zoom + delta).clamp(0.5, 3.0);
        if (next_zoom - tab.paged().zoom).abs() < f32::EPSILON {
            return;
        }
        tab.paged_mut().zoom = next_zoom;
        if matches!(tab.document.viewer, ViewerKind::Pdf | ViewerKind::Office) {
            let document_id = tab.document_id.clone();
            let active_page = tab.active_page;
            let continuous = document_uses_continuous_pages(tab);
            {
                let paged = tab.paged_mut();
                paged.page_render_generation = paged.page_render_generation.wrapping_add(1);
                // Retain rendered_pages as the preview until the new DPI arrives.
                paged.page_errors.clear();
                paged.page_clipboard_image = None;
                paged.page_objects = None;
            }
            clear_document_page_selection(tab.paged_mut());
            self.page_render_queue
                .retain(|(queued_document, _, _)| queued_document != &document_id);
            if !continuous {
                tab.viewer_scroll.set_offset(point(px(0.), px(0.)));
            }
            self.start_page_render(Some(tab_index), cx);
            if continuous {
                self.schedule_document_page_scroll(tab_index, active_page, cx);
            }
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
        let root_label = self
            .root
            .as_ref()
            .map(|root| root.display().to_string())
            .unwrap_or_else(|| tr!("empty.no_workspace"));
        let has_entries = self
            .explorer_directories
            .get("")
            .is_some_and(|entries| !entries.is_empty());
        let file_index = Arc::clone(&self.explorer_file_index);
        let explorer_tree = self.explorer_tree.clone();
        let workspace = cx.entity().downgrade();
        let root_path = self.root.clone();
        let context_menu_root = root_path.clone();
        let root_tooltip = root_path.as_ref().map(|root| root.display().to_string());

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
                    .id("explorer-root-path")
                    .px_3()
                    .pb_2()
                    .truncate()
                    .text_xs()
                    .text_color(theme::muted_foreground())
                    .when_some(root_tooltip, |this, root_tooltip| {
                        this.tooltip(move |_, cx| {
                            cx.new(|_| Tooltip::new(root_tooltip.clone()).max_w(px(520.)))
                                .into()
                        })
                    })
                    .child(root_label),
            )
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .when(!has_entries, |this| {
                        this.child(
                            div()
                                .p_3()
                                .text_sm()
                                .text_color(theme::muted_foreground())
                                .child(tr!("empty.no_workspace")),
                        )
                    })
                    .when(has_entries, |this| {
                        this.child(
                            Tree::new(&self.explorer_tree, move |_, entry, _, _, _| {
                                let item_id = entry.item().id.clone();
                                let is_folder = explorer_is_folder_id(item_id.as_str());
                                let can_expand = entry.is_folder();
                                let expanded = entry.is_expanded();
                                let depth = entry.depth().min(12);
                                let indent = rems(0.75 + depth as f32);
                                let label = entry.item().label.clone();
                                let detail = if is_folder {
                                    None
                                } else {
                                    file_index
                                        .get(item_id.as_str())
                                        .map(|file| viewer_label(file.viewer))
                                };
                                let disclosure = if can_expand {
                                    div()
                                        .size(rems(1.))
                                        .flex_shrink_0()
                                        .h_flex()
                                        .items_center()
                                        .justify_center()
                                        .child(
                                            Icon::new(if expanded {
                                                IconName::ChevronDown
                                            } else {
                                                IconName::ChevronRight
                                            })
                                            .xsmall()
                                            .text_color(theme::muted_foreground()),
                                        )
                                } else {
                                    div().size(rems(1.)).flex_shrink_0()
                                };
                                let icon = if is_folder {
                                    if expanded {
                                        IconName::FolderOpen
                                    } else {
                                        IconName::Folder
                                    }
                                } else {
                                    IconName::File
                                };
                                let row = ListItem::new(item_id.clone())
                                    .h(rems(1.75))
                                    .py_0()
                                    .pl(indent)
                                    .pr(rems(0.75))
                                    .tooltip({
                                        let tooltip_label = explorer_item_tooltip(
                                            root_path.as_deref(),
                                            &item_id,
                                            &label,
                                        );
                                        move |_, cx| {
                                            cx.new(|_| {
                                                Tooltip::new(tooltip_label.clone()).max_w(px(520.))
                                            })
                                            .into()
                                        }
                                    })
                                    .child(
                                        div()
                                            .h_flex()
                                            .w_full()
                                            .min_w_0()
                                            .items_center()
                                            .gap_2()
                                            .child(disclosure)
                                            .child(
                                                div()
                                                    .size(rems(1.))
                                                    .flex_shrink_0()
                                                    .h_flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .child(
                                                        Icon::new(icon)
                                                            .xsmall()
                                                            .text_color(theme::muted_foreground()),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .truncate()
                                                    .text_xs()
                                                    .text_color(theme::foreground())
                                                    .child(label),
                                            )
                                            .when_some(detail, |row, detail| {
                                                row.child(
                                                    div()
                                                        .flex_shrink_0()
                                                        .text_xs()
                                                        .text_color(theme::muted_foreground())
                                                        .child(detail),
                                                )
                                            }),
                                    );

                                let focus_tree = explorer_tree.clone();
                                let clickable_index = Arc::clone(&file_index);
                                let workspace = workspace.clone();
                                let click_id = item_id;
                                row.on_click(move |_, window, cx| {
                                    focus_tree.update(cx, |tree, cx| tree.focus(window, cx));
                                    if is_folder {
                                        return;
                                    }
                                    let Some(file) =
                                        clickable_index.get(click_id.as_str()).cloned()
                                    else {
                                        return;
                                    };
                                    let _ = workspace.update(cx, |this, cx| {
                                        this.open_explorer_file(&file, cx);
                                    });
                                })
                            })
                            .context_menu(
                                move |_, entry, menu, _, _| {
                                    let Some(root) = context_menu_root.as_deref() else {
                                        return menu;
                                    };
                                    let Some(path) =
                                        explorer_item_path(root, entry.item().id.as_str())
                                    else {
                                        return menu;
                                    };
                                    file_context_menu(menu, path)
                                },
                            ),
                        )
                    }),
            )
    }

    fn render_settings_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let sections = [
            (SettingsSection::Appearance, tr!("settings.appearance")),
            (SettingsSection::FileBrowser, tr!("settings.file_browser")),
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
        let active_operation = self.model_download_receiver.is_some();
        let rows = self
            .model_downloads
            .iter()
            .map(|(category, state)| {
                let download_workspace = cx.entity().downgrade();
                let uninstall_workspace = cx.entity().downgrade();
                let progress = state.progress();
                let status = match state {
                    ModelDownloadState::Checking => tr!("model.checking_status"),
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
                    ModelDownloadState::Uninstalling => tr!("model.uninstalling_status"),
                    ModelDownloadState::Failed(error) => {
                        tr!("model.download_failed", error = error)
                    }
                    ModelDownloadState::UninstallFailed(error) => {
                        tr!("model.uninstall_failed", error = error)
                    }
                };
                let category = *category;
                let user_installed = self.model_user_files_installed(category);
                let failed = matches!(
                    state,
                    ModelDownloadState::Failed(_) | ModelDownloadState::UninstallFailed(_)
                );
                let action = match state {
                    ModelDownloadState::Installed if user_installed => {
                        Button::new(format!("model-uninstall-{}", category.id()))
                            .xsmall()
                            .label(tr!("common.uninstall"))
                            .disabled(active_operation)
                            .on_click(move |_, _, cx| {
                                let _ = uninstall_workspace.update(cx, |this, cx| {
                                    this.start_model_uninstall(category, cx);
                                });
                            })
                            .into_any_element()
                    }
                    ModelDownloadState::Installed => {
                        Button::new(format!("model-download-{}", category.id()))
                            .xsmall()
                            .label(tr!("common.installed"))
                            .disabled(true)
                            .into_any_element()
                    }
                    ModelDownloadState::Checking => {
                        Button::new(format!("model-download-{}", category.id()))
                            .xsmall()
                            .label(tr!("model.checking_status"))
                            .disabled(true)
                            .into_any_element()
                    }
                    ModelDownloadState::Downloading { .. } => {
                        Button::new(format!("model-download-{}", category.id()))
                            .xsmall()
                            .label(tr!("common.downloading"))
                            .disabled(true)
                            .into_any_element()
                    }
                    ModelDownloadState::Uninstalling => {
                        Button::new(format!("model-uninstall-{}", category.id()))
                            .xsmall()
                            .label(tr!("common.uninstalling"))
                            .disabled(true)
                            .into_any_element()
                    }
                    ModelDownloadState::NotInstalled
                    | ModelDownloadState::Failed(_)
                    | ModelDownloadState::UninstallFailed(_) => {
                        let label = match state {
                            ModelDownloadState::NotInstalled => tr!("common.download"),
                            _ => tr!("common.retry"),
                        };
                        Button::new(format!("model-download-{}", category.id()))
                            .xsmall()
                            .label(label)
                            .disabled(active_operation)
                            .on_click(move |_, _, cx| {
                                let _ = download_workspace.update(cx, |this, cx| {
                                    this.start_model_download(category, cx);
                                });
                            })
                            .into_any_element()
                    }
                };
                div()
                    .w_full()
                    .min_w(px(0.))
                    .v_flex()
                    .gap_2()
                    .rounded_md()
                    .border_1()
                    .border_color(theme::panel_border())
                    .p_3()
                    .child(
                        div()
                            .id(format!("model-status-{}", category.id()))
                            .observe()
                            .w_full()
                            .min_w(px(0.))
                            .h_flex()
                            .gap_3()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .v_flex()
                                    .gap_1()
                                    .child(
                                        div()
                                            .min_w(px(0.))
                                            .truncate()
                                            .text_sm()
                                            .text_color(theme::foreground())
                                            .child(category.label()),
                                    )
                                    .child(
                                        div()
                                            .min_w(px(0.))
                                            .whitespace_normal()
                                            .text_xs()
                                            .text_color(theme::muted_foreground())
                                            .child(category.description()),
                                    ),
                            )
                            .child(div().flex_shrink_0().child(action)),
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
                            .child(div().h_full().w(relative(progress)).bg(if failed {
                                theme::danger()
                            } else {
                                theme::accent()
                            })),
                    )
                    .child(
                        div()
                            .id(format!("model-status-text-{}", category.id()))
                            .aria_label(status.clone())
                            .w_full()
                            .min_w(px(0.))
                            .overflow_hidden()
                            .truncate()
                            .text_xs()
                            .text_color(if failed {
                                theme::danger()
                            } else {
                                theme::muted_foreground()
                            })
                            .tooltip({
                                let status = status.clone();
                                move |_, cx| {
                                    cx.new(|_| Tooltip::new(status.clone()).max_w(px(520.)))
                                        .into()
                                }
                            })
                            .child(status)
                            .observe(),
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
            SettingsSection::FileBrowser => (
                tr!("settings.file_browser"),
                tr!("settings.file_browser_description"),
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
            SettingsSection::FileBrowser => {
                let folder_context_menu_workspace = cx.entity().downgrade();
                let control = div()
                    .v_flex()
                    .gap_2()
                    .child(setting_row(
                        tr!("settings.folder_context_menu_toggle"),
                        tr!("settings.folder_context_menu_toggle_description"),
                        Switch::new("folder-context-menu-toggle")
                            .checked(self.config.folder_context_menu)
                            .on_change(move |value, _, cx| {
                                let _ = folder_context_menu_workspace.update(cx, |this, cx| {
                                    this.set_folder_context_menu(*value, cx);
                                });
                            }),
                    ))
                    .when_some(self.shell_integration_error.clone(), |this, error| {
                        this.child(
                            div()
                                .whitespace_normal()
                                .text_xs()
                                .text_color(theme::danger())
                                .child(tr!("settings.folder_context_menu_error", error = error)),
                        )
                    });
                div()
                    .v_flex()
                    .gap_4()
                    .child(settings_card(
                        tr!("settings.folder_context_menu"),
                        tr!("settings.folder_context_menu_description"),
                        control,
                    ))
                    .into_any_element()
            }
            SettingsSection::Search => {
                let case_workspace = cx.entity().downgrade();
                let word_workspace = cx.entity().downgrade();
                let tokenized_workspace = cx.entity().downgrade();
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
                                            this.save_config(cx);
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
                                            this.save_config(cx);
                                            cx.notify();
                                        });
                                    }),
                            ))
                            .child(setting_row(
                                tr!("search.tokenized"),
                                tr!("search.tokenized_description"),
                                Switch::new("default-tokenized")
                                    .checked(self.match_mode == MatchMode::Tokenized)
                                    .on_change(move |value, _, cx| {
                                        let _ = tokenized_workspace.update(cx, |this, cx| {
                                            this.config.search.tokenized = *value;
                                            if *value {
                                                this.config.search.regex = false;
                                                this.match_mode = MatchMode::Tokenized;
                                            } else if this.match_mode == MatchMode::Tokenized {
                                                this.match_mode = if this.config.search.regex {
                                                    MatchMode::Regex
                                                } else {
                                                    MatchMode::Literal
                                                };
                                            }
                                            this.save_config(cx);
                                            cx.notify();
                                        });
                                    }),
                            ))
                            .child(setting_row(
                                tr!("search.regex"),
                                tr!("search.regex_description"),
                                Switch::new("default-regex")
                                    .checked(self.match_mode == MatchMode::Regex)
                                    .on_change(move |value, _, cx| {
                                        let _ = regex_workspace.update(cx, |this, cx| {
                                            this.config.search.regex = *value;
                                            if *value {
                                                this.config.search.tokenized = false;
                                                this.match_mode = MatchMode::Regex;
                                            } else if this.match_mode == MatchMode::Regex {
                                                this.match_mode = if this.config.search.tokenized {
                                                    MatchMode::Tokenized
                                                } else {
                                                    MatchMode::Literal
                                                };
                                            }
                                            this.save_config(cx);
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
                                            this.save_config(cx);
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
                                    .id(format!("engine-row-{}", engine.name))
                                    .observe()
                                    .w_full()
                                    .min_w(px(0.))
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
                                            .min_w(px(0.))
                                            .v_flex()
                                            .gap_1()
                                            .child(
                                                div()
                                                    .min_w(px(0.))
                                                    .truncate()
                                                    .text_sm()
                                                    .text_color(theme::foreground())
                                                    .child(engine.name),
                                            )
                                            .child(
                                                div()
                                                    .id(format!("engine-detail-{}", engine.name))
                                                    .aria_label(engine.detail.clone())
                                                    .w_full()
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
                                                    .child(engine.detail.clone())
                                                    .observe(),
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
                                            this.save_config(cx);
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
            SearchPhase::WaitingForModel(category) => self.waiting_for_model_message(*category),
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
            .on_action(cx.listener(Self::activate_explorer_item))
            .when(cfg!(not(target_os = "macos")), |this| {
                this.child(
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
                                                    this.on_click(|_, window, _| {
                                                        window.zoom_window()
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
                                            this.window_control_area(WindowControlArea::Close)
                                        })
                                        .child(
                                            Button::new("window-close")
                                                .ghost()
                                                .xsmall()
                                                .icon(IconName::WindowClose)
                                                .tooltip(tr!("window.close"))
                                                .when(cfg!(not(target_os = "windows")), |this| {
                                                    this.on_click(|_, window, _| {
                                                        window.remove_window()
                                                    })
                                                }),
                                        ),
                                ),
                        ),
                )
            })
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
                let workspace_body = div()
                    .flex_1()
                    .min_w(px(0.))
                    .min_h(px(0.))
                    .h_flex()
                    .items_stretch()
                    .child(self.render_activity_bar(cx));
                if self.sidebar_visible {
                    let sidebar_workspace = cx.entity().downgrade();
                    let sidebar_width = self
                        .sidebar_width
                        .clamp(WORKSPACE_SIDEBAR_MIN_WIDTH, WORKSPACE_SIDEBAR_MAX_WIDTH);
                    workspace_body.child(
                        div().flex_1().min_w(px(0.)).min_h(px(0.)).child(
                            h_resizable("workspace-sidebar-resize")
                                .on_resize(move |state, _, cx| {
                                    let Some(width) = state.read(cx).sizes().first().copied()
                                    else {
                                        return;
                                    };
                                    let width = f32::from(width).clamp(
                                        WORKSPACE_SIDEBAR_MIN_WIDTH,
                                        WORKSPACE_SIDEBAR_MAX_WIDTH,
                                    );
                                    let _ = sidebar_workspace.update(cx, |this, cx| {
                                        if (this.sidebar_width - width).abs() > 0.5 {
                                            this.sidebar_width = width;
                                            cx.notify();
                                        }
                                    });
                                })
                                .child(
                                    resizable_panel()
                                        .size(px(sidebar_width))
                                        .size_range(
                                            px(WORKSPACE_SIDEBAR_MIN_WIDTH)
                                                ..px(WORKSPACE_SIDEBAR_MAX_WIDTH),
                                        )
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
                                            .flex_1()
                                            .size_full()
                                            .min_w(px(0.))
                                            .min_h(px(0.))
                                            .observe()
                                            .child(content),
                                    ),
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

fn document_text_body(
    text: &str,
    font_family: &str,
    syntax_spans: &[Vec<SyntaxSpan>],
    search_spans: &[Vec<HighlightSpan>],
    selected_line: Option<usize>,
) -> ClipboardTextBody {
    if text.is_empty() {
        return ClipboardTextBody::default();
    }
    if text.lines().count() > 5000 {
        return ClipboardTextBody::styled(text, font_family, 11.0);
    }
    let paragraphs = text
        .lines()
        .enumerate()
        .map(|(line_index, line)| {
            let syntax_spans = syntax_spans
                .get(line_index)
                .map(Vec::as_slice)
                .unwrap_or_default();
            let search_spans = search_spans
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

fn selected_table_match_cell(
    tab: &DocumentTab,
    page: Option<&DocumentPage>,
    geometry: &TableHitGrid,
    query: Option<&CompiledQuery>,
) -> Option<(f32, f32)> {
    let page = page?;
    let row_count = geometry.row_indices.len();
    if row_count == 0 {
        return None;
    }
    let selected = tab
        .selected
        .as_ref()
        .filter(|selected| match_file_page(selected.location) == tab.active_page);
    let row_hint = selected
        .map(|selected| selected.line_number.saturating_sub(1) as usize)
        .unwrap_or(0)
        .min(row_count.saturating_sub(1));
    let mut target_row = row_hint;
    let mut target_column = None;

    if let Some(table) = page.table.as_ref() {
        if let Some(selected) = selected
            && let Some((row, column)) =
                structured_table_match_cell(table, geometry, selected.byte_start, selected.byte_end)
        {
            target_row = row;
            target_column = Some(column);
        }
        if target_column.is_none() {
            let row_index = geometry.row_indices[target_row];
            let mut row_cells = table
                .cells()
                .iter()
                .filter(|cell| cell.row() == row_index)
                .collect::<Vec<_>>();
            row_cells.sort_by_key(|cell| cell.column());
            if let Some(query) = query {
                target_column = row_cells.iter().find_map(|cell| {
                    (!query.highlight_spans(cell.text()).is_empty())
                        .then(|| geometry.column_position(cell.column()))
                        .flatten()
                });
                if target_column.is_none()
                    && let Some(cell) = table
                        .cells()
                        .iter()
                        .find(|cell| !query.highlight_spans(cell.text()).is_empty())
                {
                    target_row = geometry.row_position(cell.row()).unwrap_or(target_row);
                    target_column = geometry.column_position(cell.column());
                }
            }
            if target_column.is_none() {
                target_column = row_cells
                    .first()
                    .and_then(|cell| geometry.column_position(cell.column()));
            }
        }
    } else {
        let line = page.text.lines().nth(row_hint).unwrap_or_default();
        let fields = line.split('\t').collect::<Vec<_>>();
        if let Some(query) = query {
            target_column = fields
                .iter()
                .position(|field| !query.highlight_spans(field).is_empty());
        }
        if target_column.is_none()
            && let Some(selected) = selected
        {
            let target = selected.column_start.saturating_sub(1) as usize;
            let mut offset = 0_usize;
            for (position, field) in fields.iter().enumerate() {
                let end = offset.saturating_add(field.len());
                if target <= end {
                    target_column = Some(position);
                    break;
                }
                offset = end.saturating_add(1);
            }
        }
        target_column = target_column.or((!fields.is_empty()).then_some(0));
        target_column = target_column
            .and_then(|position| (position < geometry.column_indices.len()).then_some(position));
    }

    let target_column = target_column.unwrap_or(0);
    let x = geometry
        .column_edges
        .get(target_column)
        .copied()
        .unwrap_or(0.0);
    let y = geometry.row_edges.get(target_row).copied().unwrap_or(0.0);
    Some((x, y))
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

enum ClipboardSource {
    Text {
        text: String,
        monospace: bool,
    },
    DocumentText {
        text: String,
        font_family: &'static str,
        syntax_spans: Arc<Vec<Vec<SyntaxSpan>>>,
        search_spans: Arc<Vec<Vec<HighlightSpan>>>,
        selected_line: Option<usize>,
    },
    Table {
        page: DocumentPage,
        geometry: Option<TableHitGrid>,
        selection: Option<TableSelection>,
    },
    ImageFile(PathBuf),
    PageObjects {
        page: PageObjectPage,
        selected: Vec<usize>,
        image: Option<ClipboardImage>,
    },
    Image(ClipboardImage),
}

impl ClipboardSource {
    fn into_bundle(self) -> Result<ClipboardBundle, ClipboardError> {
        match self {
            Self::Text { text, monospace } => Ok(ClipboardBundle::text(&text, monospace)),
            Self::DocumentText {
                text,
                font_family,
                syntax_spans,
                search_spans,
                selected_line,
            } => {
                let body = document_text_body(
                    &text,
                    font_family,
                    &syntax_spans,
                    &search_spans,
                    selected_line,
                );
                if body.is_empty() {
                    Err(ClipboardError::EmptySelection)
                } else {
                    Ok(ClipboardBundle::from_text_body(body))
                }
            }
            Self::Table {
                page,
                geometry,
                selection,
            } => {
                let table = if let Some(table) = page.table.as_ref() {
                    let effective = geometry
                        .as_ref()
                        .map(|geometry| table_page_with_geometry(table, geometry));
                    let source = effective.as_ref().unwrap_or(table);
                    let selection = selection.unwrap_or_else(|| TableSelection::all(source));
                    ClipboardTable::from_table_page(source, selection)
                } else {
                    plain_table_clipboard(&page, selection)?
                };
                ClipboardBundle::from_table(&table)
            }
            Self::ImageFile(path) => image_clipboard_bundle(&path),
            Self::PageObjects {
                page,
                selected,
                image,
            } => page.clipboard_bundle(&selected, image.as_ref()),
            Self::Image(image) => Ok(ClipboardBundle::from_image(image)),
        }
    }
}

fn clipboard_source_for_tab(
    tab: &DocumentTab,
    window: &mut Window,
    app: &mut gpui_kit::App,
) -> Result<ClipboardSource, ClipboardError> {
    match tab.document.viewer {
        ViewerKind::Text => {
            let selected = tab
                .text()
                .text_view
                .as_ref()
                .map(|view| view.read(app).selected_text())
                .filter(|text| !text.is_empty())
                .or_else(|| {
                    let text = gpui_kit::base::TextSelection::selected_text(window, app);
                    (!text.is_empty()).then_some(text)
                });
            if let Some(selected) = selected {
                let selected = if selected.trim_end_matches('\n')
                    == tab.text().text_display.trim_end_matches('\n')
                {
                    tab.text().text_display.clone()
                } else {
                    selected
                };
                return Ok(ClipboardSource::Text {
                    text: selected,
                    monospace: tab.text().syntax_mode.uses_monospace(),
                });
            }
            let text = tab
                .document
                .pages
                .first()
                .map(|page| page.text.clone())
                .unwrap_or_default();
            if text.is_empty() {
                Err(ClipboardError::EmptySelection)
            } else {
                let session = tab.text();
                let font_family = if session.syntax_mode.uses_monospace() {
                    theme::MONO_FONT_FAMILY
                } else {
                    theme::UI_FONT_FAMILY
                };
                let selected_line = match tab.selected.as_ref().map(|matched| matched.location) {
                    Some(MatchLocation::TextLine { line, .. }) => Some(line as usize),
                    _ => None,
                };
                Ok(ClipboardSource::DocumentText {
                    text,
                    font_family,
                    syntax_spans: session.syntax_spans.clone(),
                    search_spans: session.text_search_spans.clone(),
                    selected_line,
                })
            }
        }
        ViewerKind::Table => {
            let page = tab
                .document
                .pages
                .iter()
                .find(|page| page.page_number == tab.active_page)
                .or_else(|| tab.document.pages.first())
                .cloned()
                .ok_or(ClipboardError::EmptySelection)?;
            Ok(ClipboardSource::Table {
                page,
                geometry: tab.table_geometry(),
                selection: tab.session.table().and_then(TableSession::selection),
            })
        }
        ViewerKind::Image => Ok(ClipboardSource::ImageFile(tab.path.clone())),
        ViewerKind::Pdf | ViewerKind::Office => {
            if let Some(page) = tab.paged().page_objects.as_ref() {
                if let Some(selection) = tab.paged().page_text_selection.clone() {
                    let text = page.selected_text(selection);
                    if !text.is_empty() {
                        return Ok(ClipboardSource::Text {
                            text,
                            monospace: false,
                        });
                    }
                }
                let selected = tab
                    .paged()
                    .selected_page_objects
                    .iter()
                    .copied()
                    .collect::<Vec<_>>();
                Ok(ClipboardSource::PageObjects {
                    page: page.clone(),
                    selected,
                    image: tab.paged().page_clipboard_image.clone(),
                })
            } else if let Some(image) = tab.paged().page_clipboard_image.as_ref() {
                Ok(ClipboardSource::Image(image.clone()))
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
                    .then_some(ClipboardSource::Text {
                        text,
                        monospace: false,
                    })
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
            Ok(ClipboardSource::Text {
                text,
                monospace: false,
            })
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
    let selection = tab.session.table()?.selection()?;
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
    let scrollbar_id = format!("table-scrollbar-{}-{page_number}", tab.document_id);
    div()
        .id(format!("table-viewer-{}", tab.document_id))
        .observe()
        .flex_1()
        .min_w(px(0.))
        .min_h(px(0.))
        .w_full()
        .v_flex()
        .child(
            div()
                .id(format!(
                    "table-scroll-area-{}-{page_number}",
                    tab.document_id
                ))
                .observe()
                .relative()
                .flex_1()
                .min_w(px(0.))
                .min_h(px(0.))
                .w_full()
                .v_flex()
                .child(
                    div()
                        .id(format!("table-scroll-{}-{page_number}", tab.document_id))
                        .relative()
                        .flex_1()
                        .min_w(px(0.))
                        .min_h(px(0.))
                        .w_full()
                        .flex()
                        .items_start()
                        .track_scroll(&tab.viewer_scroll)
                        .overflow_scroll()
                        .child(
                            div().p_4().flex_none().child(
                                div()
                                    .relative()
                                    .flex_none()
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
                )
                .child(
                    div().absolute().inset_0().child(
                        Scrollbar::new(&tab.viewer_scroll)
                            .id(scrollbar_id)
                            .axis(ScrollbarAxis::Both)
                            .mode(ScrollbarMode::Always)
                            .viewport_from_layout(),
                    ),
                ),
        )
        .into_any_element()
}

fn render_document_loading(tab: &DocumentTab, error: Option<&str>) -> gpui_kit::AnyElement {
    let external_path = tab.path.clone();
    let body = if let Some(error) = error {
        div()
            .v_flex()
            .items_center()
            .gap_3()
            .max_w(px(560.))
            .text_center()
            .child(
                div()
                    .text_sm()
                    .text_color(theme::danger())
                    .child(error.to_owned()),
            )
            .child(
                Button::new("open-failed-document-external")
                    .ghost()
                    .small()
                    .label(tr!("viewer.system_open"))
                    .on_click(move |_, _, cx| {
                        cx.open_with_system(&external_path);
                    }),
            )
            .into_any_element()
    } else {
        div()
            .h_flex()
            .gap_2()
            .text_color(theme::muted_foreground())
            .child(Spinner::new().small())
            .child(tr!("status.opening_document"))
            .into_any_element()
    };
    div()
        .id(format!("document-loading-{}", tab.document_id))
        .observe()
        .flex_1()
        .min_w(px(0.))
        .min_h(px(0.))
        .v_flex()
        .bg(theme::editor())
        .child(
            div()
                .h(px(36.))
                .px_3()
                .h_flex()
                .border_b_1()
                .border_color(theme::panel_border())
                .text_xs()
                .text_color(theme::muted_foreground())
                .child(tab.relative_path.clone()),
        )
        .child(
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .p_6()
                .child(body),
        )
        .into_any_element()
}

fn render_page_highlight_overlays(
    tab: &DocumentTab,
    query: &CompiledQuery,
    paper_width: f32,
    paper_height: f32,
) -> Vec<gpui_kit::AnyElement> {
    let Some(page) = tab.paged().page_objects.as_ref() else {
        return Vec::new();
    };
    let mut rects = Vec::new();
    if page.text_glyphs().is_empty() {
        for object in page.objects() {
            let Some(text) = page_object_plain_text(object) else {
                continue;
            };
            if !query.highlight_spans(&text).is_empty() {
                rects.push(object.bounds());
            }
        }
    } else {
        for line in page.text_lines() {
            for span in query.highlight_spans(line.text()) {
                let start = page_line_glyph_at_byte(page, line, span.start);
                let end = page_line_glyph_at_byte(page, line, span.end);
                rects.extend(page_glyph_range_rects(page, start..end));
            }
        }
    }
    rects.sort_by(|left, right| {
        left.y()
            .total_cmp(&right.y())
            .then_with(|| left.x().total_cmp(&right.x()))
    });
    rects.dedup();
    rects
        .into_iter()
        .enumerate()
        .map(|(index, bounds)| {
            div()
                .id(format!("page-match-highlight-{}-{index}", tab.document_id))
                .absolute()
                .left(px(bounds.x() * paper_width))
                .top(px(bounds.y() * paper_height))
                .w(px((bounds.width() * paper_width).max(2.0)))
                .h(px((bounds.height() * paper_height).max(2.0)))
                .rounded_sm()
                .bg(theme::current_match().opacity(0.72))
                .into_any_element()
        })
        .collect()
}

fn render_page_selection_overlays(
    tab: &DocumentTab,
    paper_width: f32,
    paper_height: f32,
) -> Vec<gpui_kit::AnyElement> {
    let mut overlays = Vec::new();
    if let Some(page) = tab.paged().page_objects.as_ref() {
        if let Some(selection) = tab.paged().page_text_selection.clone() {
            for (index, bounds) in page_glyph_range_rects(page, selection)
                .into_iter()
                .enumerate()
            {
                overlays.push(
                    div()
                        .id(format!("page-text-selection-{}-{index}", tab.document_id))
                        .observe()
                        .absolute()
                        .left(px(bounds.x() * paper_width))
                        .top(px(bounds.y() * paper_height))
                        .w(px((bounds.width() * paper_width).max(1.0)))
                        .h(px((bounds.height() * paper_height).max(1.0)))
                        .bg(theme::accent().opacity(0.26))
                        .rounded_sm()
                        .into_any_element(),
                );
            }
        }
        for index in &tab.paged().selected_page_objects {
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
    if let Some(marquee) = tab.paged().page_marquee {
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

fn page_object_plain_text(object: &find_plus_core::PageObject) -> Option<String> {
    match object.content() {
        PageObjectContent::Text(body) => Some(body.plain_text()),
        PageObjectContent::Shape(shape) => shape.text_body().map(|body| body.plain_text()),
        _ => None,
    }
}

fn page_line_glyph_at_byte(
    page: &PageObjectPage,
    line: &find_plus_core::PageTextLine,
    byte_offset: usize,
) -> usize {
    let range = line.glyph_range();
    let mut offset = 0_usize;
    for index in range.clone() {
        if offset >= byte_offset {
            return index;
        }
        let Some(glyph) = page.text_glyphs().get(index) else {
            return range.end;
        };
        offset = offset.saturating_add(glyph.text().len_utf8());
    }
    range.end
}

fn page_glyph_range_rects(page: &PageObjectPage, selection: Range<usize>) -> Vec<PageObjectBounds> {
    let glyphs = page.text_glyphs();
    if glyphs.is_empty() {
        return Vec::new();
    }
    let start = selection.start.min(glyphs.len());
    let end = selection.end.min(glyphs.len()).max(start);
    let mut output = Vec::new();
    for line in page.text_lines() {
        let line_range = line.glyph_range();
        let line_start = start.max(line_range.start);
        let line_end = end.min(line_range.end);
        if line_start >= line_end {
            continue;
        }
        let mut current: Option<PageObjectBounds> = None;
        for glyph in &glyphs[line_start..line_end] {
            let bounds = glyph.bounds();
            if !bounds.is_visible() {
                continue;
            }
            if let Some(previous) = current {
                let previous_right = previous.x() + previous.width();
                let gap = (bounds.x() - previous_right).max(0.0);
                let previous_center = previous.y() + previous.height() * 0.5;
                let current_center = bounds.y() + bounds.height() * 0.5;
                let same_row = (previous_center - current_center).abs()
                    <= previous.height().max(bounds.height()) * 0.5;
                let max_gap = previous.height().max(bounds.height()) * 1.8;
                if same_row && gap <= max_gap {
                    current = Some(previous.union(bounds));
                    continue;
                }
                output.push(previous);
            }
            current = Some(bounds);
        }
        if let Some(rect) = current {
            output.push(rect);
        }
    }
    output
}

fn nearest_page_text_glyph(page: &PageObjectPage, x: f32, y: f32) -> Option<usize> {
    let width = page.width().max(1.0);
    let height = page.height().max(1.0);
    page.text_glyphs()
        .iter()
        .enumerate()
        .filter_map(|(index, glyph)| {
            let bounds = glyph.bounds();
            if !bounds.is_visible() {
                return None;
            }
            let dx = if x < bounds.x() {
                bounds.x() - x
            } else if x > bounds.x() + bounds.width() {
                x - (bounds.x() + bounds.width())
            } else {
                0.0
            };
            let dy = if y < bounds.y() {
                bounds.y() - y
            } else if y > bounds.y() + bounds.height() {
                y - (bounds.y() + bounds.height())
            } else {
                0.0
            };
            Some((index, dx * width + dy * height))
        })
        .min_by(|left, right| left.1.total_cmp(&right.1))
        .filter(|(_, distance)| *distance <= 32.0)
        .map(|(index, _)| index)
}

fn page_match_reveal_bounds(
    tab: &DocumentTab,
    query: Option<&CompiledQuery>,
) -> Option<PageObjectBounds> {
    let page = tab.paged().page_objects.as_ref()?;
    if page.text_glyphs().is_empty() || page.text_lines().is_empty() {
        return page.objects().iter().find_map(|object| {
            let text = page_object_plain_text(object)?;
            query
                .is_none_or(|query| !query.highlight_spans(&text).is_empty())
                .then(|| object.bounds())
        });
    }
    let selected_line = tab.selected.as_ref().and_then(|selected| {
        matches!(
            selected.location,
            MatchLocation::PdfPage { .. } | MatchLocation::OfficePage { .. }
        )
        .then_some(selected.line_number.saturating_sub(1) as usize)
    });
    if let Some(query) = query {
        let mut first_match = None;
        for (line_number, line) in page.text_lines().iter().enumerate() {
            for span in query.highlight_spans(line.text()) {
                let start = page_line_glyph_at_byte(page, line, span.start);
                let end = page_line_glyph_at_byte(page, line, span.end);
                if let Some(bounds) = page_glyph_range_rects(page, start..end).into_iter().next() {
                    first_match.get_or_insert(bounds);
                    if selected_line.is_none_or(|selected| selected == line_number) {
                        return Some(bounds);
                    }
                }
            }
        }
        if let Some(bounds) = first_match {
            return Some(bounds);
        }
    }
    if let Some(line) = selected_line.and_then(|index| page.text_lines().get(index))
        && line.bounds().is_visible()
    {
        return Some(line.bounds());
    }
    page.text_lines()
        .iter()
        .find(|line| line.bounds().is_visible())
        .map(|line| line.bounds())
        .or_else(|| page.objects().first().map(|object| object.bounds()))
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

fn decode_render_page(
    path: &Path,
    adapt_document: bool,
    paper: gpui_kit::Rgba,
    paper_text: gpui_kit::Rgba,
) -> Result<(Arc<RenderImage>, Option<ClipboardImage>), String> {
    let mut image = image::open(path)
        .map_err(|error| error.to_string())?
        .into_rgba8();
    if adapt_document {
        document_theme::adapt_document_page(&mut image, paper, paper_text);
    }
    let clipboard_image =
        ClipboardImage::from_rgba(image.width(), image.height(), image.as_raw().clone()).ok();
    Ok((crate::render_image::from_rgba(image), clipboard_image))
}

fn settings_card(
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
    control: impl IntoElement,
) -> gpui_kit::AnyElement {
    let title = title.into();
    let description = description.into();
    div()
        .w_full()
        .min_w(px(0.))
        .v_flex()
        .gap_4()
        .rounded_lg()
        .border_1()
        .border_color(theme::panel_border())
        .bg(theme::sidebar())
        .p_5()
        .child(
            div()
                .w_full()
                .min_w(px(0.))
                .v_flex()
                .gap_1()
                .child(
                    div()
                        .min_w(px(0.))
                        .whitespace_normal()
                        .text_base()
                        .font_semibold()
                        .text_color(theme::foreground())
                        .child(title),
                )
                .child(
                    div()
                        .w_full()
                        .min_w(px(0.))
                        .whitespace_normal()
                        .text_xs()
                        .text_color(theme::muted_foreground())
                        .child(description),
                ),
        )
        .child(div().w_full().min_w(px(0.)).child(control))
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
        .w_full()
        .min_w(px(0.))
        .h_flex()
        .gap_4()
        .child(
            div()
                .w_full()
                .max_w_full()
                .flex_1()
                .min_w(px(0.))
                .v_flex()
                .gap_1()
                .child(
                    div()
                        .w_full()
                        .max_w_full()
                        .min_w(px(0.))
                        .whitespace_normal()
                        .text_sm()
                        .text_color(theme::foreground())
                        .child(label),
                )
                .child(
                    div()
                        .w_full()
                        .max_w_full()
                        .min_w(px(0.))
                        .whitespace_normal()
                        .text_xs()
                        .text_color(theme::muted_foreground())
                        .child(description),
                ),
        )
        .child(div().flex_shrink_0().child(control))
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
const PAGE_SCROLL_PADDING: f32 = 24.0;
const DOCUMENT_ZOOM_STEP: f32 = 0.1;
const DOCUMENT_NAVIGATION_WIDTH: f32 = 208.0;
const DOCUMENT_NAVIGATION_MIN_VIEWER_WIDTH: f32 = 760.0;
const DOCUMENT_PAGE_SIDE_PADDING: f32 = 24.0;
const DOCUMENT_PAGE_GAP: f32 = 20.0;
const MAX_CACHED_DOCUMENT_PAGES: usize = 6;
const WORKSPACE_SIDEBAR_DEFAULT_WIDTH: f32 = 360.0;
const WORKSPACE_SIDEBAR_MIN_WIDTH: f32 = 280.0;
const WORKSPACE_SIDEBAR_MAX_WIDTH: f32 = 520.0;

#[cfg(test)]
fn sidebar_width_for_screen(_screen: Screen) -> f32 {
    WORKSPACE_SIDEBAR_DEFAULT_WIDTH
}

#[cfg(test)]
fn initial_page_zoom(
    viewer: ViewerKind,
    page: Option<&DocumentPage>,
    window_width: f32,
    sidebar_visible: bool,
    screen: Screen,
) -> f32 {
    initial_page_zoom_with_sidebar_width(
        viewer,
        page,
        window_width,
        if sidebar_visible {
            sidebar_width_for_screen(screen)
        } else {
            0.0
        },
    )
}

fn initial_page_zoom_with_sidebar_width(
    viewer: ViewerKind,
    page: Option<&DocumentPage>,
    window_width: f32,
    sidebar: f32,
) -> f32 {
    if !matches!(viewer, ViewerKind::Pdf | ViewerKind::Office) {
        return 1.0;
    }
    let Some(page) = page else {
        return 1.0;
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

#[derive(Clone, Copy)]
struct DocumentPageSlot {
    page_number: u32,
    top: f32,
    width: f32,
    height: f32,
}

fn document_page_dpi(zoom: f32) -> u32 {
    (144.0 * zoom).round().clamp(72.0, 360.0) as u32
}

fn document_supports_continuous_pages(viewer: ViewerKind) -> bool {
    matches!(viewer, ViewerKind::Pdf | ViewerKind::Office)
}

fn document_uses_continuous_pages(tab: &DocumentTab) -> bool {
    document_supports_continuous_pages(tab.document.viewer)
}

fn document_page_layout(tab: &DocumentTab) -> (Vec<DocumentPageSlot>, f32) {
    let mut slots = Vec::new();
    let mut top = PAGE_SCROLL_PADDING;
    if document_uses_continuous_pages(tab) {
        for page in &tab.document.pages {
            let (width, height) = page_display_size(page.width, page.height, tab.paged().zoom);
            slots.push(DocumentPageSlot {
                page_number: page.page_number,
                top,
                width,
                height,
            });
            top += height + DOCUMENT_PAGE_GAP;
        }
    } else if let Some(page) = active_document_page(&tab.document, tab.active_page) {
        let (width, height) = page_display_size(page.width, page.height, tab.paged().zoom);
        slots.push(DocumentPageSlot {
            page_number: page.page_number,
            top,
            width,
            height,
        });
        top += height + DOCUMENT_PAGE_GAP;
    }
    (slots, top + PAGE_SCROLL_PADDING)
}

fn document_page_slot(tab: &DocumentTab, page_number: u32) -> Option<DocumentPageSlot> {
    document_page_layout(tab)
        .0
        .into_iter()
        .find(|slot| slot.page_number == page_number)
}

fn document_visible_page_range(tab: &DocumentTab) -> RangeInclusive<u32> {
    if !document_uses_continuous_pages(tab) {
        return tab.active_page..=tab.active_page;
    }
    let (slots, _) = document_page_layout(tab);
    let bounds = tab.viewer_scroll.bounds();
    let viewport_height = f32::from(bounds.size.height);
    if slots.is_empty() || viewport_height <= 0.0 {
        let active = tab.active_page.clamp(
            slots.first().map_or(1, |slot| slot.page_number),
            slots
                .last()
                .map_or(tab.active_page.max(1), |slot| slot.page_number),
        );
        return active..=active;
    }
    let viewport_top = (-f32::from(tab.viewer_scroll.offset().y)).max(0.0);
    let viewport_bottom = viewport_top + viewport_height;
    let start = slots
        .iter()
        .position(|slot| slot.top + slot.height > viewport_top)
        .unwrap_or(slots.len().saturating_sub(1));
    let end = slots
        .iter()
        .rposition(|slot| slot.top < viewport_bottom)
        .unwrap_or(start)
        .max(start);
    slots[start].page_number..=slots[end].page_number
}

fn document_active_page_at_viewport(tab: &DocumentTab) -> u32 {
    let (slots, _) = document_page_layout(tab);
    let bounds = tab.viewer_scroll.bounds();
    let viewport_height = f32::from(bounds.size.height);
    if slots.is_empty() || viewport_height <= 0.0 {
        return tab.active_page.max(1);
    }
    let viewport_top = (-f32::from(tab.viewer_scroll.offset().y)).max(0.0);
    let probe = viewport_top + (viewport_height * 0.28).min(180.0);
    slots
        .iter()
        .find(|slot| slot.top + slot.height > probe)
        .or_else(|| slots.last())
        .map_or(tab.active_page.max(1), |slot| slot.page_number)
}

fn document_page_preview(page: &DocumentPage) -> String {
    let Some(line) = page
        .text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
    else {
        return String::new();
    };
    line.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(64)
        .collect()
}

fn document_navigation_tree_items(
    document: &ExtractedDocument,
    page_rows: &[(u32, String)],
) -> Vec<TreeItem> {
    let page_items = page_rows.iter().map(|(page_number, preview)| {
        let page_label = tr!("viewer.page_number", page = page_number);
        let label = if preview.is_empty() {
            page_label
        } else {
            format!("{page_label}  {preview}")
        };
        TreeItem::new(
            format!("document-navigation-{}-{page_number}", document.document_id),
            label,
        )
    });
    let mut roots = vec![
        TreeItem::new(
            format!("document-navigation-pages-root-{}", document.document_id),
            tr!("viewer.navigation_pages"),
        )
        .children(page_items)
        .expanded(true),
    ];

    if !document.outline.is_empty() {
        let mut next_id = 0_usize;
        let heading_items = document
            .outline
            .iter()
            .map(|heading| {
                document_navigation_heading_item(&document.document_id, heading, &mut next_id)
            })
            .collect::<Vec<_>>();
        roots.push(
            TreeItem::new(
                format!("document-navigation-headings-root-{}", document.document_id),
                tr!("viewer.navigation_headings"),
            )
            .children(heading_items)
            .expanded(true),
        );
    }
    roots
}

fn document_navigation_heading_item(
    document_id: &DocumentId,
    heading: &DocumentHeading,
    next_id: &mut usize,
) -> TreeItem {
    let node_id = *next_id;
    *next_id += 1;
    let children = heading
        .children()
        .iter()
        .map(|child| document_navigation_heading_item(document_id, child, next_id))
        .collect::<Vec<_>>();
    let has_children = !children.is_empty();
    let item = TreeItem::new(
        format!(
            "document-outline-{}-{}-page-{}",
            document_id,
            node_id,
            heading.page()
        ),
        heading.title().to_owned(),
    )
    .children(children);
    if has_children {
        item.expanded(true)
    } else {
        item
    }
}

fn document_navigation_page_from_id(id: &str) -> Option<u32> {
    if id.starts_with("document-navigation-pages-root-")
        || id.starts_with("document-navigation-headings-root-")
    {
        return None;
    }
    if let Some(rest) = id.strip_prefix("document-outline-") {
        return rest
            .rsplit_once("-page-")
            .and_then(|(_, page)| page.parse().ok());
    }
    id.strip_prefix("document-navigation-")
        .and_then(|rest| rest.rsplit_once('-'))
        .and_then(|(_, page)| page.parse().ok())
}

fn clear_document_page_selection(paged: &mut PagedSession) {
    paged.selected_page_objects.clear();
    paged.page_text_anchor = None;
    paged.page_text_selection = None;
    paged.page_text_dragging = false;
    paged.page_marquee = None;
}

fn sync_document_page_fields(tab: &mut DocumentTab) {
    let dark = theme::is_dark();
    let active_page = tab.active_page;
    let dpi = document_page_dpi(tab.paged().zoom);
    let cached = tab
        .paged()
        .rendered_pages
        .get(&active_page)
        .filter(|page| page.dark == dark && page.dpi == dpi)
        .map(|page| (page.clipboard_image.clone(), page.objects.clone()));
    let paged = tab.paged_mut();
    (paged.page_clipboard_image, paged.page_objects) = cached.unwrap_or((None, None));
}

fn set_active_document_page(tab: &mut DocumentTab, page_number: u32, dark: bool) {
    if tab.active_page == page_number {
        return;
    }
    clear_document_page_selection(tab.paged_mut());
    tab.active_page = page_number;
    tab.reveal_page_match = false;
    let dpi = document_page_dpi(tab.paged().zoom);
    let cached = tab
        .paged()
        .rendered_pages
        .get(&page_number)
        .filter(|page| page.dark == dark && page.dpi == dpi)
        .map(|page| (page.clipboard_image.clone(), page.objects.clone()));
    let paged = tab.paged_mut();
    (paged.page_clipboard_image, paged.page_objects) = cached.unwrap_or((None, None));
}

fn constrain_document_page_selection(paged: &mut PagedSession) {
    let Some(page) = paged.page_objects.as_ref() else {
        clear_document_page_selection(paged);
        return;
    };
    let object_count = page.objects().len();
    let glyph_count = page.text_glyphs().len();
    paged
        .selected_page_objects
        .retain(|index| *index < object_count);
    if let Some(selection) = &mut paged.page_text_selection {
        selection.start = selection.start.min(glyph_count);
        selection.end = selection.end.min(glyph_count).max(selection.start);
    }
    paged.page_text_anchor = paged.page_text_anchor.filter(|index| *index < glyph_count);
}

fn trim_rendered_document_pages(paged: &mut PagedSession, active: u32) {
    if paged.rendered_pages.len() <= MAX_CACHED_DOCUMENT_PAGES {
        return;
    }
    let mut pages = paged.rendered_pages.keys().copied().collect::<Vec<_>>();
    pages.sort_by_key(|page| (page.abs_diff(active), *page));
    for page in pages.into_iter().skip(MAX_CACHED_DOCUMENT_PAGES) {
        paged.rendered_pages.remove(&page);
    }
}

fn pointer_normalized_bounds(
    bounds: &Rc<Cell<Bounds<Pixels>>>,
    position: gpui_kit::Point<Pixels>,
) -> Option<(f32, f32)> {
    let bounds = bounds.get();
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

const EXPLORER_FOLDER_PREFIX: &str = "explorer/folder/";
const EXPLORER_PLACEHOLDER_PREFIX: &str = "explorer/placeholder/";

fn explorer_tree_items(
    directories: &BTreeMap<String, Vec<DiscoveredDirectoryEntry>>,
    expanded: &BTreeSet<String>,
) -> Vec<TreeItem> {
    directories
        .get("")
        .into_iter()
        .flatten()
        .map(|entry| explorer_tree_item(entry, directories, expanded))
        .collect()
}

fn explorer_tree_item(
    entry: &DiscoveredDirectoryEntry,
    directories: &BTreeMap<String, Vec<DiscoveredDirectoryEntry>>,
    expanded: &BTreeSet<String>,
) -> TreeItem {
    let relative_path = normalize_relative_path(entry.relative_path());
    let label = file_name_label(entry.path());
    if entry.is_directory() {
        let item = TreeItem::new(explorer_folder_id(&relative_path), label)
            .expanded(expanded.contains(&relative_path));
        if let Some(children) = directories.get(&relative_path) {
            item.children(
                children
                    .iter()
                    .map(|child| explorer_tree_item(child, directories, expanded)),
            )
        } else {
            // gpui-kit 0.12 treats an item as a folder only when it has a child.
            // This disabled placeholder is replaced from the expansion event before paint.
            item.child(TreeItem::new(explorer_placeholder_id(&relative_path), "").disabled(true))
        }
    } else {
        TreeItem::new(explorer_file_id(&relative_path), label)
    }
}

fn explorer_file_id(relative_path: &str) -> String {
    format!("explorer-{relative_path}")
}

fn explorer_folder_id(relative_path: &str) -> String {
    format!("{EXPLORER_FOLDER_PREFIX}{relative_path}")
}

fn explorer_placeholder_id(relative_path: &str) -> String {
    format!("{EXPLORER_PLACEHOLDER_PREFIX}{relative_path}")
}

fn explorer_folder_relative_path(item_id: &str) -> Option<&str> {
    item_id
        .strip_prefix(EXPLORER_FOLDER_PREFIX)
        .filter(|relative_path| !relative_path.is_empty())
}

fn explorer_is_folder_id(item_id: &str) -> bool {
    explorer_folder_relative_path(item_id).is_some()
}

fn explorer_item_relative_path(item_id: &str) -> Option<&str> {
    explorer_folder_relative_path(item_id).or_else(|| {
        item_id
            .strip_prefix("explorer-")
            .filter(|relative_path| !relative_path.is_empty())
    })
}

fn explorer_item_path(root: &Path, item_id: &str) -> Option<PathBuf> {
    explorer_item_relative_path(item_id).map(|relative_path| root.join(relative_path))
}

fn explorer_item_tooltip(root: Option<&Path>, item_id: &str, label: &str) -> String {
    root.and_then(|root| explorer_item_path(root, item_id))
        .map(|path| path.display().to_string())
        .unwrap_or_else(|| label.to_owned())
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

fn file_context_menu(menu: PopupMenu, path: PathBuf) -> PopupMenu {
    let copy_path = path.display().to_string();
    let open_path = path.clone();
    let reveal_path = path;

    menu.item(
        PopupMenuItem::new(tr!("file_context_menu.copy"))
            .icon(IconName::Copy)
            .on_click(move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(copy_path.clone()));
            }),
    )
    .item(
        PopupMenuItem::new(tr!("file_context_menu.open_with_system"))
            .icon(IconName::ExternalLink)
            .on_click(move |_, _, cx| {
                cx.open_with_system(&open_path);
            }),
    )
    .item(
        PopupMenuItem::new(tr!("file_context_menu.reveal_in_file_manager"))
            .icon(IconName::FolderOpen)
            .on_click(move |_, _, cx| {
                cx.reveal_path(&reveal_path);
            }),
    )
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

fn match_file_page(location: MatchLocation) -> u32 {
    match location {
        MatchLocation::PdfPage { page, .. } | MatchLocation::OfficePage { page, .. } => page.max(1),
        MatchLocation::ImageRegion { .. }
        | MatchLocation::TextLine { .. }
        | MatchLocation::MediaRange { .. } => 1,
    }
}

fn active_document_page(document: &ExtractedDocument, page_number: u32) -> Option<&DocumentPage> {
    document
        .pages
        .iter()
        .find(|page| page.page_number == page_number)
        .or_else(|| document.pages.first())
}

fn fallback_document(
    document_id: DocumentId,
    path: &Path,
    relative_path: &Path,
    viewer: ViewerKind,
    text: String,
) -> ExtractedDocument {
    ExtractedDocument {
        document_id,
        path: path.to_path_buf(),
        relative_path: relative_path.to_path_buf(),
        viewer,
        pages: vec![DocumentPage {
            page_number: 1,
            width: 0.0,
            height: 0.0,
            text,
            source: PageSource::TextLayer,
            table: None,
        }],
        outline: Vec::new(),
        media_segments: Vec::new(),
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
    let session = tab.text();
    let font_family = if session.syntax_mode.uses_monospace() {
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
            let syntax_spans = session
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
    fn active_page_controls_the_rendered_page() {
        let first = page(595.0, 842.0);
        let mut fifth = page(595.0, 842.0);
        fifth.page_number = 5;
        let document = ExtractedDocument {
            document_id: DocumentId::new("document"),
            path: PathBuf::from("document.docx"),
            relative_path: PathBuf::from("document.docx"),
            viewer: ViewerKind::Office,
            pages: vec![first, fifth],
            outline: Vec::new(),
            media_segments: Vec::new(),
        };

        let rendered = active_document_page(&document, 5).expect("active page");

        assert_eq!(rendered.page_number, 5);
    }

    #[test]
    fn initial_zoom_fits_sixteen_by_nine_page_with_shared_sidebar_width() {
        let slide = page(960.0, 540.0);
        let zoom = initial_page_zoom(
            ViewerKind::Office,
            Some(&slide),
            1440.0,
            true,
            Screen::Explorer,
        );
        let (width, _) = page_display_size(slide.width, slide.height, zoom);

        assert!((zoom - 0.8).abs() < 0.001);
        assert!(width <= 968.0);
    }

    #[test]
    fn left_navigation_uses_one_shared_expanded_width() {
        let widths = [Screen::Search, Screen::Explorer, Screen::Settings]
            .into_iter()
            .map(sidebar_width_for_screen)
            .collect::<Vec<_>>();

        assert!(widths.iter().all(|width| *width == widths[0]));
        assert_eq!(widths[0], WORKSPACE_SIDEBAR_DEFAULT_WIDTH);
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
}
