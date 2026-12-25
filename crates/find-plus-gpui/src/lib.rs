//! GPUI desktop application for find+.

rust_i18n::i18n!("locales", fallback = "en");

pub mod actions;
pub mod app;
mod clipboard;
mod document_theme;
pub mod i18n;
mod media;
mod model_download;
mod render_image;
mod scope_picker;
pub mod shell_integration;
mod syntax;
pub mod theme;
mod viewer;
mod workspace_tree;

pub use app::Workspace;
