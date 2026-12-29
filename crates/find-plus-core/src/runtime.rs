//! Runtime capability discovery without invoking user content.

use std::path::PathBuf;

use crate::process::hidden_command;
use crate::runtime_paths::{configured_executable, pdfium_library};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineStatus {
    pub name: &'static str,
    pub available: bool,
    pub version: Option<String>,
    pub detail: String,
}

/// Local engines and model assets found on the current machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeCapabilities {
    pub pdf_renderer: EngineStatus,
    pub office_converter: EngineStatus,
    pub ocr: EngineStatus,
    pub media: EngineStatus,
    pub visual_model: EngineStatus,
    pub audio_model: EngineStatus,
    pub speech_model: EngineStatus,
}

impl RuntimeCapabilities {
    /// Returns placeholder statuses while runtime probes run on a background thread.
    pub fn pending() -> Self {
        let pending = |name: &'static str, purpose: &str| EngineStatus {
            name,
            available: false,
            version: None,
            detail: format!("{purpose} (checking)"),
        };
        Self {
            pdf_renderer: pending("PDFium", "PDF rendering and page metadata"),
            office_converter: built_in_office_status(),
            ocr: pending("Tesseract OCR", "image and scanned-page text recognition"),
            media: pending("FFmpeg", "media probe, decode, subtitles, and keyframes"),
            visual_model: pending("Visual embedding model", "visual similarity search"),
            audio_model: pending("Audio embedding model", "audio similarity search"),
            speech_model: pending("Speech recognition model", "audio transcription"),
        }
    }

    /// Detects capabilities without starting external engine processes.
    pub fn detect_local() -> Self {
        let tesseract = configured_executable("FIND_PLUS_TESSERACT", "tesseract");
        let ffmpeg = configured_executable("FIND_PLUS_FFMPEG", "ffmpeg");
        Self {
            pdf_renderer: detect_pdfium(),
            office_converter: built_in_office_status(),
            ocr: detect_executable_local(
                "Tesseract OCR",
                &tesseract,
                "image and scanned-page text recognition",
            ),
            media: detect_executable_local(
                "FFmpeg",
                &ffmpeg,
                "media probe, decode, subtitles, and keyframes",
            ),
            visual_model: detect_model_asset(
                "Visual embedding model",
                "FIND_PLUS_VISUAL_MODEL",
                "siglip2/vision_model_int8.onnx",
            ),
            audio_model: detect_model_asset(
                "Audio embedding model",
                "FIND_PLUS_AUDIO_MODEL",
                "clap/audio_model_quantized.onnx",
            ),
            speech_model: detect_model_asset(
                "Speech recognition model",
                "FIND_PLUS_SPEECH_MODEL",
                "ggml-base.bin",
            ),
        }
    }

    pub fn detect() -> Self {
        let tesseract = configured_executable("FIND_PLUS_TESSERACT", "tesseract");
        let ffmpeg = configured_executable("FIND_PLUS_FFMPEG", "ffmpeg");
        Self {
            pdf_renderer: detect_pdfium(),
            office_converter: built_in_office_status(),
            ocr: detect_version(
                "Tesseract OCR",
                &tesseract,
                &["--version"],
                "image and scanned-page text recognition",
            ),
            media: detect_version(
                "FFmpeg",
                &ffmpeg,
                &["-version"],
                "media probe, decode, subtitles, and keyframes",
            ),
            visual_model: detect_model_asset(
                "Visual embedding model",
                "FIND_PLUS_VISUAL_MODEL",
                "siglip2/vision_model_int8.onnx",
            ),
            audio_model: detect_model_asset(
                "Audio embedding model",
                "FIND_PLUS_AUDIO_MODEL",
                "clap/audio_model_quantized.onnx",
            ),
            speech_model: detect_model_asset(
                "Speech recognition model",
                "FIND_PLUS_SPEECH_MODEL",
                "ggml-base.bin",
            ),
        }
    }
}

fn built_in_office_status() -> EngineStatus {
    EngineStatus {
        name: "Built-in Office parser",
        available: true,
        version: None,
        detail: "Word, PowerPoint, Excel, and Access are built in; Project uses a separate helper"
            .to_owned(),
    }
}

fn detect_executable_local(
    name: &'static str,
    executable: &std::path::Path,
    purpose: &str,
) -> EngineStatus {
    EngineStatus {
        name,
        available: executable.is_file(),
        version: None,
        detail: purpose.to_owned(),
    }
}

fn detect_pdfium() -> EngineStatus {
    match pdfium_library() {
        Some(path) => EngineStatus {
            name: "PDFium",
            available: true,
            version: None,
            detail: path.display().to_string(),
        },
        None => EngineStatus {
            name: "PDFium",
            available: false,
            version: None,
            detail: "PDFium dynamic library was not found in the bundled runtime".to_owned(),
        },
    }
}

fn detect_version(
    name: &'static str,
    executable: &std::path::Path,
    args: &[&str],
    purpose: &str,
) -> EngineStatus {
    match hidden_command(executable).args(args).output() {
        Ok(output) if output.status.success() => {
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            let version = stdout
                .lines()
                .chain(stderr.lines())
                .find(|line| !line.trim().is_empty())
                .map(|line| line.trim().to_owned());
            EngineStatus {
                name,
                available: true,
                version,
                detail: purpose.to_owned(),
            }
        }
        Ok(output) => EngineStatus {
            name,
            available: false,
            version: None,
            detail: format!(
                "probe exited with {}; {purpose} is unavailable",
                output.status
            ),
        },
        Err(error) => EngineStatus {
            name,
            available: false,
            version: None,
            detail: format!(
                "{} not found ({error}); {purpose} is unavailable",
                executable.display()
            ),
        },
    }
}

fn detect_model_asset(name: &'static str, environment: &str, relative_path: &str) -> EngineStatus {
    let configured = std::env::var_os(environment).map(PathBuf::from);
    let user_path = crate::model_data_dir().join(relative_path);
    let path = configured
        .filter(|path| path.is_file())
        .unwrap_or(user_path);
    EngineStatus {
        name,
        available: path.is_file(),
        version: None,
        detail: if path.is_file() {
            path.display().to_string()
        } else {
            format!(
                "{environment} or downloaded model does not exist: {}",
                path.display()
            )
        },
    }
}
