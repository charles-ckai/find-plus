use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::thread::JoinHandle;
use std::time::Duration;

use thiserror::Error;

use crate::model::{FileMatch, QueryId};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchStats {
    pub files_scanned: u64,
    pub files_matched: u64,
    pub matches: u64,
    pub warnings: u64,
    pub elapsed: Duration,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SearchEvent {
    Started {
        query_id: QueryId,
    },
    FileMatches {
        query_id: QueryId,
        file: FileMatch,
    },
    Warning {
        query_id: QueryId,
        message: String,
        path: Option<PathBuf>,
    },
    Finished {
        query_id: QueryId,
        stats: SearchStats,
    },
    Cancelled {
        query_id: QueryId,
    },
    Failed {
        query_id: QueryId,
        message: String,
    },
}

#[derive(Debug, Error)]
pub enum SearchError {
    #[error("search pattern must not be empty")]
    EmptyPattern,
    #[error("invalid regular expression: {0}")]
    InvalidRegex(#[from] regex::Error),
    #[error("invalid glob rule: {0}")]
    InvalidGlob(#[from] globset::Error),
    #[error("search root is not a readable directory: {0}")]
    InvalidRoot(PathBuf),
    #[error("could not start search worker: {0}")]
    Worker(#[from] std::io::Error),
}

pub struct SearchSession {
    pub query_id: QueryId,
    pub events: Receiver<SearchEvent>,
    cancel: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl SearchSession {
    pub(crate) fn new(
        query_id: QueryId,
        events: Receiver<SearchEvent>,
        cancel: Arc<AtomicBool>,
        worker: JoinHandle<()>,
    ) -> Self {
        Self {
            query_id,
            events,
            cancel,
            worker: Some(worker),
        }
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    pub fn wait(mut self) {
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
