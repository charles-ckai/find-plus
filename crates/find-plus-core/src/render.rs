//! Local PDF page rasterization adapter.

use std::collections::{BTreeMap, HashSet};
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};

use betteroffice_pptx::{PngTarget, Presentation, RenderOptions};
use pdfium_render::prelude::{
    PdfAction, PdfBookmark, PdfDocument, PdfRenderConfig, Pdfium, PdfiumError,
};
use sha2::{Digest, Sha256};
use thiserror::Error;

use crate::model::DocumentHeading;
use crate::page_objects::{self, PageObjectPage};
use crate::runtime_paths::pdfium_library;
use crate::scanner::office;

const WORD_CONVERSION_CACHE_VERSION: &str = "v8";
const PRESENTATION_CACHE_VERSION: &str = "v5";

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
    Ok(pdf_page_dimensions(&document))
}

pub(crate) struct PdfPreviewMetadata {
    pub(crate) page_sizes: Vec<(f32, f32)>,
    pub(crate) outline: Vec<DocumentHeading>,
}

/// Reads preview metadata using one PDFium document handle.
pub(crate) fn pdf_preview_metadata(pdf_path: &Path) -> Result<PdfPreviewMetadata, String> {
    let pdfium = open_pdfium().map_err(|error| error.to_string())?;
    let document = pdfium
        .load_pdf_from_file(pdf_path, None)
        .map_err(|error| error.to_string())?;
    Ok(PdfPreviewMetadata {
        page_sizes: pdf_page_dimensions(&document),
        outline: pdf_outline(&document),
    })
}

fn pdf_page_dimensions(document: &PdfDocument<'_>) -> Vec<(f32, f32)> {
    document
        .pages()
        .iter()
        .map(|page| (page.width().value.max(1.0), page.height().value.max(1.0)))
        .collect()
}

/// Extracts the complete PDF outline tree, preserving bookmark hierarchy.
pub(crate) fn extract_pdf_outline(pdf_path: &Path) -> Vec<DocumentHeading> {
    let Ok(pdfium) = open_pdfium() else {
        return Vec::new();
    };
    let Ok(document) = pdfium.load_pdf_from_file(pdf_path, None) else {
        return Vec::new();
    };
    pdf_outline(&document)
}

fn pdf_outline(document: &PdfDocument<'_>) -> Vec<DocumentHeading> {
    let mut visited = HashSet::new();
    let mut remaining = 10_000_usize;
    let bookmarks = document.bookmarks();
    collect_pdf_bookmark_siblings(bookmarks.root(), 1, None, &mut visited, &mut remaining)
}

fn collect_pdf_bookmark_siblings<'a>(
    mut cursor: Option<PdfBookmark<'a>>,
    level: u8,
    inherited_page: Option<u32>,
    visited: &mut HashSet<PdfBookmark<'a>>,
    remaining: &mut usize,
) -> Vec<DocumentHeading> {
    let mut headings = Vec::new();
    while let Some(bookmark) = cursor {
        cursor = bookmark.next_sibling();
        if *remaining == 0 {
            break;
        }
        if !visited.insert(bookmark.clone()) {
            continue;
        }

        let page = pdf_bookmark_page(&bookmark).or(inherited_page).unwrap_or(1);
        let children = if level < 9 {
            collect_pdf_bookmark_siblings(
                bookmark.first_child(),
                level + 1,
                Some(page),
                visited,
                remaining,
            )
        } else {
            Vec::new()
        };
        let title = bookmark.title().unwrap_or_default();
        let title = title.trim();
        if title.is_empty() {
            headings.extend(children);
            continue;
        }
        if *remaining == 0 {
            break;
        }

        *remaining -= 1;
        headings.push(DocumentHeading::new(title, page, level).with_children(children));
    }
    headings
}

fn pdf_bookmark_page(bookmark: &PdfBookmark<'_>) -> Option<u32> {
    let page_index = match bookmark.destination() {
        Some(destination) => destination.page_index().ok(),
        None => match bookmark.action() {
            Some(PdfAction::LocalDestination(action)) => action
                .destination()
                .ok()
                .and_then(|destination| destination.page_index().ok()),
            _ => None,
        },
    }?;
    u32::try_from(page_index.checked_add(1)?).ok()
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
    let converted = ensure_word_pdf(document_path, cache_dir)?;
    render_pdf_page(&converted, page_number, dpi, cache_dir)
}

fn ensure_word_pdf(document_path: &Path, cache_dir: &Path) -> Result<PathBuf, RenderError> {
    let converted = cache_dir.join(format!(
        "word-{WORD_CONVERSION_CACHE_VERSION}-{}.pdf",
        cache_key(document_path)
    ));
    let anchor_pages = word_anchor_cache_path(&converted);
    if !converted.is_file() || !anchor_pages.is_file() {
        let original_bytes = std::fs::read(document_path)?;
        let is_docx = document_path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("docx"));
        let bytes = if is_docx {
            crate::docx::prepare_docx(&original_bytes).unwrap_or(original_bytes)
        } else {
            original_bytes
        };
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
        let anchors = word_bookmark_pages(&document, &fonts);
        write_atomic(&converted, &pdf)?;
        let anchors = serde_json::to_vec(&anchors)
            .map_err(|error| RenderError::OfficeRender(error.to_string()))?;
        write_atomic(&anchor_pages, &anchors)?;
    }
    Ok(converted)
}

fn word_anchor_cache_path(converted_pdf: &Path) -> PathBuf {
    let mut path = converted_pdf.to_path_buf();
    path.set_extension("anchors.json");
    path
}

fn word_bookmark_pages(document: &rwml::Document, fonts: &[Vec<u8>]) -> BTreeMap<String, u32> {
    if fonts.is_empty() {
        return BTreeMap::new();
    }
    let Ok(layout) = document.layout_pages_with_fonts(fonts) else {
        return BTreeMap::new();
    };
    bookmark_pages_from_layout(&document.model(), &layout)
}

fn bookmark_pages_from_layout(
    model: &rwml::DocModel,
    layout: &rwml::LayoutPages,
) -> BTreeMap<String, u32> {
    let mut anchors = BTreeMap::new();
    for (block_index, block) in model.blocks.iter().enumerate() {
        let Some(page) = layout
            .block_pages
            .get(block_index)
            .copied()
            .flatten()
            .and_then(|page| u32::try_from(page).ok())
            .filter(|page| *page > 0)
        else {
            continue;
        };
        collect_block_bookmarks(block, page, &mut anchors);
    }
    anchors
}

fn collect_block_bookmarks(block: &rwml::Block, page: u32, anchors: &mut BTreeMap<String, u32>) {
    match block {
        rwml::Block::Paragraph(paragraph) => {
            for run in &paragraph.runs {
                if let Some(bookmark) = run.bookmark.as_deref()
                    && !bookmark.trim().is_empty()
                {
                    anchors.entry(bookmark.to_owned()).or_insert(page);
                }
            }
        }
        rwml::Block::Table(table) => {
            for row in &table.rows {
                for cell in &row.cells {
                    for block in &cell.blocks {
                        collect_block_bookmarks(block, page, anchors);
                    }
                }
            }
        }
        rwml::Block::Image(_)
        | rwml::Block::Chart(_)
        | rwml::Block::PageBreak
        | rwml::Block::SectionBreak(_) => {}
    }
}

fn load_word_bookmark_pages(converted_pdf: &Path) -> BTreeMap<String, u32> {
    std::fs::read(word_anchor_cache_path(converted_pdf))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn render_presentation_page(
    document_path: &Path,
    page_number: u32,
    dpi: u32,
    cache_dir: &Path,
) -> Result<PathBuf, RenderError> {
    let hasher = cache_key(document_path);
    let output = cache_dir.join(format!(
        "slide-{PRESENTATION_CACHE_VERSION}-{hasher}-{}-{dpi}.png",
        page_number.max(1)
    ));
    if output.is_file() {
        return Ok(output);
    }

    let font_book = office::font_book()?;
    if font_book.is_empty() {
        return Err(RenderError::OfficeEngineUnavailable(
            "no local font is available for PowerPoint slide rendering".to_owned(),
        ));
    }
    let bytes = std::fs::read(document_path)?;
    let mut presentation =
        Presentation::open(&bytes).map_err(|error| RenderError::OfficeRender(error.to_string()))?;
    register_presentation_fonts(&mut presentation, &font_book)?;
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

/// Extracts selectable text, table, image, and vector objects for one PDF page.
pub fn extract_pdf_page_objects(
    pdf_path: &Path,
    page_number: u32,
) -> Result<PageObjectPage, RenderError> {
    extract_pdf_page_objects_with_anchors(pdf_path, page_number, &BTreeMap::new())
}

fn extract_pdf_page_objects_with_anchors(
    pdf_path: &Path,
    page_number: u32,
    anchor_pages: &BTreeMap<String, u32>,
) -> Result<PageObjectPage, RenderError> {
    let pdfium = open_pdfium()?;
    let document = pdfium
        .load_pdf_from_file(pdf_path, None)
        .map_err(pdfium_error)?;
    let pages = document.pages();
    let last_page_index = pages.len().saturating_sub(1).max(0);
    let requested_index = i32::try_from(page_number.saturating_sub(1)).unwrap_or(i32::MAX);
    let page_index = requested_index.min(last_page_index);
    let page = pages.get(page_index).map_err(pdfium_error)?;
    page_objects::page_objects_from_pdf_page(&page, page_number, anchor_pages)
        .map_err(RenderError::Pdfium)
}

/// Extracts selectable page objects for one Word page or PowerPoint slide.
pub fn extract_office_page_objects(
    document_path: &Path,
    page_number: u32,
    cache_dir: &Path,
) -> Result<PageObjectPage, RenderError> {
    std::fs::create_dir_all(cache_dir)?;
    match document_path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("doc" | "docx") => {
            let converted = ensure_word_pdf(document_path, cache_dir)?;
            let anchor_pages = load_word_bookmark_pages(&converted);
            extract_pdf_page_objects_with_anchors(&converted, page_number, &anchor_pages)
        }
        Some("pptx") => {
            let font_book = office::font_book()?;
            if font_book.is_empty() {
                return Err(RenderError::OfficeEngineUnavailable(
                    "no local font is available for PowerPoint slide selection".to_owned(),
                ));
            }
            let bytes = std::fs::read(document_path)?;
            let mut presentation = Presentation::open(&bytes)
                .map_err(|error| RenderError::OfficeRender(error.to_string()))?;
            register_presentation_fonts(&mut presentation, &font_book)?;
            let slide_index = page_number.saturating_sub(1) as usize;
            let rendered = presentation
                .render_slide(slide_index)
                .map_err(|error| RenderError::OfficeRender(error.to_string()))?;
            Ok(page_objects::page_objects_from_pptx_slide(
                &presentation,
                &rendered.display_list,
                page_number,
            ))
        }
        Some("rtf") => Err(RenderError::OfficeEngineUnavailable(
            "RTF rich page-object selection is not available; the text view remains usable"
                .to_owned(),
        )),
        Some("ppt") => Err(RenderError::OfficeEngineUnavailable(
            "legacy PowerPoint object selection is not available; slide text remains searchable"
                .to_owned(),
        )),
        Some(extension) => Err(RenderError::OfficeEngineUnavailable(format!(
            "no page-object extractor is needed for .{extension}"
        ))),
        None => Err(RenderError::OfficeEngineUnavailable(
            "document has no file extension".to_owned(),
        )),
    }
}

fn register_presentation_fonts(
    presentation: &mut Presentation,
    book: &[office::OfficeFontFace],
) -> Result<(), RenderError> {
    let mut registered = HashSet::new();
    register_font_alias(
        presentation,
        book,
        "Arial",
        &["Liberation Sans", "Noto Sans SC", "Noto Sans CJK SC"],
        &mut registered,
    )?;
    for (alias, preferred) in [
        (
            "Calibri",
            &["Carlito", "Liberation Sans", "Noto Sans SC"][..],
        ),
        ("Aptos", &["Liberation Sans", "Noto Sans SC"][..]),
        ("Aptos Display", &["Liberation Sans", "Noto Sans SC"][..]),
        (
            "Times New Roman",
            &["Liberation Serif", "Noto Serif", "Liberation Sans"][..],
        ),
        (
            "Courier New",
            &["Liberation Mono", "DejaVu Sans Mono", "Liberation Sans"][..],
        ),
        ("Microsoft YaHei", &["Noto Sans SC", "Noto Sans CJK SC"][..]),
        ("PingFang SC", &["Noto Sans SC", "Noto Sans CJK SC"][..]),
    ] {
        register_font_alias(presentation, book, alias, preferred, &mut registered)?;
    }

    let mut families = book
        .iter()
        .map(|face| face.family.as_str())
        .collect::<Vec<_>>();
    families.sort_unstable();
    families.dedup();
    for family in families {
        for bold in [false, true] {
            for italic in [false, true] {
                let Some(bytes) = face_bytes(book, family, bold, italic) else {
                    continue;
                };
                let key = (family.to_ascii_lowercase(), bold, italic);
                if registered.insert(key) {
                    presentation
                        .register_font(family, bold, italic, bytes)
                        .map_err(|error| RenderError::OfficeRender(error.to_string()))?;
                }
            }
        }
    }

    let mut fallbacks = HashSet::new();
    for face in book {
        if !face.family.to_ascii_lowercase().starts_with("noto") {
            continue;
        }
        let key = (face.family.to_ascii_lowercase(), face.bold, face.italic);
        if fallbacks.insert(key) {
            presentation
                .register_fallback_font(&face.family, face.bold, face.italic, &face.bytes)
                .map_err(|error| RenderError::OfficeRender(error.to_string()))?;
        }
    }
    Ok(())
}

fn register_font_alias(
    presentation: &mut Presentation,
    book: &[office::OfficeFontFace],
    alias: &str,
    preferred_families: &[&str],
    registered: &mut HashSet<(String, bool, bool)>,
) -> Result<(), RenderError> {
    let family = preferred_families
        .iter()
        .copied()
        .find(|family| face_bytes(book, family, false, false).is_some());
    let Some(family) = family else {
        return Ok(());
    };
    for bold in [false, true] {
        for italic in [false, true] {
            let Some(bytes) = face_bytes(book, family, bold, italic) else {
                continue;
            };
            let key = (alias.to_ascii_lowercase(), bold, italic);
            if registered.insert(key) {
                presentation
                    .register_font(alias, bold, italic, bytes)
                    .map_err(|error| RenderError::OfficeRender(error.to_string()))?;
            }
        }
    }
    Ok(())
}

fn face_bytes<'a>(
    book: &'a [office::OfficeFontFace],
    family: &str,
    bold: bool,
    italic: bool,
) -> Option<&'a [u8]> {
    book.iter()
        .find(|face| {
            face.family.eq_ignore_ascii_case(family) && face.bold == bold && face.italic == italic
        })
        .or_else(|| {
            book.iter()
                .find(|face| face.family.eq_ignore_ascii_case(family) && !face.bold && !face.italic)
        })
        .map(|face| face.bytes.as_ref())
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
    use crate::clipboard::ClipboardImage;
    use crate::page_objects::{PageLinkTarget, PageObjectKind};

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
    fn pdf_outline_preserves_bookmark_hierarchy_and_pages() {
        if crate::runtime_paths::pdfium_library().is_none() {
            return;
        }
        let directory = tempdir().expect("outline workspace");
        let pdf = directory.path().join("outline.pdf");
        write_bookmarked_pdf(&pdf);

        let outline = extract_pdf_outline(&pdf);

        assert_eq!(outline.len(), 2);
        assert_eq!(outline[0].title(), "Chapter 1");
        assert_eq!(outline[0].page(), 1);
        assert_eq!(outline[0].children().len(), 1);
        assert_eq!(outline[0].children()[0].title(), "Section 1.1");
        assert_eq!(outline[0].children()[0].page(), 2);
        assert_eq!(outline[1].title(), "Chapter 2");
        assert_eq!(outline[1].page(), 2);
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

    #[test]
    fn pdf_page_objects_expose_selectable_text_and_vector_shape() {
        if crate::runtime_paths::pdfium_library().is_none() {
            return;
        }
        let directory = tempdir().expect("object workspace");
        let pdf = directory.path().join("objects.pdf");
        write_pdf_with_stream(
            &pdf,
            "BT /F1 12 Tf 72 720 Td (Selectable office element) Tj ET \
             72 640 120 60 re f",
        );

        let page = extract_pdf_page_objects(&pdf, 1).expect("extract PDF objects");
        let text_index = page
            .objects()
            .iter()
            .position(|object| object.kind() == PageObjectKind::Text)
            .expect("selectable text object");
        let shape_index = page
            .objects()
            .iter()
            .position(|object| object.kind() == PageObjectKind::Shape)
            .expect("selectable vector shape");

        let text_bundle = page
            .clipboard_bundle(&[text_index], None)
            .expect("text bundle");
        assert!(
            text_bundle
                .plain_text()
                .contains("Selectable office element")
        );
        assert!(
            text_bundle
                .html_fragment()
                .contains("Selectable office element")
        );

        let shape_bundle = page
            .clipboard_bundle(&[shape_index], None)
            .expect("shape bundle");
        assert!(shape_bundle.svg().is_some_and(|svg| svg.contains("<path")));

        let line = page
            .text_lines()
            .iter()
            .find(|line| line.text().contains("Selectable office element"))
            .expect("positioned PDF text line");
        let selected = page.selected_text(line.glyph_range());
        assert!(selected.contains("Selectable office element"));
        assert!(line.bounds().is_visible());
        assert!(
            page.text_glyphs()
                .iter()
                .any(|glyph| glyph.text() == 'e' && glyph.bounds().is_visible())
        );
    }

    #[test]
    fn pdf_annotations_are_selectable_page_objects() {
        if crate::runtime_paths::pdfium_library().is_none() {
            return;
        }
        let directory = tempdir().expect("annotation workspace");
        let pdf = directory.path().join("annotated.pdf");
        write_pdf_with_objects(
            &pdf,
            "BT /F1 12 Tf 72 720 Td (Body text) Tj ET",
            "/Annots [6 0 R]",
            &[
                "<< /Type /Annot /Subtype /Text /Rect [100 500 180 550] /Contents (Annotation note) >>",
            ],
        );

        let page = extract_pdf_page_objects(&pdf, 1).expect("extract annotated PDF objects");
        let annotation_index = page
            .objects()
            .iter()
            .position(|object| {
                object.kind() == PageObjectKind::Annotation
                    && matches!(
                        object.content(),
                        crate::page_objects::PageObjectContent::Text(body)
                            if body.plain_text().contains("Annotation note")
                    )
            })
            .expect("selectable annotation object");
        let bitmap = ClipboardImage::from_rgba(100, 100, vec![255; 100 * 100 * 4]).expect("bitmap");
        let bundle = page
            .clipboard_bundle(&[annotation_index], Some(&bitmap))
            .expect("annotation clipboard bundle");
        assert!(bundle.plain_text().contains("Annotation note"));
        assert!(bundle.image().is_some());
    }

    #[test]
    fn pdf_links_expose_uris_and_resolve_internal_anchors() {
        if crate::runtime_paths::pdfium_library().is_none() {
            return;
        }
        let directory = tempdir().expect("link workspace");
        let uri_pdf = directory.path().join("uri-link.pdf");
        write_pdf_with_objects(
            &uri_pdf,
            "BT /F1 12 Tf 72 720 Td (Open documentation) Tj ET",
            "/Annots [6 0 R]",
            &[
                "<< /Type /Annot /Subtype /Link /Rect [72 700 240 735] /Border [0 0 0] /A << /S /URI /URI (https://example.com/docs) >> >>",
            ],
        );
        let page = extract_pdf_page_objects(&uri_pdf, 1).expect("extract URI link");
        let link = page.links().first().expect("URI link");
        assert_eq!(
            link.target(),
            &PageLinkTarget::Uri("https://example.com/docs".to_owned())
        );
        assert!(
            page.link_at(
                link.bounds().x() + link.bounds().width() / 2.0,
                link.bounds().y() + link.bounds().height() / 2.0,
            )
            .is_some()
        );

        let anchor_pdf = directory.path().join("anchor-link.pdf");
        write_pdf_with_objects(
            &anchor_pdf,
            "BT /F1 12 Tf 72 720 Td (Jump to chapter) Tj ET",
            "/Annots [6 0 R]",
            &[
                "<< /Type /Annot /Subtype /Link /Rect [72 700 240 735] /Border [0 0 0] /A << /S /URI /URI (#TargetBookmark) >> >>",
            ],
        );
        let anchors = BTreeMap::from([("TargetBookmark".to_owned(), 3)]);
        let page = extract_pdf_page_objects_with_anchors(&anchor_pdf, 1, &anchors)
            .expect("extract internal anchor link");
        assert_eq!(
            page.links().first().map(|link| link.target()),
            Some(&PageLinkTarget::Page(3))
        );
    }

    #[test]
    fn word_bookmarks_map_to_their_first_physical_page() {
        let mut first = rwml::Paragraph::default();
        first.runs.push(rwml::Run {
            bookmark: Some("_TocChapter".to_owned()),
            ..Default::default()
        });
        let mut repeated = rwml::Paragraph::default();
        repeated.runs.push(rwml::Run {
            bookmark: Some("_TocChapter".to_owned()),
            ..Default::default()
        });
        repeated.runs.push(rwml::Run {
            bookmark: Some("_TocAppendix".to_owned()),
            ..Default::default()
        });
        let model = rwml::DocModel {
            blocks: vec![
                rwml::Block::Paragraph(first),
                rwml::Block::PageBreak,
                rwml::Block::Paragraph(repeated),
            ],
            ..Default::default()
        };
        let layout = rwml::LayoutPages {
            pages: 4,
            block_pages: vec![Some(2), None, Some(4)],
            page_fields: Vec::new(),
        };

        let anchors = bookmark_pages_from_layout(&model, &layout);

        assert_eq!(anchors.get("_TocChapter"), Some(&2));
        assert_eq!(anchors.get("_TocAppendix"), Some(&4));
    }

    #[test]
    fn word_fixture_page_objects_expose_selectable_word_text() {
        if std::env::var_os("FIND_PLUS_OFFICE_FONT").is_none()
            || crate::runtime_paths::pdfium_library().is_none()
        {
            return;
        }
        let directory = tempdir().expect("Word object workspace");
        let path = directory.path().join("word.docx");
        std::fs::write(&path, WORD_FIXTURE).expect("write Word fixture");

        let page = extract_office_page_objects(&path, 1, &directory.path().join("cache"))
            .expect("extract Word page objects");
        assert!(!page.objects().is_empty());
        assert!(page.objects().iter().any(|object| {
            matches!(
                object.content(),
                crate::page_objects::PageObjectContent::Text(body)
                    if body.plain_text().contains("WORDNEEDLE")
            )
        }));
    }

    #[test]
    fn pptx_fixture_page_objects_expose_selectable_elements() {
        if std::env::var_os("FIND_PLUS_OFFICE_FONT").is_none() {
            return;
        }
        let directory = tempdir().expect("slide object workspace");
        let path = directory.path().join("slides.pptx");
        std::fs::write(&path, PRESENTATION_FIXTURE).expect("write presentation fixture");

        let page = extract_office_page_objects(&path, 1, &directory.path().join("cache"))
            .expect("extract slide page objects");
        assert!(!page.objects().is_empty());
        assert!(
            page.objects()
                .iter()
                .all(|object| object.bounds().is_visible())
        );
        assert!(
            page.text_lines()
                .iter()
                .any(|line| !line.text().trim().is_empty())
        );
        assert!(!page.text_glyphs().is_empty());
        let selected = (0..page.objects().len()).collect::<Vec<_>>();
        let bundle = page
            .clipboard_bundle(&selected, None)
            .expect("slide selection bundle");
        assert!(!bundle.plain_text().is_empty() || !bundle.html_fragment().is_empty());
    }

    fn write_minimal_pdf(path: &Path, text: &str) {
        write_pdf_with_stream(path, &format!("BT /F1 12 Tf 72 720 Td ({text}) Tj ET"));
    }

    fn write_pdf_with_stream(path: &Path, stream: &str) {
        write_pdf_with_objects(path, stream, "", &[]);
    }

    fn write_pdf_with_objects(path: &Path, stream: &str, page_extra: &str, extra_objects: &[&str]) {
        let mut objects = vec![
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] {page_extra} /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>"
            ),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
            format!(
                "<< /Length {} >>\nstream\n{stream}\nendstream",
                stream.len()
            ),
        ];
        objects.extend(extra_objects.iter().map(|object| (*object).to_owned()));
        write_pdf_objects(path, &objects);
    }

    fn write_bookmarked_pdf(path: &Path) {
        let first_stream = "BT /F1 12 Tf 72 720 Td (Chapter one) Tj ET";
        let second_stream = "BT /F1 12 Tf 72 720 Td (Chapter two) Tj ET";
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R /Outlines 6 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".to_owned(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 8 0 R >> >> /Contents 5 0 R >>".to_owned(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 8 0 R >> >> /Contents 7 0 R >>".to_owned(),
            format!(
                "<< /Length {} >>\nstream\n{first_stream}\nendstream",
                first_stream.len()
            ),
            "<< /Type /Outlines /First 9 0 R /Last 11 0 R /Count 3 >>".to_owned(),
            format!(
                "<< /Length {} >>\nstream\n{second_stream}\nendstream",
                second_stream.len()
            ),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
            "<< /Title (Chapter 1) /Parent 6 0 R /Next 11 0 R /First 10 0 R /Last 10 0 R /Dest [3 0 R /Fit] >>".to_owned(),
            "<< /Title (Section 1.1) /Parent 9 0 R /Dest [4 0 R /Fit] >>".to_owned(),
            "<< /Title (Chapter 2) /Parent 6 0 R /Prev 9 0 R /Dest [4 0 R /Fit] >>".to_owned(),
        ];
        write_pdf_objects(path, &objects);
    }

    fn write_pdf_objects(path: &Path, objects: &[String]) {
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
