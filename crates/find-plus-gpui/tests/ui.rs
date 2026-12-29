#![cfg(feature = "test-support")]

use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use find_plus_core::{AppConfig, QueryMedia};
use find_plus_gpui::i18n::Language;
use find_plus_gpui::{Workspace, actions::register_keybindings};
#[cfg(feature = "test-support")]
use gpui_kit::Modifiers;
#[cfg(feature = "test-support")]
use gpui_kit::test::ClickOptions;
use gpui_kit::test::{
    TestAppContextExt as _, TestEventExt as _, TestQueryExt as _, TestWindowExt as _,
};
use gpui_kit::{
    AppContext as _, Bounds, ClipboardItem, MouseButton, ScrollDelta, TestAppContext, WindowBounds,
    WindowOptions, point, px, size,
};
use tempfile::tempdir;

static UI_TEST_LOCK: Mutex<()> = Mutex::new(());

fn ui_test_lock() -> MutexGuard<'static, ()> {
    UI_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner())
}

fn open_context_menu(cx: &mut TestAppContext, handle: gpui_kit::AnyWindowHandle, element_id: &str) {
    let element_id = element_id.to_owned();
    cx.update_window(handle, move |_, window, cx| {
        window.right_click(element_id, cx);
    })
    .expect("right-click element");
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| window.render_frame(cx))
        .expect("render context menu");
}

fn click_menu_label(cx: &mut TestAppContext, handle: gpui_kit::AnyWindowHandle, label: &str) {
    cx.update_window(handle, |_, window, cx| {
        let center = window.find_by_label(label).bounds().center();
        window.pointer_move(center, None, cx);
        window.pointer_down(center, MouseButton::Left, cx);
        window.pointer_up(center, MouseButton::Left, cx);
        window.render_frame(cx);
    })
    .expect("click context-menu item");
    cx.run_until_parked();
}

#[cfg(feature = "test-support")]
fn word_runtime_ready() -> bool {
    std::env::var_os("FIND_PLUS_OFFICE_FONT")
        .map(std::path::PathBuf::from)
        .is_some_and(|path| path.is_file())
        && find_plus_core::pdfium_library().is_some()
}

#[cfg(feature = "test-support")]
fn write_linked_pdf(path: &std::path::Path) {
    let first_stream = "BT /F1 16 Tf 72 720 Td (Chapter contents) Tj ET";
    let second_stream = "BT /F1 16 Tf 72 720 Td (Target page) Tj ET";
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R /Outlines 9 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 8 0 R >> >> /Contents 5 0 R /Annots [7 0 R] >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 8 0 R >> >> /Contents 6 0 R >>".to_owned(),
        format!(
            "<< /Length {} >>\nstream\n{first_stream}\nendstream",
            first_stream.len()
        ),
        format!(
            "<< /Length {} >>\nstream\n{second_stream}\nendstream",
            second_stream.len()
        ),
        "<< /Type /Annot /Subtype /Link /Rect [72 700 260 740] /Border [0 0 0] /A << /S /GoTo /D [4 0 R /Fit] >> >>".to_owned(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
        "<< /Type /Outlines /First 10 0 R /Last 12 0 R /Count 3 >>".to_owned(),
        "<< /Title (Chapter 1) /Parent 9 0 R /Next 12 0 R /First 11 0 R /Last 11 0 R /Dest [3 0 R /Fit] >>".to_owned(),
        "<< /Title (Section 1.1) /Parent 10 0 R /Dest [4 0 R /Fit] >>".to_owned(),
        "<< /Title (Chapter 2) /Parent 9 0 R /Prev 10 0 R /Dest [4 0 R /Fit] >>".to_owned(),
    ];
    let mut bytes = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::with_capacity(objects.len());
    for (index, object) in objects.iter().enumerate() {
        offsets.push(bytes.len());
        bytes.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", index + 1).as_bytes());
    }
    let xref_offset = bytes.len();
    bytes.extend_from_slice(format!("xref\n0 {}\n", objects.len() + 1).as_bytes());
    bytes.extend_from_slice(b"0000000000 65535 f \n");
    for offset in offsets {
        bytes.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    bytes.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    std::fs::write(path, bytes).expect("write linked PDF fixture");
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
    cx.run_until_parked();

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
fn explorer_expands_folders_and_opens_files_from_the_keyboard(cx: &mut TestAppContext) {
    let _test_guard = ui_test_lock();
    let workspace_directory = tempdir().expect("workspace");
    std::fs::create_dir(workspace_directory.path().join("src")).expect("create folder");
    std::fs::write(workspace_directory.path().join("notes.txt"), "root").expect("write root file");
    std::fs::write(workspace_directory.path().join("src/child.txt"), "nested")
        .expect("write nested file");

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
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("activity-explorer", cx);
        window.render_frame(cx);
        assert!(window.find("explorer/folder/src").visible());
        assert!(window.find("explorer-notes.txt").visible());
        assert!(window.try_find("explorer-src/child.txt").is_none());

        window.click("explorer/folder/src", cx);
    })
    .expect("expand explorer folder");
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("explorer-src/child.txt").visible());

        window.press("enter", cx);
        assert!(window.try_find("explorer-src/child.txt").is_none());

        window.press("enter", cx);
        assert!(window.find("explorer-src/child.txt").visible());

        window.press("down", cx);
        window.press("enter", cx);
        let nested_tab = "document-tab-src/child.txt";
        assert!(window.find(nested_tab).visible());
    })
    .expect("browse explorer tree");
}

#[gpui_kit::test]
fn explorer_loads_folders_only_as_they_are_expanded(cx: &mut TestAppContext) {
    let _test_guard = ui_test_lock();
    let workspace_directory = tempdir().expect("workspace");
    std::fs::create_dir_all(workspace_directory.path().join("src/nested"))
        .expect("create nested folder");
    std::fs::create_dir(workspace_directory.path().join("empty")).expect("create empty folder");
    std::fs::write(workspace_directory.path().join("notes.txt"), "root").expect("write root file");
    std::fs::write(
        workspace_directory.path().join("src/nested/child.txt"),
        "nested",
    )
    .expect("write nested file");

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
    cx.run_until_parked();

    cx.read(|cx| {
        assert_eq!(
            workspace
                .read(cx)
                .explorer_loaded_directory_count_for_test(),
            1
        );
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("activity-explorer", cx);
        window.render_frame(cx);
        assert!(window.find("explorer/folder/empty").visible());
        assert!(window.find("explorer/folder/src").visible());
        assert!(window.try_find("explorer/folder/src/nested").is_none());
        assert!(window.try_find("explorer-src/nested/child.txt").is_none());

        window.click("explorer/folder/src", cx);
    })
    .expect("expand first explorer folder");
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            workspace
                .read(cx)
                .explorer_loaded_directory_count_for_test(),
            2
        );
        assert!(window.find("explorer/folder/src/nested").visible());
        assert!(window.try_find("explorer-src/nested/child.txt").is_none());

        window.click("explorer/folder/src/nested", cx);
    })
    .expect("expand nested explorer folder");
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            workspace
                .read(cx)
                .explorer_loaded_directory_count_for_test(),
            3
        );
        assert!(window.find("explorer-src/nested/child.txt").visible());
    })
    .expect("lazy-load explorer folders");
}

#[gpui_kit::test]
fn explorer_ignores_stale_workspace_scan_after_root_change(cx: &mut TestAppContext) {
    let _test_guard = ui_test_lock();
    let first = tempdir().expect("first workspace");
    let second = tempdir().expect("second workspace");
    std::fs::write(first.path().join("old.txt"), "old").expect("write old file");
    std::fs::write(second.path().join("new.txt"), "new").expect("write new file");

    cx.update(gpui_kit::init);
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
            workspace.open_workspace_path(first.path().to_path_buf(), cx);
            workspace.open_workspace_path(second.path().to_path_buf(), cx);
        });
    });
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("activity-explorer", cx);
        window.render_frame(cx);
        assert!(window.find("explorer-new.txt").visible());
        assert!(window.try_find("explorer-old.txt").is_none());
    })
    .expect("show latest workspace explorer");
    assert_eq!(
        cx.read(|cx| {
            workspace
                .read(cx)
                .explorer_loaded_directory_count_for_test()
        }),
        1
    );
}

#[gpui_kit::test]
#[expect(
    clippy::await_holding_lock,
    reason = "GPUI localization is process-global, so this async UI test must own the serial test lock for its full lifecycle"
)]
async fn stopping_search_preserves_results_until_a_new_search_starts(cx: &mut TestAppContext) {
    let _test_guard = ui_test_lock();
    cx.executor().allow_parking();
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
    find_plus_gpui::i18n::set_language(Language::SimplifiedChinese);
    cx.update(|cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.open_workspace_path(workspace_directory.path().to_path_buf(), cx);
        });
    });

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("run-search").visible());
        assert!(window.try_find("cancel-search").is_none());

        window.click("query-input", cx);
        window.input("needle", cx);
        window.press("enter", cx);
    })
    .expect("start first search");

    cx.wait_for(handle, Duration::from_secs(5), |window, _| {
        window.try_find("result-file-notes.txt").is_some()
            && window.try_find("cancel-search").is_none()
    })
    .await;

    cx.update(|cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.set_search_running_for_test(cx);
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("result-file-notes.txt").visible());
        let stop = window.find("cancel-search");
        assert!(stop.visible());
        assert_eq!(stop.label(), Some("停止搜索"));
        window.click("cancel-search", cx);
        window.render_frame(cx);

        assert!(window.try_find("cancel-search").is_none());
        assert!(window.find("run-search").visible());
        assert!(window.find("result-file-notes.txt").visible());

        window.click("run-search", cx);
        window.render_frame(cx);
        assert!(window.find("cancel-search").visible());
        assert!(window.try_find("result-file-notes.txt").is_none());
    })
    .expect("preserve results while stopping and clear them when searching restarts");

    cx.wait_for(handle, Duration::from_secs(5), |window, _| {
        window.try_find("result-file-notes.txt").is_some()
    })
    .await;
}

#[gpui_kit::test]
#[expect(
    clippy::await_holding_lock,
    reason = "GPUI localization is process-global, so this async UI test must own the serial test lock for its full lifecycle"
)]
async fn pressing_enter_during_search_cancels_it_and_starts_the_new_query(cx: &mut TestAppContext) {
    let _test_guard = ui_test_lock();
    let workspace_directory = tempdir().expect("workspace");
    std::fs::write(workspace_directory.path().join("old.txt"), "needle\n")
        .expect("write old fixture");
    std::fs::write(workspace_directory.path().join("new.txt"), "target\n")
        .expect("write new fixture");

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
        workspace.update(cx, |workspace, cx| {
            workspace.set_search_running_for_test(cx);
        });
        window.render_frame(cx);
        assert!(window.find("cancel-search").visible());

        window.click("query-input", cx);
        window.press("secondary-a", cx);
        window.input("target", cx);
        window.press("enter", cx);
    })
    .expect("replace the active search from the query input");

    cx.executor().allow_parking();
    cx.wait_for(handle, Duration::from_secs(30), |window, _| {
        window.try_find("result-file-new.txt").is_some()
            && window.try_find("result-file-old.txt").is_none()
    })
    .await;

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("result-file-new.txt").visible());
        assert!(window.try_find("result-file-old.txt").is_none());
    })
    .expect("show only the replacement search result");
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
        window.click("search-mode-regex", cx);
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
async fn search_results_and_explorer_items_expose_file_context_menus(cx: &mut TestAppContext) {
    let _test_guard = ui_test_lock();
    cx.executor().allow_parking();
    let workspace_directory = tempdir().expect("workspace");
    let nested_directory = workspace_directory.path().join("nested");
    std::fs::create_dir(&nested_directory).expect("create nested directory");
    let notes_path = nested_directory.join("notes.txt");
    std::fs::write(&notes_path, "needle\n").expect("write searchable file");
    let folder_path_text = nested_directory.display().to_string();
    let file_path_text = notes_path.display().to_string();

    cx.update(|cx| {
        gpui_kit::init(cx);
        register_keybindings(cx);
    });
    find_plus_gpui::i18n::set_language(Language::SimplifiedChinese);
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
        window.try_find("result-file-nested/notes.txt").is_some()
            && window
                .try_find("result-match-nested/notes.txt-line-1-1")
                .is_some()
    })
    .await;

    for element_id in [
        "result-file-nested/notes.txt",
        "result-match-nested/notes.txt-line-1-1",
    ] {
        open_context_menu(cx, handle, element_id);
        cx.update_window(handle, |_, window, _| {
            for label in ["复制", "从系统打开", "在资源管理器中浏览"] {
                assert!(
                    window.find_by_label(label).visible(),
                    "search result context menu should show {label}"
                );
            }
        })
        .expect("verify search result context menu");
        click_menu_label(cx, handle, "复制");
        assert_eq!(
            cx.read_from_clipboard()
                .and_then(|item| item.text())
                .as_deref(),
            Some(file_path_text.as_str())
        );
    }

    cx.update_window(handle, |_, window, cx| {
        window.click("activity-explorer", cx);
        window.render_frame(cx);
    })
    .expect("show explorer");
    cx.wait_for(handle, Duration::from_secs(5), |window, _| {
        window.try_find("explorer/folder/nested").is_some()
    })
    .await;

    open_context_menu(cx, handle, "explorer/folder/nested");
    cx.update_window(handle, |_, window, _| {
        for label in ["复制", "从系统打开", "在资源管理器中浏览"] {
            assert!(
                window.find_by_label(label).visible(),
                "explorer context menu should show {label}"
            );
        }
    })
    .expect("verify explorer folder context menu");
    click_menu_label(cx, handle, "复制");
    assert_eq!(
        cx.read_from_clipboard()
            .and_then(|item| item.text())
            .as_deref(),
        Some(folder_path_text.as_str())
    );

    cx.update_window(handle, |_, window, cx| {
        window.click("explorer/folder/nested", cx);
        window.render_frame(cx);
    })
    .expect("expand nested folder");
    cx.wait_for(handle, Duration::from_secs(5), |window, _| {
        window.try_find("explorer-nested/notes.txt").is_some()
    })
    .await;
    open_context_menu(cx, handle, "explorer-nested/notes.txt");
    cx.update_window(handle, |_, window, _| {
        for label in ["复制", "从系统打开", "在资源管理器中浏览"] {
            assert!(
                window.find_by_label(label).visible(),
                "explorer context menu should show {label}"
            );
        }
    })
    .expect("verify explorer file context menu");
    click_menu_label(cx, handle, "复制");
    assert_eq!(
        cx.read_from_clipboard()
            .and_then(|item| item.text())
            .as_deref(),
        Some(file_path_text.as_str())
    );

    find_plus_gpui::i18n::set_language(Language::English);
    open_context_menu(cx, handle, "explorer-nested/notes.txt");
    cx.update_window(handle, |_, window, cx| {
        for label in ["Copy", "Open with system", "Browse in File Explorer"] {
            assert!(window.find_by_label(label).visible());
        }
        window.press("escape", cx);
    })
    .expect("verify localized explorer context menu");
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find_by_label("Copy").is_none());
    })
    .expect("dismiss explorer context menu");
    find_plus_gpui::i18n::set_language(Language::SimplifiedChinese);
}

#[gpui_kit::test]
#[expect(
    clippy::await_holding_lock,
    reason = "GPUI localization is process-global, so this async UI test must own the serial test lock for its full lifecycle"
)]
async fn search_defaults_to_literal_and_tokenized_control_splits_queries_into_words(
    cx: &mut TestAppContext,
) {
    let _test_guard = ui_test_lock();
    cx.executor().allow_parking();
    let workspace_directory = tempdir().expect("workspace");
    std::fs::write(
        workspace_directory.path().join("notes.txt"),
        "这里讨论中文，并且提供分词搜索能力\n",
    )
    .expect("write source");

    cx.update(|cx| {
        gpui_kit::init(cx);
        register_keybindings(cx);
    });
    find_plus_gpui::i18n::set_language(Language::SimplifiedChinese);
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
            |window, cx| {
                cx.new(|cx| Workspace::new_with_config(window, AppConfig::default(), None, cx))
            },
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
        for (id, label, toggled) in [
            ("search-mode-literal", "普通搜索", true),
            ("search-mode-tokenized", "分词搜索", false),
            ("search-mode-regex", "使用正则表达式", false),
        ] {
            let control = window.find(id);
            assert!(control.visible());
            assert_eq!(control.label(), Some(label));
            assert_eq!(control.checked(), Some(toggled));
        }
        window.click("search-mode-tokenized", cx);
        window.click("query-input", cx);
        window.input("中文分词", cx);
        window.press("enter", cx);
    })
    .expect("start tokenized search");

    cx.wait_for(handle, Duration::from_secs(5), |window, _| {
        window.try_find("result-file-notes.txt").is_some()
    })
    .await;

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("result-file-notes.txt").visible());
    })
    .expect("show tokenized search result");
}

#[gpui_kit::test]
#[cfg(feature = "test-support")]
#[expect(
    clippy::await_holding_lock,
    reason = "GPUI localization is process-global, so this async UI test must own the serial test lock for its full lifecycle"
)]
async fn pdf_pages_scroll_continuously_and_navigation_can_hide_and_reopen(cx: &mut TestAppContext) {
    if find_plus_core::pdfium_library().is_none() {
        return;
    }
    let _test_guard = ui_test_lock();
    cx.executor().allow_parking();
    let workspace_directory = tempdir().expect("workspace");
    let pdf_path = workspace_directory.path().join("linked.pdf");
    write_linked_pdf(&pdf_path);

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
        .expect("open PDF reader window")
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
        window.try_find("explorer-linked.pdf").is_some()
    })
    .await;
    cx.update_window(handle, |_, window, cx| {
        window.click("explorer-linked.pdf", cx);
        window.render_frame(cx);
    })
    .expect("open linked PDF");
    cx.wait_for(handle, Duration::from_secs(20), |window, _| {
        window
            .try_find("page-object-layer-linked.pdf-1")
            .is_some_and(|layer| layer.visible())
    })
    .await;

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("document-navigation-linked.pdf").visible());
        assert!(
            window
                .find("document-navigation-pages-root-linked.pdf")
                .visible()
        );
        assert!(
            window
                .find("document-navigation-headings-root-linked.pdf")
                .visible()
        );
        assert!(window.find_by_label("Chapter 1").visible());
        assert!(window.find_by_label("Section 1.1").visible());
        assert!(window.find_by_label("Chapter 2").visible());
        window.click("close-document-navigation", cx);
        window.render_frame(cx);
        assert!(window.try_find("document-navigation-linked.pdf").is_none());
        assert!(
            window
                .find("collapsed-document-navigation-linked.pdf")
                .visible()
        );
        assert!(window.find("open-document-navigation").visible());
        window.click("open-document-navigation", cx);
        window.render_frame(cx);
        assert!(window.find("document-navigation-linked.pdf").visible());
        window.click("close-document-navigation", cx);
        window.render_frame(cx);
        window.click("toggle-document-navigation", cx);
        window.render_frame(cx);
        assert!(window.find("document-navigation-linked.pdf").visible());
    })
    .expect("hide and reopen PDF page navigation");
    let scrollbar_overlay = cx
        .update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            (
                window.find("page-viewer-linked.pdf").bounds(),
                window.find("page-scrollbar-linked.pdf").bounds(),
            )
        })
        .expect("read PDF scrollbar geometry");
    assert!(
        (f32::from(scrollbar_overlay.1.left()) - f32::from(scrollbar_overlay.0.left())).abs()
            <= 1.0
            && (f32::from(scrollbar_overlay.1.bottom()) - f32::from(scrollbar_overlay.0.bottom()))
                .abs()
                <= 1.0,
        "the scrollbar overlay must stay anchored to the document viewport: viewer={:?}, scrollbar={:?}",
        scrollbar_overlay.0,
        scrollbar_overlay.1
    );
    let pdf_scroll_extent = cx
        .read(|cx| workspace.read(cx).active_page_scroll_extent_for_test())
        .expect("read PDF scroll extent");
    assert!(
        pdf_scroll_extent.0 <= 1.0,
        "a fit-to-width PDF page must not create a spurious horizontal scroll range: {pdf_scroll_extent:?}"
    );

    cx.update_window(handle, |_, window, cx| {
        window.click("document-outline-linked.pdf-1-page-2", cx);
        window.render_frame(cx);
    })
    .expect("open PDF page 2 from the nested heading tree");
    let outline_wait_workspace = workspace.clone();
    cx.wait_for(handle, Duration::from_secs(20), move |window, cx| {
        if outline_wait_workspace
            .read(cx)
            .active_page_error_for_test()
            .is_some()
        {
            return true;
        }
        window
            .try_find("rendered-page-image-linked.pdf-2")
            .is_some_and(|image| image.visible())
    })
    .await;
    let pdf_page_error = cx.read(|cx| workspace.read(cx).active_page_error_for_test());
    assert!(
        pdf_page_error.is_none(),
        "PDF page 2 should render from the nested outline: {pdf_page_error:?}"
    );
    cx.update_window(handle, |_, window, _| {
        assert!(
            window
                .try_find("rendered-page-image-linked.pdf-2")
                .is_some_and(|image| image.visible())
        );
    })
    .expect("verify the rendered PDF page 2 image");
    assert_eq!(
        cx.read(|cx| workspace.read(cx).active_page_for_test()),
        Some(2)
    );

    cx.update_window(handle, |_, window, cx| {
        window.click("document-navigation-linked.pdf-1", cx);
        window.render_frame(cx);
    })
    .expect("return to PDF page 1 from the page tree");
    cx.wait_for(handle, Duration::from_secs(20), |window, _| {
        window
            .find("page-position-label")
            .label()
            .is_some_and(|label| label == "1 / 2")
    })
    .await;

    cx.update_window(handle, |_, window, cx| {
        window.click("document-navigation-linked.pdf-2", cx);
        window.render_frame(cx);
    })
    .expect("open PDF page 2 from page navigation");
    let page_wait_workspace = workspace.clone();
    cx.wait_for(handle, Duration::from_secs(20), move |window, cx| {
        if page_wait_workspace
            .read(cx)
            .active_page_error_for_test()
            .is_some()
        {
            return true;
        }
        window
            .try_find("rendered-page-image-linked.pdf-2")
            .is_some_and(|image| image.visible())
    })
    .await;
    let page_navigation_error = cx.read(|cx| workspace.read(cx).active_page_error_for_test());
    assert!(
        page_navigation_error.is_none(),
        "PDF page 2 should open from the page tree: {page_navigation_error:?}"
    );
    assert_eq!(
        cx.update_window(handle, |_, window, _| {
            window
                .find("page-position-label")
                .label()
                .map(str::to_owned)
        })
        .expect("read selected PDF page"),
        Some("2 / 2".to_owned())
    );

    cx.update_window(handle, |_, window, cx| {
        window.scroll(
            "page-viewer-linked.pdf",
            ScrollDelta::Pixels(point(px(0.), px(10_000.))),
            cx,
        );
        window.render_frame(cx);
    })
    .expect("scroll PDF back to page 1");
    cx.wait_for(handle, Duration::from_secs(20), |window, _| {
        window
            .find("page-position-label")
            .label()
            .is_some_and(|label| label == "1 / 2")
    })
    .await;

    cx.update_window(handle, |_, window, cx| {
        window.scroll(
            "page-viewer-linked.pdf",
            ScrollDelta::Pixels(point(px(0.), px(-10_000.))),
            cx,
        );
        window.render_frame(cx);
    })
    .expect("scroll PDF down to page 2");
    cx.wait_for(handle, Duration::from_secs(20), |window, _| {
        window
            .find("page-position-label")
            .label()
            .is_some_and(|label| label == "2 / 2")
    })
    .await;

    let zoom_before = cx
        .read(|cx| workspace.read(cx).active_page_zoom_for_test())
        .expect("read PDF zoom");
    cx.update_window(handle, |_, window, cx| {
        window.scroll(
            "page-viewer-linked.pdf",
            ScrollDelta::Lines(point(0., -1.)),
            cx,
        );
    })
    .expect("scroll PDF without zoom");
    let zoom_after_scroll = cx
        .read(|cx| workspace.read(cx).active_page_zoom_for_test())
        .expect("read PDF zoom after scrolling");
    assert_eq!(
        zoom_after_scroll, zoom_before,
        "plain mouse-wheel scrolling must not change document zoom"
    );

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window
                .try_find("rendered-page-image-linked.pdf-2")
                .is_some_and(|image| image.visible()),
            "PDF page 2 should be rendered before zooming"
        );
        window.set_modifiers(Modifiers::control());
        window.scroll(
            "page-viewer-linked.pdf",
            ScrollDelta::Lines(point(0., 1.)),
            cx,
        );
        window.set_modifiers(Modifiers::none());
        window.render_frame(cx);
        assert!(
            window
                .try_find("rendered-page-image-linked.pdf-2")
                .is_some_and(|image| image.visible()),
            "zooming must keep the rendered page visible while the new DPI renders"
        );
        assert!(
            window
                .try_find("page-render-placeholder-linked.pdf-2")
                .is_none(),
            "zooming must not replace the rendered page with a loading placeholder"
        );
    })
    .expect("zoom PDF in with Ctrl and mouse wheel");
    let zoom_in = cx
        .read(|cx| workspace.read(cx).active_page_zoom_for_test())
        .expect("read zoomed-in PDF zoom");
    assert!(
        zoom_in > zoom_before,
        "Ctrl+wheel up should zoom in: before={zoom_before}, after={zoom_in}"
    );

    cx.update_window(handle, |_, window, cx| {
        window.set_modifiers(Modifiers::control());
        window.scroll(
            "page-viewer-linked.pdf",
            ScrollDelta::Lines(point(0., -1.)),
            cx,
        );
        window.set_modifiers(Modifiers::none());
    })
    .expect("zoom PDF out with Ctrl and mouse wheel");
    let zoom_out = cx
        .read(|cx| workspace.read(cx).active_page_zoom_for_test())
        .expect("read zoomed-out PDF zoom");
    assert!(
        (zoom_out - zoom_before).abs() < 0.001,
        "Ctrl+wheel down should zoom out: before={zoom_before}, after={zoom_out}"
    );
    let zoom_wait_workspace = workspace.clone();
    cx.wait_for(handle, Duration::from_secs(20), move |window, cx| {
        if zoom_wait_workspace
            .read(cx)
            .active_page_error_for_test()
            .is_some()
        {
            return true;
        }
        window
            .try_find("rendered-page-image-linked.pdf-2")
            .is_some_and(|image| image.visible())
    })
    .await;
    let zoom_page_error = cx.read(|cx| workspace.read(cx).active_page_error_for_test());
    assert!(
        zoom_page_error.is_none(),
        "PDF page 2 should rerender after zoom: {zoom_page_error:?}"
    );
}

#[gpui_kit::test]
#[cfg(feature = "test-support")]
#[expect(
    clippy::await_holding_lock,
    reason = "GPUI localization is process-global, so this async UI test must own the serial test lock for its full lifecycle"
)]
async fn opened_json_result_is_reused_and_keeps_keyword_highlight(cx: &mut TestAppContext) {
    let _test_guard = ui_test_lock();
    cx.executor().allow_parking();
    let workspace_directory = tempdir().expect("workspace");
    std::fs::write(
        workspace_directory.path().join("data.json"),
        "{\n  \"first\": \"needle one\",\n  \"second\": \"needle two\"\n}\n",
    )
    .expect("write JSON source");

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
    .expect("search JSON");
    cx.wait_for(handle, Duration::from_secs(5), |window, _| {
        window
            .try_find("result-match-data.json-line-2-13")
            .is_some()
            && window
                .try_find("result-match-data.json-line-3-14")
                .is_some()
    })
    .await;

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("result-match-data.json-line-2-13", cx);
    })
    .expect("open first JSON match");
    cx.wait_for(handle, Duration::from_secs(5), |window, _| {
        window
            .try_find("text-viewer-content-data.json")
            .is_some_and(|viewer| viewer.visible())
    })
    .await;
    let first_state = cx.update(|cx| {
        let workspace = workspace.read(cx);
        (
            workspace.document_load_count_for_test(),
            workspace.tab_count_for_test(),
            workspace.active_selected_line_for_test(),
            workspace.active_text_search_span_count_for_test(),
        )
    });
    assert_eq!(first_state, (1, 1, Some(2), 2));

    cx.update_window(handle, |_, window, cx| {
        window.click("result-match-data.json-line-3-14", cx);
        window.render_frame(cx);
    })
    .expect("reveal second JSON match");
    let second_state = cx.update(|cx| {
        let workspace = workspace.read(cx);
        (
            workspace.document_load_count_for_test(),
            workspace.tab_count_for_test(),
            workspace.active_selected_line_for_test(),
            workspace.active_text_search_span_count_for_test(),
        )
    });
    assert_eq!(second_state, (1, 1, Some(3), 2));
}

#[gpui_kit::test]
#[cfg(feature = "test-support")]
#[expect(
    clippy::await_holding_lock,
    reason = "GPUI localization is process-global, so this async UI test must own the serial test lock for its full lifecycle"
)]
async fn opening_csv_shows_a_loading_state_before_becoming_interactive(cx: &mut TestAppContext) {
    let _test_guard = ui_test_lock();
    cx.executor().allow_parking();
    let workspace_directory = tempdir().expect("workspace");
    let mut csv = String::from("id,value\n");
    for index in 0..2000 {
        csv.push_str(&format!("{index},needle value {index}\n"));
    }
    std::fs::write(workspace_directory.path().join("data.csv"), &csv).expect("write CSV");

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
        window.try_find("explorer-data.csv").is_some()
    })
    .await;

    cx.update_window(handle, |_, window, cx| {
        window.click("explorer-data.csv", cx);
        window.render_frame(cx);
        assert!(window.find("document-loading-data.csv").visible());
    })
    .expect("show CSV loading state");
    cx.wait_for(handle, Duration::from_secs(10), |window, _| {
        window
            .try_find("text-viewer-content-data.csv")
            .is_some_and(|viewer| viewer.visible())
    })
    .await;
    assert!(!cx.read(|cx| workspace.read(cx).active_tab_loading_for_test()));
    cx.update_window(handle, |_, window, cx| {
        window.click("text-viewer-content-data.csv", cx);
        window.press("secondary-a", cx);
        window.press("secondary-c", cx);
    })
    .expect("select and copy the complete CSV");
    cx.wait_for(handle, Duration::from_secs(5), |_, cx| {
        cx.read_from_clipboard()
            .and_then(|item| item.text())
            .is_some_and(|text| !text.is_empty())
    })
    .await;
    let clipboard = cx
        .read_from_clipboard()
        .and_then(|item| item.text())
        .unwrap_or_default();
    assert_eq!(
        clipboard,
        csv.strip_suffix('\n')
            .expect("CSV fixture ends with a newline")
    );
}

#[gpui_kit::test]
fn sidebar_width_is_preserved_across_collapse_and_navigation(cx: &mut TestAppContext) {
    let _test_guard = ui_test_lock();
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
    let initial_width = cx
        .update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.find("sidebar-panel").bounds().size.width
        })
        .expect("read initial sidebar width");

    cx.update_window(handle, |_, window, cx| {
        window.click("activity-search", cx);
        window.render_frame(cx);
        assert!(window.try_find("sidebar-panel").is_none());
        window.click("activity-search", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("sidebar-panel").bounds().size.width,
            initial_width
        );
        window.click("activity-explorer", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("sidebar-panel").bounds().size.width,
            initial_width
        );
    })
    .expect("verify sidebar widths");
}

#[gpui_kit::test]
#[expect(
    clippy::await_holding_lock,
    reason = "GPUI localization is process-global, so this async UI test must own the serial test lock for its full lifecycle"
)]
async fn overflowing_tabs_scroll_repeatedly_with_vertical_wheel(cx: &mut TestAppContext) {
    let _test_guard = ui_test_lock();
    cx.executor().allow_parking();
    let workspace_directory = tempdir().expect("workspace");
    for index in 1..=9 {
        std::fs::write(
            workspace_directory
                .path()
                .join(format!("file-{index:02}.txt")),
            "needle\n",
        )
        .expect("write tab fixture");
    }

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

    for index in 1..=9 {
        let name = format!("file-{index:02}.txt");
        let explorer_id = format!("explorer-{name}");
        let explorer_for_wait = explorer_id.clone();
        cx.wait_for(handle, Duration::from_secs(5), move |window, _| {
            window.try_find(explorer_for_wait.clone()).is_some()
        })
        .await;
        let click_id = explorer_id.clone();
        cx.update_window(handle, move |_, window, cx| {
            window.click(click_id.clone(), cx);
            window.render_frame(cx);
        })
        .expect("open tab fixture");
        let tab_id = format!("document-tab-{name}");
        let loading_id = format!("document-loading-{name}");
        cx.wait_for(handle, Duration::from_secs(5), move |window, _| {
            window.try_find(tab_id.clone()).is_some()
                && window.try_find(loading_id.clone()).is_none()
        })
        .await;
    }

    cx.update_window(handle, |_, window, cx| {
        let active_tab = "document-tab-file-09.txt";
        window.render_frame(cx);
        let tab_bar = window.find("tab-bar").bounds();
        let active_bounds = window.find(active_tab).bounds();
        assert!(active_bounds.left() >= tab_bar.left());
        assert!(
            active_bounds.right() <= tab_bar.right(),
            "the newly opened tab must be fully visible: tab={active_bounds:?}, bar={tab_bar:?}"
        );
        let before = active_bounds.left();
        window.scroll("tab-bar", ScrollDelta::Pixels(point(px(0.), px(60.))), cx);
        window.render_frame(cx);
        let after_first = window.find(active_tab).bounds().left();
        assert!(after_first > before);
        window.scroll("tab-bar", ScrollDelta::Pixels(point(px(0.), px(60.))), cx);
        window.render_frame(cx);
        let after_second = window.find(active_tab).bounds().left();
        assert!(after_second > after_first);
        window.scroll("tab-bar", ScrollDelta::Pixels(point(px(0.), px(-60.))), cx);
        window.render_frame(cx);
        let after_third = window.find(active_tab).bounds().left();
        assert!(after_third < after_second);
        window.scroll("tab-bar", ScrollDelta::Pixels(point(px(0.), px(-60.))), cx);
        window.render_frame(cx);
        let after_fourth = window.find(active_tab).bounds().left();
        assert!(after_fourth < after_third);
    })
    .expect("scroll overflowing tabs with the vertical wheel");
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
        window.click("settings-section-FileBrowser", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("settings-page-title").label(),
            Some("文件浏览器")
        );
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
fn folder_context_menu_setting_toggles_in_workspace_config(cx: &mut TestAppContext) {
    let _test_guard = ui_test_lock();
    cx.update(gpui_kit::init);
    let (handle, workspace) = cx.update(|cx| {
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
        window.click("settings-section-FileBrowser", cx);
        window.render_frame(cx);

        assert_eq!(
            window.find("folder-context-menu-toggle").checked(),
            Some(true)
        );
        window.click("folder-context-menu-toggle", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("folder-context-menu-toggle").checked(),
            Some(false)
        );
    })
    .expect("disable folder context menu");
    assert!(!cx.update(|cx| workspace.read(cx).folder_context_menu_enabled_for_test()));

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("folder-context-menu-toggle").checked(),
            Some(false)
        );
        window.click("folder-context-menu-toggle", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("folder-context-menu-toggle").checked(),
            Some(true)
        );
    })
    .expect("enable folder context menu");
    assert!(cx.update(|cx| workspace.read(cx).folder_context_menu_enabled_for_test()));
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
#[cfg(feature = "test-support")]
#[expect(
    clippy::await_holding_lock,
    reason = "GPUI localization and dialog state are process-global, so this async UI test must own the serial test lock for its full lifecycle"
)]
async fn image_search_prompts_to_install_a_missing_image_model(cx: &mut TestAppContext) {
    let _test_guard = ui_test_lock();
    cx.executor().allow_parking();
    let workspace_directory = tempdir().expect("workspace");
    std::fs::write(workspace_directory.path().join("notes.txt"), "dog\n").expect("write source");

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
            workspace.set_model_download_progress_for_test("image", 0.0);
            cx.notify();
        });
    });

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("search-kind-ImageDescription", cx);
        window.click("query-input", cx);
        window.input("dog", cx);
        window.press("enter", cx);
    })
    .expect("start image search with missing model");
    cx.wait_for(handle, Duration::from_secs(2), |window, _| {
        window.try_find("dialog").is_some()
    })
    .await;
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find_by_label("安装图像理解模型？").visible());
        assert_eq!(window.find("ok").label(), Some("下载并搜索"));
        window.press("escape", cx);
    })
    .expect("verify image model install prompt");
    cx.wait_for(handle, Duration::from_secs(2), |window, _| {
        window.try_find("dialog").is_none()
    })
    .await;
}

#[gpui_kit::test]
#[cfg(feature = "test-support")]
#[expect(
    clippy::await_holding_lock,
    reason = "GPUI localization and dialog state are process-global, so this async UI test must own the serial test lock for its full lifecycle"
)]
async fn audio_search_prompts_to_install_a_missing_audio_model(cx: &mut TestAppContext) {
    let _test_guard = ui_test_lock();
    cx.executor().allow_parking();
    let workspace_directory = tempdir().expect("workspace");
    std::fs::write(workspace_directory.path().join("notes.txt"), "barking\n")
        .expect("write source");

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
            workspace.set_model_download_progress_for_test("audio", 0.0);
            cx.notify();
        });
    });

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("search-kind-AudioDescription", cx);
        window.click("query-input", cx);
        window.input("barking", cx);
        window.press("enter", cx);
    })
    .expect("start audio search with missing model");
    cx.wait_for(handle, Duration::from_secs(2), |window, _| {
        window.try_find("dialog").is_some()
    })
    .await;
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find_by_label("安装声音事件模型（预留）？").visible());
        assert_eq!(window.find("ok").label(), Some("下载并搜索"));
        window.press("escape", cx);
    })
    .expect("verify audio model install prompt");
    cx.wait_for(handle, Duration::from_secs(2), |window, _| {
        window.try_find("dialog").is_none()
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
    cx.wait_for(handle, Duration::from_secs(5), |_, cx| {
        cx.read_from_clipboard()
            .and_then(|item| item.text())
            .is_some_and(|text| text.contains("needle in the second line"))
    })
    .await;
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
    cx.wait_for(handle, Duration::from_secs(5), |_, cx| {
        cx.read_from_clipboard()
            .and_then(|item| item.text())
            .is_some_and(|text| text.contains("LEGACYNEEDLE"))
    })
    .await;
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
    cx.wait_for(handle, Duration::from_secs(5), |_, cx| {
        cx.read_from_clipboard()
            .and_then(|item| item.text())
            .is_some_and(|text| text.contains("EXCELNEEDLE"))
    })
    .await;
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
    cx.wait_for(handle, Duration::from_secs(5), |_, cx| {
        cx.read_from_clipboard()
            .is_some_and(|item| item.text().is_none())
    })
    .await;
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
    cx.wait_for(handle, Duration::from_secs(5), |_, cx| {
        cx.read_from_clipboard()
            .is_some_and(|item| item.text().as_deref() != Some("sentinel"))
    })
    .await;
    let clipboard = cx.read_from_clipboard().expect("clipboard item");
    assert_ne!(clipboard.text().as_deref(), Some("sentinel"));
    cx.update_window(handle, |_, window, cx| {
        cx.write_to_clipboard(ClipboardItem::new_string("sentinel".into()));
        window.press("secondary-a", cx);
        window.press("secondary-c", cx);
    })
    .expect("copy all slide objects");
    cx.wait_for(handle, Duration::from_secs(5), |_, cx| {
        cx.read_from_clipboard()
            .is_some_and(|item| item.text().as_deref() != Some("sentinel"))
    })
    .await;
    let all = cx.read_from_clipboard().expect("all-object clipboard item");
    assert_ne!(all.text().as_deref(), Some("sentinel"));
}

#[gpui_kit::test]
#[expect(
    clippy::await_holding_lock,
    reason = "GPUI localization is process-global, so this async UI test must own the serial test lock for its full lifecycle"
)]
async fn word_page_text_can_be_drag_selected_and_copied(cx: &mut TestAppContext) {
    if std::env::var_os("FIND_PLUS_OFFICE_FONT").is_none()
        || find_plus_core::pdfium_library().is_none()
    {
        return;
    }
    let _test_guard = ui_test_lock();
    cx.executor().allow_parking();
    let workspace_directory = tempdir().expect("workspace");
    let fixture =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/word-source.docx");
    let word_path = workspace_directory.path().join("word.docx");
    std::fs::copy(&fixture, &word_path).expect("copy Word fixture");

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
        window.try_find("explorer-word.docx").is_some()
    })
    .await;
    cx.update_window(handle, |_, window, cx| {
        window.click("explorer-word.docx", cx);
        window.render_frame(cx);
    })
    .expect("open Word document");
    cx.wait_for(handle, Duration::from_secs(20), |window, _| {
        window
            .try_find("page-object-layer-word.docx-1")
            .is_some_and(|layer| layer.visible())
    })
    .await;

    let page = find_plus_core::extract_office_page_objects(
        &word_path,
        1,
        &workspace_directory.path().join("cache"),
    )
    .expect("extract positioned Word text");
    let first = page
        .text_glyphs()
        .iter()
        .find(|glyph| glyph.bounds().is_visible())
        .expect("first visible glyph")
        .bounds();
    let last = page
        .text_glyphs()
        .iter()
        .rev()
        .find(|glyph| glyph.bounds().is_visible())
        .expect("last visible glyph")
        .bounds();
    cx.update_window(handle, |_, window, cx| {
        let layer = window.find("page-object-layer-word.docx-1").bounds();
        let width = f32::from(layer.size.width);
        let height = f32::from(layer.size.height);
        let start = point(
            layer.origin.x + px((first.x() + first.width() / 2.0) * width),
            layer.origin.y + px((first.y() + first.height() / 2.0) * height),
        );
        let end = point(
            layer.origin.x + px((last.x() + last.width() / 2.0) * width),
            layer.origin.y + px((last.y() + last.height() / 2.0) * height),
        );
        window.drag(start, end, cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("page-text-selection-word.docx-0")
                .is_some_and(|selection| selection.visible())
        );
        window.press("secondary-c", cx);
    })
    .expect("drag-select Word text");
    cx.wait_for(handle, Duration::from_secs(5), |_, cx| {
        cx.read_from_clipboard()
            .and_then(|item| item.text())
            .is_some_and(|text| text.contains("WORDNEEDLE"))
    })
    .await;
    let clipboard = cx
        .read_from_clipboard()
        .and_then(|item| item.text())
        .unwrap_or_default();
    assert!(clipboard.contains("WORDNEEDLE"));
}

#[gpui_kit::test]
#[cfg(feature = "test-support")]
#[expect(
    clippy::await_holding_lock,
    reason = "GPUI localization is process-global, so this async UI test must own the serial test lock for its full lifecycle"
)]
async fn multi_page_word_navigates_every_rendered_page(cx: &mut TestAppContext) {
    if !word_runtime_ready() {
        assert!(
            std::env::var_os("FIND_PLUS_RUNTIME_DIR").is_none(),
            "runtime directory is configured but the Word renderer prerequisites are missing"
        );
        return;
    }
    let _test_guard = ui_test_lock();
    cx.executor().allow_parking();
    let workspace_directory = tempdir().expect("workspace");
    std::fs::copy(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/word-multipage.docx"),
        workspace_directory.path().join("multipage.docx"),
    )
    .expect("copy multipage Word fixture");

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
        window.try_find("explorer-multipage.docx").is_some()
    })
    .await;
    cx.update_window(handle, |_, window, cx| {
        window.click("explorer-multipage.docx", cx);
        window.render_frame(cx);
    })
    .expect("open multipage Word document");
    cx.wait_for(handle, Duration::from_secs(5), |window, _| {
        window
            .try_find("rendered-page-image-multipage.docx-1")
            .is_some_and(|image| image.visible())
    })
    .await;
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("document-navigation-multipage.docx").visible());
        assert!(window.try_find_by_label("Office 页面").is_none());
        assert!(
            window
                .find("document-navigation-pages-root-multipage.docx")
                .visible()
        );
        assert!(
            window
                .find("document-navigation-headings-root-multipage.docx")
                .visible()
        );
        assert!(
            window
                .find("document-outline-multipage.docx-0-page-1")
                .visible()
        );
        assert!(window.find_by_label("WORDNEEDLE rich layout").visible());
        window.click("close-document-navigation", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("document-navigation-multipage.docx")
                .is_none()
        );
        assert!(
            window
                .find("collapsed-document-navigation-multipage.docx")
                .visible()
        );
        assert!(window.find("open-document-navigation").visible());
        window.click("open-document-navigation", cx);
        window.render_frame(cx);
        assert!(window.find("document-navigation-multipage.docx").visible());
        window.click("close-document-navigation", cx);
        window.render_frame(cx);
        window.click("toggle-document-navigation", cx);
        window.render_frame(cx);
        assert!(window.find("document-navigation-multipage.docx").visible());
    })
    .expect("hide and reopen Word page navigation");
    let word_scroll_extent = cx
        .read(|cx| workspace.read(cx).active_page_scroll_extent_for_test())
        .expect("read Word scroll extent");
    assert!(
        word_scroll_extent.0 <= 1.0,
        "a fit-to-width Word page must not create a spurious horizontal scroll range: {word_scroll_extent:?}"
    );
    let first_label = cx
        .update_window(handle, |_, window, _| {
            window
                .find("page-position-label")
                .label()
                .map(str::to_owned)
        })
        .expect("read first page label");
    assert_eq!(first_label.as_deref(), Some("1 / 3"));

    cx.update_window(handle, |_, window, cx| {
        window.click("document-navigation-multipage.docx-2", cx);
        window.render_frame(cx);
    })
    .expect("move to Word page 2 from page navigation");
    cx.wait_for(handle, Duration::from_secs(30), |window, _| {
        window
            .try_find("rendered-page-image-multipage.docx-2")
            .is_some_and(|image| image.visible())
    })
    .await;
    let second_label = cx
        .update_window(handle, |_, window, _| {
            window
                .find("page-position-label")
                .label()
                .map(str::to_owned)
        })
        .expect("read second page label");
    assert_eq!(second_label.as_deref(), Some("2 / 3"));
    assert_eq!(
        cx.read(|cx| workspace.read(cx).active_page_for_test()),
        Some(2)
    );

    cx.update_window(handle, |_, window, cx| {
        window.click("document-outline-multipage.docx-0-page-1", cx);
        window.render_frame(cx);
    })
    .expect("return to Word page 1 from its heading");
    cx.wait_for(handle, Duration::from_secs(30), |window, _| {
        window
            .find("page-position-label")
            .label()
            .is_some_and(|label| label == "1 / 3")
    })
    .await;
    assert_eq!(
        cx.read(|cx| workspace.read(cx).active_page_for_test()),
        Some(1)
    );

    cx.update_window(handle, |_, window, cx| {
        window.click("document-navigation-multipage.docx-2", cx);
        window.render_frame(cx);
    })
    .expect("return to Word page 2 from the page tree");
    cx.wait_for(handle, Duration::from_secs(30), |window, _| {
        window
            .try_find("rendered-page-image-multipage.docx-2")
            .is_some_and(|image| image.visible())
    })
    .await;

    cx.update_window(handle, |_, window, cx| {
        window.scroll(
            "page-viewer-multipage.docx",
            ScrollDelta::Pixels(point(px(0.), px(-10_000.))),
            cx,
        );
        window.render_frame(cx);
    })
    .expect("scroll continuously to Word page 3");
    cx.wait_for(handle, Duration::from_secs(30), |window, _| {
        window
            .try_find("rendered-page-image-multipage.docx-3")
            .is_some_and(|image| image.visible())
    })
    .await;
    let third_label = cx
        .update_window(handle, |_, window, _| {
            window
                .find("page-position-label")
                .label()
                .map(str::to_owned)
        })
        .expect("read third page label");
    assert_eq!(third_label.as_deref(), Some("3 / 3"));

    cx.update_window(handle, |_, window, cx| {
        window.click("page-previous", cx);
        window.render_frame(cx);
    })
    .expect("return to Word page 2");
    cx.wait_for(handle, Duration::from_secs(30), |window, _| {
        window
            .try_find("rendered-page-image-multipage.docx-2")
            .is_some_and(|image| image.visible())
    })
    .await;
    assert_eq!(
        cx.read(|cx| workspace.read(cx).active_page_for_test()),
        Some(2)
    );
}

#[gpui_kit::test]
#[cfg(feature = "test-support")]
#[expect(
    clippy::await_holding_lock,
    reason = "GPUI localization is process-global, so this async UI test must own the serial test lock for its full lifecycle"
)]
async fn multi_page_presentation_scrolls_continuously_and_uses_page_navigation(
    cx: &mut TestAppContext,
) {
    if !word_runtime_ready() {
        assert!(
            std::env::var_os("FIND_PLUS_RUNTIME_DIR").is_none(),
            "runtime directory is configured but the presentation renderer prerequisites are missing"
        );
        return;
    }
    let _test_guard = ui_test_lock();
    cx.executor().allow_parking();
    let workspace_directory = tempdir().expect("workspace");
    std::fs::copy(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/slides.pptx"),
        workspace_directory.path().join("deck.pptx"),
    )
    .expect("copy multipage presentation fixture");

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
        .expect("open presentation window")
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
    .expect("open multipage presentation");
    cx.wait_for(handle, Duration::from_secs(30), |window, _| {
        window
            .try_find("rendered-page-image-deck.pptx-1")
            .is_some_and(|image| image.visible())
    })
    .await;

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("document-navigation-deck.pptx").visible());
        assert!(
            window
                .find("document-navigation-pages-root-deck.pptx")
                .visible()
        );
        assert!(
            window
                .find("document-navigation-headings-root-deck.pptx")
                .visible()
        );
        assert!(window.find("document-outline-deck.pptx-0-page-1").visible());
        assert!(window.find("document-outline-deck.pptx-1-page-2").visible());
        assert!(
            window
                .find_by_label("SLIDENEEDLE presentation search")
                .visible()
        );
        assert!(window.find_by_label("SLIDENEEDLE second slide").visible());
        window.click("close-document-navigation", cx);
        window.render_frame(cx);
        assert!(window.try_find("document-navigation-deck.pptx").is_none());
        assert!(
            window
                .find("collapsed-document-navigation-deck.pptx")
                .visible()
        );
        assert!(window.find("open-document-navigation").visible());
        window.click("open-document-navigation", cx);
        window.render_frame(cx);
        assert!(window.find("document-navigation-deck.pptx").visible());
        window.click("close-document-navigation", cx);
        window.render_frame(cx);
        window.click("toggle-document-navigation", cx);
        window.render_frame(cx);
        assert!(window.find("document-navigation-deck.pptx").visible());
        window.click("zoom-in", cx);
        window.click("zoom-in", cx);
        window.render_frame(cx);
    })
    .expect("toggle presentation navigation and zoom the slide stream");
    cx.wait_for(handle, Duration::from_secs(30), |window, _| {
        window
            .try_find("rendered-page-image-deck.pptx-1")
            .is_some_and(|image| image.visible())
    })
    .await;

    cx.update_window(handle, |_, window, cx| {
        window.scroll(
            "page-viewer-deck.pptx",
            ScrollDelta::Pixels(point(px(0.), px(-10_000.))),
            cx,
        );
        window.render_frame(cx);
    })
    .expect("scroll continuously through presentation slides");
    cx.wait_for(handle, Duration::from_secs(30), |window, _| {
        window
            .try_find("rendered-page-image-deck.pptx-2")
            .is_some_and(|image| image.visible())
    })
    .await;
    assert_eq!(
        cx.read(|cx| workspace.read(cx).active_page_for_test()),
        Some(2)
    );

    cx.update_window(handle, |_, window, cx| {
        window.click("document-outline-deck.pptx-0-page-1", cx);
        window.render_frame(cx);
    })
    .expect("return to the first presentation slide from its heading");
    cx.wait_for(handle, Duration::from_secs(30), |window, _| {
        window
            .find("page-position-label")
            .label()
            .is_some_and(|label| label == "1 / 2")
    })
    .await;
    assert_eq!(
        cx.read(|cx| workspace.read(cx).active_page_for_test()),
        Some(1)
    );

    cx.update_window(handle, |_, window, cx| {
        window.click("document-outline-deck.pptx-1-page-2", cx);
        window.render_frame(cx);
    })
    .expect("open the second presentation slide from its heading");
    cx.wait_for(handle, Duration::from_secs(30), |window, _| {
        window
            .try_find("rendered-page-image-deck.pptx-2")
            .is_some_and(|image| image.visible())
    })
    .await;

    cx.update_window(handle, |_, window, cx| {
        window.click("document-navigation-deck.pptx-1", cx);
        window.render_frame(cx);
    })
    .expect("return to the first presentation slide from page navigation");
    cx.wait_for(handle, Duration::from_secs(30), |window, _| {
        window
            .try_find("rendered-page-image-deck.pptx-1")
            .is_some_and(|image| image.visible())
    })
    .await;
    assert_eq!(
        cx.read(|cx| workspace.read(cx).active_page_for_test()),
        Some(1)
    );

    cx.update_window(handle, |_, window, cx| {
        window.click("document-navigation-deck.pptx-2", cx);
        window.render_frame(cx);
    })
    .expect("open the second presentation slide from page navigation");
    cx.wait_for(handle, Duration::from_secs(30), |window, _| {
        window
            .try_find("rendered-page-image-deck.pptx-2")
            .is_some_and(|image| image.visible())
    })
    .await;
    assert_eq!(
        cx.read(|cx| workspace.read(cx).active_page_for_test()),
        Some(2)
    );
}

#[gpui_kit::test]
#[cfg(feature = "test-support")]
#[expect(
    clippy::await_holding_lock,
    reason = "GPUI localization is process-global, so this async UI test must own the serial test lock for its full lifecycle"
)]
async fn linked_document_ctrl_click_jumps_to_target_page(cx: &mut TestAppContext) {
    if find_plus_core::pdfium_library().is_none() {
        return;
    }
    let _test_guard = ui_test_lock();
    cx.executor().allow_parking();
    let workspace_directory = tempdir().expect("workspace");
    let pdf_path = workspace_directory.path().join("linked.pdf");
    write_linked_pdf(&pdf_path);
    let page =
        find_plus_core::extract_pdf_page_objects(&pdf_path, 1).expect("extract linked PDF page");
    let link = page.links().first().expect("clickable PDF link");
    let link_bounds = link.bounds();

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
        window.try_find("explorer-linked.pdf").is_some()
    })
    .await;
    cx.update_window(handle, |_, window, cx| {
        window.click("explorer-linked.pdf", cx);
        window.render_frame(cx);
    })
    .expect("open linked PDF");
    cx.wait_for(handle, Duration::from_secs(20), |window, _| {
        window
            .try_find("page-object-layer-linked.pdf-1")
            .is_some_and(|layer| layer.visible())
    })
    .await;

    let point_on_link = cx
        .update_window(handle, |_, window, _| {
            let layer = window.find("page-object-layer-linked.pdf-1").bounds();
            point(
                layer.origin.x
                    + px(
                        (link_bounds.x() + link_bounds.width() / 2.0) * f32::from(layer.size.width)
                    ),
                layer.origin.y
                    + px((link_bounds.y() + link_bounds.height() / 2.0)
                        * f32::from(layer.size.height)),
            )
        })
        .expect("read link position");
    let layer_origin = cx
        .update_window(handle, |_, window, _| {
            window
                .find("page-object-layer-linked.pdf-1")
                .bounds()
                .origin
        })
        .expect("read page layer origin");
    let offset = point(
        point_on_link.x - layer_origin.x,
        point_on_link.y - layer_origin.y,
    );

    cx.update_window(handle, |_, window, cx| {
        window.click_with_options(
            "page-object-layer-linked.pdf-1",
            ClickOptions::new().with_offset(offset),
            cx,
        );
        window.render_frame(cx);
    })
    .expect("plain click PDF link");
    assert_eq!(
        cx.read(|cx| workspace.read(cx).active_page_for_test()),
        Some(1),
        "a plain click must keep the current page"
    );

    cx.update_window(handle, |_, window, cx| {
        window.click_with_options(
            "page-object-layer-linked.pdf-1",
            ClickOptions::new()
                .with_offset(offset)
                .with_modifiers(Modifiers {
                    control: true,
                    ..Default::default()
                }),
            cx,
        );
        window.render_frame(cx);
    })
    .expect("Ctrl-click PDF link");
    assert_eq!(
        cx.read(|cx| workspace.read(cx).active_page_for_test()),
        Some(2),
        "Ctrl-click must follow the link to page two"
    );
}

#[gpui_kit::test]
#[cfg(feature = "test-support")]
#[expect(
    clippy::await_holding_lock,
    reason = "GPUI localization is process-global, so this async UI test must own the serial test lock for its full lifecycle"
)]
async fn already_open_word_result_scrolls_back_without_reloading(cx: &mut TestAppContext) {
    if !word_runtime_ready() {
        assert!(
            std::env::var_os("FIND_PLUS_RUNTIME_DIR").is_none(),
            "runtime directory is configured but the Word renderer prerequisites are missing"
        );
        return;
    }
    let _test_guard = ui_test_lock();
    cx.executor().allow_parking();
    let workspace_directory = tempdir().expect("workspace");
    std::fs::copy(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/word-source.docx"),
        workspace_directory.path().join("word.docx"),
    )
    .expect("copy Word fixture");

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
        window.input("WORDNEEDLE", cx);
        window.press("enter", cx);
    })
    .expect("search Word fixture");
    cx.wait_for(handle, Duration::from_secs(10), |window, _| {
        window
            .try_find("result-match-word.docx-office-1-1")
            .is_some()
    })
    .await;
    cx.update_window(handle, |_, window, cx| {
        window.double_click("result-match-word.docx-office-1-1", cx);
        window.render_frame(cx);
    })
    .expect("open Word search result");
    let page_error_workspace = workspace.clone();
    cx.wait_for(handle, Duration::from_secs(30), move |window, cx| {
        window
            .try_find("rendered-page-image-word.docx-1")
            .is_some_and(|image| image.visible())
            || page_error_workspace
                .read(cx)
                .active_page_error_for_test()
                .is_some()
    })
    .await;
    let page_error = cx.read(|cx| workspace.read(cx).active_page_error_for_test());
    assert!(
        page_error.is_none(),
        "Word page render failed: {page_error:?}"
    );
    let top_before_scroll = cx
        .update_window(handle, |_, window, _| {
            window.find("page-paper-word.docx").bounds().origin.y
        })
        .expect("read paper top before scroll");
    cx.update_window(handle, |_, window, cx| {
        window.scroll(
            "page-paper-word.docx",
            ScrollDelta::Pixels(point(px(0.), px(-10_000.))),
            cx,
        );
        window.render_frame(cx);
    })
    .expect("scroll Word page to bottom");
    let top_after_scroll = cx
        .update_window(handle, |_, window, _| {
            window.find("page-paper-word.docx").bounds().origin.y
        })
        .expect("read paper top after scroll");
    assert!(
        top_after_scroll < top_before_scroll - px(80.),
        "Word page should scroll before result reveal"
    );

    cx.update_window(handle, |_, window, cx| {
        window.double_click("result-match-word.docx-office-1-1", cx);
        window.render_frame(cx);
        assert!(window.try_find("document-loading-word.docx").is_none());
        assert!(window.find("rendered-page-image-word.docx-1").visible());
    })
    .expect("reveal existing Word search result");
    cx.wait_for(handle, Duration::from_secs(5), move |window, _| {
        window.find("page-paper-word.docx").bounds().origin.y > top_after_scroll + px(80.)
    })
    .await;
    assert_eq!(
        cx.read(|cx| {
            (
                workspace.read(cx).document_load_count_for_test(),
                workspace.read(cx).tab_count_for_test(),
            )
        }),
        (1, 1)
    );
}

#[gpui_kit::test]
#[cfg(feature = "test-support")]
fn long_engine_and_model_paths_stay_inside_settings_cards(cx: &mut TestAppContext) {
    let _test_guard = ui_test_lock();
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
    let long_path = format!(
        "C:\\Users\\11\\AppData\\Local\\find-plus\\models\\{}",
        "very-long-directory-segment\\".repeat(16)
    );
    let engine_detail =
        format!("FIND_PLUS_VISUAL_MODEL or downloaded model does not exist: {long_path}");
    let model_error = format!("checksum mismatch: {long_path}");
    let expected_engine_detail = engine_detail.clone();
    let expected_model_error = model_error.clone();

    cx.update_window(handle, move |_, window, cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.set_engine_detail_for_test("visual", engine_detail);
            workspace.set_model_error_for_test("image", model_error);
            cx.notify();
        });
        window.render_frame(cx);
        window.click("activity-settings", cx);
        window.click("settings-section-Engines", cx);
        window.render_frame(cx);

        let main = window.find("main-content").bounds();
        let engine_row = window.find("engine-row-Visual embedding model").bounds();
        let engine_text = window.find("engine-detail-Visual embedding model");
        let engine_bounds = engine_text.bounds();
        assert_eq!(engine_text.label(), Some(expected_engine_detail.as_str()));
        assert!(engine_row.right() <= main.right());
        assert!(engine_bounds.left() >= engine_row.left());
        assert!(engine_bounds.right() <= engine_row.right());
        assert!(engine_bounds.size.width > px(0.));

        let model_row = window.find("model-status-image").bounds();
        let model_text = window.find("model-status-text-image");
        let model_bounds = model_text.bounds();
        assert!(
            model_text
                .label()
                .is_some_and(|label| label.contains(&expected_model_error))
        );
        assert!(model_bounds.left() >= model_row.left());
        assert!(model_bounds.right() <= model_row.right());
        assert!(model_bounds.size.width > px(0.));
    })
    .expect("verify long engine and model paths stay inside cards");
}

#[gpui_kit::test]
#[cfg(feature = "test-support")]
fn narrow_search_settings_rows_keep_switches_inside_the_content(cx: &mut TestAppContext) {
    let _test_guard = ui_test_lock();
    cx.update(|cx| {
        gpui_kit::init(cx);
        register_keybindings(cx);
    });
    let config = find_plus_core::AppConfig {
        language: "en".to_owned(),
        ..Default::default()
    };
    let (handle, _workspace) = cx.update(|cx| {
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    Default::default(),
                    size(px(900.), px(640.)),
                ))),
                ..Default::default()
            },
            cx,
            move |window, cx| cx.new(|cx| Workspace::new_with_config(window, config, None, cx)),
        )
        .expect("open window")
    });

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("activity-settings", cx);
        window.click("settings-section-Search", cx);
        window.render_frame(cx);

        let main = window.find("main-content").bounds();
        for switch_id in [
            "default-match-case",
            "default-whole-word",
            "default-tokenized",
            "default-regex",
            "default-group",
        ] {
            let switch = window.find(switch_id);
            let bounds = switch.bounds();
            assert!(switch.visible(), "{switch_id} should remain visible");
            assert!(
                bounds.left() >= main.left() && bounds.right() <= main.right(),
                "{switch_id} escaped the settings content: {bounds:?} vs {main:?}"
            );
            assert!(bounds.size.width > px(0.));
        }

        let match_case = window.find("default-match-case").bounds();
        let whole_word = window.find("default-whole-word").bounds();
        let tokenized = window.find("default-tokenized").bounds();
        let regex = window.find("default-regex").bounds();
        let compact_row_gap = whole_word.center().y - match_case.center().y;
        let wrapped_row_gap = regex.center().y - tokenized.center().y;
        assert!(
            wrapped_row_gap > compact_row_gap + px(4.),
            "the long tokenized-search description should wrap and grow its row: \
             compact={compact_row_gap:?}, wrapped={wrapped_row_gap:?}, \
             match={match_case:?}, whole={whole_word:?}, \
             tokenized={tokenized:?}, regex={regex:?}, main={main:?}"
        );
    })
    .expect("verify narrow search settings layout");
}

#[gpui_kit::test]
#[cfg(feature = "test-support")]
#[expect(
    clippy::await_holding_lock,
    reason = "GPUI localization is process-global, so this async UI test must own the serial test lock for its full lifecycle"
)]
async fn narrow_word_viewer_actions_stay_inside_the_editor(cx: &mut TestAppContext) {
    if !word_runtime_ready() {
        return;
    }
    let _test_guard = ui_test_lock();
    find_plus_gpui::i18n::set_language(Language::SimplifiedChinese);
    cx.executor().allow_parking();
    let workspace_directory = tempdir().expect("workspace");
    std::fs::copy(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/word-source.docx"),
        workspace_directory.path().join("word.docx"),
    )
    .expect("copy Word fixture");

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
        .expect("open narrow window")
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
        window.try_find("explorer-word.docx").is_some()
    })
    .await;

    cx.update_window(handle, |_, window, cx| {
        window.click("explorer-word.docx", cx);
        window.render_frame(cx);
    })
    .expect("open Word document");
    cx.wait_for(handle, Duration::from_secs(10), |window, _| {
        window.try_find("page-position-label").is_some()
    })
    .await;

    cx.update_window(handle, |_, window, cx| {
        let sidebar = window.find("sidebar-panel").bounds();
        let main = window.find("main-content").bounds();
        let y = sidebar.center().y;
        window.drag(
            point(main.left(), y),
            point(sidebar.left() + px(520.), y),
            cx,
        );
        window.render_frame(cx);
        assert!(window.find("sidebar-panel").bounds().size.width >= px(519.));
    })
    .expect("maximize sidebar after opening Word document");

    cx.simulate_window_resize(handle, size(px(900.), px(600.)));

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.render_frame(cx);
        let window_bounds = window.bounds();
        let main = window.find("main-content").bounds();
        let tab_bar = window.find("tab-bar").bounds();
        let copy = window.find("copy-page-selection");
        let open_external = window.find("open-document-external");
        assert!(main.left() >= window_bounds.left());
        assert!(main.right() <= window_bounds.right());
        assert!(tab_bar.left() >= main.left());
        assert!(tab_bar.right() <= main.right());
        assert!(copy.visible());
        assert!(open_external.visible());
        assert!(copy.bounds().left() >= main.left());
        assert!(copy.bounds().right() <= main.right());
        assert!(open_external.bounds().left() >= main.left());
        assert!(open_external.bounds().right() <= main.right());
    })
    .expect("verify viewer actions stay inside the editor");
}
