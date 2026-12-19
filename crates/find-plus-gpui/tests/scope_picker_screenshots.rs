#![cfg(feature = "test-support")]

//! Real GPUI screenshots for workspace file and folder scope selection.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use find_plus_core::ThemePreference;
use find_plus_gpui::{Workspace, actions::register_keybindings};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AppContext as _, Bounds, Entity, HeadlessAppContext, WindowBounds, WindowOptions,
    assets::Assets, px, size,
};
use tempfile::TempDir;

const WINDOW_WIDTH: f32 = 1440.;
const WINDOW_HEIGHT: f32 = 900.;

fn screenshot_context() -> HeadlessAppContext {
    let mut cx = HeadlessAppContext::with_platform(
        gpui_kit::platform::current_platform(true).text_system(),
        Arc::new(Assets),
        gpui_kit::platform::current_headless_renderer,
    );
    cx.update(|cx| {
        gpui_kit::init(cx);
        register_keybindings(cx);
        cx.set_reduce_motion(true);
    });
    cx.allow_parking();
    cx
}

fn open_workspace(cx: &mut HeadlessAppContext) -> (gpui_kit::AnyWindowHandle, Entity<Workspace>) {
    let (handle, workspace) = cx.update(|cx| {
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    Default::default(),
                    size(px(WINDOW_WIDTH), px(WINDOW_HEIGHT)),
                ))),
                focus: false,
                show: false,
                ..Default::default()
            },
            cx,
            |window, cx| cx.new(|cx| Workspace::new(window, cx)),
        )
        .expect("open headless workspace")
    });
    cx.update(|cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.set_theme_preference_for_test(ThemePreference::Dark, cx);
        });
    });
    (handle, workspace)
}

fn screenshot_directory() -> PathBuf {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../screenshots/scope-picker");
    std::fs::create_dir_all(&path).expect("create scope picker screenshot directory");
    path
}

fn capture(cx: &mut HeadlessAppContext, handle: gpui_kit::AnyWindowHandle, name: &str) -> PathBuf {
    for _ in 0..2 {
        cx.update_window(handle, |_, window, cx| window.render_frame(cx))
            .expect("render frame");
        cx.run_until_parked();
    }
    let image = cx
        .capture_screenshot(handle)
        .expect("capture headless screenshot");
    assert!(image.width() > 0 && image.height() > 0);
    let path = screenshot_directory().join(name);
    image.save(&path).expect("save screenshot");
    eprintln!("SCREENSHOT {}", path.display());
    path
}

fn wait_until(
    cx: &mut HeadlessAppContext,
    handle: gpui_kit::AnyWindowHandle,
    timeout: Duration,
    mut predicate: impl FnMut(&gpui_kit::Window) -> bool,
) {
    let started = Instant::now();
    loop {
        cx.run_until_parked();
        let ready = cx
            .update_window(handle, |_, window, cx| {
                window.render_frame(cx);
                predicate(window)
            })
            .expect("inspect waiting workspace");
        if ready {
            return;
        }
        assert!(
            started.elapsed() < timeout,
            "timed out after {timeout:?} waiting for UI state"
        );
        cx.advance_clock(Duration::from_millis(33));
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn scope_workspace() -> TempDir {
    let directory = tempfile::tempdir().expect("scope workspace");
    for (path, text) in [
        ("README.md", "needle readme\n"),
        ("docs/guide.md", "needle guide\n"),
        ("src/main.rs", "needle main\n"),
        ("src/search/index.rs", "needle index\n"),
        ("src/search/query.rs", "needle query\n"),
        ("tests/ui.rs", "needle tests\n"),
    ] {
        let file = directory.path().join(path);
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent).expect("create fixture folder");
        }
        std::fs::write(file, text).expect("write fixture");
    }
    directory
}

fn many_scope_workspace() -> TempDir {
    let directory = tempfile::tempdir().expect("many scope workspace");
    for index in 0..30 {
        std::fs::write(
            directory.path().join(format!("scope-{index:02}.txt")),
            format!("needle scope {index}\n"),
        )
        .expect("write scope fixture");
    }
    directory
}

fn open_path(cx: &mut HeadlessAppContext, workspace: &Entity<Workspace>, path: &Path) {
    cx.update(|cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.open_workspace_path(path.to_path_buf(), cx);
        });
    });
}

#[test]
fn capture_workspace_scope_picker() {
    let workspace_directory = scope_workspace();
    let mut cx = screenshot_context();
    let (handle, workspace) = open_workspace(&mut cx);
    open_path(&mut cx, &workspace, workspace_directory.path());

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("select-include-scopes", cx);
    })
    .expect("open include picker");
    wait_until(&mut cx, handle, Duration::from_secs(3), |window| {
        window.try_find("scope-picker-filter").is_some()
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("scope-picker-toggle-src", cx);
        window.render_frame(cx);
        window.click("scope-picker-toggle-src/search", cx);
        window.render_frame(cx);
        window.click("scope-picker-entry-docs", cx);
        window.click("scope-picker-entry-src/main.rs", cx);
        window.click("scope-picker-entry-src/search", cx);
        window.render_frame(cx);
    })
    .expect("expand tree and select include scopes");
    capture(&mut cx, handle, "01-scope-tree-picker-dark.png");

    cx.update_window(handle, |_, window, cx| {
        window.click("scope-picker-apply", cx);
    })
    .expect("apply include scopes");
    wait_until(&mut cx, handle, Duration::from_secs(3), |window| {
        window.try_find("dialog").is_none()
            && window.try_find("remove-include-scope-docs").is_some()
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("query-input", cx);
        window.input("needle", cx);
        window.press("enter", cx);
    })
    .expect("run scoped search");
    wait_until(&mut cx, handle, Duration::from_secs(5), |window| {
        window.try_find("result-file-src/main.rs").is_some()
            && window.try_find("result-file-docs/guide.md").is_some()
    });
    capture(&mut cx, handle, "02-sidebar-single-line-selection.png");

    cx.update_window(handle, |_, window, cx| {
        window.click("include-scope-selected-trigger", cx);
    })
    .expect("open selected scopes popup");
    wait_until(&mut cx, handle, Duration::from_secs(3), |window| {
        window.try_find("include-scope-popup").is_some()
    });
    capture(&mut cx, handle, "03-selected-scopes-popover-dark.png");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.press("escape", cx);
    })
    .expect("close selected scopes popup");
    wait_until(&mut cx, handle, Duration::from_secs(3), |window| {
        window.try_find("include-scope-popup").is_none()
    });

    cx.update_window(handle, |_, window, cx| {
        window.click("select-exclude-scopes", cx);
    })
    .expect("open exclude picker");
    wait_until(&mut cx, handle, Duration::from_secs(3), |window| {
        window.try_find("scope-picker-filter").is_some()
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("scope-picker-filter", cx);
        window.input("search", cx);
    })
    .expect("filter exclude picker");
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("scope-picker-entry-src/search", cx);
        window.render_frame(cx);
    })
    .expect("select excluded folder");
    capture(&mut cx, handle, "04-exclude-tree-filtered-dark.png");

    cx.update_window(handle, |_, window, cx| {
        window.click("scope-picker-cancel", cx);
    })
    .expect("close exclude picker");
    wait_until(&mut cx, handle, Duration::from_secs(3), |window| {
        window.try_find("dialog").is_none()
    });
    cx.update(|cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.set_theme_preference_for_test(ThemePreference::Light, cx);
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("select-include-scopes", cx);
    })
    .expect("open include picker in light theme");
    wait_until(&mut cx, handle, Duration::from_secs(3), |window| {
        window.try_find("scope-picker-filter").is_some()
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("scope-picker-toggle-src", cx);
        window.render_frame(cx);
        window.click("scope-picker-toggle-src/search", cx);
        window.render_frame(cx);
    })
    .expect("expand tree in light theme");
    capture(&mut cx, handle, "05-scope-tree-picker-light.png");

    cx.update_window(handle, |_, window, cx| {
        window.click("scope-picker-cancel", cx);
    })
    .expect("close light include picker");
    wait_until(&mut cx, handle, Duration::from_secs(3), |window| {
        window.try_find("dialog").is_none()
    });

    let many_directory = many_scope_workspace();
    open_path(&mut cx, &workspace, many_directory.path());
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("select-include-scopes", cx);
    })
    .expect("open include picker for many scopes");
    wait_until(&mut cx, handle, Duration::from_secs(3), |window| {
        window.try_find("scope-picker-filter").is_some()
    });
    for index in 0..30 {
        let query = format!("scope-{index:02}");
        cx.update_window(handle, |_, window, cx| {
            window.click("scope-picker-filter", cx);
            window.press("secondary-a", cx);
            window.input(query.as_str(), cx);
        })
        .expect("filter scope item");
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.click(format!("scope-picker-entry-{query}.txt"), cx);
        })
        .expect("select scope item");
        cx.run_until_parked();
    }
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("scope-picker-apply", cx);
    })
    .expect("apply thirty include scopes");
    wait_until(&mut cx, handle, Duration::from_secs(3), |window| {
        window.try_find("dialog").is_none()
            && window.try_find("include-scope-selected-row").is_some()
            && window.try_find("include-scope-overflow").is_some()
    });
    capture(&mut cx, handle, "06-thirty-selected-single-line-light.png");

    cx.update_window(handle, |_, window, cx| {
        window.click("include-scope-selected-trigger", cx);
    })
    .expect("open thirty selected popup");
    wait_until(&mut cx, handle, Duration::from_secs(3), |window| {
        window.try_find("include-scope-popup").is_some()
    });
    capture(&mut cx, handle, "07-thirty-selected-popover-light.png");
}
