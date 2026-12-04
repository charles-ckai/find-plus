//! Product theme tokens. Raw colors are intentionally confined to this module.

use std::sync::atomic::{AtomicBool, Ordering};

use gpui_kit::{Hsla, rgb};

static DARK_MODE: AtomicBool = AtomicBool::new(true);

#[cfg(target_os = "windows")]
pub const UI_FONT_FAMILY: &str = "Microsoft YaHei UI";
#[cfg(target_os = "macos")]
pub const UI_FONT_FAMILY: &str = "PingFang SC";
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub const UI_FONT_FAMILY: &str = "Noto Sans SC";

#[cfg(target_os = "windows")]
pub const MONO_FONT_FAMILY: &str = "Cascadia Mono";
#[cfg(target_os = "macos")]
pub const MONO_FONT_FAMILY: &str = "SF Mono";
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub const MONO_FONT_FAMILY: &str = "DejaVu Sans Mono";

pub fn set_dark(dark: bool) {
    DARK_MODE.store(dark, Ordering::Relaxed);
}

pub fn is_dark() -> bool {
    DARK_MODE.load(Ordering::Relaxed)
}

fn color(dark: u32, light: u32) -> Hsla {
    if is_dark() {
        rgb(dark).into()
    } else {
        rgb(light).into()
    }
}

pub fn activity_bar() -> Hsla {
    color(0x181818, 0xF6F8FA)
}

pub fn sidebar() -> Hsla {
    color(0x181818, 0xF6F8FA)
}

pub fn editor() -> Hsla {
    color(0x1F1F1F, 0xFFFFFF)
}

pub fn titlebar() -> Hsla {
    color(0x181818, 0xEAEEF2)
}

pub fn panel_border() -> Hsla {
    color(0x2B2B2B, 0xD0D7DE)
}

pub fn input_background() -> Hsla {
    color(0x1F1F1F, 0xFFFFFF)
}

pub fn input_border() -> Hsla {
    color(0x3C3C3C, 0xD0D7DE)
}

pub fn foreground() -> Hsla {
    color(0xCCCCCC, 0x24292F)
}

pub fn muted_foreground() -> Hsla {
    color(0x969696, 0x57606A)
}

pub fn selected_row() -> Hsla {
    color(0x2A2D2E, 0xEAEEF2)
}

pub fn hover() -> Hsla {
    color(0x252526, 0xEAEEF2)
}

pub fn current_match() -> Hsla {
    color(0x613214, 0xFFF1B8)
}

pub fn current_match_text() -> Hsla {
    color(0xF8C555, 0x5C3B00)
}

pub fn status_bar() -> Hsla {
    color(0x181818, 0xEAEEF2)
}

pub fn accent() -> Hsla {
    color(0x0078D4, 0x0969DA)
}

pub fn success() -> Hsla {
    color(0x59A869, 0x1A7F37)
}

pub fn warning() -> Hsla {
    color(0xD7A641, 0x9A6700)
}

pub fn danger() -> Hsla {
    color(0xF14C4C, 0xCF222E)
}

pub fn paper() -> Hsla {
    color(0x1F1F1F, 0xFFFFFF)
}

pub fn paper_text() -> Hsla {
    color(0xCCCCCC, 0x24292F)
}

pub fn syntax_keyword() -> Hsla {
    color(0xC586C0, 0xAF00DB)
}

pub fn syntax_string() -> Hsla {
    color(0xCE9178, 0xA31515)
}

pub fn syntax_number() -> Hsla {
    color(0xB5CEA8, 0x098658)
}

pub fn syntax_comment() -> Hsla {
    color(0x6A9955, 0x008000)
}

pub fn syntax_type() -> Hsla {
    color(0x4EC9B0, 0x267F99)
}

pub fn syntax_function() -> Hsla {
    color(0xDCDCAA, 0x795E26)
}

pub fn syntax_tag() -> Hsla {
    color(0x569CD6, 0x0000FF)
}

pub fn syntax_attribute() -> Hsla {
    color(0x9CDCFE, 0x001080)
}

pub fn syntax_heading() -> Hsla {
    color(0x4FC1FF, 0x0451A5)
}

pub fn syntax_link() -> Hsla {
    color(0x4FC1FF, 0x0969DA)
}

pub fn syntax_punctuation() -> Hsla {
    color(0xD4D4D4, 0x24292F)
}

pub fn syntax_meta() -> Hsla {
    color(0xD7BA7D, 0x9A6700)
}
