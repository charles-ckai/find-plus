//! Searchable multi-select tree for workspace files and folders.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::sync::Arc;

use find_plus_core::{DiscoveredFile, escape_glob_literal};
use gpui_kit::base::StyledExt as _;
use gpui_kit::{
    AppContext as _, Context, Entity, Focusable as _, InteractiveElement as _, IntoElement,
    ParentElement, Render, SharedString, StatefulInteractiveElement as _, Styled, Subscription,
    Window,
    component::{
        Disableable, Icon, IconName, Sizable, VirtualListScrollHandle, WindowExt,
        button::{Button, ButtonVariants as _},
        checkbox::Checkbox,
        input::{Input, InputEvent, InputState},
        scroll::Scrollbar,
        v_virtual_list,
    },
    div,
    prelude::FluentBuilder as _,
    px, rems, size,
};

use crate::{i18n::tr, theme};

/// Number of selected scopes shown directly in the sidebar's single-line summary.
pub(crate) const INLINE_SCOPE_LIMIT: usize = 1;

/// A selected workspace file or folder used to build search include/exclude rules.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ScopeSelection {
    pub relative_path: String,
    pub is_directory: bool,
}

impl ScopeSelection {
    pub(crate) fn display_path(&self) -> String {
        if self.is_directory {
            format!("{}/", self.relative_path)
        } else {
            self.relative_path.clone()
        }
    }

    fn glob_rule(&self) -> String {
        let escaped = escape_glob_literal(&self.relative_path);
        if self.is_directory {
            format!("{escaped}/**")
        } else {
            escaped
        }
    }
}

#[derive(Debug, Clone)]
struct ScopeNode {
    relative_path: String,
    search_path: String,
    name: String,
    parent: Option<usize>,
    is_directory: bool,
    file_count: usize,
    extension: String,
    children: Vec<usize>,
}

impl ScopeNode {
    fn selection(&self) -> ScopeSelection {
        ScopeSelection {
            relative_path: self.relative_path.clone(),
            is_directory: self.is_directory,
        }
    }
}

/// Immutable workspace hierarchy displayed by the scope picker.
#[derive(Debug, Clone)]
pub(crate) struct ScopeTree {
    nodes: Vec<ScopeNode>,
    roots: Vec<usize>,
}

impl ScopeTree {
    fn visible_rows(&self, query: &str, expanded: &BTreeSet<String>) -> Vec<ScopeRow> {
        let visible = (!query.is_empty()).then(|| {
            let mut visible = BTreeSet::new();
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

    fn matching_expansion_paths(&self, query: &str) -> BTreeSet<String> {
        let mut paths = BTreeSet::new();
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
        expanded: &BTreeSet<String>,
        visible: Option<&BTreeSet<usize>>,
        rows: &mut Vec<ScopeRow>,
    ) {
        for &index in indices {
            if visible.is_some_and(|visible| !visible.contains(&index)) {
                continue;
            }
            let node = &self.nodes[index];
            let is_expanded = node.is_directory && expanded.contains(node.relative_path.as_str());
            rows.push(ScopeRow {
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
struct ScopeRow {
    node_index: usize,
    depth: usize,
    expanded: bool,
}

#[derive(Debug)]
struct PendingScopeNode {
    relative_path: String,
    name: String,
    sort_name: String,
    is_directory: bool,
    file_count: usize,
    extension: String,
}

/// Splits selected scopes into the single-line preview and the overflow count.
pub(crate) fn inline_scope_selection_summary(
    scopes: &[ScopeSelection],
) -> (&[ScopeSelection], usize) {
    let inline_count = scopes.len().min(INLINE_SCOPE_LIMIT);
    (
        &scopes[..inline_count],
        scopes.len().saturating_sub(inline_count),
    )
}

type ApplyScopeSelection = Rc<dyn Fn(Vec<ScopeSelection>, &mut Window, &mut gpui_kit::App)>;

/// Retained state for one open scope-picker dialog.
pub(crate) struct ScopePicker {
    description: SharedString,
    tree: Arc<ScopeTree>,
    filter: Entity<InputState>,
    rows: Arc<Vec<ScopeRow>>,
    expanded: BTreeSet<String>,
    selected: BTreeSet<ScopeSelection>,
    scroll_handle: VirtualListScrollHandle,
    on_apply: ApplyScopeSelection,
    _filter_subscription: Subscription,
}

impl ScopePicker {
    pub(crate) fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        description: impl Into<SharedString>,
        tree: ScopeTree,
        selected: Vec<ScopeSelection>,
        on_apply: impl Fn(Vec<ScopeSelection>, &mut Window, &mut gpui_kit::App) + 'static,
    ) -> Self {
        let tree = Arc::new(tree);
        let expanded = BTreeSet::new();
        let rows = Arc::new(tree.visible_rows("", &expanded));
        let filter =
            cx.new(|cx| InputState::new(window, cx).placeholder(tr!("scope.filter_placeholder")));
        let filter_subscription = cx.subscribe(&filter, |this, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                this.refresh_rows(cx);
                cx.notify();
            }
        });
        Self {
            description: description.into(),
            tree,
            filter,
            rows,
            expanded,
            selected: selected.into_iter().collect(),
            scroll_handle: VirtualListScrollHandle::new(),
            on_apply: Rc::new(on_apply),
            _filter_subscription: filter_subscription,
        }
    }

    pub(crate) fn focus_filter(&self, window: &mut Window, cx: &mut gpui_kit::App) {
        self.filter.focus_handle(cx).focus(window, cx);
    }

    pub(crate) fn commit(&self, window: &mut Window, cx: &mut gpui_kit::App) {
        (self.on_apply)(self.selected.iter().cloned().collect(), window, cx);
    }

    fn refresh_rows(&mut self, cx: &mut Context<Self>) {
        let query = self.filter.read(cx).value().trim().to_lowercase();
        if !query.is_empty() {
            self.expanded
                .extend(self.tree.matching_expansion_paths(&query));
        }
        self.rows = Arc::new(self.tree.visible_rows(&query, &self.expanded));
        self.scroll_handle
            .scroll_to_item(0, gpui_kit::ScrollStrategy::Top);
    }

    fn toggle_folder(&mut self, relative_path: &str, cx: &mut Context<Self>) {
        if !self.expanded.remove(relative_path) {
            self.expanded.insert(relative_path.to_owned());
        }
        let query = self.filter.read(cx).value().trim().to_lowercase();
        self.rows = Arc::new(self.tree.visible_rows(&query, &self.expanded));
        cx.notify();
    }

    fn set_selected(&mut self, selection: ScopeSelection, selected: bool, cx: &mut Context<Self>) {
        if selected {
            self.selected.insert(selection);
        } else {
            self.selected.remove(&selection);
        }
        cx.notify();
    }
}

impl Render for ScopePicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rem_size = window.rem_size();
        let row_width = rems(33.).to_pixels(rem_size);
        let entry_height = rems(2.75).to_pixels(rem_size);
        let row_sizes = Rc::new(
            self.rows
                .iter()
                .map(|_| size(row_width, entry_height))
                .collect::<Vec<_>>(),
        );
        let rows = self.rows.clone();
        let tree = self.tree.clone();
        let scroll_handle = self.scroll_handle.clone();
        let list_picker_handle = cx.entity().downgrade();
        let selected_count = self.selected.len();
        let selected_count_label = if selected_count == 1 {
            tr!("scope.selected_count_one")
        } else {
            tr!("scope.selected_count", count = selected_count)
        };
        let clear_handle = cx.entity().downgrade();
        let apply_handle = cx.entity().downgrade();

        div()
            .v_flex()
            .size_full()
            .h(rems(30.))
            .gap_3()
            .child(
                div()
                    .text_xs()
                    .text_color(theme::muted_foreground())
                    .child(self.description.clone()),
            )
            .child(
                Input::new(&self.filter)
                    .id("scope-picker-filter")
                    .aria_label(tr!("scope.filter_placeholder"))
                    .small()
                    .cleanable(true)
                    .prefix(Icon::new(IconName::Search).small())
                    .w_full(),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_hidden()
                    .rounded_lg()
                    .border_1()
                    .border_color(theme::panel_border())
                    .bg(theme::sidebar())
                    .when(rows.is_empty(), |this| {
                        this.child(
                            div()
                                .size_full()
                                .v_flex()
                                .items_center()
                                .justify_center()
                                .gap_2()
                                .text_color(theme::muted_foreground())
                                .child(Icon::new(IconName::Search).small())
                                .child(tr!("scope.empty")),
                        )
                    })
                    .when(!rows.is_empty(), |this| {
                        this.child(
                            v_virtual_list(
                                cx.entity(),
                                "scope-picker-list",
                                row_sizes,
                                move |picker, visible_range, _, _| {
                                    visible_range
                                        .map(|index| {
                                            let Some(row) = rows.get(index).copied() else {
                                                return div().into_any_element();
                                            };
                                            let Some(node) = tree.nodes.get(row.node_index) else {
                                                return div().into_any_element();
                                            };
                                            let selection = node.selection();
                                            let checked = picker.selected.contains(&selection);
                                            let indent =
                                                rems(0.75 + row.depth.min(12) as f32 * 1.25)
                                                    .to_pixels(rem_size);
                                            let detail = if node.is_directory {
                                                if node.file_count == 1 {
                                                    tr!("scope.file_count_one")
                                                } else {
                                                    tr!("scope.file_count", count = node.file_count)
                                                }
                                            } else {
                                                node.extension.clone()
                                            };
                                            let node_icon = if node.is_directory {
                                                if row.expanded {
                                                    IconName::FolderOpen
                                                } else {
                                                    IconName::Folder
                                                }
                                            } else {
                                                IconName::File
                                            };
                                            let expand_label = if row.expanded {
                                                tr!("scope.collapse_folder")
                                            } else {
                                                tr!("scope.expand_folder")
                                            };
                                            let toggle_picker = list_picker_handle.clone();
                                            let toggle_path = node.relative_path.clone();
                                            let select_picker = list_picker_handle.clone();
                                            let selection_for_toggle = selection.clone();
                                            let full_path = node.relative_path.clone();
                                            let node_name = node.name.clone();

                                            div()
                                                .id(format!(
                                                    "scope-picker-row-{}",
                                                    node.relative_path
                                                ))
                                                .w_full()
                                                .h(entry_height)
                                                .pl(indent)
                                                .pr_2()
                                                .h_flex()
                                                .items_center()
                                                .gap_1()
                                                .when(checked, |this| {
                                                    this.bg(theme::selected_row())
                                                })
                                                .when(!checked, |this| {
                                                    this.hover(|hovered| hovered.bg(theme::hover()))
                                                })
                                                .child(if node.is_directory {
                                                    Button::new(format!(
                                                        "scope-picker-toggle-{}",
                                                        node.relative_path
                                                    ))
                                                    .ghost()
                                                    .xsmall()
                                                    .icon(if row.expanded {
                                                        IconName::ChevronDown
                                                    } else {
                                                        IconName::ChevronRight
                                                    })
                                                    .accessibility_label(expand_label.clone())
                                                    .tooltip(expand_label)
                                                    .on_click(move |_, _, cx| {
                                                        let _ =
                                                            toggle_picker.update(cx, |this, cx| {
                                                                this.toggle_folder(
                                                                    &toggle_path,
                                                                    cx,
                                                                );
                                                            });
                                                    })
                                                    .into_any_element()
                                                } else {
                                                    div()
                                                        .size_5()
                                                        .flex_shrink_0()
                                                        .into_any_element()
                                                })
                                                .child(
                                                    Checkbox::new(format!(
                                                        "scope-picker-entry-{}",
                                                        node.relative_path
                                                    ))
                                                    .flex_1()
                                                    .min_w_0()
                                                    .checked(checked)
                                                    .accessibility_label(full_path.clone())
                                                    .tooltip(full_path)
                                                    .on_change(move |value, _, cx| {
                                                        let _ =
                                                            select_picker.update(cx, |this, cx| {
                                                                this.set_selected(
                                                                    selection_for_toggle.clone(),
                                                                    *value,
                                                                    cx,
                                                                );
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
                                                                Icon::new(node_icon)
                                                                    .xsmall()
                                                                    .text_color(
                                                                        theme::muted_foreground(),
                                                                    ),
                                                            )
                                                            .child(
                                                                div()
                                                                    .min_w_0()
                                                                    .flex_1()
                                                                    .truncate()
                                                                    .text_sm()
                                                                    .text_color(theme::foreground())
                                                                    .child(node_name),
                                                            )
                                                            .child(
                                                                div()
                                                                    .flex_shrink_0()
                                                                    .text_xs()
                                                                    .text_color(
                                                                        theme::muted_foreground(),
                                                                    )
                                                                    .child(detail),
                                                            ),
                                                    ),
                                                )
                                                .into_any_element()
                                        })
                                        .collect::<Vec<_>>()
                                },
                            )
                            .track_scroll(&scroll_handle),
                        )
                        .child(Scrollbar::vertical(&scroll_handle))
                    }),
            )
            .child(
                div()
                    .v_flex()
                    .gap_2()
                    .child(
                        div()
                            .id("scope-picker-selected-count")
                            .aria_label(selected_count_label.clone())
                            .text_xs()
                            .text_color(theme::muted_foreground())
                            .child(selected_count_label),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .w_full()
                            .gap_2()
                            .child(
                                Button::new("scope-picker-clear")
                                    .ghost()
                                    .small()
                                    .label(tr!("scope.clear_selected"))
                                    .disabled(selected_count == 0)
                                    .on_click(move |_, _, cx| {
                                        let _ = clear_handle.update(cx, |this, cx| {
                                            this.selected.clear();
                                            cx.notify();
                                        });
                                    }),
                            )
                            .child(
                                div()
                                    .h_flex()
                                    .gap_2()
                                    .child(
                                        Button::new("scope-picker-cancel")
                                            .ghost()
                                            .small()
                                            .label(tr!("common.cancel"))
                                            .on_click(|_, window, cx| {
                                                window.close_dialog(cx);
                                            }),
                                    )
                                    .child(
                                        Button::new("scope-picker-apply")
                                            .primary()
                                            .small()
                                            .label(tr!("scope.apply"))
                                            .on_click(move |_, window, cx| {
                                                let _ = apply_handle.update(cx, |this, cx| {
                                                    this.commit(window, cx);
                                                });
                                                window.close_dialog(cx);
                                            }),
                                    ),
                            ),
                    ),
            )
    }
}

/// Builds the recursive workspace folder and supported-file hierarchy.
pub(crate) fn workspace_scope_tree(files: &[DiscoveredFile]) -> ScopeTree {
    let mut directory_counts = BTreeMap::<String, usize>::new();
    let mut children_by_parent = BTreeMap::<String, Vec<PendingScopeNode>>::new();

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
            .push(PendingScopeNode {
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
            .push(PendingScopeNode {
                sort_name: name.to_lowercase(),
                name,
                relative_path,
                is_directory: true,
                file_count,
                extension: String::new(),
            });
    }

    let mut nodes = Vec::new();
    let roots = push_scope_nodes("", None, &mut children_by_parent, &mut nodes);
    ScopeTree { nodes, roots }
}

fn push_scope_nodes(
    parent_path: &str,
    parent: Option<usize>,
    children_by_parent: &mut BTreeMap<String, Vec<PendingScopeNode>>,
    nodes: &mut Vec<ScopeNode>,
) -> Vec<usize> {
    let Some(mut children) = children_by_parent.remove(parent_path) else {
        return Vec::new();
    };
    sort_pending_scope_nodes(&mut children);

    let mut indices = Vec::with_capacity(children.len());
    for child in children {
        let index = nodes.len();
        let full_path = child.relative_path;
        let is_directory = child.is_directory;
        let search_path = full_path.to_lowercase();
        nodes.push(ScopeNode {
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
            let nested = push_scope_nodes(&full_path, Some(index), children_by_parent, nodes);
            nodes[index].children = nested;
        }
        indices.push(index);
    }
    indices
}

fn sort_pending_scope_nodes(nodes: &mut [PendingScopeNode]) {
    nodes.sort_by(|left, right| {
        right
            .is_directory
            .cmp(&left.is_directory)
            .then_with(|| left.sort_name.cmp(&right.sort_name))
            .then_with(|| left.name.cmp(&right.name))
            .then_with(|| left.relative_path.cmp(&right.relative_path))
    });
}

/// Merges hand-written glob rules with selected files and folders.
pub(crate) fn combine_search_rules(
    manual: Option<String>,
    scopes: &[ScopeSelection],
) -> Option<String> {
    let mut rules = Vec::new();
    if let Some(manual) = manual {
        let manual = manual.trim();
        if !manual.is_empty() {
            rules.push(manual.to_owned());
        }
    }
    rules.extend(scopes.iter().map(ScopeSelection::glob_rule));
    (!rules.is_empty()).then(|| rules.join(", "))
}

fn normalize_relative_path(path: &std::path::Path) -> String {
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

fn file_extension_label(path: &std::path::Path) -> String {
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

    fn fixture_tree() -> (tempfile::TempDir, ScopeTree) {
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
        (directory, workspace_scope_tree(&files))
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
    fn scope_tree_filter_reveals_nested_matches_and_ancestors() {
        let (_directory, tree) = fixture_tree();
        let mut expanded = BTreeSet::new();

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

    #[test]
    fn thirty_selected_scopes_keep_one_inline_preview_and_report_overflow() {
        let scopes = (0..30)
            .map(|index| ScopeSelection {
                relative_path: format!("src/file-{index:02}.rs"),
                is_directory: false,
            })
            .collect::<Vec<_>>();

        let (inline, overflow) = inline_scope_selection_summary(&scopes);

        assert_eq!(inline.len(), 1);
        assert_eq!(overflow, 29);
        assert_eq!(inline[0], scopes[0]);
    }

    #[test]
    fn scope_selections_merge_with_manual_patterns_as_escaped_globs() {
        let rules = combine_search_rules(
            Some("**/*.rs".to_owned()),
            &[
                ScopeSelection {
                    relative_path: "src".to_owned(),
                    is_directory: true,
                },
                ScopeSelection {
                    relative_path: "notes, final?.txt".to_owned(),
                    is_directory: false,
                },
            ],
        )
        .expect("combined rules");

        assert_eq!(rules, "**/*.rs, src/**, notes[,] final[?].txt");
    }
}
