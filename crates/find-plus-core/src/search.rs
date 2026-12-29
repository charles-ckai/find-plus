use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Instant;

use ignore::{DirEntry, WalkBuilder, WalkState};

use crate::event::{SearchError, SearchEvent, SearchSession, SearchStats};
use crate::model::{SearchConfig, SearchQuery};
use crate::query::CompiledQuery;
use crate::scanner::ScannerRegistry;

const EVENT_BUFFER_SIZE: usize = 1024;

impl SearchSession {
    pub fn start(query: SearchQuery) -> Result<Self, SearchError> {
        Self::start_with_config(query, SearchConfig::default())
    }

    pub fn start_with_config(
        query: SearchQuery,
        config: SearchConfig,
    ) -> Result<Self, SearchError> {
        Self::start_with_registry(query, config, ScannerRegistry::default())
    }

    pub fn start_with_registry(
        query: SearchQuery,
        config: SearchConfig,
        registry: ScannerRegistry,
    ) -> Result<Self, SearchError> {
        if !query.root().is_dir() {
            return Err(SearchError::InvalidRoot(query.root().to_path_buf()));
        }

        let query_id = query.id();
        let root = query.root().to_path_buf();
        let compiled = Arc::new(CompiledQuery::compile(query)?);
        let registry = Arc::new(registry);
        let cancel = Arc::new(AtomicBool::new(false));
        let (sender, receiver) = mpsc::sync_channel(EVENT_BUFFER_SIZE);
        let worker_cancel = cancel.clone();

        let worker = thread::Builder::new()
            .name(format!("find-plus-search-{query_id}"))
            .spawn(move || {
                run_search(
                    query_id,
                    root,
                    config,
                    compiled,
                    registry,
                    worker_cancel,
                    sender,
                );
            })?;

        Ok(Self::new(query_id, receiver, cancel, worker))
    }
}

fn run_search(
    query_id: crate::model::QueryId,
    root: PathBuf,
    config: SearchConfig,
    compiled: Arc<CompiledQuery>,
    registry: Arc<ScannerRegistry>,
    cancel: Arc<AtomicBool>,
    sender: mpsc::SyncSender<SearchEvent>,
) {
    let start = Instant::now();
    let files_scanned = Arc::new(AtomicU64::new(0));
    let files_matched = Arc::new(AtomicU64::new(0));
    let matches = Arc::new(AtomicU64::new(0));
    let warnings = Arc::new(AtomicU64::new(0));
    let retained_matches = Arc::new(AtomicUsize::new(0));
    let truncated = Arc::new(AtomicBool::new(false));

    if sender.send(SearchEvent::Started { query_id }).is_err() {
        return;
    }

    let worker_count = config
        .worker_threads
        .max(1)
        .min(thread::available_parallelism().map_or(1, |count| count.get()));

    let walker = WalkBuilder::new(&root)
        .hidden(false)
        .parents(false)
        .ignore(true)
        .git_global(true)
        .git_ignore(true)
        .git_exclude(true)
        .follow_links(false)
        .threads(worker_count)
        .build_parallel();

    walker.run(|| {
        let sender = sender.clone();
        let cancel = cancel.clone();
        let compiled = compiled.clone();
        let registry = registry.clone();
        let root = root.clone();
        let files_scanned = files_scanned.clone();
        let files_matched = files_matched.clone();
        let matches = matches.clone();
        let warnings = warnings.clone();
        let retained_matches = retained_matches.clone();
        let truncated = truncated.clone();

        Box::new(move |entry| {
            if cancel.load(Ordering::Relaxed) {
                return WalkState::Quit;
            }

            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    warnings.fetch_add(1, Ordering::Relaxed);
                    let _ = sender.send(SearchEvent::Warning {
                        query_id,
                        message: error.to_string(),
                        path: None,
                    });
                    return WalkState::Continue;
                }
            };

            if !entry
                .file_type()
                .is_some_and(|file_type| file_type.is_file())
            {
                return WalkState::Continue;
            }

            let relative_path = match entry.path().strip_prefix(&root) {
                Ok(relative_path) => relative_path,
                Err(error) => {
                    warnings.fetch_add(1, Ordering::Relaxed);
                    let _ = sender.send(SearchEvent::Warning {
                        query_id,
                        message: error.to_string(),
                        path: Some(entry.path().to_path_buf()),
                    });
                    return WalkState::Continue;
                }
            };

            if !compiled.allows_path(relative_path) {
                return WalkState::Continue;
            }

            let Some(scanner) = registry.scanner_for(entry.path()) else {
                return WalkState::Continue;
            };

            let scanned = files_scanned.fetch_add(1, Ordering::Relaxed) + 1;
            if scanned.is_multiple_of(512) && cancel.load(Ordering::Relaxed) {
                return WalkState::Quit;
            }

            match scanner.scan(
                entry.path(),
                relative_path,
                &compiled,
                config.max_file_bytes,
                &cancel,
            ) {
                Ok(Some(mut file_match)) => {
                    if !compiled.allows_viewer(file_match.viewer) {
                        return WalkState::Continue;
                    }
                    let retained = retained_matches.load(Ordering::Relaxed);
                    if retained >= config.max_results {
                        truncated.store(true, Ordering::Relaxed);
                        return WalkState::Continue;
                    }

                    let remaining = config.max_results - retained;
                    if file_match.matches.len() > remaining {
                        file_match.matches.truncate(remaining);
                        truncated.store(true, Ordering::Relaxed);
                    }

                    let count = file_match.matches.len();
                    if count == 0 {
                        return WalkState::Continue;
                    }

                    retained_matches.fetch_add(count, Ordering::Relaxed);
                    files_matched.fetch_add(1, Ordering::Relaxed);
                    matches.fetch_add(count as u64, Ordering::Relaxed);

                    if sender
                        .send(SearchEvent::FileMatches {
                            query_id,
                            file: file_match,
                        })
                        .is_err()
                    {
                        return WalkState::Quit;
                    }
                }
                Ok(None) => {}
                Err(error) => {
                    warnings.fetch_add(1, Ordering::Relaxed);
                    let _ = sender.send(SearchEvent::Warning {
                        query_id,
                        message: error.to_string(),
                        path: Some(entry.path().to_path_buf()),
                    });
                }
            }

            WalkState::Continue
        })
    });

    let stats = SearchStats {
        files_scanned: files_scanned.load(Ordering::Relaxed),
        files_matched: files_matched.load(Ordering::Relaxed),
        matches: matches.load(Ordering::Relaxed),
        warnings: warnings.load(Ordering::Relaxed),
        elapsed: start.elapsed(),
        truncated: truncated.load(Ordering::Relaxed),
    };

    let final_event = if cancel.load(Ordering::Relaxed) {
        SearchEvent::Cancelled { query_id }
    } else {
        SearchEvent::Finished { query_id, stats }
    };
    let _ = sender.send(final_event);
}

#[allow(dead_code)]
fn entry_path(entry: &DirEntry) -> &std::path::Path {
    entry.path()
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::sync::mpsc::RecvTimeoutError;
    use std::time::Duration;

    use tempfile::tempdir;

    use crate::{MatchMode, SearchEvent, SearchQuery, SearchSession};

    fn collect_events(session: SearchSession) -> Vec<SearchEvent> {
        let mut events = Vec::new();
        while let Ok(event) = session.events.recv_timeout(Duration::from_secs(5)) {
            let terminal = matches!(
                event,
                SearchEvent::Finished { .. }
                    | SearchEvent::Cancelled { .. }
                    | SearchEvent::Failed { .. }
            );
            events.push(event);
            if terminal {
                break;
            }
        }
        session.wait();
        events
    }

    #[test]
    fn searches_first_line_and_uppercase_extension() {
        let directory = tempdir().unwrap();
        fs::write(directory.path().join("FIRST.TXT"), "Needle\nsecond line\n").unwrap();

        let session =
            SearchSession::start(SearchQuery::new(directory.path().to_path_buf(), "needle"))
                .unwrap();
        let events = collect_events(session);
        let file = events
            .iter()
            .find_map(|event| match event {
                SearchEvent::FileMatches { file, .. } => Some(file),
                _ => None,
            })
            .expect("file match");

        assert_eq!(file.matches[0].line_number, 1);
        assert_eq!(file.matches[0].preview, "Needle");
    }

    #[test]
    fn whole_word_filters_prefixes() {
        let directory = tempdir().unwrap();
        fs::write(directory.path().join("words.txt"), "precompute\ncompute\n").unwrap();
        let query =
            SearchQuery::new(directory.path().to_path_buf(), "compute").with_whole_word(true);

        let session = SearchSession::start(query).unwrap();
        let events = collect_events(session);
        let file = events
            .iter()
            .find_map(|event| match event {
                SearchEvent::FileMatches { file, .. } => Some(file),
                _ => None,
            })
            .expect("file match");

        assert_eq!(file.matches.len(), 1);
        assert_eq!(file.matches[0].line_number, 2);
    }

    #[test]
    fn match_case_limits_results() {
        let directory = tempdir().unwrap();
        fs::write(directory.path().join("case.txt"), "Needle\nneedle\n").unwrap();
        let query =
            SearchQuery::new(directory.path().to_path_buf(), "needle").with_match_case(true);

        let session = SearchSession::start(query).unwrap();
        let events = collect_events(session);
        let file = events
            .iter()
            .find_map(|event| match event {
                SearchEvent::FileMatches { file, .. } => Some(file),
                _ => None,
            })
            .expect("file match");

        assert_eq!(file.matches.len(), 1);
        assert_eq!(file.matches[0].line_number, 2);
    }

    #[test]
    fn unicode_prefix_produces_character_column_and_utf8_spans() {
        let directory = tempdir().unwrap();
        fs::write(directory.path().join("unicode.txt"), "甲乙needle\n").unwrap();
        let session =
            SearchSession::start(SearchQuery::new(directory.path().to_path_buf(), "needle"))
                .unwrap();
        let events = collect_events(session);
        let file = events
            .iter()
            .find_map(|event| match event {
                SearchEvent::FileMatches { file, .. } => Some(file),
                _ => None,
            })
            .expect("file match");
        let matched = &file.matches[0];

        assert_eq!(matched.column_start, 3);
        assert_eq!(matched.byte_start, 6);
        assert_eq!(
            &matched.preview[matched.spans[0].start..matched.spans[0].end],
            "needle"
        );
    }

    #[test]
    fn invalid_regex_returns_before_worker_start() {
        let directory = tempdir().unwrap();
        let query = SearchQuery::new(directory.path().to_path_buf(), "(")
            .with_mode(crate::MatchMode::Regex);

        let Err(error) = SearchSession::start(query) else {
            panic!("invalid regex should fail before the search starts");
        };
        assert!(error.to_string().contains("invalid regular expression"));
    }

    #[test]
    fn include_and_exclude_rules_restrict_results() {
        let directory = tempdir().unwrap();
        fs::create_dir(directory.path().join("src")).unwrap();
        fs::create_dir(directory.path().join("target")).unwrap();
        fs::write(directory.path().join("src/lib.rs"), "needle\n").unwrap();
        fs::write(directory.path().join("target/generated.rs"), "needle\n").unwrap();
        fs::write(directory.path().join("notes.txt"), "needle\n").unwrap();
        let query = SearchQuery::new(directory.path().to_path_buf(), "needle")
            .with_include(Some("**/*.rs".into()))
            .with_exclude(Some("target/**".into()));

        let session = SearchSession::start(query).unwrap();
        let events = collect_events(session);
        let files = events
            .iter()
            .filter_map(|event| match event {
                SearchEvent::FileMatches { file, .. } => Some(file.relative_path.clone()),
                _ => None,
            })
            .collect::<Vec<_>>();

        assert_eq!(files, [PathBuf::from("src/lib.rs")]);
    }

    #[test]
    fn folder_include_covers_descendants_and_exclude_overrides_include() {
        // Arrange
        let directory = tempdir().unwrap();
        fs::create_dir_all(directory.path().join("src/nested")).unwrap();
        fs::create_dir_all(directory.path().join("docs")).unwrap();
        fs::write(directory.path().join("src/main.rs"), "needle\n").unwrap();
        fs::write(directory.path().join("src/nested/deep.rs"), "needle\n").unwrap();
        fs::write(directory.path().join("src/nested/keep.md"), "needle\n").unwrap();
        fs::write(directory.path().join("docs/guide.md"), "needle\n").unwrap();
        let run = |include: &str, exclude: &str| {
            let query = SearchQuery::new(directory.path().to_path_buf(), "needle")
                .with_include(Some(include.to_owned()))
                .with_exclude(Some(exclude.to_owned()));
            let events = collect_events(SearchSession::start(query).expect("start search"));
            let mut files = events
                .iter()
                .filter_map(|event| match event {
                    SearchEvent::FileMatches { file, .. } => Some(file.relative_path.clone()),
                    _ => None,
                })
                .collect::<Vec<_>>();
            files.sort();
            files
        };

        // Act & Assert: selecting a folder includes nested files; exact file exclusion wins.
        assert_eq!(
            run("src/**", "src/nested/keep.md"),
            [
                PathBuf::from("src/main.rs"),
                PathBuf::from("src/nested/deep.rs")
            ]
        );

        // Act & Assert: excluding a subfolder removes every descendant despite parent include.
        assert_eq!(
            run("src/**", "src/nested/**"),
            [PathBuf::from("src/main.rs")]
        );

        // Act & Assert: exclude always wins when the same folder is included and excluded.
        assert!(run("src/**", "src/**").is_empty());
    }

    #[test]
    fn comma_separated_include_rules_are_supported() {
        let directory = tempdir().unwrap();
        fs::write(directory.path().join("main.rs"), "needle\n").unwrap();
        fs::write(directory.path().join("Cargo.toml"), "needle\n").unwrap();
        fs::write(directory.path().join("notes.txt"), "needle\n").unwrap();
        let query = SearchQuery::new(directory.path().to_path_buf(), "needle")
            .with_include(Some("**/*.rs, **/*.toml".into()));

        let session = SearchSession::start(query).unwrap();
        let events = collect_events(session);
        let mut files = events
            .iter()
            .filter_map(|event| match event {
                SearchEvent::FileMatches { file, .. } => {
                    Some(file.relative_path.to_string_lossy().into_owned())
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        files.sort();

        assert_eq!(files, ["Cargo.toml", "main.rs"]);
    }

    #[test]
    fn binary_files_are_skipped() {
        let directory = tempdir().unwrap();
        fs::write(
            directory.path().join("binary.txt"),
            [b'n', b'e', b'e', b'd', b'l', b'e', 0, 1, 2],
        )
        .unwrap();
        let session =
            SearchSession::start(SearchQuery::new(directory.path().to_path_buf(), "needle"))
                .unwrap();
        let events = collect_events(session);

        assert!(
            !events
                .iter()
                .any(|event| matches!(event, SearchEvent::FileMatches { .. }))
        );
    }

    #[test]
    fn search_finishes_when_no_file_matches() {
        let directory = tempdir().unwrap();
        fs::write(directory.path().join("ok.txt"), "needle\n").unwrap();

        let session =
            SearchSession::start(SearchQuery::new(directory.path().to_path_buf(), "needle"))
                .unwrap();
        let events = collect_events(session);

        assert!(
            events
                .iter()
                .any(|event| matches!(event, SearchEvent::Finished { .. }))
        );
    }

    #[test]
    fn event_stream_ends_after_terminal_event() {
        let directory = tempdir().unwrap();
        fs::write(directory.path().join("empty.txt"), "nothing\n").unwrap();
        let session =
            SearchSession::start(SearchQuery::new(directory.path().to_path_buf(), "needle"))
                .unwrap();

        let mut terminal = false;
        loop {
            match session.events.recv_timeout(Duration::from_secs(5)) {
                Ok(SearchEvent::Finished { .. }) => {
                    terminal = true;
                    break;
                }
                Ok(_) => {}
                Err(RecvTimeoutError::Timeout) => panic!("search timed out"),
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        session.wait();
        assert!(terminal);
    }

    #[test]
    fn tokenized_search_matches_segmented_words_in_all_supported_languages() {
        let cases = [
            ("这里讨论中文，并且提供分词搜索能力", "中文分词"),
            ("繁體中文，也提供搜尋與功能", "繁體搜尋"),
            ("日本語の検索機能", "日本語検索"),
            ("local full text search", "full search"),
            ("la búsqueda rápida y española", "busqueda rapida"),
        ];

        for (text, pattern) in cases {
            let directory = tempdir().unwrap();
            fs::write(directory.path().join("multilingual.txt"), text).unwrap();
            let query = SearchQuery::new(directory.path().to_path_buf(), pattern)
                .with_mode(MatchMode::Tokenized);
            let events = collect_events(SearchSession::start(query).unwrap());

            assert!(
                events
                    .iter()
                    .any(|event| matches!(event, SearchEvent::FileMatches { .. })),
                "{pattern} should match {text}"
            );
        }
    }

    #[test]
    fn tokenized_search_requires_every_segmented_word() {
        let directory = tempdir().unwrap();
        fs::write(directory.path().join("partial.txt"), "alpha beta").unwrap();
        let query = SearchQuery::new(directory.path().to_path_buf(), "alpha gamma")
            .with_mode(MatchMode::Tokenized);
        let events = collect_events(SearchSession::start(query).unwrap());

        assert!(
            !events
                .iter()
                .any(|event| matches!(event, SearchEvent::FileMatches { .. }))
        );
    }

    #[test]
    fn tokenized_search_matches_segmented_words_across_lines() {
        let directory = tempdir().unwrap();
        fs::write(
            directory.path().join("spread.txt"),
            "alpha on the first line\nseparator\nbeta on the third line\n",
        )
        .unwrap();
        let query = SearchQuery::new(directory.path().to_path_buf(), "alpha beta")
            .with_mode(MatchMode::Tokenized);
        let events = collect_events(SearchSession::start(query).unwrap());
        let file = events
            .iter()
            .find_map(|event| match event {
                SearchEvent::FileMatches { file, .. } => Some(file),
                _ => None,
            })
            .expect("file match");

        assert_eq!(file.matches.len(), 2);
        assert_eq!(file.matches[0].line_number, 1);
        assert_eq!(file.matches[1].line_number, 3);
    }
}
