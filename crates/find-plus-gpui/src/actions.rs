use gpui_kit::actions;

actions!(
    find_plus,
    [
        OpenFolder,
        FocusSearch,
        RunSearch,
        CancelSearch,
        CloseActiveTab,
        BuildIndex,
        OpenSelectedMatch,
        NextResult,
        PreviousResult,
        ShowSearch,
        ShowExplorer,
        ShowSettings,
        ToggleTheme,
        PauseIndex,
        ClearIndex,
        CopySelection,
        SelectAllViewer,
        ActivateExplorerItem,
    ]
);

/// Registers the application keyboard map.
pub fn register_keybindings(cx: &mut gpui_kit::App) {
    cx.bind_keys([
        gpui_kit::KeyBinding::new("ctrl-shift-f", FocusSearch, None),
        gpui_kit::KeyBinding::new("ctrl-k ctrl-o", OpenFolder, None),
        gpui_kit::KeyBinding::new("enter", RunSearch, Some("SearchInput")),
        gpui_kit::KeyBinding::new("escape", CancelSearch, Some("Workspace")),
        gpui_kit::KeyBinding::new("ctrl-w", CloseActiveTab, None),
        gpui_kit::KeyBinding::new("ctrl-shift-b", BuildIndex, None),
        gpui_kit::KeyBinding::new("ctrl-enter", OpenSelectedMatch, None),
        gpui_kit::KeyBinding::new("enter", OpenSelectedMatch, Some("Results")),
        gpui_kit::KeyBinding::new("down", NextResult, Some("Results")),
        gpui_kit::KeyBinding::new("up", PreviousResult, Some("Results")),
        gpui_kit::KeyBinding::new("ctrl-shift-e", ShowExplorer, None),
        gpui_kit::KeyBinding::new("ctrl-comma", ShowSettings, None),
        gpui_kit::KeyBinding::new("ctrl-shift-p", ToggleTheme, None),
        gpui_kit::KeyBinding::new("cmd-c", CopySelection, Some("DocumentViewer")),
        gpui_kit::KeyBinding::new("ctrl-c", CopySelection, Some("DocumentViewer")),
        gpui_kit::KeyBinding::new("cmd-c", CopySelection, Some("TextView")),
        gpui_kit::KeyBinding::new("ctrl-c", CopySelection, Some("TextView")),
        gpui_kit::KeyBinding::new("cmd-a", SelectAllViewer, Some("DocumentViewer")),
        gpui_kit::KeyBinding::new("ctrl-a", SelectAllViewer, Some("DocumentViewer")),
        gpui_kit::KeyBinding::new("enter", ActivateExplorerItem, Some("Tree")),
    ]);
}
