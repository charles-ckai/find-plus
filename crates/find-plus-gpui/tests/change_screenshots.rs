#![cfg(feature = "test-support")]

//! Focused screenshots for the multilingual and content-recognition change set.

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
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../screenshots/change-set-2026-12-08");
    std::fs::create_dir_all(&path).expect("create change-set screenshot directory");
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

fn multilingual_workspace() -> TempDir {
    let directory = tempfile::tempdir().expect("multilingual workspace");
    for (name, text) in [
        ("zh-cn.txt", "简体中文：多语言检索\n"),
        ("zh-tw.txt", "繁體中文：多語言檢索\n"),
        ("ja.txt", "日本語：多言語コンテンツ検索\n"),
        ("es.txt", "búsqueda española multilingüe\n"),
        ("en.txt", "multilingual content search\n"),
    ] {
        std::fs::write(directory.path().join(name), text).expect("write multilingual fixture");
    }
    directory
}

fn open_path(cx: &mut HeadlessAppContext, workspace: Entity<Workspace>, path: &Path) {
    cx.update(|cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.open_workspace_path(path.to_path_buf(), cx);
        });
    });
}

#[test]
fn capture_all_change_set_features() {
    let workspace_directory = multilingual_workspace();
    let mut cx = screenshot_context();
    let (handle, workspace) = open_workspace(&mut cx);
    open_path(&mut cx, workspace, workspace_directory.path());

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("activity-language", cx);
        window.render_frame(cx);
    })
    .expect("open language menu");
    capture(&mut cx, handle, "01-activity-language-menu.png");
    cx.update_window(handle, |_, window, cx| {
        window.press("escape", cx);
        window.render_frame(cx);
        window.click("activity-settings", cx);
        window.render_frame(cx);
        window.click("settings-section-Recognition", cx);
        window.render_frame(cx);
    })
    .expect("open recognition settings");
    capture(&mut cx, handle, "02-recognition-zh-CN.png");

    for (index, screenshot) in [
        (1usize, "03-recognition-zh-TW.png"),
        (2, "04-recognition-en.png"),
        (3, "05-recognition-es.png"),
        (4, "06-recognition-ja.png"),
    ] {
        cx.update_window(handle, |_, window, cx| {
            window.click("settings-section-Appearance", cx);
            window.render_frame(cx);
            window.within("language-preference-group").click(index, cx);
            window.render_frame(cx);
            window.click("settings-section-Recognition", cx);
            window.render_frame(cx);
        })
        .expect("switch interface language");
        capture(&mut cx, handle, screenshot);
    }

    cx.update_window(handle, |_, window, cx| {
        window.click("settings-section-Appearance", cx);
        window.render_frame(cx);
        window.within("language-preference-group").click(0usize, cx);
        window.render_frame(cx);
        window.click("settings-section-Index", cx);
        window.render_frame(cx);
        window.click("settings-build-index", cx);
    })
    .expect("build multilingual index");
    wait_until(&mut cx, handle, Duration::from_secs(60), |window| {
        window
            .try_find("settings-build-index")
            .and_then(|button| button.label().map(str::to_owned))
            .as_deref()
            == Some("重建索引")
    });

    cx.update_window(handle, |_, window, cx| {
        window.click("settings-section-Recognition", cx);
        window.render_frame(cx);
        window.click("ocr-language-ja", cx);
        window.render_frame(cx);
        window.click("settings-section-Index", cx);
        window.render_frame(cx);
    })
    .expect("mark index stale");
    capture(&mut cx, handle, "07-index-stale-after-language-change.png");

    cx.update_window(handle, |_, window, cx| {
        window.click("activity-search", cx);
        window.render_frame(cx);
        window.click("search-mode-regex", cx);
        window.click("query-input", cx);
        window.input("检索|檢索|検索|españ|content", cx);
        window.press("enter", cx);
    })
    .expect("run multilingual regex search");
    wait_until(&mut cx, handle, Duration::from_secs(10), |window| {
        ["zh-cn.txt", "zh-tw.txt", "ja.txt", "es.txt", "en.txt"]
            .into_iter()
            .all(|name| window.try_find(format!("result-file-{name}")).is_some())
    });
    capture(&mut cx, handle, "08-multilingual-search-results.png");

    cx.update_window(handle, |_, window, cx| {
        window.click("search-mode-regex", cx);
        window.click("query-input", cx);
        window.press("secondary-a", cx);
        window.input("espanola", cx);
        window.press("enter", cx);
    })
    .expect("run accent-insensitive search");
    wait_until(&mut cx, handle, Duration::from_secs(10), |window| {
        window.try_find("result-file-es.txt").is_some()
    });
    capture(&mut cx, handle, "09-accent-insensitive-search.png");
}
