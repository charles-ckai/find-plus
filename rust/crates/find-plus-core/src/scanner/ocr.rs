use std::path::Path;
use std::process::Command;

use super::ScanError;

pub(crate) fn executable() -> String {
    std::env::var("FIND_PLUS_TESSERACT").unwrap_or_else(|_| "tesseract".to_owned())
}

pub(crate) fn languages() -> String {
    std::env::var("FIND_PLUS_TESSERACT_LANGS").unwrap_or_else(|_| "chi_sim+eng".to_owned())
}

pub(crate) fn recognize_image(
    executable: &str,
    languages: &str,
    image_path: &Path,
) -> Result<String, ScanError> {
    let mut last_error = None;
    for page_segmentation in ["3", "6"] {
        match run_tesseract(executable, languages, image_path, page_segmentation) {
            Ok(text) if !text.trim().is_empty() => return Ok(text),
            Ok(_) => {}
            Err(error) => last_error = Some(error),
        }
    }
    if let Some(error) = last_error {
        Err(error)
    } else {
        Ok(String::new())
    }
}

fn run_tesseract(
    executable: &str,
    languages: &str,
    image_path: &Path,
    page_segmentation: &str,
) -> Result<String, ScanError> {
    let mut command = Command::new(executable);
    command
        .arg(image_path)
        .arg("stdout")
        .arg("-l")
        .arg(languages)
        .arg("--psm")
        .arg(page_segmentation);

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }

    let output = command.output().map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            ScanError::engine(
                "Tesseract OCR",
                format!("executable '{executable}' was not found"),
            )
        } else {
            ScanError::io(image_path, error)
        }
    })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(ScanError::engine(
            "Tesseract OCR",
            format!("failed with status {}: {}", output.status, stderr.trim()),
        ));
    }

    String::from_utf8(output.stdout)
        .map_err(|error| ScanError::extraction(image_path, error.to_string()))
}
