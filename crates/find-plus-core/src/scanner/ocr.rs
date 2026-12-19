use std::path::Path;
use std::process::Command;

use crate::config::OcrLanguage;
use crate::runtime_paths::{configured_executable, tessdata_dir};

use super::ScanError;

pub(crate) fn executable() -> String {
    configured_executable("FIND_PLUS_TESSERACT", "tesseract")
        .to_string_lossy()
        .into_owned()
}

pub(crate) fn languages() -> String {
    std::env::var("FIND_PLUS_TESSERACT_LANGS")
        .unwrap_or_else(|_| "chi_sim+chi_tra+eng+spa+jpn".to_owned())
}

pub(crate) fn recognize_image(
    executable: &str,
    languages: &str,
    image_path: &Path,
) -> Result<String, ScanError> {
    let selected = OcrLanguage::from_tessdata_codes_set(languages);
    if let [language] = selected.as_slice() {
        return recognize_with_languages(executable, language.tessdata_codes(), image_path);
    }
    if selected.len() > 1 {
        return recognize_selected(executable, image_path, &selected);
    }
    recognize_with_languages(executable, languages, image_path)
}

fn recognize_with_languages(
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

#[derive(Debug)]
struct OcrCandidate {
    languages: &'static str,
    page_segmentation: &'static str,
    score: f64,
}

const LATIN_CONFIDENCE_THRESHOLD: f64 = 70.0;

fn recognize_selected(
    executable: &str,
    image_path: &Path,
    languages: &[OcrLanguage],
) -> Result<String, ScanError> {
    let mut best = None;
    let mut last_error = None;
    for language in languages
        .iter()
        .copied()
        .filter(|language| matches!(language, OcrLanguage::English | OcrLanguage::Spanish))
    {
        match best_candidate_for_language(executable, image_path, language) {
            Ok(Some(candidate)) => update_candidate(&mut best, candidate),
            Ok(None) => {}
            Err(error) => last_error = Some(error),
        }
    }
    if let Some(candidate) = best.take() {
        if candidate.score >= LATIN_CONFIDENCE_THRESHOLD {
            return run_candidate(executable, image_path, candidate);
        }
        best = Some(candidate);
    }

    for language in languages
        .iter()
        .copied()
        .filter(|language| !matches!(language, OcrLanguage::English | OcrLanguage::Spanish))
    {
        match best_candidate_for_language(executable, image_path, language) {
            Ok(Some(candidate)) => update_candidate(&mut best, candidate),
            Ok(None) => {}
            Err(error) => last_error = Some(error),
        }
    }
    if let Some(candidate) = best {
        return run_candidate(executable, image_path, candidate);
    }
    if let Some(error) = last_error {
        Err(error)
    } else {
        Ok(String::new())
    }
}

fn best_candidate_for_language(
    executable: &str,
    image_path: &Path,
    language: OcrLanguage,
) -> Result<Option<OcrCandidate>, ScanError> {
    let mut last_error = None;
    for page_segmentation in ["3", "6"] {
        let output = match run_tesseract_tsv(
            executable,
            language.tessdata_codes(),
            image_path,
            page_segmentation,
        ) {
            Ok(output) => output,
            Err(error) => {
                last_error = Some(error);
                continue;
            }
        };
        if let Some(score) = tsv_confidence(&output) {
            return Ok(Some(OcrCandidate {
                languages: language.tessdata_codes(),
                page_segmentation,
                score,
            }));
        }
    }
    last_error.map_or(Ok(None), Err)
}

fn update_candidate(best: &mut Option<OcrCandidate>, candidate: OcrCandidate) {
    if best
        .as_ref()
        .is_none_or(|current| candidate.score > current.score)
    {
        *best = Some(candidate);
    }
}

fn run_candidate(
    executable: &str,
    image_path: &Path,
    candidate: OcrCandidate,
) -> Result<String, ScanError> {
    run_tesseract(
        executable,
        candidate.languages,
        image_path,
        candidate.page_segmentation,
    )
}

fn tsv_confidence(output: &str) -> Option<f64> {
    let mut weighted_confidence = 0.0;
    let mut characters = 0_usize;
    for row in output.lines().skip(1) {
        let fields = row.split('\t').collect::<Vec<_>>();
        if fields.len() < 12 || fields.first().copied() != Some("5") {
            continue;
        }
        let Ok(confidence) = fields[10].parse::<f64>() else {
            continue;
        };
        let text = fields[11..].join(" ").trim().to_owned();
        if confidence < 0.0 || text.is_empty() {
            continue;
        }
        let text_characters = text.chars().count();
        weighted_confidence += confidence * text_characters as f64;
        characters += text_characters;
    }
    (characters > 0).then_some(weighted_confidence / characters as f64)
}

fn run_tesseract(
    executable: &str,
    languages: &str,
    image_path: &Path,
    page_segmentation: &str,
) -> Result<String, ScanError> {
    run_tesseract_with_config(executable, languages, image_path, page_segmentation, None)
}

fn run_tesseract_tsv(
    executable: &str,
    languages: &str,
    image_path: &Path,
    page_segmentation: &str,
) -> Result<String, ScanError> {
    run_tesseract_with_config(
        executable,
        languages,
        image_path,
        page_segmentation,
        Some("tsv"),
    )
}

fn run_tesseract_with_config(
    executable: &str,
    languages: &str,
    image_path: &Path,
    page_segmentation: &str,
    output_config: Option<&str>,
) -> Result<String, ScanError> {
    let mut command = Command::new(executable);
    command
        .arg(image_path)
        .arg("stdout")
        .arg("-l")
        .arg(languages)
        .arg("--psm")
        .arg(page_segmentation);
    if let Some(output_config) = output_config {
        command.arg(output_config);
    }
    if let Some(directory) = tessdata_dir() {
        command.env("TESSDATA_PREFIX", directory);
    }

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

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::tempdir;

    use super::*;
    use crate::OcrLanguage;

    #[cfg(unix)]
    #[test]
    fn every_supported_ocr_language_reaches_tesseract() {
        use std::os::unix::fs::PermissionsExt;

        let directory = tempdir().expect("OCR workspace");
        let image = directory.path().join("page.png");
        let tesseract = directory.path().join("tesseract");
        fs::write(&image, b"image").expect("image fixture");
        fs::write(
            &tesseract,
            r#"#!/bin/sh
language=
last=
while [ "$#" -gt 0 ]; do
  last="$1"
  case "$1" in
    -l) language="$2"; shift 2 ;;
    *) shift ;;
  esac
done
if [ "$last" = "tsv" ]; then
  case "$language" in
    chi_sim) confidence=25 ;;
    chi_tra) confidence=94 ;;
    eng) confidence=10 ;;
    spa) confidence=15 ;;
    jpn) confidence=20 ;;
    *) confidence=1 ;;
  esac
  printf 'level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n'
  printf '5\t1\t1\t1\t1\t1\t0\t0\t10\t10\t%s\t%s\n' "$confidence" "$language"
else
  printf 'recognized %s\n' "$language"
fi
"#,
        )
        .expect("fake tesseract");
        let mut permissions = fs::metadata(&tesseract)
            .expect("executable metadata")
            .permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(&tesseract, permissions).expect("executable mode");

        for language in OcrLanguage::ALL.into_iter().skip(1) {
            let text = recognize_image(
                tesseract.to_str().expect("UTF-8 executable path"),
                language.tessdata_codes(),
                &image,
            )
            .expect("recognized fake page");
            assert_eq!(
                text.trim(),
                format!("recognized {}", language.tessdata_codes())
            );
        }

        let auto_text = recognize_image(
            tesseract.to_str().expect("UTF-8 executable path"),
            OcrLanguage::Auto.tessdata_codes(),
            &image,
        )
        .expect("auto language recognition");
        assert_eq!(auto_text.trim(), "recognized chi_tra");

        let selected_text = recognize_image(
            tesseract.to_str().expect("UTF-8 executable path"),
            "chi_sim+chi_tra",
            &image,
        )
        .expect("selected language recognition");
        assert_eq!(selected_text.trim(), "recognized chi_tra");
    }

    #[test]
    fn real_tesseract_auto_selects_the_expected_language_when_configured() {
        let Ok(executable) = std::env::var("FIND_PLUS_TESSERACT") else {
            return;
        };
        let Ok(image) = std::env::var("FIND_PLUS_OCR_AUTO_TEST_IMAGE") else {
            return;
        };
        let Ok(expected) = std::env::var("FIND_PLUS_OCR_AUTO_TEST_TEXT") else {
            return;
        };

        let text = recognize_image(
            &executable,
            OcrLanguage::Auto.tessdata_codes(),
            Path::new(&image),
        )
        .expect("real auto OCR");

        assert!(
            text.contains(&expected),
            "expected {expected:?} in auto OCR result {text:?}"
        );
    }
}
