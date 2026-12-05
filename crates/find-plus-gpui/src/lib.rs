//! GPUI desktop application for find+.

pub mod actions;
pub mod app;
mod document_theme;
pub mod i18n;
mod media;
mod model_download;
pub mod shell_integration;
mod syntax;
pub mod theme;

pub use app::Workspace;
