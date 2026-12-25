//! Shared folder and file hierarchy for workspace-scoped views.

use std::collections::BTreeMap;
use std::path::Path;

use find_plus_core::DiscoveredFile;

#[derive(Debug, Clone)]
pub(crate) struct WorkspaceTreeNode {
    pub(crate) relative_path: String,
    search_path: String,
    pub(crate) name: String,
    parent: Option<usize>,
    pub(crate) is_directory: bool,
    pub(crate) file_count: usize,
    pub(crate) extension: String,
    pub(crate) children: Vec<usize>,
}

/// Immutable workspace hierarchy displayed by the explorer and scope picker.
#[derive(Debug, Clone)]
pub(crate) struct WorkspaceTree {
    pub(crate) nodes: Vec<WorkspaceTreeNode>,
    pub(crate) roots: Vec<usize>,
}

impl WorkspaceTree {
    pub(crate) fn visible_rows(
        &self,
        query: &str,
        expanded: &std::collections::BTreeSet<String>,
    ) -> Vec<WorkspaceTreeRow> {
        let visible = (!query.is_empty()).then(|| {
            let mut visible = std::collections::BTreeSet::new();
            for (index, node) in self.nodes.iter().enumerate() {
                if !node.search_path.contains(query) {
                    continue;
                }
                let mut current = Some(index);
                while let Some(node_index) = current {
                    visible.insert(node_index);
                    current = self.nodes[node_index].parent;
                }
            }
            visible
        });

        let mut rows = Vec::new();
        self.collect_rows(&self.roots, 0, expanded, visible.as_ref(), &mut rows);
        rows
    }

    pub(crate) fn matching_expansion_paths(
        &self,
        query: &str,
    ) -> std::collections::BTreeSet<String> {
        let mut paths = std::collections::BTreeSet::new();
        if query.is_empty() {
            return paths;
        }

        for (index, node) in self.nodes.iter().enumerate() {
            if !node.search_path.contains(query) {
                continue;
            }
            let mut current = Some(index);
            while let Some(node_index) = current {
                let node = &self.nodes[node_index];
                if node.is_directory {
                    paths.insert(node.relative_path.clone());
                }
                current = node.parent;
            }
        }
        paths
    }

    fn collect_rows(
        &self,
        indices: &[usize],
        depth: usize,
        expanded: &std::collections::BTreeSet<String>,
        visible: Option<&std::collections::BTreeSet<usize>>,
        rows: &mut Vec<WorkspaceTreeRow>,
    ) {
        for &index in indices {
            if visible.is_some_and(|visible| !visible.contains(&index)) {
                continue;
            }
            let node = &self.nodes[index];
            let is_expanded = node.is_directory && expanded.contains(node.relative_path.as_str());
            rows.push(WorkspaceTreeRow {
                node_index: index,
                depth,
                expanded: is_expanded,
            });
            if is_expanded {
                self.collect_rows(&node.children, depth + 1, expanded, visible, rows);
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct WorkspaceTreeRow {
    pub(crate) node_index: usize,
    pub(crate) depth: usize,
    pub(crate) expanded: bool,
}

#[derive(Debug)]
struct PendingWorkspaceNode {
    relative_path: String,
    name: String,
    sort_name: String,
    is_directory: bool,
    file_count: usize,
    extension: String,
}

/// Builds the recursive folder and supported-file hierarchy for a workspace.
pub(crate) fn workspace_tree(files: &[DiscoveredFile]) -> WorkspaceTree {
    let mut directory_counts = BTreeMap::<String, usize>::new();
    let mut children_by_parent = BTreeMap::<String, Vec<PendingWorkspaceNode>>::new();

    for file in files {
        let relative_path = normalize_relative_path(&file.relative_path);
        if relative_path.is_empty() {
            continue;
        }
        let segments = relative_path.split('/').collect::<Vec<_>>();
        for end in 1..segments.len() {
            *directory_counts
                .entry(segments[..end].join("/"))
                .or_default() += 1;
        }
        let (name, parent_path) = split_relative_path(&relative_path);
        children_by_parent
            .entry(parent_path)
            .or_default()
            .push(PendingWorkspaceNode {
                sort_name: name.to_lowercase(),
                name,
                relative_path,
                is_directory: false,
                file_count: 0,
                extension: file_extension_label(&file.relative_path),
            });
    }

    for (relative_path, file_count) in directory_counts {
        let (name, parent_path) = split_relative_path(&relative_path);
        children_by_parent
            .entry(parent_path)
            .or_default()
            .push(PendingWorkspaceNode {
                sort_name: name.to_lowercase(),
                name,
                relative_path,
                is_directory: true,
                file_count,
                extension: String::new(),
            });
    }

    let mut nodes = Vec::new();
    let roots = push_workspace_nodes("", None, &mut children_by_parent, &mut nodes);
    WorkspaceTree { nodes, roots }
}

fn push_workspace_nodes(
    parent_path: &str,
    parent: Option<usize>,
    children_by_parent: &mut BTreeMap<String, Vec<PendingWorkspaceNode>>,
    nodes: &mut Vec<WorkspaceTreeNode>,
) -> Vec<usize> {
    let Some(mut children) = children_by_parent.remove(parent_path) else {
        return Vec::new();
    };
    sort_pending_workspace_nodes(&mut children);

    let mut indices = Vec::with_capacity(children.len());
    for child in children {
        let index = nodes.len();
        let full_path = child.relative_path;
        let is_directory = child.is_directory;
        let search_path = full_path.to_lowercase();
        nodes.push(WorkspaceTreeNode {
            relative_path: full_path.clone(),
            search_path,
            name: child.name,
            parent,
            is_directory,
            file_count: child.file_count,
            extension: child.extension,
            children: Vec::new(),
        });
        if is_directory {
            let nested = push_workspace_nodes(&full_path, Some(index), children_by_parent, nodes);
            nodes[index].children = nested;
        }
        indices.push(index);
    }
    indices
}

fn sort_pending_workspace_nodes(nodes: &mut [PendingWorkspaceNode]) {
    nodes.sort_by(|left, right| {
        right
            .is_directory
            .cmp(&left.is_directory)
            .then_with(|| left.sort_name.cmp(&right.sort_name))
            .then_with(|| left.name.cmp(&right.name))
            .then_with(|| left.relative_path.cmp(&right.relative_path))
    });
}

pub(crate) fn normalize_relative_path(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "/")
        .trim_start_matches("./")
        .trim_matches('/')
        .to_owned()
}

fn split_relative_path(path: &str) -> (String, String) {
    path.rsplit_once('/').map_or_else(
        || (path.to_owned(), String::new()),
        |(parent, name)| (name.to_owned(), parent.to_owned()),
    )
}

fn file_extension_label(path: &Path) -> String {
    let path = normalize_relative_path(path);
    let name = path.rsplit('/').next().unwrap_or(&path);
    name.rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_uppercase())
        .filter(|extension| !extension.is_empty())
        .unwrap_or_else(|| "FILE".to_owned())
}

#[cfg(test)]
mod tests {
    use tempfile::tempdir;

    use super::*;

    fn fixture_tree() -> (tempfile::TempDir, WorkspaceTree) {
        let directory = tempdir().expect("workspace");
        std::fs::create_dir_all(directory.path().join("src/nested")).expect("source folders");
        std::fs::create_dir_all(directory.path().join("docs")).expect("docs folder");
        std::fs::create_dir_all(directory.path().join("tests")).expect("tests folder");
        std::fs::write(directory.path().join("README.md"), "root").expect("root file");
        std::fs::write(directory.path().join("docs/guide.md"), "guide").expect("docs file");
        std::fs::write(directory.path().join("src/main.rs"), "main").expect("source file");
        std::fs::write(directory.path().join("src/nested/lib.rs"), "lib").expect("nested file");
        std::fs::write(directory.path().join("tests/spec.rs"), "spec").expect("tests file");
        let files =
            find_plus_core::discover_supported_files(directory.path(), 100).expect("discover");
        (directory, workspace_tree(&files))
    }

    #[test]
    fn workspace_tree_nests_folders_before_files_with_recursive_counts() {
        let (_directory, tree) = fixture_tree();

        let roots = tree
            .roots
            .iter()
            .map(|&index| {
                let node = &tree.nodes[index];
                (node.name.as_str(), node.is_directory, node.file_count)
            })
            .collect::<Vec<_>>();
        assert_eq!(
            roots,
            [
                ("docs", true, 1),
                ("src", true, 2),
                ("tests", true, 1),
                ("README.md", false, 0),
            ]
        );

        let src_index = tree
            .roots
            .iter()
            .copied()
            .find(|&index| tree.nodes[index].name == "src")
            .expect("src root");
        let src_children = tree.nodes[src_index]
            .children
            .iter()
            .map(|&index| {
                let node = &tree.nodes[index];
                (node.name.as_str(), node.is_directory, node.file_count)
            })
            .collect::<Vec<_>>();
        assert_eq!(src_children, [("nested", true, 1), ("main.rs", false, 0)]);

        let nested_index = tree.nodes[src_index]
            .children
            .iter()
            .copied()
            .find(|&index| tree.nodes[index].name == "nested")
            .expect("nested folder");
        let nested_children = tree.nodes[nested_index]
            .children
            .iter()
            .map(|&index| tree.nodes[index].name.as_str())
            .collect::<Vec<_>>();
        assert_eq!(nested_children, ["lib.rs"]);
    }

    #[test]
    fn workspace_tree_filter_reveals_nested_matches_and_ancestors() {
        let (_directory, tree) = fixture_tree();
        let mut expanded = std::collections::BTreeSet::new();

        let rows = tree.visible_rows("", &expanded);
        assert_eq!(
            rows.iter()
                .map(|row| tree.nodes[row.node_index].relative_path.as_str())
                .collect::<Vec<_>>(),
            ["docs", "src", "tests", "README.md"]
        );
        assert!(rows.iter().all(|row| row.depth == 0));

        expanded.insert("src".to_owned());
        let rows = tree.visible_rows("", &expanded);
        assert_eq!(
            rows.iter()
                .map(|row| tree.nodes[row.node_index].relative_path.as_str())
                .collect::<Vec<_>>(),
            [
                "docs",
                "src",
                "src/nested",
                "src/main.rs",
                "tests",
                "README.md"
            ]
        );
        assert_eq!(
            rows.iter().map(|row| row.depth).collect::<Vec<_>>(),
            [0, 0, 1, 1, 0, 0]
        );

        expanded.extend(tree.matching_expansion_paths("lib"));
        let rows = tree.visible_rows("lib", &expanded);
        assert_eq!(
            rows.iter()
                .map(|row| tree.nodes[row.node_index].relative_path.as_str())
                .collect::<Vec<_>>(),
            ["src", "src/nested", "src/nested/lib.rs"]
        );
        assert_eq!(
            rows.iter().map(|row| row.depth).collect::<Vec<_>>(),
            [0, 1, 2]
        );

        assert!(tree.visible_rows("missing", &expanded).is_empty());
    }
}
