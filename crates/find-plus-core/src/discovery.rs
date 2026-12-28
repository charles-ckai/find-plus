//! Read-only workspace file discovery for the explorer.

use std::path::{Component, Path, PathBuf};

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

/// One immediate child discovered under a workspace directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiscoveredDirectoryEntry {
    Directory {
        path: PathBuf,
        relative_path: PathBuf,
    },
    File(DiscoveredFile),
}

impl DiscoveredDirectoryEntry {
    pub fn path(&self) -> &Path {
        match self {
            Self::Directory { path, .. } => path,
            Self::File(file) => &file.path,
        }
    }

    pub fn relative_path(&self) -> &Path {
        match self {
            Self::Directory { relative_path, .. } => relative_path,
            Self::File(file) => &file.relative_path,
        }
    }

    pub const fn is_directory(&self) -> bool {
        matches!(self, Self::Directory { .. })
    }
}

#[derive(Debug, Error)]
pub enum DiscoveryError {
    #[error("workspace root is not a directory: {0}")]
    InvalidRoot(PathBuf),
    #[error("workspace directory is invalid: {0}")]
    InvalidDirectory(PathBuf),
    #[error("directory traversal failed: {0}")]
    Walk(String),
}

/// Lists immediate folders and supported regular files without descending into child folders.
pub fn discover_directory_entries(
    root: &Path,
    relative_directory: &Path,
) -> Result<Vec<DiscoveredDirectoryEntry>, DiscoveryError> {
    if !root.is_dir() {
        return Err(DiscoveryError::InvalidRoot(root.to_path_buf()));
    }
    if relative_directory
        .components()
        .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err(DiscoveryError::InvalidDirectory(
            relative_directory.to_path_buf(),
        ));
    }
    let directory = root.join(relative_directory);
    if !directory.is_dir() {
        return Err(DiscoveryError::InvalidDirectory(
            relative_directory.to_path_buf(),
        ));
    }

    let mut entries = Vec::new();
    let walker = WalkBuilder::new(&directory)
        .hidden(false)
        .parents(!relative_directory.as_os_str().is_empty())
        .ignore(true)
        .git_global(true)
        .git_ignore(true)
        .git_exclude(true)
        .follow_links(false)
        .min_depth(Some(1))
        .max_depth(Some(1))
        .build();
    for entry in walker {
        let entry = entry.map_err(|error| DiscoveryError::Walk(error.to_string()))?;
        let Some(file_type) = entry.file_type() else {
            continue;
        };
        let relative_path = entry
            .path()
            .strip_prefix(root)
            .map_err(|error| DiscoveryError::Walk(error.to_string()))?
            .to_path_buf();
        if file_type.is_dir() {
            entries.push(DiscoveredDirectoryEntry::Directory {
                path: entry.path().to_path_buf(),
                relative_path,
            });
        } else if file_type.is_file()
            && let Some(info) = FormatRegistry.classify(entry.path())
        {
            entries.push(DiscoveredDirectoryEntry::File(DiscoveredFile {
                path: entry.path().to_path_buf(),
                relative_path,
                viewer: info.viewer,
                family: info.family,
            }));
        }
    }
    entries.sort_by_cached_key(|entry| {
        let name = entry
            .relative_path()
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let sort_name = name.to_lowercase();
        (!entry.is_directory(), sort_name, name)
    });
    Ok(entries)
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

    #[test]
    fn directory_discovery_reads_only_the_requested_level() {
        // Arrange
        let directory = tempdir().expect("workspace");
        fs::create_dir_all(directory.path().join("nested/deep")).expect("nested folders");
        fs::create_dir(directory.path().join("empty")).expect("empty folder");
        fs::write(directory.path().join("root.txt"), "root").expect("root file");
        fs::write(directory.path().join("nested/child.txt"), "child").expect("child file");
        fs::write(
            directory.path().join("nested/deep/grandchild.txt"),
            "grandchild",
        )
        .expect("grandchild file");
        fs::write(directory.path().join("image.unknown"), "unsupported").expect("unknown file");

        // Act
        let root_entries =
            discover_directory_entries(directory.path(), Path::new("")).expect("root entries");
        let nested_entries = discover_directory_entries(directory.path(), Path::new("nested"))
            .expect("nested entries");
        let deep_entries = discover_directory_entries(directory.path(), Path::new("nested/deep"))
            .expect("deep entries");

        // Assert
        assert_eq!(
            root_entries
                .iter()
                .map(|entry| entry.relative_path())
                .collect::<Vec<_>>(),
            [
                Path::new("empty"),
                Path::new("nested"),
                Path::new("root.txt")
            ]
        );
        assert!(root_entries[0].is_directory());
        assert!(root_entries[1].is_directory());
        assert!(!root_entries[2].is_directory());
        assert_eq!(
            nested_entries
                .iter()
                .map(|entry| entry.relative_path())
                .collect::<Vec<_>>(),
            [Path::new("nested/deep"), Path::new("nested/child.txt")]
        );
        assert_eq!(
            deep_entries
                .iter()
                .map(|entry| entry.relative_path())
                .collect::<Vec<_>>(),
            [Path::new("nested/deep/grandchild.txt")]
        );
    }

    #[test]
    fn directory_discovery_rejects_parent_traversal() {
        // Arrange
        let directory = tempdir().expect("workspace");

        // Act
        let result = discover_directory_entries(directory.path(), Path::new("../outside"));

        // Assert
        assert!(matches!(result, Err(DiscoveryError::InvalidDirectory(_))));
    }
}
