use std::time::Duration;

use find_plus_core::QueryMedia;
use find_plus_gpui::{Workspace, actions::register_keybindings};
use gpui_kit::test::{TestAppContextExt as _, TestWindowExt as _};
use gpui_kit::{AppContext as _, Bounds, TestAppContext, WindowBounds, WindowOptions, px, size};
use tempfile::tempdir;

#[gpui_kit::test]
fn opening_folder_from_shell_switches_to_search_and_populates_tree(cx: &mut TestAppContext) {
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
async fn search_result_opens_the_selected_text_line(cx: &mut TestAppContext) {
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
fn settings_navigation_switches_between_real_configuration_pages(cx: &mut TestAppContext) {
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
        window.click("settings-section-Privacy", cx);
        window.render_frame(cx);
        assert_eq!(window.find("settings-page-title").label(), Some("隐私"));
    })
    .expect("navigate settings");
}

#[gpui_kit::test]
async fn similar_image_search_streams_matching_files(cx: &mut TestAppContext) {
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
async fn search_folder_button_uses_the_native_folder_prompt(cx: &mut TestAppContext) {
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
