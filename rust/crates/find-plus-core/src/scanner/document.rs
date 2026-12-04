use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::formats::{FormatFamily, FormatRegistry};
use crate::model::{DocumentId, DocumentPage, ExtractedDocument, PageSource};

use super::{ScanError, Scanner, ocr, office};

/// Extracts searchable pages from PDF, Word, PowerPoint, Excel, Access, and Project files.
#[derive(Debug, Clone)]
pub struct DocumentScanner {
    ocr_enabled: bool,
}

impl Default for DocumentScanner {
    fn default() -> Self {
        Self { ocr_enabled: true }
    }
}

impl DocumentScanner {
    pub fn new(ocr_enabled: bool) -> Self {
        Self { ocr_enabled }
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
        let pages = match info.family {
            FormatFamily::Pdf => extract_pdf_pages(path, self.ocr_enabled)?,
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
            media_segments: Vec::new(),
        }))
    }
}

fn extract_pdf_pages(path: &Path, ocr_enabled: bool) -> Result<Vec<DocumentPage>, ScanError> {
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
            let page_count = pdf_page_count(path)?;
            vec![String::new(); page_count]
        }
    };

    let pages = pages
        .into_iter()
        .enumerate()
        .map(|(index, text)| DocumentPage {
            page_number: u32::try_from(index + 1).unwrap_or(u32::MAX),
            width: 612.0,
            height: 792.0,
            text,
            source: PageSource::TextLayer,
        })
        .collect::<Vec<_>>();
    Ok(if ocr_enabled {
        ocr_low_text_pdf_pages(path, pages)
    } else {
        pages
    })
}

fn pdf_page_count(path: &Path) -> Result<usize, ScanError> {
    let executable = std::env::var("FIND_PLUS_PDFINFO").unwrap_or_else(|_| "pdfinfo".to_owned());
    let mut command = Command::new(&executable);
    command.arg(path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let output = command.output().map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            ScanError::engine(
                "Poppler pdfinfo",
                format!("executable '{executable}' was not found"),
            )
        } else {
            ScanError::io(path, error)
        }
    })?;
    if !output.status.success() {
        return Err(ScanError::engine(
            "Poppler pdfinfo",
            String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        ));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    stdout
        .lines()
        .find_map(|line| line.strip_prefix("Pages:"))
        .and_then(|count| count.trim().parse::<usize>().ok())
        .filter(|count| *count > 0)
        .ok_or_else(|| ScanError::extraction(path, "pdfinfo did not report a page count"))
}

fn ocr_low_text_pdf_pages(path: &Path, mut pages: Vec<DocumentPage>) -> Vec<DocumentPage> {
    let force_all =
        std::env::var("FIND_PLUS_PDF_OCR_MODE").is_ok_and(|mode| mode.eq_ignore_ascii_case("all"));
    let Ok(temporary) = tempfile::tempdir() else {
        return pages;
    };
    let pdftoppm = std::env::var("FIND_PLUS_PDFTOPPM").unwrap_or_else(|_| "pdftoppm".to_owned());
    let dpi = std::env::var("FIND_PLUS_OCR_DPI").unwrap_or_else(|_| "200".to_owned());
    let tesseract = ocr::executable();
    let languages = ocr::languages();

    for page in &mut pages {
        let text_characters = page
            .text
            .chars()
            .filter(|character| !character.is_whitespace())
            .count();
        if !force_all && text_characters >= 24 {
            continue;
        }
        let prefix = temporary.path().join(format!("page-{}", page.page_number));
        let mut render = Command::new(&pdftoppm);
        render
            .arg("-f")
            .arg(page.page_number.to_string())
            .arg("-l")
            .arg(page.page_number.to_string())
            .arg("-singlefile")
            .arg("-png")
            .arg("-r")
            .arg(&dpi)
            .arg(path)
            .arg(&prefix);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            render.creation_flags(0x0800_0000);
        }
        let Ok(status) = render.output() else {
            continue;
        };
        if !status.status.success() {
            continue;
        }
        let image_path = prefix.with_extension("png");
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
