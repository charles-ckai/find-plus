//! Local PDF page rasterization adapter.

use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};

use betteroffice_pptx::{PngTarget, Presentation, RenderOptions};
use pdfium_render::prelude::{PdfRenderConfig, Pdfium, PdfiumError};
use sha2::{Digest, Sha256};
use thiserror::Error;

use crate::runtime_paths::pdfium_library;
use crate::scanner::office;

#[derive(Debug, Error)]
pub enum RenderError {
    #[error("render I/O failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("PDF rasterizer is unavailable: {0}")]
    EngineUnavailable(String),
    #[error("PDFium rendering failed: {0}")]
    Pdfium(String),
    #[error("Office renderer is unavailable: {0}")]
    OfficeEngineUnavailable(String),
    #[error("Office rendering failed: {0}")]
    OfficeRender(String),
}

/// Rasterizes one PDF page into a stable cache path.
pub fn render_pdf_page(
    pdf_path: &Path,
    page_number: u32,
    dpi: u32,
    cache_dir: &Path,
) -> Result<PathBuf, RenderError> {
    std::fs::create_dir_all(cache_dir)?;
    let mut hasher = Sha256::new();
    hasher.update(pdf_path.to_string_lossy().as_bytes());
    if let Ok(metadata) = std::fs::metadata(pdf_path) {
        hasher.update(metadata.len().to_le_bytes());
        if let Ok(modified) = metadata.modified()
            && let Ok(duration) = modified.duration_since(std::time::UNIX_EPOCH)
        {
            hasher.update(duration.as_millis().to_le_bytes());
        }
    }
    hasher.update(page_number.to_le_bytes());
    hasher.update(dpi.to_le_bytes());
    let digest = hasher.finalize();
    let key = digest
        .iter()
        .take(16)
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let output = cache_dir.join(format!("pdf-{key}.png"));
    if output.is_file() && render_image_is_valid(&output) {
        return Ok(output);
    }
    if output.is_file() {
        std::fs::remove_file(&output)?;
    }

    let pdfium = open_pdfium()?;
    let document = pdfium
        .load_pdf_from_file(pdf_path, None)
        .map_err(pdfium_error)?;
    let last_page_index = document.pages().len().saturating_sub(1).max(0);
    let requested_page_index = i32::try_from(page_number.saturating_sub(1)).unwrap_or(i32::MAX);
    let page_index = requested_page_index.min(last_page_index);
    let page = document.pages().get(page_index).map_err(pdfium_error)?;
    let config = PdfRenderConfig::new()
        .scale_page_by_factor(dpi.max(72) as f32 / 72.0)
        .render_form_data(true)
        .render_annotations(true);
    let image = page
        .render_with_config(&config)
        .map_err(pdfium_error)?
        .as_image()
        .map_err(pdfium_error)?
        .into_rgba8();
    let mut encoded = Cursor::new(Vec::new());
    image
        .write_to(&mut encoded, image::ImageFormat::Png)
        .map_err(|error| RenderError::Pdfium(error.to_string()))?;
    write_atomic(&output, encoded.get_ref())?;
    Ok(output)
}

pub(crate) fn pdf_page_sizes(pdf_path: &Path) -> Result<Vec<(f32, f32)>, String> {
    let pdfium = open_pdfium().map_err(|error| error.to_string())?;
    let document = pdfium
        .load_pdf_from_file(pdf_path, None)
        .map_err(|error| error.to_string())?;
    Ok(document
        .pages()
        .iter()
        .map(|page| (page.width().value.max(1.0), page.height().value.max(1.0)))
        .collect::<Vec<_>>())
}

fn open_pdfium() -> Result<Pdfium, RenderError> {
    let path = pdfium_library().ok_or_else(|| {
        RenderError::EngineUnavailable(format!(
            "PDFium library was not found; set FIND_PLUS_PDFIUM_PATH or ship {}",
            pdfium_library_name()
        ))
    })?;
    match Pdfium::bind_to_library(&path) {
        Ok(bindings) => Ok(Pdfium::new(bindings)),
        Err(PdfiumError::PdfiumLibraryBindingsAlreadyInitialized) => Ok(Pdfium::default()),
        Err(error) => Err(RenderError::EngineUnavailable(format!(
            "could not load {}: {error}",
            path.display()
        ))),
    }
}

fn pdfium_error(error: PdfiumError) -> RenderError {
    RenderError::Pdfium(error.to_string())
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

fn render_image_is_valid(path: &Path) -> bool {
    let Ok(reader) = image::ImageReader::open(path) else {
        return false;
    };
    let Ok(reader) = reader.with_guessed_format() else {
        return false;
    };
    reader
        .into_dimensions()
        .is_ok_and(|(width, height)| width > 0 && height > 0)
}

/// Renders one Word page or PowerPoint slide without a bundled Office suite.
pub fn render_office_page(
    document_path: &Path,
    page_number: u32,
    dpi: u32,
    cache_dir: &Path,
) -> Result<PathBuf, RenderError> {
    std::fs::create_dir_all(cache_dir)?;
    match document_path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("doc" | "docx") => render_word_page(document_path, page_number, dpi, cache_dir),
        Some("pptx") => render_presentation_page(document_path, page_number, dpi, cache_dir),
        Some("rtf") => Err(RenderError::OfficeEngineUnavailable(
            "RTF rich rendering is not available; the text view remains usable".to_owned(),
        )),
        Some("ppt") => Err(RenderError::OfficeEngineUnavailable(
            "legacy PowerPoint slide rendering is not available; slide text remains searchable"
                .to_owned(),
        )),
        Some(extension) => Err(RenderError::OfficeEngineUnavailable(format!(
            "no page renderer is needed for .{extension}; use the table viewer"
        ))),
        None => Err(RenderError::OfficeEngineUnavailable(
            "document has no file extension".to_owned(),
        )),
    }
}

fn render_word_page(
    document_path: &Path,
    page_number: u32,
    dpi: u32,
    cache_dir: &Path,
) -> Result<PathBuf, RenderError> {
    let converted = cache_dir.join(format!("word-{}.pdf", cache_key(document_path)));
    if !converted.is_file() {
        let bytes = std::fs::read(document_path)?;
        let document = rwml::Document::open(&bytes)
            .map_err(|error| RenderError::OfficeRender(error.to_string()))?;
        let fonts = office::font_files()?;
        let pdf = if fonts.is_empty() {
            document
                .try_to_pdf()
                .map_err(|error| RenderError::OfficeRender(error.to_string()))?
        } else {
            document
                .try_to_pdf_with_fonts(&fonts)
                .map_err(|error| RenderError::OfficeRender(error.to_string()))?
        };
        write_atomic(&converted, &pdf)?;
    }
    render_pdf_page(&converted, page_number, dpi, cache_dir)
}

fn render_presentation_page(
    document_path: &Path,
    page_number: u32,
    dpi: u32,
    cache_dir: &Path,
) -> Result<PathBuf, RenderError> {
    let hasher = cache_key(document_path);
    let output = cache_dir.join(format!("slide-{hasher}-{}-{dpi}.png", page_number.max(1)));
    if output.is_file() {
        return Ok(output);
    }

    let fonts = office::font_files()?;
    let Some(font) = fonts.first() else {
        return Err(RenderError::OfficeEngineUnavailable(
            "a CJK font is required for PowerPoint slide rendering".to_owned(),
        ));
    };
    let bytes = std::fs::read(document_path)?;
    let mut presentation =
        Presentation::open(&bytes).map_err(|error| RenderError::OfficeRender(error.to_string()))?;
    for family in [
        "Noto Sans SC",
        "Arial",
        "Calibri",
        "Microsoft YaHei",
        "PingFang SC",
    ] {
        for bold in [false, true] {
            for italic in [false, true] {
                presentation
                    .register_font(family, bold, italic, font)
                    .map_err(|error| RenderError::OfficeRender(error.to_string()))?;
            }
        }
    }
    let scale = (dpi.max(72) as f32 / 96.0).clamp(0.75, 3.75);
    let rendered = presentation
        .render_png(
            PngTarget {
                slide: page_number.saturating_sub(1) as usize,
            },
            &RenderOptions {
                scale,
                ..RenderOptions::default()
            },
        )
        .map_err(|error| RenderError::OfficeRender(error.to_string()))?;
    write_atomic(&output, &rendered.bytes)?;
    Ok(output)
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), RenderError> {
    let parent = path.parent().ok_or_else(|| {
        RenderError::OfficeRender(format!("render path has no parent: {}", path.display()))
    })?;
    std::fs::create_dir_all(parent)?;
    let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
    temporary.write_all(bytes)?;
    temporary.as_file().sync_all()?;
    temporary
        .persist(path)
        .map_err(|error| RenderError::Io(error.error))?;
    Ok(())
}

fn cache_key(path: &Path) -> String {
    let mut hasher = Sha256::new();
    hasher.update(path.to_string_lossy().as_bytes());
    if let Ok(metadata) = std::fs::metadata(path) {
        hasher.update(metadata.len().to_le_bytes());
        if let Ok(modified) = metadata.modified()
            && let Ok(duration) = modified.duration_since(std::time::UNIX_EPOCH)
        {
            hasher.update(duration.as_millis().to_le_bytes());
        }
    }
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use tempfile::tempdir;

    use super::*;

    const WORD_FIXTURE: &[u8] = include_bytes!("../tests/fixtures/word-source.docx");
    const PRESENTATION_FIXTURE: &[u8] = include_bytes!("../tests/fixtures/slides.pptx");

    #[test]
    fn pdfium_renders_a_pdf_page_when_configured() {
        if crate::runtime_paths::pdfium_library().is_none() {
            return;
        }
        let directory = tempdir().expect("workspace");
        let pdf = directory.path().join("page.pdf");
        write_minimal_pdf(&pdf, "render me");

        let image =
            render_pdf_page(&pdf, 1, 96, &directory.path().join("cache")).expect("render page");

        assert!(image.is_file());
        assert!(
            image::ImageReader::open(&image)
                .expect("open rendered page")
                .with_guessed_format()
                .expect("guess format")
                .into_dimensions()
                .is_ok()
        );
    }

    #[test]
    fn word_fixture_renders_without_libreoffice_when_font_and_pdfium_are_configured() {
        if std::env::var_os("FIND_PLUS_OFFICE_FONT").is_none()
            || crate::runtime_paths::pdfium_library().is_none()
        {
            return;
        }
        let directory = tempdir().expect("Word render workspace");
        let path = directory.path().join("word.docx");
        std::fs::write(&path, WORD_FIXTURE).expect("write Word fixture");

        let image = render_office_page(&path, 1, 96, &directory.path().join("cache"))
            .expect("render Word preview");

        assert!(image.is_file());
        assert_eq!(
            image.extension().and_then(|value| value.to_str()),
            Some("png")
        );
    }

    #[test]
    fn pptx_fixture_renders_without_libreoffice_when_font_is_configured() {
        if std::env::var_os("FIND_PLUS_OFFICE_FONT").is_none() {
            return;
        }
        let directory = tempdir().expect("slide render workspace");
        let path = directory.path().join("slides.pptx");
        std::fs::write(&path, PRESENTATION_FIXTURE).expect("write presentation fixture");

        let image = render_office_page(&path, 1, 96, &directory.path().join("cache"))
            .expect("render presentation preview");

        assert!(image.is_file());
        assert_eq!(
            image.extension().and_then(|value| value.to_str()),
            Some("png")
        );
    }

    fn write_minimal_pdf(path: &Path, text: &str) {
        let stream = format!("BT /F1 12 Tf 72 720 Td ({text}) Tj ET");
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>".to_owned(),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
            format!("<< /Length {} >>\nstream\n{stream}\nendstream", stream.len()),
        ];
        let mut bytes = b"%PDF-1.4\n".to_vec();
        let mut offsets = Vec::new();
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
