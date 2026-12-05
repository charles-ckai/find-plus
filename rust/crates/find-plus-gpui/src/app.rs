use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use find_plus_core::{
    AppConfig, CompiledQuery, DiscoveredFile, DocumentId, DocumentPage, ExtractedDocument,
    FileMatch, HighlightSpan, IndexStats, Match, MatchLocation, MatchMode, ModelDownloadRegion,
    PageSource, PersistentVectorIndex, QueryId, QueryMedia, RuntimeCapabilities, ScannerRegistry,
    SearchConfig, SearchEvent, SearchKind, SearchQuery, SearchSession, SearchStats,
    SensitiveFilePolicy, SyncReport, ViewerKind, WorkspaceIndex, app_data_dir, config_path,
    discover_supported_files, render_office_page, render_pdf_page, search_semantic_visual,
    search_similar_audio, search_similar_images, workspace_index_path,
};
use gpui_kit::base::{ElementExt as _, InteractiveElementExt as _, StyledExt as _};
use gpui_kit::{
    AppContext as _, Bounds, Context, Entity, FocusHandle, ImageSource, InteractiveElement,
    IntoElement, MouseButton, ObjectFit, ParentElement, PathPromptOptions, Pixels, Render,
    RenderImage, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, StyledImage,
    Subscription, Task, Window, WindowBounds, WindowControlArea,
    component::{
        Disableable, Icon, IconName, Selectable, Sizable, VirtualListScrollHandle, WindowExt,
        button::{Button, ButtonVariant, ButtonVariants},
        h_resizable,
        input::{Input, InputEvent, InputState},
        menu::{ContextMenuExt as _, PopupMenuItem},
        resizable_panel,
        scroll::{ScrollableElement, Scrollbar},
        spinner::Spinner,
        switch::Switch,
        tooltip::Tooltip,
        v_virtual_list,
    },
    div, img, point,
    prelude::FluentBuilder as _,
    px, relative, size,
};

use crate::actions::{
    BuildIndex, CancelSearch, ClearIndex, CloseActiveTab, FocusSearch, NextResult, OpenFolder,
    OpenSelectedMatch, PauseIndex, PreviousResult, RunSearch, ShowExplorer, ShowSearch,
    ShowSettings, ToggleTheme,
};
use crate::document_theme;
use crate::i18n;
use crate::media::{self, MediaMetadata, MediaPlayback};
use crate::model_download::{
    ModelCategory, ModelDownloadEvent, ModelDownloadState, download_model,
    installed_state_in_environment, model_root,
};
use crate::syntax::{self, SyntaxKind, SyntaxMode, SyntaxSpan};
use crate::theme;

type FileBatchReceiver = Receiver<Result<Vec<FileMatch>, String>>;
type QueryBatchReceiver = Option<(QueryId, FileBatchReceiver)>;
type PageRenderReceiver = Option<(DocumentId, u32, Receiver<Result<PathBuf, String>>)>;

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

#[derive(Debug, Clone)]
struct DocumentTab {
    document_id: DocumentId,
    path: PathBuf,
    relative_path: String,
    document: ExtractedDocument,
    selected: Option<Match>,
    active_page: u32,
    zoom: f32,
    page_image: Option<(u32, bool, Arc<RenderImage>)>,
    render_error: Option<String>,
    text_scroll: ScrollHandle,
    page_scroll: ScrollHandle,
    syntax_mode: SyntaxMode,
    syntax_spans: Arc<Vec<Vec<SyntaxSpan>>>,
    media_position_ms: u64,
    media_duration_ms: Option<u64>,
    media_playing: bool,
    media_seek: Option<Entity<MediaSeekState>>,
    image_frame: Option<Arc<RenderImage>>,
    video_frame: Option<Arc<RenderImage>>,
    media_error: Option<String>,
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
    Ocr,
    Engines,
    Privacy,
}

#[derive(Debug, Clone)]
enum IndexPhase {
    NotBuilt,
    Building,
    Ready(IndexStats),
    Failed(String),
}

pub struct Workspace {
    root: Option<PathBuf>,
    query_input: Entity<InputState>,
    include_input: Entity<InputState>,
    exclude_input: Entity<InputState>,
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
    config: AppConfig,
    config_error: Option<String>,
    capabilities: RuntimeCapabilities,
    explorer_files: Vec<DiscoveredFile>,
    explorer_receiver: Option<Receiver<Vec<DiscoveredFile>>>,
    index_phase: IndexPhase,
    index_receiver: Option<Receiver<Result<IndexStats, String>>>,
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
            cx.new(|cx| InputState::new(window, cx).placeholder(i18n::SEARCH_PLACEHOLDER));
        let include_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(i18n::INCLUDE_PLACEHOLDER));
        let exclude_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(i18n::EXCLUDE_PLACEHOLDER));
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
            if this.window_maximized != maximized {
                this.window_maximized = maximized;
                cx.notify();
            }
        });

        Self {
            root: None,
            query_input,
            include_input,
            exclude_input,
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

    #[cfg(feature = "test-support")]
    pub fn model_download_region_for_test(&self) -> ModelDownloadRegion {
        self.config.model_download_region
    }

    fn scanner_registry(&self) -> ScannerRegistry {
        ScannerRegistry::with_options(
            None,
            Some(self.config.ocr.languages.clone()),
            self.config.ocr.enabled,
            self.config.media.transcription,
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
            prompt: Some(i18n::OPEN_FOLDER.into()),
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
        cx.notify();
    }

    fn activate_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.tabs.len() {
            self.active_tab = Some(index);
            self.tabs_scroll.scroll_to_item(index);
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
        cx.notify();
    }

    fn close_all_tabs(&mut self, cx: &mut Context<Self>) {
        self.stop_media_playback();
        self.tabs.clear();
        self.active_tab = None;
        cx.notify();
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
                tab.media_error =
                    Some("媒体播放进程提前结束，请检查音频输出设备或文件编码。".to_owned());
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

    fn refresh_page_images(&mut self, cx: &mut Context<Self>) {
        for tab in &mut self.tabs {
            tab.page_image = None;
            tab.render_error = None;
        }
        self.start_page_render(self.active_tab, cx);
    }

    fn set_search_kind(&mut self, kind: SearchKind, cx: &mut Context<Self>) {
        self.search_kind = kind;
        cx.notify();
    }

    fn choose_image_query(&mut self, cx: &mut Context<Self>) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter(
                "Images",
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
                "Audio",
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
            self.index_phase = IndexPhase::Failed(i18n::NO_WORKSPACE.to_owned());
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
        let ocr_languages = self.config.ocr.languages.clone();
        let ocr_enabled = self.config.ocr.enabled;
        let transcription_enabled = self.config.media.transcription;
        let cancelled = Arc::new(AtomicBool::new(false));
        self.index_cancel = Some(cancelled.clone());
        std::thread::Builder::new()
            .name("find-plus-index".to_owned())
            .spawn(move || {
                let result = (|| {
                    let mut index = WorkspaceIndex::open_or_recover_with_privacy(
                        &index_path,
                        ScannerRegistry::with_options(
                            None,
                            Some(ocr_languages),
                            ocr_enabled,
                            transcription_enabled,
                        ),
                        SensitiveFilePolicy::default().with_persist_sensitive(persist_sensitive),
                    )
                    .map_err(|error| error.to_string())?;
                    let _report: SyncReport = index
                        .sync(&root, max_file_bytes, &cancelled)
                        .map_err(|error| error.to_string())?;
                    let _ = PersistentVectorIndex::rebuild(
                        index_path.join("vector-index.json"),
                        &root,
                        &cancelled,
                    );
                    index.stats().map_err(|error| error.to_string())
                })();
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
        std::thread::Builder::new()
            .name("find-plus-index-open".to_owned())
            .spawn(move || {
                let result = WorkspaceIndex::open_or_create(
                    &index_path,
                    ScannerRegistry::with_default_scanners(),
                )
                .and_then(|index| index.stats())
                .map_err(|error| error.to_string());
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
        std::thread::Builder::new()
            .name("find-plus-index-clear".to_owned())
            .spawn(move || {
                let result = WorkspaceIndex::open_or_recover_with_privacy(
                    &index_path,
                    ScannerRegistry::with_default_scanners(),
                    SensitiveFilePolicy::default(),
                )
                .and_then(|mut index| {
                    index.clear()?;
                    index.stats()
                })
                .map_err(|error| error.to_string());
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
                .title("删除索引？")
                .description("索引正文、OCR 文本和派生缓存将不再可检索。源文件不会被删除。")
                .confirm()
                .ok_text("删除")
                .cancel_text(i18n::CANCEL)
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
                Ok(Ok(stats)) => {
                    self.index_phase = IndexPhase::Ready(stats);
                    self.index_receiver = None;
                    self.index_cancel = None;
                    changed = true;
                }
                Ok(Err(error)) => {
                    self.index_phase = IndexPhase::Failed(error);
                    self.index_receiver = None;
                    self.index_cancel = None;
                    changed = true;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => pending = true,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.index_phase =
                        IndexPhase::Failed("index worker stopped unexpectedly".to_owned());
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
                        self.config_error = Some(format!("索引查询失败: {error}"));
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
                Ok(Ok(path)) => {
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
                        match load_render_image(&path, adapt_to_theme && dark) {
                            Some(frame) => {
                                tab.page_image = Some((*page_number, dark, frame));
                                tab.render_error = None;
                            }
                            None => {
                                tab.render_error =
                                    Some("页面图片解码失败，显示文本层。".to_owned());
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
                        tab.render_error = Some(error);
                    }
                    self.page_render_receiver = None;
                    changed = true;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => pending = true,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.page_render_receiver = None;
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
            self.phase = SearchPhase::Failed(i18n::NO_QUERY.to_owned());
            cx.notify();
            return;
        }
        if similar_image && self.query_media.is_none() {
            self.phase = SearchPhase::Failed("选择一张示例图片后再搜索".to_owned());
            cx.notify();
            return;
        }
        if similar_audio && self.query_media.is_none() {
            self.phase = SearchPhase::Failed("选择一个示例音频后再搜索".to_owned());
            cx.notify();
            return;
        }

        if self.root.is_none() {
            self.pending_search_after_open = true;
            self.prompt_open_folder(window, cx);
            return;
        }

        let include = non_empty(self.include_input.read(cx).value().to_string());
        let exclude = non_empty(self.exclude_input.read(cx).value().to_string());
        let Some(root) = self.root.clone() else {
            self.phase = SearchPhase::Failed(i18n::NO_WORKSPACE.to_owned());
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
        let cancelled = Arc::new(AtomicBool::new(false));
        self.index_search_cancel = Some(cancelled.clone());
        let (sender, receiver) = std::sync::mpsc::channel();
        self.index_search_receiver = Some((query_id, receiver));
        std::thread::Builder::new()
            .name("find-plus-index-query".to_owned())
            .spawn(move || {
                let result = WorkspaceIndex::open_or_create_with_privacy(
                    &index_path,
                    ScannerRegistry::with_default_scanners(),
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
        let region = self.config.model_download_region;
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
            .spawn(move || download_model(&root, category, region, sender));
        if let Err(error) = spawn_result {
            self.model_download_receiver = None;
            self.model_download_category = None;
            self.set_model_download_state(category, ModelDownloadState::Failed(error.to_string()));
        } else {
            self.spawn_model_download_poll(cx);
        }
        cx.notify();
    }

    fn set_model_download_region(&mut self, region: ModelDownloadRegion, cx: &mut Context<Self>) {
        if self.model_download_receiver.is_some() {
            return;
        }
        self.config.model_download_region = region;
        #[cfg(not(feature = "test-support"))]
        self.save_config();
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
                text: format!("{}: {}", i18n::VIEWER_UNAVAILABLE, path.display()),
                source: find_plus_core::PageSource::TextLayer,
            }],
            media_segments: Vec::new(),
        });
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
        if let Some(tab_index) = self.tabs.iter().position(|tab| tab.path == path) {
            let tab = &mut self.tabs[tab_index];
            tab.document = document;
            tab.selected = Some(file_match);
            tab.active_page = active_page;
            tab.text_scroll.scroll_to_top_of_item(selected_line);
            tab.page_scroll.scroll_to_top_of_item(selected_line);
            tab.syntax_mode = syntax_mode;
            tab.syntax_spans = syntax_spans;
            tab.media_position_ms = initial_media_position;
            tab.media_duration_ms = media_duration_ms;
            tab.media_playing = false;
            tab.media_seek = media_seek.or_else(|| tab.media_seek.clone());
            tab.image_frame = image_frame;
            tab.video_frame = None;
            tab.media_error = None;
            self.active_tab = Some(tab_index);
            self.tabs_scroll.scroll_to_item(tab_index);
        } else {
            let text_scroll = ScrollHandle::new();
            text_scroll.scroll_to_top_of_item(selected_line);
            let page_scroll = ScrollHandle::new();
            page_scroll.scroll_to_top_of_item(selected_line);
            self.tabs.push(DocumentTab {
                document_id: document_id.clone(),
                path: path.to_path_buf(),
                relative_path: relative_path.to_owned(),
                document,
                selected: Some(file_match),
                active_page,
                zoom: 1.0,
                page_image: None,
                render_error: None,
                text_scroll,
                page_scroll,
                syntax_mode,
                syntax_spans,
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
                    text: i18n::VIEWER_UNAVAILABLE.to_owned(),
                    source: find_plus_core::PageSource::TextLayer,
                }],
                media_segments: Vec::new(),
            });
        let relative_path = file.relative_path.display().to_string();
        let media_metadata = if matches!(file.viewer, ViewerKind::Audio | ViewerKind::Video) {
            media::probe_media(&file.path)
        } else {
            MediaMetadata::default()
        };
        let media_duration_ms = media_duration(&document, media_metadata);
        let media_seek = matches!(file.viewer, ViewerKind::Audio | ViewerKind::Video)
            .then(|| cx.new(|_| MediaSeekState::default()));
        let image_frame = (file.viewer == ViewerKind::Image)
            .then(|| load_image_frame(&file.path))
            .flatten();
        let (syntax_mode, syntax_spans) = if file.viewer == ViewerKind::Text {
            syntax_snapshot(&file.path, &document)
        } else {
            (SyntaxMode::Plain, Arc::new(Vec::new()))
        };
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
                zoom: 1.0,
                page_image: None,
                render_error: None,
                text_scroll: ScrollHandle::new(),
                page_scroll: ScrollHandle::new(),
                syntax_mode,
                syntax_spans,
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
            return i18n::NO_RESULTS.into();
        }

        let suffix = match &self.phase {
            SearchPhase::Running => format!(" · {}", i18n::SEARCHING),
            SearchPhase::Finished(stats) if stats.truncated => " · truncated".to_owned(),
            _ => String::new(),
        };
        format!("{matches} results in {files} files{suffix}").into()
    }

    fn empty_results_message(&self) -> SharedString {
        if self.root.is_none() {
            return i18n::NO_WORKSPACE.into();
        }
        match &self.phase {
            SearchPhase::Idle => i18n::OPEN_RESULT_HINT.into(),
            SearchPhase::Running => i18n::SEARCHING.into(),
            SearchPhase::Finished(_) => i18n::NO_RESULTS.into(),
            SearchPhase::Cancelled => i18n::CANCELLED.into(),
            SearchPhase::Failed(message) => message.clone().into(),
        }
    }

    fn root_label(&self) -> SharedString {
        self.root
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| i18n::NO_WORKSPACE.to_owned())
            .into()
    }

    fn render_activity_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let search_workspace = cx.entity().downgrade();
        let explorer_workspace = cx.entity().downgrade();
        let settings_workspace = cx.entity().downgrade();
        let theme_workspace = cx.entity().downgrade();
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
                    .tooltip(i18n::SEARCH)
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
                    .tooltip("资源管理器")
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
                    .tooltip("切换主题")
                    .on_click(move |_, window, cx| {
                        let _ = theme_workspace.update(cx, |this, cx| {
                            this.toggle_theme(&ToggleTheme, window, cx);
                        });
                    }),
            )
            .child(
                Button::new("activity-settings")
                    .ghost()
                    .icon(IconName::Settings)
                    .selected(self.screen == Screen::Settings)
                    .tooltip("设置")
                    .on_click(move |_, _, cx| {
                        let _ = settings_workspace.update(cx, |this, cx| {
                            this.toggle_screen(Screen::Settings, cx);
                        });
                    }),
            )
            .pb_2()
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
                    .child(i18n::SEARCH)
                    .child(
                        div()
                            .h_flex()
                            .gap_1()
                            .child(
                                Button::new("search-open-folder")
                                    .ghost()
                                    .xsmall()
                                    .icon(IconName::Folder)
                                    .tooltip(i18n::OPEN_FOLDER)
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
                                        .tooltip("停止搜索")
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
                        .aria_label(i18n::SEARCH)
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
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .v_flex()
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme::muted_foreground())
                                    .child(i18n::INCLUDE),
                            )
                            .child(
                                Input::new(&self.include_input)
                                    .id("include-input")
                                    .small()
                                    .bg(theme::input_background())
                                    .border_color(theme::input_border()),
                            ),
                    )
                    .child(
                        div()
                            .v_flex()
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme::muted_foreground())
                                    .child(i18n::EXCLUDE),
                            )
                            .child(
                                Input::new(&self.exclude_input)
                                    .id("exclude-input")
                                    .small()
                                    .bg(theme::input_background())
                                    .border_color(theme::input_border()),
                            ),
                    ),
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
                                            ResultRow::File { .. } => 52.,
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
                                                    div()
                                                        .w_full()
                                                        .h(px(52.))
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
                                                        .child(if group.expanded {
                                                            "▾"
                                                        } else {
                                                            "▸"
                                                        })
                                                        .child(file_format_badge(&group.path))
                                                        .child(
                                                            div()
                                                                .flex_1()
                                                                .min_w(px(0.))
                                                                .v_flex()
                                                                .gap_1()
                                                                .child(
                                                                    div()
                                                                        .w_full()
                                                                        .truncate()
                                                                        .text_sm()
                                                                        .child(file_name_label(
                                                                            &group.path,
                                                                        )),
                                                                )
                                                                .child(
                                                                    div()
                                                                        .w_full()
                                                                        .truncate()
                                                                        .text_xs()
                                                                        .text_color(
                                                                            theme::muted_foreground(),
                                                                        )
                                                                        .child(
                                                                            relative_parent_label(
                                                                                &group.relative_path,
                                                                            ),
                                                                        ),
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
                                                    div()
                                                        .w_full()
                                                        .h(px(30.))
                                                        .pl_6()
                                                        .pr_2()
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
                                                        .id(match_element_id(
                                                            &groups[group].document_id,
                                                            file_match,
                                                        ))
                                                        .cursor_pointer()
                                                        .on_click(move |_, _, cx| {
                                                            let _ =
                                                                workspace.update(cx, |this, cx| {
                                                                    this.activate_row(index, cx);
                                                                });
                                                        })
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
                                                                .w_12()
                                                                .flex_shrink_0()
                                                                .text_color(
                                                                    theme::muted_foreground(),
                                                                )
                                                                .child(file_extension_label(
                                                                    &groups[group].path,
                                                                )),
                                                        )
                                                        .when(
                                                            groups[group].viewer
                                                                == ViewerKind::Image,
                                                            |this| {
                                                                this.child(
                                                                    img(groups[group].path.clone())
                                                                        .w(px(18.))
                                                                        .h(px(18.))
                                                                        .object_fit(
                                                                            ObjectFit::Cover,
                                                                        )
                                                                        .rounded_sm(),
                                                                )
                                                            },
                                                        )
                                                        .child(
                                                            div()
                                                                .min_w(px(0.))
                                                                .flex()
                                                                .truncate()
                                                                .children(render_preview(
                                                                    &file_match.preview,
                                                                    &file_match.spans,
                                                                )),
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
            (SearchKind::Text, i18n::SEARCH_KINDS[0]),
            (SearchKind::ImageDescription, i18n::SEARCH_KINDS[1]),
            (SearchKind::SimilarImage, "相似"),
            (SearchKind::AudioDescription, i18n::SEARCH_KINDS[2]),
            (SearchKind::SimilarAudio, "相似"),
            (SearchKind::VideoDescription, i18n::SEARCH_KINDS[3]),
            (SearchKind::Hybrid, i18n::SEARCH_KINDS[4]),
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
                .unwrap_or("示例媒体")
                .to_owned(),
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
                                        "选择示例音频"
                                    } else {
                                        "选择示例图片"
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
                                        .label("清除")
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
            IndexPhase::NotBuilt => (i18n::INDEX_NOT_BUILT.to_owned(), theme::muted_foreground()),
            IndexPhase::Building => (i18n::INDEX_BUILDING.to_owned(), theme::warning()),
            IndexPhase::Ready(stats) => (
                format!(
                    "{} · {} docs · rev {}",
                    i18n::INDEX_READY,
                    stats.documents,
                    stats.revision
                ),
                theme::success(),
            ),
            IndexPhase::Failed(error) => (error.clone(), theme::danger()),
        };
        let build_label = if matches!(self.index_phase, IndexPhase::Ready(_)) {
            i18n::REBUILD_INDEX
        } else {
            i18n::BUILD_INDEX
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
                            .tooltip("关闭标签页")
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
                            PopupMenuItem::new(i18n::CLOSE_LEFT)
                                .disabled(index == 0)
                                .on_click(move |_, _, cx| {
                                    let _ = left_workspace.update(cx, |this, cx| {
                                        this.close_tabs_to_left(index, cx);
                                    });
                                }),
                        )
                        .item(
                            PopupMenuItem::new(i18n::CLOSE_RIGHT)
                                .disabled(index + 1 >= tab_count)
                                .on_click(move |_, _, cx| {
                                    let _ = right_workspace.update(cx, |this, cx| {
                                        this.close_tabs_to_right(index, cx);
                                    });
                                }),
                        )
                        .separator()
                        .item(
                            PopupMenuItem::new(i18n::CLOSE_ALL).on_click(move |_, _, cx| {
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
            .child(i18n::OPEN_RESULT_HINT)
            .child(
                div()
                    .h_flex()
                    .gap_2()
                    .text_xs()
                    .child("Ctrl+Shift+F  搜索")
                    .child("Ctrl+K Ctrl+O  打开文件夹"),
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
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .v_flex()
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
                                this.child(format!("第 {} 行", selected.line_number))
                            }),
                    )
                    .child(
                        div()
                            .id("image-viewer-image")
                            .observe()
                            .flex_1()
                            .min_h(px(0.))
                            .p_6()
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
                    .into_any_element()
            }
            ViewerKind::Audio | ViewerKind::Video => {
                self.render_media_viewer(tab, cx).into_any_element()
            }
            ViewerKind::Table => self.render_table_viewer(&tab, page, highlight_query.as_ref(), cx),
            ViewerKind::Pdf | ViewerKind::Office => {
                let page_number = page.map_or(1, |page| page.page_number);
                let total_pages = tab.document.pages.len().max(1);
                let paper_width = page
                    .map_or(612.0, |page| page.width.max(1.0))
                    .mul_add(1.2 * tab.zoom, 0.0)
                    .clamp(360.0, 2400.0);
                let paper_min_height = page
                    .map_or(792.0, |page| page.height.max(1.0))
                    .mul_add(1.2 * tab.zoom, 0.0)
                    .clamp(480.0, 3200.0);
                let workspace_previous = cx.entity().downgrade();
                let workspace_next = cx.entity().downgrade();
                let workspace_zoom_out = cx.entity().downgrade();
                let workspace_zoom_in = cx.entity().downgrade();
                let tab_index = self.active_tab;
                let external_path = tab.path.clone();
                let text = page.map(|page| page.text.clone()).unwrap_or_default();
                let lines = render_page_lines(&text, &tab, page_number, highlight_query.as_ref());
                let dark = theme::is_dark();
                let has_rendered_image =
                    tab.page_image
                        .as_ref()
                        .is_some_and(|(rendered_page, rendered_dark, _)| {
                            *rendered_page == page_number && *rendered_dark == dark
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
                            .child(
                                img(ImageSource::Render(image.clone()))
                                    .object_fit(ObjectFit::Contain)
                                    .w_full(),
                            )
                            .into_any_element()
                    } else {
                        div()
                            .v_flex()
                            .when_some(tab.render_error.clone(), |this, error| {
                                this.child(
                                    div()
                                        .pb_3()
                                        .text_xs()
                                        .text_color(theme::warning())
                                        .child(format!("页面渲染不可用，显示文本层：{error}")),
                                )
                            })
                            .children(lines)
                            .into_any_element()
                    };
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .v_flex()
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
                            .child(if matches!(tab.document.viewer, ViewerKind::Pdf) {
                                "PDF 页面"
                            } else {
                                "Office 页面"
                            })
                            .child(
                                Button::new("open-document-external")
                                    .ghost()
                                    .xsmall()
                                    .label("系统打开")
                                    .on_click(move |_, _, _| {
                                        let _ = open::that(&external_path);
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .id(format!("page-viewer-{}", tab.document_id))
                            .flex_1()
                            .min_h(px(0.))
                            .track_scroll(&tab.page_scroll)
                            .overflow_y_scrollbar()
                            .p_6()
                            .child(
                                div()
                                    .mx_auto()
                                    .w(px(paper_width))
                                    .min_h(px(paper_min_height))
                                    .bg(theme::paper())
                                    .border_1()
                                    .border_color(theme::panel_border())
                                    .text_color(theme::paper_text())
                                    .when(!has_rendered_image, |this| this.p_8())
                                    .font_family(theme::UI_FONT_FAMILY)
                                    .text_sm()
                                    .child(paper_content),
                            ),
                    )
                    .into_any_element()
            }
            ViewerKind::Text => {
                let text = page.map(|page| page.text.clone()).unwrap_or_default();
                let lines = render_text_lines(&text, &tab, highlight_query.as_ref());
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .id(format!("text-viewer-{}", tab.document_id))
                    .track_scroll(&tab.text_scroll)
                    .overflow_y_scrollbar()
                    .font_family("monospace")
                    .text_sm()
                    .children(lines)
                    .into_any_element()
            }
            ViewerKind::Unsupported => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(theme::muted_foreground())
                .child(i18n::VIEWER_UNAVAILABLE)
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
            "音频内容"
        } else {
            "视频内容"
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
        div()
            .flex_1()
            .min_h(px(0.))
            .v_flex()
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
                        Button::new("open-media-external")
                            .ghost()
                            .xsmall()
                            .label("系统播放器")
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
                                            .child("本地音频播放"),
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
                                                "暂停"
                                            } else {
                                                "播放"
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
                                            .label("回到开头")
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
        let tab_index = self.active_tab;
        let title = table_viewer_label(&tab.path);
        let table = page.map_or("", |page| page.text.as_str());
        let rows = table
            .lines()
            .take(4000)
            .enumerate()
            .map(|(row_index, line)| {
                let spans = highlight_query
                    .map(|query| query.highlight_spans(line))
                    .unwrap_or_default();
                let is_header = row_index == 0;
                div()
                    .h(px(24.))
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
                            .w(px(56.))
                            .px_2()
                            .text_right()
                            .text_xs()
                            .text_color(theme::muted_foreground())
                            .child((row_index + 1).to_string()),
                    )
                    .children({
                        let mut cell_offset = 0_usize;
                        line.split('\t')
                            .map(|cell| {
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
                                div()
                                    .w(px(180.))
                                    .min_w(px(180.))
                                    .px_2()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .children(render_line_matches(cell, &local_spans))
                                    .into_any_element()
                            })
                            .collect::<Vec<_>>()
                    })
                    .into_any_element()
            })
            .collect::<Vec<_>>();

        div()
            .flex_1()
            .min_h(px(0.))
            .v_flex()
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
                    .child(div().flex_1())
                    .child(tab.relative_path.clone()),
            )
            .child(
                div()
                    .id(format!("table-viewer-{}", tab.document_id))
                    .observe()
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_x_scrollbar()
                    .child(div().min_w_full().overflow_y_scrollbar().children(rows)),
            )
            .into_any_element()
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
        tab.page_image = None;
        tab.render_error = None;
        let cache_dir = app_data_dir().join("cache").join("pages");
        let (sender, receiver) = std::sync::mpsc::channel();
        self.page_render_receiver = Some((document_id, page_number, receiver));
        std::thread::Builder::new()
            .name("find-plus-pdf-page".to_owned())
            .spawn(move || {
                let result = match viewer {
                    ViewerKind::Pdf => render_pdf_page(&pdf_path, page_number, dpi, &cache_dir),
                    ViewerKind::Office => {
                        render_office_page(&pdf_path, page_number, dpi, &cache_dir)
                    }
                    _ => unreachable!("page rendering is limited to PDF and Office"),
                }
                .map_err(|error| error.to_string());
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
            tab.page_image = None;
            tab.render_error = None;
            tab.page_scroll.scroll_to_top_of_item(0);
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
            tab.page_image = None;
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
            .unwrap_or_else(|| i18n::NO_WORKSPACE.to_owned());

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
                    .child(i18n::EXPLORER)
                    .child(
                        Button::new("explorer-open-folder")
                            .ghost()
                            .xsmall()
                            .icon(IconName::Folder)
                            .tooltip(i18n::OPEN_FOLDER)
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
                                .child(i18n::NO_WORKSPACE)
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
            (SettingsSection::Appearance, i18n::APPEARANCE),
            (SettingsSection::Search, i18n::SEARCH_SETTINGS),
            (SettingsSection::Index, i18n::INDEX),
            (SettingsSection::Ocr, i18n::OCR),
            (SettingsSection::Engines, i18n::ENGINES),
            (SettingsSection::Privacy, i18n::PRIVACY),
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
                    .child(i18n::SETTINGS),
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
        let region_buttons = ModelDownloadRegion::ALL
            .into_iter()
            .map(|region| {
                let workspace = cx.entity().downgrade();
                let selected = self.config.model_download_region == region;
                Button::new(format!("model-region-{}", model_download_region_id(region)))
                    .xsmall()
                    .label(model_download_region_label(region))
                    .selected(selected)
                    .toggled(selected)
                    .disabled(active_download)
                    .on_click(move |_, _, cx| {
                        let _ = workspace.update(cx, |this, cx| {
                            this.set_model_download_region(region, cx);
                        });
                    })
                    .into_any_element()
            })
            .collect::<Vec<_>>();
        let rows = self
            .model_downloads
            .iter()
            .map(|(category, state)| {
                let workspace = cx.entity().downgrade();
                let progress = state.progress();
                let status = match state {
                    ModelDownloadState::NotInstalled => {
                        format!("未安装 · {}", format_bytes(category.total_bytes()))
                    }
                    ModelDownloadState::Downloading { bytes, total } => format!(
                        "下载中 {:.0}% · {} / {}",
                        (*bytes as f32 / *total as f32).clamp(0.0, 1.0) * 100.0,
                        format_bytes(*bytes),
                        format_bytes(*total)
                    ),
                    ModelDownloadState::Installed => "已安装，可离线使用".to_owned(),
                    ModelDownloadState::Failed(error) => format!("下载失败：{error}"),
                };
                let button_label = match state {
                    ModelDownloadState::NotInstalled => "下载",
                    ModelDownloadState::Downloading { .. } => "下载中",
                    ModelDownloadState::Installed => "已安装",
                    ModelDownloadState::Failed(_) => "重试",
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
            "本地模型",
            "按需要下载；支持断点续传、SHA-256 校验和跨区域线路回退。",
            div()
                .v_flex()
                .gap_4()
                .child(
                    div()
                        .v_flex()
                        .gap_2()
                        .child(
                            div()
                                .text_sm()
                                .text_color(theme::foreground())
                                .child("下载区域"),
                        )
                        .child(div().h_flex().gap_2().children(region_buttons))
                        .child(div().text_xs().text_color(theme::muted_foreground()).child(
                            model_download_region_description(self.config.model_download_region),
                        )),
                )
                .child(div().v_flex().gap_2().children(rows)),
        )
    }

    fn render_settings_content(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (title, description) = match self.settings_section {
            SettingsSection::Appearance => (i18n::APPEARANCE, "选择主题、界面密度和默认字号。"),
            SettingsSection::Search => (
                i18n::SEARCH_SETTINGS,
                "配置搜索模式、结果行为和默认文件范围。",
            ),
            SettingsSection::Index => (i18n::INDEX, "建立、暂停、重建或删除本地全文索引。"),
            SettingsSection::Ocr => (i18n::OCR, "配置扫描版 PDF 与图片的本地文字识别。"),
            SettingsSection::Engines => {
                (i18n::ENGINES, "检查 PDF、Office、OCR、媒体和本地模型组件。")
            }
            SettingsSection::Privacy => (i18n::PRIVACY, "控制敏感文件、索引正文和本地数据留存。"),
        };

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
                            .aria_label(title)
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
                let document_theme_workspace = cx.entity().downgrade();
                let sections = [
                    (find_plus_core::ThemePreference::System, i18n::SYSTEM),
                    (find_plus_core::ThemePreference::Light, i18n::LIGHT),
                    (find_plus_core::ThemePreference::Dark, i18n::DARK),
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
                        "主题",
                        "自定义界面强调色与阅读背景。",
                        div().h_flex().gap_2().children(sections),
                    ))
                    .child(settings_card(
                        "文档正文",
                        "数字型页面可跟随亮色或暗色主题。",
                        setting_row(
                            "跟随主题",
                            "Word、PowerPoint 和 PDF 页面使用主题纸张与正文颜色；扫描件和照片保留原色。",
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
                        "界面密度",
                        "结果列表采用紧凑密度，查看器保持舒适阅读。",
                        div()
                            .text_sm()
                            .text_color(theme::foreground())
                            .child("紧凑"),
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
                        "搜索默认值",
                        "新搜索沿用这些选项。",
                        div()
                            .v_flex()
                            .gap_3()
                            .child(setting_row(
                                i18n::MATCH_CASE,
                                "区分大写和小写。",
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
                                i18n::MATCH_WHOLE_WORD,
                                "只匹配完整 Unicode 单词。",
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
                                i18n::USE_REGEX,
                                "使用受限正则表达式。",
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
                                "按文件分组",
                                "结果树按完整路径聚合命中。",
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
                let build_label = if matches!(self.index_phase, IndexPhase::Ready(_)) {
                    i18n::REBUILD_INDEX
                } else {
                    i18n::BUILD_INDEX
                };
                let status = match &self.index_phase {
                    IndexPhase::NotBuilt => i18n::INDEX_NOT_BUILT.to_owned(),
                    IndexPhase::Building => i18n::INDEX_BUILDING.to_owned(),
                    IndexPhase::Ready(stats) => format!(
                        "{} 个文档 · 修订 {} · {:.1} MB",
                        stats.documents,
                        stats.revision,
                        stats.index_bytes as f64 / 1_048_576.0
                    ),
                    IndexPhase::Failed(error) => error.clone(),
                };
                div()
                    .v_flex()
                    .gap_4()
                    .child(settings_card(
                        i18n::INDEX,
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
                                    .label(i18n::PAUSE_INDEX)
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
                                    .label(i18n::CLEAR_INDEX)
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
            SettingsSection::Ocr => {
                let ocr_workspace = cx.entity().downgrade();
                div()
                    .v_flex()
                    .gap_4()
                    .child(settings_card(
                        i18n::OCR,
                        "OCR 在本机运行；缺少语言包时查看器仍可打开图片。",
                        div()
                            .v_flex()
                            .gap_3()
                            .child(setting_row(
                                "启用 OCR",
                                "扫描版 PDF 和图片参与关键字检索。",
                                Switch::new("ocr-enabled")
                                    .checked(self.config.ocr.enabled)
                                    .on_change(move |value, _, cx| {
                                        let _ = ocr_workspace.update(cx, |this, cx| {
                                            this.config.ocr.enabled = *value;
                                            this.save_config();
                                            cx.notify();
                                        });
                                    }),
                            ))
                            .child(setting_row(
                                "语言包",
                                "Tesseract 语言标识，使用 + 组合。",
                                div()
                                    .text_sm()
                                    .text_color(theme::foreground())
                                    .child(self.config.ocr.languages.clone()),
                            ))
                            .child(setting_row(
                                "最高 DPI",
                                "提高分辨率可改善小字识别，但会增加耗时。",
                                div()
                                    .text_sm()
                                    .text_color(theme::foreground())
                                    .child(self.config.ocr.max_dpi.to_string()),
                            )),
                    ))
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
                        i18n::ENGINES,
                        "本地组件状态。模型可从上方列表按需下载。",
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
                                                i18n::AVAILABLE
                                            } else {
                                                i18n::UNAVAILABLE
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
                        i18n::PRIVACY,
                        "查询正文、OCR 文本和媒体内容默认不离开本机。",
                        div()
                            .v_flex()
                            .gap_3()
                            .child(setting_row(
                                "持久化敏感文件正文",
                                "关闭时 .env、凭据和私钥只在内存中临时搜索。",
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
                                    .child("改变持久化策略后应重建索引，以移除旧正文片段。"),
                            ),
                    ))
                    .into_any_element()
            }
        }
    }

    fn render_status_bar(&self, _cx: &mut Context<Self>) -> impl IntoElement {
        let status = match &self.phase {
            SearchPhase::Idle => i18n::READY.to_owned(),
            SearchPhase::Running => i18n::SEARCHING.to_owned(),
            SearchPhase::Finished(stats) => format!("{:.0} ms", stats.elapsed.as_millis()),
            SearchPhase::Cancelled => i18n::CANCELLED.to_owned(),
            SearchPhase::Failed(message) => message.clone(),
        };
        let index_status = match &self.index_phase {
            IndexPhase::NotBuilt => i18n::INDEX_NOT_BUILT.to_owned(),
            IndexPhase::Building => i18n::INDEX_BUILDING.to_owned(),
            IndexPhase::Ready(stats) => {
                format!("索引 rev {} · {} docs", stats.revision, stats.documents)
            }
            IndexPhase::Failed(error) => format!("索引错误: {error}"),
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
            .child(format!("{result_count} 个结果"))
            .child(index_status)
            .child(format!("{} {}", i18n::WARNINGS, self.warning_count))
    }
}

impl Render for Workspace {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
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
                                            .tooltip("最小化")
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
                                                "还原"
                                            } else {
                                                "最大化"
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
                                            .tooltip("关闭")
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
    Some(Arc::new(RenderImage::new([image::Frame::new(image)])))
}

fn render_preview(preview: &str, spans: &[HighlightSpan]) -> Vec<gpui_kit::AnyElement> {
    let mut elements = Vec::new();
    let mut cursor = 0;
    for span in spans {
        if span.start < cursor || span.end > preview.len() {
            continue;
        }
        if span.start > cursor {
            elements.push(
                div()
                    .child(preview[cursor..span.start].to_owned())
                    .into_any_element(),
            );
        }
        elements.push(
            div()
                .bg(theme::current_match())
                .text_color(theme::current_match_text())
                .child(preview[span.start..span.end].to_owned())
                .into_any_element(),
        );
        cursor = span.end;
    }
    if cursor < preview.len() {
        elements.push(div().child(preview[cursor..].to_owned()).into_any_element());
    }
    elements
}

fn settings_card(
    title: &str,
    description: &str,
    control: impl IntoElement,
) -> gpui_kit::AnyElement {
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
                        .child(title.to_owned()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::muted_foreground())
                        .child(description.to_owned()),
                ),
        )
        .child(control)
        .into_any_element()
}

fn setting_row(label: &str, description: &str, control: impl IntoElement) -> gpui_kit::AnyElement {
    div()
        .h_flex()
        .gap_4()
        .child(
            div()
                .flex_1()
                .v_flex()
                .gap_1()
                .child(
                    div()
                        .text_sm()
                        .text_color(theme::foreground())
                        .child(label.to_owned()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::muted_foreground())
                        .child(description.to_owned()),
                ),
        )
        .child(control)
        .into_any_element()
}

fn viewer_label(viewer: ViewerKind) -> &'static str {
    match viewer {
        ViewerKind::Text => "文本",
        ViewerKind::Pdf => "PDF",
        ViewerKind::Office => "Office",
        ViewerKind::Table => "表格",
        ViewerKind::Image => "图片",
        ViewerKind::Audio => "音频",
        ViewerKind::Video => "视频",
        ViewerKind::Unsupported => "不支持",
    }
}

fn model_download_region_id(region: ModelDownloadRegion) -> &'static str {
    match region {
        ModelDownloadRegion::Auto => "auto",
        ModelDownloadRegion::China => "china",
        ModelDownloadRegion::UnitedStates => "united-states",
        ModelDownloadRegion::Japan => "japan",
        ModelDownloadRegion::Europe => "europe",
    }
}

fn model_download_region_label(region: ModelDownloadRegion) -> &'static str {
    match region {
        ModelDownloadRegion::Auto => "自动",
        ModelDownloadRegion::China => "中国大陆",
        ModelDownloadRegion::UnitedStates => "美国",
        ModelDownloadRegion::Japan => "日本",
        ModelDownloadRegion::Europe => "欧洲",
    }
}

fn model_download_region_description(region: ModelDownloadRegion) -> &'static str {
    match region {
        ModelDownloadRegion::Auto => {
            "优先中国大陆镜像，并依次尝试全球 Anycast 与 Hugging Face 官方源。"
        }
        ModelDownloadRegion::China => "优先中国大陆镜像；失败时自动切换全球 Anycast 与官方源。",
        ModelDownloadRegion::UnitedStates => {
            "优先美国就近的全球 Anycast；失败时切换 Hugging Face 官方源与中国大陆镜像。"
        }
        ModelDownloadRegion::Japan => {
            "优先日本及亚太就近的全球 Anycast；失败时切换中国大陆镜像与官方源。"
        }
        ModelDownloadRegion::Europe => {
            "优先欧洲就近的全球 Anycast；失败时切换官方源与中国大陆镜像。"
        }
    }
}

fn file_name_label(path: &Path) -> String {
    path.file_name()
        .and_then(|name| name.to_str())
        .map(str::to_owned)
        .unwrap_or_else(|| path.display().to_string())
}

fn relative_parent_label(relative_path: &str) -> String {
    let parent = Path::new(relative_path).parent();
    parent
        .filter(|parent| !parent.as_os_str().is_empty())
        .map_or_else(|| ".".to_owned(), |parent| parent.display().to_string())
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

fn table_viewer_label(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("xls" | "xlsx" | "xlsm" | "xlsb") => "Excel 工作表",
        Some("mdb" | "accdb") => "Access 数据表",
        Some("mpp") => "Project 任务",
        _ => "数据表",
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
                .child(format!(
                    "仅显示前 {MAX_RENDERED_LINES} 行；可使用索引与片段继续定位。"
                ))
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
