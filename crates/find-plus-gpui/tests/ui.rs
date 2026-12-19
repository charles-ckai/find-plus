use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use find_plus_core::QueryMedia;
use find_plus_gpui::i18n::Language;
use find_plus_gpui::{Workspace, actions::register_keybindings};
use gpui_kit::test::{
    TestAppContextExt as _, TestEventExt as _, TestQueryExt as _, TestWindowExt as _,
};
use gpui_kit::{
    AppContext as _, Bounds, ClipboardItem, MouseButton, TestAppContext, WindowBounds,
    WindowOptions, point, px, size,
};
use tempfile::tempdir;

static UI_TEST_LOCK: Mutex<()> = Mutex::new(());

fn ui_test_lock() -> MutexGuard<'static, ()> {
    UI_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner())
}

#[gpui_kit::test]
fn opening_folder_from_shell_switches_to_search_and_populates_tree(cx: &mut TestAppContext) {
    let _test_guard = ui_test_lock();
    let workspace_directory = tempdir().expect("workspace");
    std::fs::write(workspace_directory.path().join("notes.txt"), "needle\n").expect("write source");

    cx.update(|cx| {
        gpui_kit::init(cx);
        register_keybindings(cx);
    });
    let (handle, workspace) = cx.update(|cx| {
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    Default::default(),
                    size(px(1200.), px(800.)),
                ))),
                ..Default::default()
            },
            cx,
            |window, cx| cx.new(|cx| Workspace::new(window, cx)),
        )
        .expect("open window")
    });
    cx.update(|cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.open_workspace_path(workspace_directory.path().to_path_buf(), cx);
        });
    });

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("sidebar-panel").visible());
        assert!(window.find("query-input").visible());
        window.click("activity-explorer", cx);
        window.render_frame(cx);
        assert!(window.find("explorer-notes.txt").visible());
    })
    .expect("open shell workspace");
}

#[gpui_kit::test]
#[expect(
    clippy::await_holding_lock,
    reason = "GPUI localization is process-global, so this async UI test must own the serial test lock for its full lifecycle"
)]
async fn search_result_opens_the_selected_text_line(cx: &mut TestAppContext) {
    let _test_guard = ui_test_lock();
    cx.executor().allow_parking();
    let workspace_directory = tempdir().expect("workspace");
    std::fs::write(
        workspace_directory.path().join("notes.txt"),
        "heading\nneedle in the second line\n",
    )
    .expect("write source");

    cx.update(|cx| {
        gpui_kit::init(cx);
        register_keybindings(cx);
    });
    let (handle, workspace) = cx.update(|cx| {
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    Default::default(),
                    size(px(1200.), px(800.)),
                ))),
                ..Default::default()
            },
            cx,
            |window, cx| cx.new(|cx| Workspace::new(window, cx)),
        )
        .expect("open window")
    });
    cx.update(|cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.open_workspace_path(workspace_directory.path().to_path_buf(), cx);
        });
    });

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("query-input", cx);
        window.input("needle", cx);
        window.press("enter", cx);
    })
    .expect("start search");

    cx.wait_for(handle, Duration::from_secs(5), |window, _| {
        window.try_find("result-file-notes.txt").is_some()
    })
    .await;

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("result-file-notes.txt").visible());
        window.click("regex-toggle", cx);
        window.click("query-input", cx);
        window.press("secondary-a", cx);
        window.input("(", cx);
        window.press("enter", cx);
        window.render_frame(cx);
        assert!(window.find("result-file-notes.txt").visible());
        window.click("result-match-notes.txt-line-2-1", cx);
        window.render_frame(cx);
        assert!(window.find("document-tab-notes.txt").visible());
        window.press("ctrl-w", cx);
        window.render_frame(cx);
        assert!(window.try_find("document-tab-notes.txt").is_none());
    })
    .expect("open result");
}

#[gpui_kit::test]
#[expect(
    clippy::await_holding_lock,
    reason = "GPUI localization is process-global, so this async UI test must own the serial test lock for its full lifecycle"
)]
async fn search_result_columns_align_and_root_files_hide_parent_dot(cx: &mut TestAppContext) {
    let _test_guard = ui_test_lock();
    cx.executor().allow_parking();
    let workspace_directory = tempdir().expect("workspace");
    std::fs::write(workspace_directory.path().join("root.txt"), "needle root\n")
        .expect("write root source");
    std::fs::create_dir(workspace_directory.path().join("nested")).expect("nested directory");
    std::fs::write(
        workspace_directory.path().join("nested/child.txt"),
        "needle nested\n",
    )
    .expect("write nested source");

    cx.update(|cx| {
        gpui_kit::init(cx);
        register_keybindings(cx);
    });
    let (handle, workspace) = cx.update(|cx| {
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    Default::default(),
                    size(px(1200.), px(800.)),
                ))),
                ..Default::default()
            },
            cx,
            |window, cx| cx.new(|cx| Workspace::new(window, cx)),
        )
        .expect("open window")
    });
    cx.update(|cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.open_workspace_path(workspace_directory.path().to_path_buf(), cx);
        });
    });

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("query-input", cx);
        window.input("needle", cx);
        window.press("enter", cx);
    })
    .expect("start search");
    cx.wait_for(handle, Duration::from_secs(5), |window, _| {
        window.try_find("result-file-root.txt").is_some()
            && window.try_find("result-file-nested/child.txt").is_some()
    })
    .await;

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("result-file-name-root.txt").label(),
            Some("root.txt")
        );
        assert!(window.try_find("result-file-parent-root.txt").is_none());
        assert_eq!(
            window.find("result-file-name-root.txt").bounds().left(),
            window
                .find("result-match-root.txt-line-1-1-preview")
                .bounds()
                .left()
        );
        assert_eq!(
            window.find("result-file-parent-nested/child.txt").label(),
            Some("nested")
        );
        assert_eq!(
            window
                .find("result-file-name-nested/child.txt")
                .bounds()
                .left(),
            window
                .find("result-match-nested/child.txt-line-1-1-preview")
                .bounds()
                .left()
        );
    })
    .expect("verify result columns");
}

#[gpui_kit::test]
#[expect(
    clippy::await_holding_lock,
    reason = "GPUI localization and dialog state are process-global, so this async UI test must own the serial test lock for its full lifecycle"
)]
async fn workspace_scope_picker_merges_typed_patterns_with_multiple_selections(
    cx: &mut TestAppContext,
) {
    let _test_guard = ui_test_lock();
    cx.executor().allow_parking();
    let workspace_directory = tempdir().expect("workspace");
    std::fs::create_dir_all(workspace_directory.path().join("src/nested")).expect("source folders");
    std::fs::create_dir_all(workspace_directory.path().join("docs")).expect("docs folder");
    std::fs::create_dir_all(workspace_directory.path().join("tests")).expect("tests folder");
    for (path, text) in [
        ("root.txt", "needle root\n"),
        ("docs/guide.md", "needle docs\n"),
        ("src/main.rs", "needle main\n"),
        ("src/nested/helper.rs", "needle helper\n"),
        ("tests/spec.rs", "needle tests\n"),
    ] {
        std::fs::write(workspace_directory.path().join(path), text).expect("write fixture");
    }

    cx.update(|cx| {
        gpui_kit::init(cx);
        register_keybindings(cx);
        cx.set_reduce_motion(true);
    });
    let (handle, workspace) = cx.update(|cx| {
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    Default::default(),
                    size(px(1200.), px(800.)),
                ))),
                ..Default::default()
            },
            cx,
            |window, cx| cx.new(|cx| Workspace::new(window, cx)),
        )
        .expect("open window")
    });
    cx.update(|cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.open_workspace_path(workspace_directory.path().to_path_buf(), cx);
        });
    });

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("select-include-scopes", cx);
    })
    .expect("open include picker");
    cx.wait_for(handle, Duration::from_secs(2), |window, _| {
        window.try_find("scope-picker-filter").is_some()
    })
    .await;
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("dialog").visible());
        assert!(window.find("scope-picker-entry-src").visible());
        assert!(window.find("scope-picker-toggle-src").visible());
        assert!(
            window
                .try_find("scope-picker-entry-src/nested")
                .is_none_or(|entry| !entry.visible())
        );
        window.click("scope-picker-toggle-src", cx);
        window.render_frame(cx);
        assert!(window.find("scope-picker-entry-src/nested").visible());
        assert!(window.find("scope-picker-entry-src/main.rs").visible());
        window.click("scope-picker-toggle-src", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("scope-picker-entry-src/main.rs")
                .is_none_or(|entry| !entry.visible())
        );
        window.click("scope-picker-filter", cx);
        window.input("src", cx);
    })
    .expect("filter include scopes");
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("scope-picker-filter").value(), Some("src"));
        assert!(window.find("scope-picker-entry-src").visible());
        assert!(window.find("scope-picker-entry-src/nested").visible());
        assert!(
            window
                .find("scope-picker-entry-src/nested/helper.rs")
                .visible()
        );
        assert!(
            window
                .try_find("scope-picker-entry-docs")
                .is_none_or(|entry| !entry.visible())
        );
        window.click("scope-picker-entry-src", cx);
        window.render_frame(cx);
        window.click("scope-picker-filter", cx);
        window.press("secondary-a", cx);
        window.input("docs", cx);
    })
    .expect("filter include scopes again");
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("scope-picker-filter").value(), Some("docs"));
        window.click("scope-picker-entry-docs/guide.md", cx);
        window.render_frame(cx);
        window.click("scope-picker-apply", cx);
        window.render_frame(cx);
        assert!(window.try_find("dialog").is_none());
        let summary = window.find("include-scope-selected-row");
        assert!(summary.visible());
        assert!(summary.bounds().size.height <= px(40.));
        assert!(window.find("remove-include-scope-docs/guide.md").visible());
        assert!(window.try_find("remove-include-scope-src").is_none());
        assert_eq!(window.find("include-scope-overflow").label(), Some("+1"));
        window.click("include-scope-selected-trigger", cx);
    })
    .expect("apply include scopes and open selected popup");
    cx.wait_for(handle, Duration::from_secs(2), |window, _| {
        window.try_find("include-scope-popup").is_some()
    })
    .await;
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("include-scope-popup").visible());
        assert!(window.find("include-scope-popup-item-src").visible());
        assert!(
            window
                .find("include-scope-popup-item-docs/guide.md")
                .visible()
        );
        window.press("escape", cx);
    })
    .expect("inspect selected scopes popup");
    cx.wait_for(handle, Duration::from_secs(2), |window, _| {
        window.try_find("include-scope-popup").is_none()
    })
    .await;
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("include-input", cx);
        window.input("root.txt", cx);
        window.click("query-input", cx);
        window.input("needle", cx);
        window.press("enter", cx);
    })
    .expect("run include scope search");
    cx.wait_for(handle, Duration::from_secs(5), |window, _| {
        window.try_find("result-file-src/main.rs").is_some()
            && window.try_find("result-file-docs/guide.md").is_some()
            && window.try_find("result-file-root.txt").is_some()
    })
    .await;
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("result-file-src/main.rs").visible());
        assert!(window.find("result-file-src/nested/helper.rs").visible());
        assert!(window.find("result-file-docs/guide.md").visible());
        assert!(window.find("result-file-root.txt").visible());
        assert!(window.try_find("result-file-tests/spec.rs").is_none());
        window.click("select-exclude-scopes", cx);
    })
    .expect("open exclude picker");
    cx.wait_for(handle, Duration::from_secs(2), |window, _| {
        window.try_find("scope-picker-filter").is_some()
    })
    .await;
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("scope-picker-entry-src").visible());
        assert!(
            window
                .try_find("scope-picker-entry-src/nested")
                .is_none_or(|entry| !entry.visible())
        );
        window.click("scope-picker-toggle-src", cx);
        window.render_frame(cx);
        assert!(window.find("scope-picker-entry-src/nested").visible());
        window.click("scope-picker-entry-src/nested", cx);
        window.render_frame(cx);
        window.click("scope-picker-apply", cx);
        window.render_frame(cx);
        assert!(window.try_find("remove-exclude-scope-src/nested").is_some());
        window.click("query-input", cx);
        window.press("enter", cx);
    })
    .expect("exclude nested folder and search");
    cx.wait_for(handle, Duration::from_secs(5), |window, _| {
        window.try_find("result-file-src/main.rs").is_some()
            && window.try_find("result-file-docs/guide.md").is_some()
    })
    .await;
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("result-file-src/main.rs").visible());
        assert!(window.find("result-file-docs/guide.md").visible());
        assert!(window.find("result-file-root.txt").visible());
        assert!(
            window
                .try_find("result-file-src/nested/helper.rs")
                .is_none()
        );
        window.click("remove-exclude-scope-src/nested", cx);
        window.render_frame(cx);
        assert!(window.try_find("remove-exclude-scope-src/nested").is_none());
        window.click("select-exclude-scopes", cx);
    })
    .expect("verify excluded folder and switch to exact-file exclusion");
    cx.wait_for(handle, Duration::from_secs(2), |window, _| {
        window.try_find("scope-picker-filter").is_some()
    })
    .await;
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("scope-picker-filter", cx);
        window.input("main.rs", cx);
    })
    .expect("filter exact exclude file");
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("scope-picker-entry-src/main.rs").visible());
        window.click("scope-picker-entry-src/main.rs", cx);
        window.render_frame(cx);
        window.click("scope-picker-apply", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("remove-exclude-scope-src/main.rs")
                .is_some()
        );
        window.click("query-input", cx);
        window.press("enter", cx);
    })
    .expect("exclude exact file and search");
    cx.wait_for(handle, Duration::from_secs(5), |window, _| {
        window
            .try_find("result-file-src/nested/helper.rs")
            .is_some()
            && window.try_find("result-file-docs/guide.md").is_some()
    })
    .await;
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("result-file-src/nested/helper.rs").visible());
        assert!(window.find("result-file-docs/guide.md").visible());
        assert!(window.find("result-file-root.txt").visible());
        assert!(window.try_find("result-file-src/main.rs").is_none());
        window.click("select-include-scopes", cx);
    })
    .expect("verify folder descendants included and exact file excluded");
    cx.wait_for(handle, Duration::from_secs(2), |window, _| {
        window.try_find("scope-picker-filter").is_some()
    })
    .await;
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("scope-picker-filter", cx);
        window.input("spec", cx);
    })
    .expect("filter pending scope selection");
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("scope-picker-entry-tests/spec.rs", cx);
        window.render_frame(cx);
        window.click("scope-picker-cancel", cx);
        window.render_frame(cx);
        assert!(window.try_find("dialog").is_none());
        assert!(
            window
                .try_find("remove-include-scope-tests/spec.rs")
                .is_none()
        );
        assert!(
            window
                .try_find("remove-include-scope-docs/guide.md")
                .is_some()
        );
        assert_eq!(window.find("include-scope-overflow").label(), Some("+1"));
    })
    .expect("cancel discards pending scope selection");

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("select-include-scopes", cx);
    })
    .expect("reopen include picker for escape");
    cx.wait_for(handle, Duration::from_secs(2), |window, _| {
        window.try_find("scope-picker-filter").is_some()
    })
    .await;
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.press("escape", cx);
    })
    .expect("dismiss include picker with escape");
    cx.wait_for(handle, Duration::from_secs(2), |window, _| {
        window.try_find("dialog").is_none()
    })
    .await;
}

#[gpui_kit::test]
#[expect(
    clippy::await_holding_lock,
    reason = "GPUI dialog and popover state are process-global, so this async UI test must own the serial test lock for its full lifecycle"
)]
async fn workspace_scope_selection_summary_stays_single_line_with_popover(cx: &mut TestAppContext) {
    let _test_guard = ui_test_lock();
    cx.executor().allow_parking();
    let workspace_directory = tempdir().expect("workspace");
    for name in ["alpha.txt", "beta.txt", "delta.txt", "gamma.txt"] {
        std::fs::write(workspace_directory.path().join(name), "needle\n").expect("write fixture");
    }

    cx.update(|cx| {
        gpui_kit::init(cx);
        register_keybindings(cx);
        cx.set_reduce_motion(true);
    });
    let (handle, workspace) = cx.update(|cx| {
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    Default::default(),
                    size(px(1200.), px(800.)),
                ))),
                ..Default::default()
            },
            cx,
            |window, cx| cx.new(|cx| Workspace::new(window, cx)),
        )
        .expect("open window")
    });
    cx.update(|cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.open_workspace_path(workspace_directory.path().to_path_buf(), cx);
        });
    });

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("select-include-scopes", cx);
    })
    .expect("open include picker");
    cx.wait_for(handle, Duration::from_secs(2), |window, _| {
        window.try_find("scope-picker-filter").is_some()
    })
    .await;
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        for name in ["alpha.txt", "beta.txt", "delta.txt", "gamma.txt"] {
            window.click(format!("scope-picker-entry-{name}"), cx);
            window.render_frame(cx);
        }
        window.click("scope-picker-apply", cx);
        window.render_frame(cx);
        assert!(window.try_find("dialog").is_none());

        let summary = window.find("include-scope-selected-row");
        assert!(summary.visible());
        assert!(summary.bounds().size.height <= px(40.));
        assert!(window.find("remove-include-scope-alpha.txt").visible());
        assert!(window.try_find("remove-include-scope-beta.txt").is_none());
        assert_eq!(window.find("include-scope-overflow").label(), Some("+3"));
        window.click("include-scope-selected-trigger", cx);
    })
    .expect("select four scopes and open selected popup");
    cx.wait_for(handle, Duration::from_secs(2), |window, _| {
        window.try_find("include-scope-popup").is_some()
    })
    .await;
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("include-scope-popup").visible());
        for name in ["alpha.txt", "beta.txt", "delta.txt", "gamma.txt"] {
            assert!(
                window
                    .find(format!("include-scope-popup-item-{name}"))
                    .visible()
            );
        }
        window.click("include-scope-popup-item-beta.txt", cx);
    })
    .expect("remove a scope from the popup");
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("include-scope-popup").visible());
        assert!(
            window
                .try_find("include-scope-popup-item-beta.txt")
                .is_none()
        );
        assert_eq!(window.find("include-scope-overflow").label(), Some("+2"));
        window.press("escape", cx);
    })
    .expect("verify popup removal and close popup");
    cx.wait_for(handle, Duration::from_secs(2), |window, _| {
        window.try_find("include-scope-popup").is_none()
    })
    .await;
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window
                .find("include-scope-selected-row")
                .bounds()
                .size
                .height
                <= px(40.)
        );
        assert_eq!(window.find("include-scope-overflow").label(), Some("+2"));
        window.click("remove-include-scope-alpha.txt", cx);
        window.render_frame(cx);
        assert!(window.try_find("include-scope-popup").is_none());
        assert!(window.try_find("remove-include-scope-alpha.txt").is_none());
        assert!(window.find("remove-include-scope-delta.txt").visible());
        assert_eq!(window.find("include-scope-overflow").label(), Some("+1"));
        assert!(
            window
                .find("include-scope-selected-row")
                .bounds()
                .size
                .height
                <= px(40.)
        );
    })
    .expect("remove inline scope without wrapping");
}

#[gpui_kit::test]
fn settings_navigation_switches_between_real_configuration_pages(cx: &mut TestAppContext) {
    let _test_guard = ui_test_lock();
    cx.update(gpui_kit::init);
    let (handle, _workspace) = cx.update(|cx| {
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    Default::default(),
                    size(px(1000.), px(720.)),
                ))),
                ..Default::default()
            },
            cx,
            |window, cx| cx.new(|cx| Workspace::new(window, cx)),
        )
        .expect("open window")
    });

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("activity-settings", cx);
        window.render_frame(cx);
        assert_eq!(window.find("settings-page-title").label(), Some("外观"));
        window.click("settings-section-Engines", cx);
        window.render_frame(cx);
        assert_eq!(window.find("settings-page-title").label(), Some("文档引擎"));
        window.click("settings-section-Index", cx);
        window.render_frame(cx);
        assert_eq!(window.find("settings-page-title").label(), Some("索引"));
        assert_eq!(
            window.find("settings-build-index").label(),
            Some("建立索引")
        );
        window.click("settings-section-Recognition", cx);
        window.render_frame(cx);
        assert_eq!(window.find("settings-page-title").label(), Some("内容识别"));
        window.click("settings-section-Privacy", cx);
        window.render_frame(cx);
        assert_eq!(window.find("settings-page-title").label(), Some("隐私"));
    })
    .expect("navigate settings");
}

#[gpui_kit::test]
fn appearance_language_switches_across_all_supported_locales(cx: &mut TestAppContext) {
    let _test_guard = ui_test_lock();
    // Arrange
    cx.update(gpui_kit::init);
    let (handle, _workspace) = cx.update(|cx| {
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    Default::default(),
                    size(px(1000.), px(720.)),
                ))),
                ..Default::default()
            },
            cx,
            |window, cx| cx.new(|cx| Workspace::new(window, cx)),
        )
        .expect("open window")
    });

    // Act and assert
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("activity-settings", cx);
        window.render_frame(cx);

        for (language_index, expected_title, expected_recognition_title) in [
            (0usize, "外观", "内容识别"),
            (1usize, "外觀", "內容辨識"),
            (2usize, "Appearance", "Content recognition"),
            (3usize, "Apariencia", "Reconocimiento de contenido"),
            (4usize, "外観", "コンテンツ認識"),
        ] {
            window
                .within("language-preference-group")
                .click(language_index, cx);
            window.render_frame(cx);
            assert_eq!(
                window.find("settings-page-title").label(),
                Some(expected_title)
            );
            assert_eq!(
                window
                    .within("language-preference-group")
                    .find(language_index)
                    .checked(),
                Some(true)
            );
            window.click("settings-section-Recognition", cx);
            window.render_frame(cx);
            assert_eq!(
                window.find("settings-page-title").label(),
                Some(expected_recognition_title)
            );
            window.click("settings-section-Appearance", cx);
            window.render_frame(cx);
        }

        window.within("language-preference-group").click(3usize, cx);
        window.render_frame(cx);
        window.click("activity-search", cx);
        window.render_frame(cx);
        assert_eq!(window.find("query-input").label(), Some("Buscar"));
    })
    .expect("switch interface language");
}

#[gpui_kit::test]
fn activity_language_menu_switches_locale_between_settings_and_theme(cx: &mut TestAppContext) {
    let _test_guard = ui_test_lock();
    cx.update(gpui_kit::init);
    let (handle, _workspace) = cx.update(|cx| {
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    Default::default(),
                    size(px(1000.), px(720.)),
                ))),
                ..Default::default()
            },
            cx,
            |window, cx| cx.new(|cx| Workspace::new(window, cx)),
        )
        .expect("open window")
    });

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let theme_y = window.find("activity-theme").bounds().center().y;
        let language_y = window.find("activity-language").bounds().center().y;
        let settings_y = window.find("activity-settings").bounds().center().y;
        assert!(theme_y < language_y);
        assert!(language_y < settings_y);

        window.click("activity-language", cx);
        window.render_frame(cx);
        for language in Language::ALL {
            assert!(window.find_by_label(language.native_name()).visible());
        }
        let target = window.find_by_label("繁體中文").bounds().center();
        window.pointer_move(target, None, cx);
        window.pointer_down(target, MouseButton::Left, cx);
        window.pointer_up(target, MouseButton::Left, cx);
        window.render_frame(cx);
        assert_eq!(window.find("query-input").label(), Some("搜尋"));
    })
    .expect("switch language from activity bar");
}

#[gpui_kit::test]
fn recognition_language_checkboxes_support_multiple_selections(cx: &mut TestAppContext) {
    let _test_guard = ui_test_lock();
    cx.update(gpui_kit::init);
    let (handle, _workspace) = cx.update(|cx| {
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    Default::default(),
                    size(px(1000.), px(720.)),
                ))),
                ..Default::default()
            },
            cx,
            |window, cx| cx.new(|cx| Workspace::new(window, cx)),
        )
        .expect("open window")
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("activity-settings", cx);
        window.render_frame(cx);
        window.click("settings-section-Recognition", cx);
        window.render_frame(cx);

        if window.find("ocr-language-en").checked() != Some(true) {
            window.click("ocr-language-en", cx);
            window.render_frame(cx);
        }
        for language in ["zh-CN", "zh-TW", "es", "ja"] {
            let id = format!("ocr-language-{language}");
            if window.find(id.clone()).checked() == Some(true) {
                window.click(id, cx);
                window.render_frame(cx);
            }
        }
        assert_eq!(window.find("ocr-language-en").checked(), Some(true));
        assert_eq!(window.find("ocr-language-en").disabled(), Some(true));
        assert_eq!(window.find("ocr-language-zh-TW").checked(), Some(false));
        window.click("ocr-language-zh-TW", cx);
        window.render_frame(cx);
        assert_eq!(window.find("ocr-language-en").checked(), Some(true));
        assert_eq!(window.find("ocr-language-en").disabled(), None);
        assert_eq!(window.find("ocr-language-zh-TW").checked(), Some(true));
        window.click("ocr-language-ja", cx);
        window.render_frame(cx);
        assert_eq!(window.find("ocr-language-en").checked(), Some(true));
        assert_eq!(window.find("ocr-language-zh-TW").checked(), Some(true));
        assert_eq!(window.find("ocr-language-ja").checked(), Some(true));
        assert_eq!(window.find("settings-page-title").label(), Some("内容识别"));
    })
    .expect("toggle content recognition language checkboxes");
}

#[gpui_kit::test]
#[expect(
    clippy::await_holding_lock,
    reason = "GPUI localization is process-global, so this async UI test must own the serial test lock for its full lifecycle"
)]
async fn similar_image_search_streams_matching_files(cx: &mut TestAppContext) {
    let _test_guard = ui_test_lock();
    cx.executor().allow_parking();
    let workspace_directory = tempdir().expect("workspace");
    let query_directory = tempdir().expect("query");
    let query_path = query_directory.path().join("query.png");
    image::RgbImage::from_pixel(24, 24, image::Rgb([230, 20, 20]))
        .save(&query_path)
        .expect("query image");
    image::RgbImage::from_pixel(24, 24, image::Rgb([190, 40, 40]))
        .save(workspace_directory.path().join("red.png"))
        .expect("red image");
    image::RgbImage::from_pixel(24, 24, image::Rgb([20, 20, 220]))
        .save(workspace_directory.path().join("blue.png"))
        .expect("blue image");

    cx.update(|cx| {
        gpui_kit::init(cx);
        register_keybindings(cx);
    });
    let (handle, workspace) = cx.update(|cx| {
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    Default::default(),
                    size(px(1200.), px(800.)),
                ))),
                ..Default::default()
            },
            cx,
            |window, cx| cx.new(|cx| Workspace::new(window, cx)),
        )
        .expect("open window")
    });
    cx.update(|cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.open_workspace_path(workspace_directory.path().to_path_buf(), cx);
            workspace.set_query_media(QueryMedia::Image(query_path), cx);
        });
    });

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("query-input", cx);
        window.press("enter", cx);
    })
    .expect("start image query");

    cx.wait_for(handle, Duration::from_secs(5), |window, _| {
        window.try_find("result-file-red.png").is_some()
    })
    .await;
}

#[gpui_kit::test]
#[expect(
    clippy::await_holding_lock,
    reason = "GPUI localization is process-global, so this async UI test must own the serial test lock for its full lifecycle"
)]
async fn search_folder_button_uses_the_native_folder_prompt(cx: &mut TestAppContext) {
    let _test_guard = ui_test_lock();
    cx.executor().allow_parking();
    let workspace_directory = tempdir().expect("workspace");
    std::fs::write(workspace_directory.path().join("notes.txt"), "needle\n").expect("write source");

    cx.update(|cx| {
        gpui_kit::init(cx);
        register_keybindings(cx);
    });
    let (handle, _workspace) = cx.update(|cx| {
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    Default::default(),
                    size(px(1200.), px(800.)),
                ))),
                ..Default::default()
            },
            cx,
            |window, cx| cx.new(|cx| Workspace::new(window, cx)),
        )
        .expect("open window")
    });

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("search-open-folder", cx);
    })
    .expect("open folder picker");
    assert!(cx.did_prompt_for_paths());

    let selected = workspace_directory.path().to_path_buf();
    cx.simulate_path_prompt_response(move |options| {
        assert!(options.directories);
        assert!(!options.files);
        Some(vec![selected.clone()])
    });
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("activity-explorer", cx);
        window.render_frame(cx);
    })
    .expect("show explorer");
    cx.wait_for(handle, Duration::from_secs(5), |window, _| {
        window.try_find("explorer-notes.txt").is_some()
    })
    .await;
}

#[gpui_kit::test]
#[expect(
    clippy::await_holding_lock,
    reason = "GPUI localization is process-global, so this async UI test must own the serial test lock for its full lifecycle"
)]
async fn viewer_copy_shortcuts_copy_text_and_table_selections(cx: &mut TestAppContext) {
    let _test_guard = ui_test_lock();
    cx.executor().allow_parking();
    let workspace_directory = tempdir().expect("workspace");
    std::fs::write(
        workspace_directory.path().join("notes.txt"),
        "  alpha\nneedle in the second line\n",
    )
    .expect("write source");
    std::fs::write(
        workspace_directory.path().join("legacy.rtf"),
        r"{\rtf1\ansi LEGACYNEEDLE\par selectable RTF text}",
    )
    .expect("write RTF source");
    std::fs::copy(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/excel-source.xlsx"),
        workspace_directory.path().join("workbook.xlsx"),
    )
    .expect("copy workbook fixture");
    image::RgbaImage::from_pixel(8, 8, image::Rgba([30, 80, 160, 255]))
        .save(workspace_directory.path().join("picture.png"))
        .expect("write image fixture");

    cx.update(|cx| {
        gpui_kit::init(cx);
        register_keybindings(cx);
    });
    let (handle, workspace) = cx.update(|cx| {
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    Default::default(),
                    size(px(1200.), px(800.)),
                ))),
                ..Default::default()
            },
            cx,
            |window, cx| cx.new(|cx| Workspace::new(window, cx)),
        )
        .expect("open window")
    });
    cx.update(|cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.open_workspace_path(workspace_directory.path().to_path_buf(), cx);
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("activity-explorer", cx);
        window.render_frame(cx);
    })
    .expect("show explorer");
    cx.wait_for(handle, Duration::from_secs(5), |window, _| {
        window.try_find("explorer-notes.txt").is_some()
            && window.try_find("explorer-legacy.rtf").is_some()
            && window.try_find("explorer-workbook.xlsx").is_some()
            && window.try_find("explorer-picture.png").is_some()
    })
    .await;

    cx.update_window(handle, |_, window, cx| {
        window.click("explorer-notes.txt", cx);
        window.render_frame(cx);
    })
    .expect("open text file");
    cx.wait_for(handle, Duration::from_secs(5), |window, _| {
        window
            .try_find("text-viewer-content-notes.txt")
            .is_some_and(|viewer| viewer.visible())
    })
    .await;
    cx.update_window(handle, |_, window, cx| {
        window.click("text-viewer-content-notes.txt", cx);
        window.press("secondary-a", cx);
        window.press("secondary-c", cx);
    })
    .expect("copy text selection");
    let text_clipboard = cx
        .read_from_clipboard()
        .and_then(|item| item.text())
        .unwrap_or_default();
    assert!(text_clipboard.starts_with("  alpha"));
    assert!(text_clipboard.contains("needle in the second line"));

    cx.update_window(handle, |_, window, cx| {
        window.click("explorer-legacy.rtf", cx);
        window.render_frame(cx);
    })
    .expect("open RTF file");
    cx.wait_for(handle, Duration::from_secs(5), |window, _| {
        window
            .try_find("text-viewer-content-legacy.rtf")
            .is_some_and(|viewer| viewer.visible())
    })
    .await;
    cx.update_window(handle, |_, window, cx| {
        window.click("text-viewer-content-legacy.rtf", cx);
        window.press("secondary-a", cx);
        window.press("secondary-c", cx);
    })
    .expect("copy RTF text selection");
    let rtf_clipboard = cx
        .read_from_clipboard()
        .and_then(|item| item.text())
        .unwrap_or_default();
    assert!(rtf_clipboard.contains("LEGACYNEEDLE"));
    assert!(rtf_clipboard.contains("selectable RTF text"));

    cx.update_window(handle, |_, window, cx| {
        window.click("explorer-workbook.xlsx", cx);
        window.render_frame(cx);
    })
    .expect("open workbook");
    cx.wait_for(handle, Duration::from_secs(5), |window, _| {
        window
            .try_find("table-interaction-workbook.xlsx-1")
            .is_some()
    })
    .await;
    cx.update_window(handle, |_, window, cx| {
        window.click_at(
            "table-interaction-workbook.xlsx-1",
            point(px(70.), px(40.)),
            cx,
        );
        window.render_frame(cx);
    })
    .expect("select table cell");
    cx.update_window(handle, |_, window, cx| {
        assert!(window.find("table-selection-workbook.xlsx").visible());
        window.press("secondary-a", cx);
        window.press("secondary-c", cx);
    })
    .expect("copy table selection");
    let table_clipboard = cx
        .read_from_clipboard()
        .and_then(|item| item.text())
        .unwrap_or_default();
    assert!(table_clipboard.contains("Category\tValue\tNote"));
    assert!(table_clipboard.contains("EXCELNEEDLE"));

    cx.update_window(handle, |_, window, cx| {
        window.click("explorer-picture.png", cx);
        window.render_frame(cx);
    })
    .expect("open image");
    cx.wait_for(handle, Duration::from_secs(5), |window, _| {
        window
            .try_find("image-viewer-image")
            .is_some_and(|viewer| viewer.visible())
    })
    .await;
    cx.update_window(handle, |_, window, cx| {
        window.click("image-viewer-image", cx);
        window.press("secondary-c", cx);
    })
    .expect("copy image");
    let image_clipboard = cx.read_from_clipboard().expect("image clipboard item");
    assert!(image_clipboard.text().is_none());
}

#[gpui_kit::test]
#[expect(
    clippy::await_holding_lock,
    reason = "GPUI localization is process-global, so this async UI test must own the serial test lock for its full lifecycle"
)]
async fn spreadsheet_columns_and_rows_resize_by_dragging_headers(cx: &mut TestAppContext) {
    let _test_guard = ui_test_lock();
    cx.executor().allow_parking();
    let workspace_directory = tempdir().expect("workspace");
    std::fs::copy(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/excel-source.xlsx"),
        workspace_directory.path().join("workbook.xlsx"),
    )
    .expect("copy workbook fixture");

    cx.update(|cx| {
        gpui_kit::init(cx);
        register_keybindings(cx);
    });
    let (handle, workspace) = cx.update(|cx| {
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    Default::default(),
                    size(px(1200.), px(800.)),
                ))),
                ..Default::default()
            },
            cx,
            |window, cx| cx.new(|cx| Workspace::new(window, cx)),
        )
        .expect("open window")
    });
    cx.update(|cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.open_workspace_path(workspace_directory.path().to_path_buf(), cx);
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("activity-explorer", cx);
        window.render_frame(cx);
    })
    .expect("show explorer");
    cx.wait_for(handle, Duration::from_secs(5), |window, _| {
        window.try_find("explorer-workbook.xlsx").is_some()
    })
    .await;
    cx.update_window(handle, |_, window, cx| {
        window.click("explorer-workbook.xlsx", cx);
        window.render_frame(cx);
    })
    .expect("open workbook");
    cx.wait_for(handle, Duration::from_secs(5), |window, _| {
        window
            .try_find("table-interaction-workbook.xlsx-1")
            .is_some()
    })
    .await;

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let initial_cell = window.find("table-cell-workbook.xlsx-0-0").bounds();

        let column_handle = window.find("table-column-resize-workbook.xlsx-0").bounds();
        let column_start = column_handle.center();
        let column_end = column_start + point(px(48.), px(0.));
        window.drag(column_start, column_end, cx);
        window.render_frame(cx);
        let after_column = window.find("table-cell-workbook.xlsx-0-0").bounds();
        assert!(
            after_column.size.width >= initial_cell.size.width + px(40.),
            "column drag should widen the cell: before={:?}, after={:?}",
            initial_cell.size.width,
            after_column.size.width
        );

        let row_handle = window.find("table-row-resize-workbook.xlsx-0").bounds();
        let row_start = row_handle.center();
        let row_end = row_start + point(px(0.), px(18.));
        window.drag(row_start, row_end, cx);
        window.render_frame(cx);
        let after_row = window.find("table-cell-workbook.xlsx-0-0").bounds();
        assert!(
            after_row.size.height >= after_column.size.height + px(14.),
            "row drag should increase the row height: before={:?}, after={:?}",
            after_column.size.height,
            after_row.size.height
        );
        assert!(window.find("table-column-resize-workbook.xlsx-2").visible());
        assert!(window.find("table-row-resize-workbook.xlsx-0").visible());
    })
    .expect("resize spreadsheet columns and rows");
}

#[gpui_kit::test]
#[expect(
    clippy::await_holding_lock,
    reason = "GPUI localization is process-global, so this async UI test must own the serial test lock for its full lifecycle"
)]
async fn page_viewer_selection_copies_objects_with_keyboard(cx: &mut TestAppContext) {
    if std::env::var_os("FIND_PLUS_OFFICE_FONT").is_none() {
        return;
    }
    let _test_guard = ui_test_lock();
    cx.executor().allow_parking();
    let workspace_directory = tempdir().expect("workspace");
    std::fs::copy(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/slides.pptx"),
        workspace_directory.path().join("deck.pptx"),
    )
    .expect("copy presentation fixture");

    cx.update(|cx| {
        gpui_kit::init(cx);
        register_keybindings(cx);
    });
    let (handle, workspace) = cx.update(|cx| {
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    Default::default(),
                    size(px(1200.), px(800.)),
                ))),
                ..Default::default()
            },
            cx,
            |window, cx| cx.new(|cx| Workspace::new(window, cx)),
        )
        .expect("open window")
    });
    cx.update(|cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.open_workspace_path(workspace_directory.path().to_path_buf(), cx);
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("activity-explorer", cx);
        window.render_frame(cx);
    })
    .expect("show explorer");
    cx.wait_for(handle, Duration::from_secs(5), |window, _| {
        window.try_find("explorer-deck.pptx").is_some()
    })
    .await;
    cx.update_window(handle, |_, window, cx| {
        window.click("explorer-deck.pptx", cx);
        window.render_frame(cx);
    })
    .expect("open presentation");
    cx.wait_for(handle, Duration::from_secs(15), |window, _| {
        window
            .try_find("page-object-layer-deck.pptx-1")
            .is_some_and(|layer| layer.visible())
    })
    .await;
    cx.update_window(handle, |_, window, cx| {
        cx.write_to_clipboard(ClipboardItem::new_string("sentinel".into()));
        window.click_at(
            "page-object-layer-deck.pptx-1",
            point(px(200.), px(150.)),
            cx,
        );
        window.render_frame(cx);
        window.press("secondary-c", cx);
    })
    .expect("copy selected slide object");
    let clipboard = cx.read_from_clipboard().expect("clipboard item");
    assert_ne!(clipboard.text().as_deref(), Some("sentinel"));
    cx.update_window(handle, |_, window, cx| {
        window.press("secondary-a", cx);
        window.press("secondary-c", cx);
    })
    .expect("copy all slide objects");
    let all = cx.read_from_clipboard().expect("all-object clipboard item");
    assert_ne!(all.text().as_deref(), Some("sentinel"));
}
