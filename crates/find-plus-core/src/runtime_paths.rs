//! Locate binaries, libraries, and model data shipped beside the application.

use std::path::{Path, PathBuf};

/// Environment variable that overrides automatic runtime discovery.
pub const RUNTIME_DIR_ENV: &str = "FIND_PLUS_RUNTIME_DIR";

/// Environment variable that overrides the isolated Project parser.
pub const PROJECT_HELPER_ENV: &str = "FIND_PLUS_PROJECT_HELPER";

/// Returns the first runtime directory that exists for this executable.
pub fn runtime_dir() -> Option<PathBuf> {
    runtime_candidates()
        .into_iter()
        .find(|candidate| candidate.is_dir())
}

/// Resolves a bundled executable, falling back to the system path.
///
/// Callers that expose an explicit environment variable should check that
/// override first and use this function as their default.
pub fn bundled_executable(name: &str) -> PathBuf {
    let executable_name = executable_name(name);
    if let Some(runtime) = runtime_dir() {
        for relative in [
            Path::new("bin").join(&executable_name),
            PathBuf::from(&executable_name),
        ] {
            let candidate = runtime.join(relative);
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    PathBuf::from(executable_name)
}

/// Resolves a configured executable override, then a bundled tool, then PATH.
pub fn configured_executable(environment: &str, default_name: &str) -> PathBuf {
    std::env::var_os(environment)
        .map(PathBuf::from)
        .filter(|path| path.is_file())
        .unwrap_or_else(|| bundled_executable(default_name))
}

/// Resolves the LGPL-isolated Microsoft Project helper.
///
/// The helper is normally installed beside the main executable so the Project
/// parser remains a separate process in commercial distributions.
pub fn project_helper_executable() -> PathBuf {
    if let Some(path) = std::env::var_os(PROJECT_HELPER_ENV)
        .map(PathBuf::from)
        .filter(|path| path.is_file())
    {
        return path;
    }

    if let Ok(executable) = std::env::current_exe()
        && let Some(parent) = executable.parent()
    {
        let sibling = parent.join(executable_name("find-plus-project-helper"));
        if sibling.is_file() {
            return sibling;
        }
    }

    bundled_executable("find-plus-project-helper")
}

/// Returns the PDFium dynamic library bundled with the application.
pub fn pdfium_library() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("FIND_PLUS_PDFIUM_PATH")
        .map(PathBuf::from)
        .filter(|path| path.is_file())
    {
        return Some(path);
    }

    let runtime = runtime_dir()?;
    ["lib", "."]
        .into_iter()
        .map(|directory| runtime.join(directory).join(pdfium_library_name()))
        .find(|candidate| candidate.is_file())
}

/// Returns the ONNX Runtime dynamic library bundled with the application.
pub fn onnxruntime_library() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("FIND_PLUS_ONNX_RUNTIME")
        .map(PathBuf::from)
        .filter(|path| path.is_file())
    {
        return Some(path);
    }

    let runtime = runtime_dir()?;
    ["lib", "."]
        .into_iter()
        .map(|directory| runtime.join(directory).join(onnxruntime_library_name()))
        .find(|candidate| candidate.is_file())
}

/// Returns the bundled font directory, when present.
pub fn font_dir() -> Option<PathBuf> {
    runtime_dir()
        .map(|runtime| runtime.join("fonts"))
        .filter(|path| path.is_dir())
}

/// Returns the Tesseract language-data directory bundled with the application.
pub fn tessdata_dir() -> Option<PathBuf> {
    let runtime = runtime_dir()?;
    [
        runtime.join("share/tessdata"),
        runtime.join("share/tesseract-ocr/5/tessdata"),
        runtime.join("tessdata"),
    ]
    .into_iter()
    .find(|path| path.is_dir())
}

fn runtime_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(path) = std::env::var_os(RUNTIME_DIR_ENV) {
        candidates.push(PathBuf::from(path));
    }

    if let Ok(executable) = std::env::current_exe()
        && let Some(parent) = executable.parent()
    {
        candidates.push(parent.join("runtime"));
        candidates.push(parent.join("../Resources/runtime"));
        candidates.push(parent.join("../../runtime").join(platform_runtime_name()));
    }

    candidates.push(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join("runtime")
            .join(platform_runtime_name()),
    );
    candidates
}

fn executable_name(name: &str) -> String {
    if cfg!(target_os = "windows") && !name.to_ascii_lowercase().ends_with(".exe") {
        format!("{name}.exe")
    } else {
        name.to_owned()
    }
}

fn pdfium_library_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "pdfium.dll"
    } else if cfg!(target_os = "macos") {
        "libpdfium.dylib"
    } else {
        "libpdfium.so"
    }
}

fn onnxruntime_library_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "onnxruntime.dll"
    } else if cfg!(target_os = "macos") {
        "libonnxruntime.dylib"
    } else {
        "libonnxruntime.so"
    }
}

fn platform_runtime_name() -> &'static str {
    if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        "windows-x64"
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        "macos-arm64"
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        "macos-x64"
    } else {
        "linux-x64"
    }
}
