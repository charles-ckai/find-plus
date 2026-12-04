//! Read-only workspace file discovery for the explorer.

use std::path::{Path, PathBuf};

use ignore::WalkBuilder;
use thiserror::Error;

use crate::formats::{FormatFamily, FormatRegistry};
use crate::model::ViewerKind;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredFile {
    pub path: PathBuf,
    pub relative_path: PathBuf,
    pub viewer: ViewerKind,
    pub family: FormatFamily,
}

#[derive(Debug, Error)]
pub enum DiscoveryError {
    #[error("workspace root is not a directory: {0}")]
    InvalidRoot(PathBuf),
    #[error("directory traversal failed: {0}")]
    Walk(String),
}

/// Lists supported regular files without reading their contents.
pub fn discover_supported_files(
    root: &Path,
    limit: usize,
) -> Result<Vec<DiscoveredFile>, DiscoveryError> {
    if !root.is_dir() {
        return Err(DiscoveryError::InvalidRoot(root.to_path_buf()));
    }
    let mut files = Vec::new();
    let walker = WalkBuilder::new(root)
        .hidden(false)
        .parents(false)
        .ignore(true)
        .git_global(true)
        .git_ignore(true)
        .git_exclude(true)
        .follow_links(false)
        .build();
    for entry in walker {
        if files.len() >= limit {
            break;
        }
        let entry = entry.map_err(|error| DiscoveryError::Walk(error.to_string()))?;
        if !entry
            .file_type()
            .is_some_and(|file_type| file_type.is_file())
        {
            continue;
        }
        let Some(info) = FormatRegistry.classify(entry.path()) else {
            continue;
        };
        let relative_path = entry
            .path()
            .strip_prefix(root)
            .map_err(|error| DiscoveryError::Walk(error.to_string()))?
            .to_path_buf();
        files.push(DiscoveredFile {
            path: entry.path().to_path_buf(),
            relative_path,
            viewer: info.viewer,
            family: info.family,
        });
    }
    files.sort_by(|left, right| left.relative_path.cmp(&right.relative_path));
    Ok(files)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::tempdir;

    use super::*;

    #[test]
    fn explorer_discovery_includes_supported_formats_only() {
        let directory = tempdir().expect("workspace");
        fs::write(directory.path().join("main.rs"), "fn main() {}").expect("source");
        fs::write(directory.path().join("README"), "read me").expect("readme");
        fs::write(directory.path().join("image.unknown"), "skip").expect("unknown");

        let files = discover_supported_files(directory.path(), 20).expect("discover");

        assert_eq!(files.len(), 2);
        assert!(
            files
                .iter()
                .any(|file| file.relative_path == Path::new("main.rs"))
        );
        assert!(
            files
                .iter()
                .any(|file| file.relative_path == Path::new("README"))
        );
    }
}
