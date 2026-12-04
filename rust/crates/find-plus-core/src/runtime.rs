//! Runtime capability discovery without invoking user content.

use std::path::PathBuf;
use std::process::Command;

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
    pub fn detect() -> Self {
        let tesseract = configured_command("FIND_PLUS_TESSERACT", "tesseract");
        let ffmpeg = configured_command("FIND_PLUS_FFMPEG", "ffmpeg");
        Self {
            pdf_renderer: detect_pdfium(),
            office_converter: EngineStatus {
                name: "Built-in Office parser",
                available: true,
                version: None,
                detail: "Word, PowerPoint, Excel, Access, and Project read-only parsing".to_owned(),
            },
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

fn detect_pdfium() -> EngineStatus {
    if let Some(path) = std::env::var_os("FIND_PLUS_PDFIUM_PATH") {
        let path = PathBuf::from(path);
        return EngineStatus {
            name: "PDFium",
            available: path.is_file(),
            version: None,
            detail: if path.is_file() {
                path.display().to_string()
            } else {
                format!("configured library does not exist: {}", path.display())
            },
        };
    }
    let pdftoppm = configured_command("FIND_PLUS_PDFTOPPM", "pdftoppm");
    detect_version(
        "PDF page renderer",
        &pdftoppm,
        &["-v"],
        "PDF page rasterization",
    )
}

fn configured_command(environment: &str, default: &str) -> String {
    std::env::var(environment).unwrap_or_else(|_| default.to_owned())
}

fn detect_version(
    name: &'static str,
    executable: &str,
    args: &[&str],
    purpose: &str,
) -> EngineStatus {
    match Command::new(executable).args(args).output() {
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
            detail: format!("{executable} not found ({error}); {purpose} is unavailable"),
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
