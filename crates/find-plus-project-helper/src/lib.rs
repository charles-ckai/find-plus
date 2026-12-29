//! Isolated Microsoft Project extraction for the closed-source find+ client.
//!
//! This crate links the LGPL `mpxj-rs` parser and is distributed as a separate
//! executable. The main application consumes only the emitted TSV, so the LGPL
//! library remains outside the proprietary process boundary.

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

use mpxj::mpp::mpp_reader::MPPReader;
use thiserror::Error;

/// Failure while reading or serializing a Microsoft Project file.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum ExtractionError {
    /// The project file could not be opened.
    #[error("could not read {path}: {source}")]
    Read {
        /// Path supplied to the helper.
        path: PathBuf,
        /// Underlying filesystem error.
        #[source]
        source: std::io::Error,
    },

    /// The project parser rejected the file.
    #[error("could not parse {path}: {message}")]
    Parse {
        /// Path supplied to the helper.
        path: PathBuf,
        /// Parser diagnostic.
        message: String,
    },

    /// The file did not contain any tasks.
    #[error("project file contains no readable tasks")]
    NoTasks,

    /// The table could not be written to standard output.
    #[error("could not write project table: {0}")]
    Output(#[from] std::io::Error),
}

/// Writes one task table row per Project task.
///
/// # Errors
///
/// Returns [`ExtractionError`] when the file cannot be opened or parsed, when
/// it contains no tasks, or when the output stream fails.
pub fn write_project_tsv<W: Write>(path: &Path, output: &mut W) -> Result<(), ExtractionError> {
    let mut file = File::open(path).map_err(|source| ExtractionError::Read {
        path: path.to_path_buf(),
        source,
    })?;
    let reader = MPPReader::new();
    let project = reader
        .read_stream(&mut file)
        .map_err(|error| ExtractionError::Parse {
            path: path.to_path_buf(),
            message: error.to_string(),
        })?;
    let project = project
        .try_borrow()
        .map_err(|error| ExtractionError::Parse {
            path: path.to_path_buf(),
            message: error.to_string(),
        })?;

    let mut task_count = 0usize;
    writeln!(output, "ID\tOutline\tName\tStart\tFinish\tComplete\tWBS")?;
    for task in project.get_tasks().iter() {
        let task = task.try_borrow().map_err(|error| ExtractionError::Parse {
            path: path.to_path_buf(),
            message: error.to_string(),
        })?;
        writeln!(
            output,
            "{}\t{}\t{}\t{}\t{}\t{}\t{}",
            task.get_id()
                .map_or_else(String::new, |value| value.to_string()),
            task.get_outline_level()
                .map_or_else(String::new, |value| value.to_string()),
            task.get_name().as_deref().unwrap_or_default(),
            task.get_start()
                .map_or_else(String::new, |value| value.to_string()),
            task.get_finish()
                .map_or_else(String::new, |value| value.to_string()),
            task.get_percentage_complete()
                .map_or_else(String::new, |value| value.to_string()),
            task.get_wbs().as_deref().unwrap_or_default(),
        )?;
        task_count += 1;
    }

    if task_count == 0 {
        return Err(ExtractionError::NoTasks);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_project_bytes_return_parse_error() {
        let directory = tempfile::tempdir().expect("test directory");
        let path = directory.path().join("invalid.mpp");
        std::fs::write(&path, b"not a project").expect("write fixture");
        let mut output = Vec::new();

        let error = write_project_tsv(&path, &mut output).expect_err("invalid input must fail");

        assert!(matches!(error, ExtractionError::Parse { .. }));
        assert!(output.is_empty());
    }
}
