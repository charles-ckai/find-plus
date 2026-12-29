use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::config::OcrLanguage;
use crate::formats::FormatFamily;
use crate::model::{DocumentId, DocumentPage, ExtractedDocument, PageSource, ViewerKind};

use super::{ScanError, Scanner, ocr};

/// OCR-backed image scanner. The engine remains an external local process.
#[derive(Debug, Clone)]
pub struct ImageScanner {
    executable: Option<String>,
    languages: Option<String>,
    enabled: bool,
}

impl Default for ImageScanner {
    fn default() -> Self {
        Self::new(None, None)
    }
}

impl ImageScanner {
    pub fn new(executable: Option<String>, languages: Option<String>) -> Self {
        Self {
            executable,
            languages,
            enabled: true,
        }
    }

    pub fn with_enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    fn executable(&self) -> String {
        self.executable
            .clone()
            .or_else(|| std::env::var("FIND_PLUS_TESSERACT").ok())
            .unwrap_or_else(|| "tesseract".to_owned())
    }

    fn languages(&self) -> String {
        self.languages
            .clone()
            .or_else(|| std::env::var("FIND_PLUS_TESSERACT_LANGS").ok())
            .unwrap_or_else(|| OcrLanguage::Auto.tessdata_codes().to_owned())
    }
}

impl Scanner for ImageScanner {
    fn name(&self) -> &'static str {
        "image-ocr"
    }

    fn supports(&self, info: crate::formats::FormatInfo) -> bool {
        info.family == FormatFamily::Image
    }

    fn extract(
        &self,
        path: &Path,
        relative_path: &Path,
        max_file_bytes: u64,
        cancelled: &Arc<AtomicBool>,
    ) -> Result<Option<ExtractedDocument>, ScanError> {
        if cancelled.load(Ordering::Relaxed) {
            return Ok(None);
        }
        if !self.enabled {
            return Ok(None);
        }

        let metadata = std::fs::metadata(path).map_err(|error| ScanError::io(path, error))?;
        if metadata.len() > max_file_bytes {
            return Err(ScanError::too_large(path));
        }

        let (width, height) = image_dimensions(path)?;
        let text = ocr::recognize_image(&self.executable(), &self.languages(), path)?;
        if cancelled.load(Ordering::Relaxed) {
            return Ok(None);
        }

        Ok(Some(ExtractedDocument {
            document_id: DocumentId::from_relative_path(relative_path),
            path: path.to_path_buf(),
            relative_path: relative_path.to_path_buf(),
            viewer: ViewerKind::Image,
            pages: vec![DocumentPage {
                page_number: 1,
                width,
                height,
                text,
                source: PageSource::Ocr,
                table: None,
            }],
            outline: Vec::new(),
            media_segments: Vec::new(),
        }))
    }
}

fn image_dimensions(path: &Path) -> Result<(f32, f32), ScanError> {
    let reader = image::ImageReader::open(path)
        .map_err(|error| ScanError::io(path, error))?
        .with_guessed_format()
        .map_err(|error| ScanError::io(path, error))?;
    let (width, height) = reader
        .into_dimensions()
        .map_err(|error| ScanError::extraction(path, error.to_string()))?;
    Ok((width as f32, height as f32))
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    use std::fs;
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;

    use tempfile::tempdir;

    use super::*;
    #[cfg(unix)]
    use crate::{SearchEvent, SearchQuery, SearchSession};

    #[cfg(unix)]
    #[test]
    fn image_scanner_uses_configured_tesseract_process() {
        let directory = tempdir().expect("temporary directory");
        let image_path = directory.path().join("scan.png");
        image::RgbaImage::from_pixel(4, 4, image::Rgba([255, 255, 255, 255]))
            .save(&image_path)
            .expect("write image");

        let fake_tesseract = directory.path().join("fake-tesseract");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::write(
                &fake_tesseract,
                "#!/bin/sh\nprintf 'visible needle text\\n'\n",
            )
            .expect("write fake OCR");
            let mut permissions = fs::metadata(&fake_tesseract)
                .expect("fake OCR metadata")
                .permissions();
            permissions.set_mode(0o755);
            fs::set_permissions(&fake_tesseract, permissions).expect("set executable");
        }

        let query = SearchQuery::new(directory.path().to_path_buf(), "needle");
        let registry = crate::ScannerRegistry::with_default_scanners_and_ocr(
            Some(fake_tesseract.display().to_string()),
            Some("eng".to_owned()),
        );
        let session =
            SearchSession::start_with_registry(query, crate::SearchConfig::default(), registry)
                .expect("start search");

        let mut found = false;
        while let Ok(event) = session
            .events
            .recv_timeout(std::time::Duration::from_secs(5))
        {
            if let SearchEvent::FileMatches { file, .. } = event {
                found |= file
                    .matches
                    .iter()
                    .any(|matched| matched.kind == crate::HitKind::Ocr);
            }
        }
        session.wait();

        assert!(found);
    }

    #[test]
    fn real_tesseract_reads_drawn_english_text_when_configured() {
        let Ok(executable) = std::env::var("FIND_PLUS_TESSERACT") else {
            return;
        };
        let directory = tempdir().expect("temporary directory");
        let image_path = std::env::var_os("FIND_PLUS_OCR_TEST_IMAGE")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| directory.path().join("ocr.png"));
        write_bitmap_text(&image_path, "HELL");
        let scanner = ImageScanner::new(
            Some(executable),
            Some(std::env::var("FIND_PLUS_TESSERACT_LANGS").unwrap_or_else(|_| "eng".to_owned())),
        );

        let document = scanner
            .extract(
                &image_path,
                Path::new("ocr.png"),
                16 * 1024 * 1024,
                &Arc::new(AtomicBool::new(false)),
            )
            .expect("OCR")
            .expect("document");

        assert!(
            document.pages[0].text.to_uppercase().contains("HELL"),
            "OCR text was {:?}",
            document.pages[0].text
        );
    }

    fn write_bitmap_text(path: &Path, text: &str) {
        const SCALE: u32 = 12;
        let glyphs = text
            .chars()
            .map(|character| match character {
                'E' => [
                    "11111", "10000", "10000", "11110", "10000", "10000", "11111",
                ],
                'H' => [
                    "10001", "10001", "10001", "11111", "10001", "10001", "10001",
                ],
                'L' => [
                    "10000", "10000", "10000", "10000", "10000", "10000", "11111",
                ],
                'O' => [
                    "01110", "10001", "10001", "10001", "10001", "10001", "01110",
                ],
                _ => [
                    "00000", "00000", "00000", "00000", "00000", "00000", "00000",
                ],
            })
            .collect::<Vec<_>>();
        let width = (glyphs.len() as u32 * 6 + 1) * SCALE;
        let height = 9 * SCALE;
        let mut image = image::GrayImage::from_pixel(width, height, image::Luma([255]));
        for (glyph_index, glyph) in glyphs.iter().enumerate() {
            for (row, pixels) in glyph.iter().enumerate() {
                for (column, pixel) in pixels.chars().enumerate() {
                    if pixel == '0' {
                        continue;
                    }
                    let origin_x = (glyph_index as u32 * 6 + 1 + column as u32) * SCALE;
                    let origin_y = (1 + row as u32) * SCALE;
                    for y in origin_y..origin_y + SCALE {
                        for x in origin_x..origin_x + SCALE {
                            image.put_pixel(x, y, image::Luma([0]));
                        }
                    }
                }
            }
        }
        image.save(path).expect("write OCR image");
    }
}
