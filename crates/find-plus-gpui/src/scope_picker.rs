//! Searchable multi-select tree for workspace files and folders.

use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::Arc;

use find_plus_core::escape_glob_literal;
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

use crate::{
    i18n::tr,
    theme,
    workspace_tree::{WorkspaceTree, WorkspaceTreeNode, WorkspaceTreeRow},
};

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

fn scope_selection(node: &WorkspaceTreeNode) -> ScopeSelection {
    ScopeSelection {
        relative_path: node.relative_path.clone(),
        is_directory: node.is_directory,
    }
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
    tree: Arc<WorkspaceTree>,
    filter: Entity<InputState>,
    rows: Arc<Vec<WorkspaceTreeRow>>,
    expanded: BTreeSet<String>,
    selected: BTreeSet<ScopeSelection>,
    scroll_handle: VirtualListScrollHandle,
    rows_generation: u64,
    on_apply: ApplyScopeSelection,
    _filter_subscription: Subscription,
}

impl ScopePicker {
    pub(crate) fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        description: impl Into<SharedString>,
        tree: WorkspaceTree,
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
                this.schedule_rows_refresh(cx);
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
            rows_generation: 0,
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

    fn schedule_rows_refresh(&mut self, cx: &mut Context<Self>) {
        let generation = self.rows_generation.wrapping_add(1);
        self.rows_generation = generation;
        let query = self.filter.read(cx).value().trim().to_lowercase();
        let tree = Arc::clone(&self.tree);
        let expanded = self.expanded.clone();
        let workspace = cx.entity().downgrade();
        cx.spawn(async move |_, cx| {
            let (expanded, rows) = cx
                .background_executor()
                .spawn(async move {
                    let mut expanded = expanded;
                    if !query.is_empty() {
                        expanded.extend(tree.matching_expansion_paths(&query));
                    }
                    let rows = tree.visible_rows(&query, &expanded);
                    (expanded, rows)
                })
                .await;
            let _ = workspace.update(cx, |this, cx| {
                if this.rows_generation != generation {
                    return;
                }
                this.expanded = expanded;
                this.rows = Arc::new(rows);
                this.scroll_handle
                    .scroll_to_item(0, gpui_kit::ScrollStrategy::Top);
                cx.notify();
            });
        })
        .detach();
    }

    fn toggle_folder(&mut self, relative_path: &str, cx: &mut Context<Self>) {
        if !self.expanded.remove(relative_path) {
            self.expanded.insert(relative_path.to_owned());
        }
        let query = self.filter.read(cx).value().trim().to_lowercase();
        if query.is_empty() {
            self.rows_generation = self.rows_generation.wrapping_add(1);
            self.rows = Arc::new(self.tree.visible_rows("", &self.expanded));
        } else {
            self.schedule_rows_refresh(cx);
        }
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
                                            let selection = scope_selection(node);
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

#[cfg(test)]
mod tests {
    use super::*;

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
