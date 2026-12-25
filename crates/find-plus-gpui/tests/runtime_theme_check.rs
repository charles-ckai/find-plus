use std::time::{Duration, Instant};

use find_plus_core::{ThemePreference, config_path};
use find_plus_gpui::{Workspace, actions::register_keybindings, theme};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, Bounds, TestAppContext, WindowBounds, WindowOptions, px, size};

#[gpui_kit::test]
fn activity_theme_switch_renders_quickly_and_persists(cx: &mut TestAppContext) {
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

    let mut samples = Vec::new();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        for _ in 0..9 {
            let before = theme::is_dark();
            let started = Instant::now();
            window.click("activity-theme", cx);
            samples.push(started.elapsed());
            assert_ne!(theme::is_dark(), before, "theme did not toggle");
            assert!(window.find("activity-theme").visible());
        }
    })
    .expect("render workspace");

    let expected = if theme::is_dark() { "dark" } else { "light" };
    let expected_entry = format!("\"theme\": \"{expected}\"");
    let config_file = config_path();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        cx.run_until_parked();
        if std::fs::read_to_string(&config_file)
            .is_ok_and(|contents| contents.contains(&expected_entry))
        {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "configuration was not persisted to {}",
            config_file.display()
        );
        std::thread::sleep(Duration::from_millis(10));
    }

    samples.sort_unstable();
    let median = samples[samples.len() / 2];
    let max = *samples.last().expect("theme switch samples");
    eprintln!(
        "THEME_SWITCH_MS median={:.2} max={:.2} samples={:?}",
        median.as_secs_f64() * 1000.0,
        max.as_secs_f64() * 1000.0,
        samples
            .iter()
            .map(|sample| (sample.as_secs_f64() * 1000.0 * 100.0).round() / 100.0)
            .collect::<Vec<_>>()
    );
    assert!(
        max < Duration::from_secs(1),
        "theme switch took too long: {max:?}"
    );

    let expected_preference = if expected == "dark" {
        ThemePreference::Dark
    } else {
        ThemePreference::Light
    };
    assert_eq!(
        find_plus_core::AppConfig::load(&config_file)
            .expect("load persisted config")
            .theme,
        expected_preference
    );
}
