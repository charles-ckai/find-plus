use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::formats::{FormatFamily, FormatRegistry};
use crate::model::{DocumentId, DocumentPage, ExtractedDocument, PageSource};
use crate::render::{extract_pdf_outline, pdf_page_sizes, pdf_preview_metadata, render_pdf_page};

use super::{ScanError, Scanner, ocr, office};

/// Extracts searchable pages from PDF, Word, PowerPoint, Excel, Access, and Project files.
#[derive(Debug, Clone)]
pub struct DocumentScanner {
    ocr_enabled: bool,
    ocr_executable: Option<String>,
    ocr_languages: Option<String>,
}

impl Default for DocumentScanner {
    fn default() -> Self {
        Self::new(true)
    }
}

impl DocumentScanner {
    pub fn new(ocr_enabled: bool) -> Self {
        Self {
            ocr_enabled,
            ocr_executable: None,
            ocr_languages: None,
        }
    }

    /// Applies the same OCR process and language data used by image scanning.
    pub fn with_ocr_options(
        mut self,
        tesseract_executable: Option<String>,
        tesseract_languages: Option<String>,
    ) -> Self {
        self.ocr_executable = tesseract_executable;
        self.ocr_languages = tesseract_languages;
        self
    }
}

impl Scanner for DocumentScanner {
    fn name(&self) -> &'static str {
        "document"
    }

    fn supports(&self, info: crate::formats::FormatInfo) -> bool {
        matches!(
            info.family,
            FormatFamily::Pdf
                | FormatFamily::Word
                | FormatFamily::Presentation
                | FormatFamily::Spreadsheet
                | FormatFamily::AccessDatabase
                | FormatFamily::ProjectPlan
        )
    }

    fn extract(
        &self,
        path: &Path,
        relative_path: &Path,
        max_file_bytes: u64,
        cancelled: &Arc<AtomicBool>,
    ) -> Result<Option<ExtractedDocument>, ScanError> {
        let metadata = std::fs::metadata(path).map_err(|error| ScanError::io(path, error))?;
        if metadata.len() > max_file_bytes {
            return Err(ScanError::too_large(path));
        }

        let info = FormatRegistry
            .classify(path)
            .ok_or_else(|| ScanError::unsupported(path))?;
        let (pages, outline) = match info.family {
            FormatFamily::Pdf => {
                let pages = extract_pdf_pages(
                    path,
                    self.ocr_enabled,
                    self.ocr_executable.as_deref(),
                    self.ocr_languages.as_deref(),
                )?;
                (pages, extract_pdf_outline(path))
            }
            FormatFamily::Word
            | FormatFamily::Presentation
            | FormatFamily::Spreadsheet
            | FormatFamily::AccessDatabase
            | FormatFamily::ProjectPlan => office::extract(path, info.family)?,
            _ => return Ok(None),
        };

        if cancelled.load(Ordering::Relaxed) {
            return Ok(None);
        }

        Ok(Some(ExtractedDocument {
            document_id: DocumentId::from_relative_path(relative_path),
            path: path.to_path_buf(),
            relative_path: relative_path.to_path_buf(),
            viewer: info.viewer,
            pages,
            outline,
            media_segments: Vec::new(),
        }))
    }

    fn extract_preview(
        &self,
        path: &Path,
        relative_path: &Path,
        max_file_bytes: u64,
        cancelled: &Arc<AtomicBool>,
    ) -> Result<Option<ExtractedDocument>, ScanError> {
        let metadata = std::fs::metadata(path).map_err(|error| ScanError::io(path, error))?;
        if metadata.len() > max_file_bytes {
            return Err(ScanError::too_large(path));
        }
        let info = FormatRegistry
            .classify(path)
            .ok_or_else(|| ScanError::unsupported(path))?;
        if info.family != FormatFamily::Pdf {
            return self.extract(path, relative_path, max_file_bytes, cancelled);
        }

        // Viewer metadata only needs page count and dimensions. Running text
        // extraction and OCR for every page before the first page is visible
        // makes large and scanned PDFs appear stalled.
        let metadata = match pdf_preview_metadata(path) {
            Ok(metadata) if !metadata.page_sizes.is_empty() => metadata,
            _ => return self.extract(path, relative_path, max_file_bytes, cancelled),
        };
        if cancelled.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let pages = metadata
            .page_sizes
            .iter()
            .copied()
            .enumerate()
            .map(|(index, (width, height))| DocumentPage {
                page_number: u32::try_from(index + 1).unwrap_or(u32::MAX),
                width,
                height,
                text: String::new(),
                source: PageSource::TextLayer,
                table: None,
            })
            .collect();
        Ok(Some(ExtractedDocument {
            document_id: DocumentId::from_relative_path(relative_path),
            path: path.to_path_buf(),
            relative_path: relative_path.to_path_buf(),
            viewer: info.viewer,
            pages,
            outline: metadata.outline,
            media_segments: Vec::new(),
        }))
    }
}

fn extract_pdf_pages(
    path: &Path,
    ocr_enabled: bool,
    tesseract_executable: Option<&str>,
    tesseract_languages: Option<&str>,
) -> Result<Vec<DocumentPage>, ScanError> {
    let page_sizes = pdf_page_sizes(path).unwrap_or_default();
    let result = std::panic::catch_unwind(|| pdf_extract::extract_text_by_pages(path));
    let pages = match result {
        Ok(Ok(pages)) if !pages.is_empty() => pages,
        Ok(Err(error)) if !ocr_enabled => {
            return Err(ScanError::extraction(path, error.to_string()));
        }
        Err(_) if !ocr_enabled => {
            return Err(ScanError::extraction(
                path,
                "PDF parser rejected the document and OCR is disabled",
            ));
        }
        _ => {
            let page_count = page_sizes.len();
            if page_count == 0 {
                return Err(ScanError::extraction(
                    path,
                    "PDFium could not determine the PDF page count",
                ));
            }
            vec![String::new(); page_count]
        }
    };

    let pages = pages
        .into_iter()
        .enumerate()
        .map(|(index, text)| DocumentPage {
            page_number: u32::try_from(index + 1).unwrap_or(u32::MAX),
            width: page_sizes.get(index).map_or(612.0, |(width, _)| *width),
            height: page_sizes.get(index).map_or(792.0, |(_, height)| *height),
            text,
            source: PageSource::TextLayer,
            table: None,
        })
        .collect::<Vec<_>>();
    Ok(if ocr_enabled {
        ocr_low_text_pdf_pages(path, pages, tesseract_executable, tesseract_languages)
    } else {
        pages
    })
}

fn ocr_low_text_pdf_pages(
    path: &Path,
    mut pages: Vec<DocumentPage>,
    tesseract_executable: Option<&str>,
    tesseract_languages: Option<&str>,
) -> Vec<DocumentPage> {
    let force_all =
        std::env::var("FIND_PLUS_PDF_OCR_MODE").is_ok_and(|mode| mode.eq_ignore_ascii_case("all"));
    let Ok(temporary) = tempfile::tempdir() else {
        return pages;
    };
    let dpi = std::env::var("FIND_PLUS_OCR_DPI")
        .ok()
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(200);
    let tesseract = tesseract_executable
        .map(str::to_owned)
        .unwrap_or_else(ocr::executable);
    let languages = tesseract_languages
        .map(str::to_owned)
        .unwrap_or_else(ocr::languages);
    let render_dir = temporary.path().join("render");

    for page in &mut pages {
        let text_characters = page
            .text
            .chars()
            .filter(|character| !character.is_whitespace())
            .count();
        if !force_all && text_characters >= 24 {
            continue;
        }
        let Ok(image_path) = render_pdf_page(path, page.page_number, dpi, &render_dir) else {
            continue;
        };
        let Ok(ocr_text) = ocr::recognize_image(&tesseract, &languages, &image_path) else {
            continue;
        };
        if ocr_text.trim().is_empty() {
            continue;
        }
        if page.text.trim().is_empty() {
            page.text = ocr_text;
            page.source = PageSource::Ocr;
        } else {
            page.text.push('\n');
            page.text.push_str(&ocr_text);
            page.source = PageSource::Mixed;
        }
    }
    pages
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;

    use tempfile::tempdir;

    use super::*;

    #[test]
    fn pdf_text_layer_is_extracted_by_page() {
        let directory = tempdir().expect("workspace");
        let path = directory.path().join("sample.pdf");
        write_minimal_text_pdf(&path, "needle in pdf");

        let document = DocumentScanner::default()
            .extract(
                &path,
                Path::new("sample.pdf"),
                16 * 1024 * 1024,
                &Arc::new(AtomicBool::new(false)),
            )
            .expect("extract")
            .expect("document");

        assert_eq!(document.pages.len(), 1);
        assert!(document.pages[0].text.contains("needle in pdf"));
    }

    #[test]
    fn pdf_preview_keeps_page_geometry_without_eager_text_or_ocr() {
        if crate::runtime_paths::pdfium_library().is_none() {
            return;
        }
        let directory = tempdir().expect("workspace");
        let path = directory.path().join("sample.pdf");
        write_minimal_text_pdf(&path, "needle in pdf");

        let document = DocumentScanner::default()
            .extract_preview(
                &path,
                Path::new("sample.pdf"),
                16 * 1024 * 1024,
                &Arc::new(AtomicBool::new(false)),
            )
            .expect("extract preview")
            .expect("document");

        assert_eq!(document.pages.len(), 1);
        let page = &document.pages[0];
        assert_eq!((page.width, page.height), (612.0, 792.0));
        assert!(
            page.text.is_empty(),
            "preview loading must not run full-document text extraction or OCR"
        );
    }

    #[test]
    fn rtf_text_is_searchable_without_office_runtime() {
        let directory = tempdir().expect("workspace");
        let path = directory.path().join("sample.rtf");
        std::fs::write(&path, r"{\rtf1\ansi hello\par needle}").expect("write RTF");

        let document = DocumentScanner::default()
            .extract(
                &path,
                Path::new("sample.rtf"),
                16 * 1024 * 1024,
                &Arc::new(AtomicBool::new(false)),
            )
            .expect("extract")
            .expect("document");

        assert!(document.pages[0].text.contains("needle"));
    }

    fn write_minimal_text_pdf(path: &Path, text: &str) {
        let stream = format!("BT /F1 12 Tf 72 720 Td ({text}) Tj ET");
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>".to_owned(),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
            format!("<< /Length {} >>\nstream\n{stream}\nendstream", stream.len()),
        ];
        let mut bytes = b"%PDF-1.4\n".to_vec();
        let mut offsets = Vec::with_capacity(objects.len());
        for (index, object) in objects.iter().enumerate() {
            offsets.push(bytes.len());
            bytes.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", index + 1).as_bytes());
        }
        let xref_offset = bytes.len();
        bytes.extend_from_slice(format!("xref\n0 {}\n", objects.len() + 1).as_bytes());
        bytes.extend_from_slice(b"0000000000 65535 f \n");
        for offset in offsets {
            bytes.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
        }
        bytes.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n",
                objects.len() + 1
            )
            .as_bytes(),
        );
        std::fs::write(path, bytes).expect("write PDF");
    }
}
