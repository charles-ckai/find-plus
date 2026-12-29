#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

use std::path::PathBuf;

use find_plus_core::{AppConfig, ThemePreference, config_path};
use gpui_kit::{
    AppContext as _, Bounds, TitlebarOptions, WindowBounds, WindowDecorations, WindowOptions,
    component::{Theme, ThemeMode, TitleBar},
    px, size,
};

use find_plus_gpui::actions::register_keybindings;
use find_plus_gpui::{Workspace, i18n, i18n::Language, shell_integration, theme};

fn main() {
    let (initial_config, initial_config_error) = match AppConfig::load(&config_path()) {
        Ok(config) => (config, None),
        Err(error) => (AppConfig::default(), Some(error.to_string())),
    };
    let initial_language = Language::from_config(&initial_config.language);
    i18n::set_language(initial_language);
    shell_integration::apply_in_background(initial_config.folder_context_menu, initial_language);
    let startup_config = initial_config.clone();
    let startup_config_error = initial_config_error.clone();
    let initial_root = std::env::args_os().nth(1).map(PathBuf::from);
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            cx.set_app_identity("com.findplus.desktop", "find+");
            let dark = matches!(
                startup_config.theme,
                ThemePreference::Dark | ThemePreference::System
            );
            theme::set_dark(dark);
            Theme::change(
                if dark {
                    ThemeMode::Dark
                } else {
                    ThemeMode::Light
                },
                None,
                cx,
            );
            Theme::update(cx, |theme| {
                theme.font_family = theme::UI_FONT_FAMILY.into();
                theme.mono_font_family = theme::MONO_FONT_FAMILY.into();
            });
            register_keybindings(cx);
            let workspace_config = startup_config;
            let workspace_config_error = startup_config_error;

            let bounds = Bounds::centered(None, size(px(1280.), px(800.)), cx);
            // Let AppKit own the macOS title bar; other platforms keep find+'s custom chrome.
            let platform_options = if cfg!(target_os = "macos") {
                WindowOptions {
                    titlebar: Some(TitlebarOptions {
                        title: None,
                        appears_transparent: false,
                        traffic_light_position: None,
                    }),
                    app_owns_titlebar_drag: false,
                    window_decorations: Some(WindowDecorations::Server),
                    ..WindowOptions::default()
                }
            } else {
                WindowOptions {
                    window_decorations: Some(WindowDecorations::Client),
                    ..TitleBar::window_options()
                }
            };
            let mut options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(900.), px(600.))),
                app_id: Some("com.findplus.desktop".to_owned()),
                ..platform_options
            };
            if let Some(titlebar) = &mut options.titlebar {
                titlebar.title = Some(i18n::APP_TITLE.into());
            }

            gpui_kit::open_window(options, cx, move |window, cx| {
                let workspace = cx.new(|cx| {
                    Workspace::new_with_config(window, workspace_config, workspace_config_error, cx)
                });
                if let Some(root) = initial_root {
                    workspace.update(cx, |workspace, cx| {
                        workspace.open_workspace_path(root, cx);
                    });
                }
                workspace
            })
            .expect("failed to open find+ window");
        });
}
