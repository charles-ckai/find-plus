//! Pure Rust extraction for Word, PowerPoint, Excel, and Access files.

use std::path::Path;
use std::sync::Arc;

use fontique::{Blob, Collection, CollectionOptions, FontStyle};
use jetdb::{
    ObjectType, PageReader, Value as AccessValue, query_to_sql, read_catalog, read_queries,
    read_table_def, read_table_rows,
};
use rust_pptx::{SlideNode, TableCell, TextParagraph, parse_presentation};
use rwml::Block;

use super::ScanError;
use crate::formats::FormatFamily;
use crate::model::{DocumentHeading, DocumentPage, PageSource, nest_document_headings};
use crate::process::hidden_command;
use crate::runtime_paths::{font_dir, project_helper_executable};

pub(super) fn extract(
    path: &Path,
    family: FormatFamily,
) -> Result<(Vec<DocumentPage>, Vec<DocumentHeading>), ScanError> {
    match family {
        FormatFamily::Word => extract_word_pages_with_outline(path),
        FormatFamily::Presentation => extract_presentation_pages_with_outline(path),
        FormatFamily::Spreadsheet => Ok((extract_spreadsheet_pages(path)?, Vec::new())),
        FormatFamily::AccessDatabase => Ok((extract_access_pages(path)?, Vec::new())),
        FormatFamily::ProjectPlan => Ok((extract_project_pages(path)?, Vec::new())),
        _ => Err(ScanError::unsupported(path)),
    }
}

#[derive(Debug, Clone)]
pub(crate) struct OfficeFontFace {
    pub(crate) family: String,
    pub(crate) bold: bool,
    pub(crate) italic: bool,
    pub(crate) bytes: Arc<[u8]>,
}

fn font_sources() -> Result<Vec<Arc<[u8]>>, std::io::Error> {
    let mut paths = Vec::new();
    if let Some(path) = std::env::var_os("FIND_PLUS_OFFICE_FONT") {
        paths.push(std::path::PathBuf::from(path));
    }
    if let Some(directory) = font_dir()
        && let Ok(entries) = std::fs::read_dir(directory)
    {
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            if path
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| {
                    matches!(
                        extension.to_ascii_lowercase().as_str(),
                        "otf" | "ttf" | "ttc"
                    )
                })
            {
                paths.push(path);
            }
        }
    }
    let mut canonical_paths = paths
        .into_iter()
        .filter_map(|path| path.canonicalize().ok())
        .collect::<Vec<_>>();
    canonical_paths.sort_by_key(|path| font_path_priority(path));
    canonical_paths.dedup();

    let mut sources = Vec::with_capacity(canonical_paths.len());
    for path in canonical_paths {
        sources.push(Arc::<[u8]>::from(std::fs::read(path)?));
    }
    Ok(sources)
}

fn font_path_priority(path: &Path) -> (u8, String) {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let rank = if name == "liberationsans-regular.ttf" {
        0
    } else if name == "liberationserif-regular.ttf" {
        1
    } else if name == "liberationmono-regular.ttf" {
        2
    } else if name == "notosanssc-regular.otf" {
        3
    } else if name.starts_with("liberationsans") {
        4
    } else if name.starts_with("liberationserif") {
        5
    } else if name.starts_with("liberationmono") {
        6
    } else if name.starts_with("notosans") || name.starts_with("notoserif") {
        7
    } else {
        8
    };
    (rank, name)
}

pub(crate) fn font_files() -> Result<Vec<Vec<u8>>, std::io::Error> {
    Ok(font_sources()?
        .into_iter()
        .map(|bytes| bytes.to_vec())
        .collect())
}

pub(crate) fn font_book() -> Result<Vec<OfficeFontFace>, std::io::Error> {
    let mut collection = Collection::new(CollectionOptions {
        system_fonts: false,
        shared: false,
    });
    let mut faces = Vec::new();
    for bytes in font_sources()? {
        let registrations = collection.register_fonts(Blob::from(bytes.to_vec()), None);
        for (family_id, infos) in registrations {
            let Some(family) = collection.family_name(family_id).map(str::to_owned) else {
                continue;
            };
            for info in infos {
                faces.push(OfficeFontFace {
                    family: family.clone(),
                    bold: info.weight().value() >= 600.0,
                    italic: info.style() != FontStyle::Normal,
                    bytes: Arc::clone(&bytes),
                });
            }
        }
    }
    Ok(faces)
}

#[cfg(test)]
fn extract_word_pages(path: &Path) -> Result<Vec<DocumentPage>, ScanError> {
    extract_word_pages_with_outline(path).map(|(pages, _)| pages)
}

fn extract_word_pages_with_outline(
    path: &Path,
) -> Result<(Vec<DocumentPage>, Vec<DocumentHeading>), ScanError> {
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default();
    if extension.eq_ignore_ascii_case("rtf") {
        return Ok((extract_rtf_page(path)?, Vec::new()));
    }

    let original_bytes = std::fs::read(path).map_err(|error| ScanError::io(path, error))?;
    let bytes = if extension.eq_ignore_ascii_case("docx") {
        crate::docx::prepare_docx(&original_bytes).unwrap_or(original_bytes)
    } else {
        original_bytes
    };
    let document = rwml::Document::open(&bytes)
        .map_err(|error| ScanError::archive(path, error.to_string()))?;
    let fonts = font_files().unwrap_or_default();
    if !fonts.is_empty()
        && let Ok(layout) = document.layout_pages_with_fonts(&fonts)
    {
        let model = document.model();
        let mut page_text = vec![String::new(); layout.pages.max(1)];
        for (block_index, block) in model.blocks.iter().enumerate() {
            let page = layout
                .block_pages
                .get(block_index)
                .and_then(|page| *page)
                .unwrap_or(1)
                .saturating_sub(1)
                .min(page_text.len().saturating_sub(1));
            append_word_block_text(block, &mut page_text[page]);
        }
        let sizes = word_page_sizes(&model, &layout);
        let outline = word_outline(&model, &layout);
        return Ok((document_pages_with_sizes(page_text, &sizes), outline));
    }

    let text = document
        .text()
        .replace(crate::docx::BLANK_PARAGRAPH_MARKER, "");
    if text.trim().is_empty() {
        return Err(ScanError::extraction(
            path,
            "Word document contains no searchable text",
        ));
    }
    let page = document.model().setup.page;
    let outline = word_outline_without_layout(&document.model());
    Ok((
        document_pages(vec![text], page.width_pt, page.height_pt),
        outline,
    ))
}

fn word_outline(model: &rwml::DocModel, layout: &rwml::LayoutPages) -> Vec<DocumentHeading> {
    let mut headings = Vec::new();
    for (block_index, block) in model.blocks.iter().enumerate() {
        let page = layout
            .block_pages
            .get(block_index)
            .copied()
            .flatten()
            .filter(|page| *page > 0)
            .and_then(|page| u32::try_from(page).ok())
            .unwrap_or(1);
        collect_word_headings(block, page, &mut headings);
    }
    nest_document_headings(headings)
}

fn word_outline_without_layout(model: &rwml::DocModel) -> Vec<DocumentHeading> {
    let mut headings = Vec::new();
    for block in &model.blocks {
        collect_word_headings(block, 1, &mut headings);
    }
    nest_document_headings(headings)
}

fn collect_word_headings(block: &Block, page: u32, headings: &mut Vec<DocumentHeading>) {
    match block {
        Block::Paragraph(paragraph) => {
            let Some(level) = paragraph.props.heading_level else {
                return;
            };
            let title = paragraph
                .text()
                .replace(crate::docx::BLANK_PARAGRAPH_MARKER, "");
            let title = normalized_heading_title(&title);
            if !title.is_empty() {
                headings.push(DocumentHeading::new(title, page, level));
            }
        }
        Block::Table(table) => {
            for row in &table.rows {
                for cell in &row.cells {
                    for block in &cell.blocks {
                        collect_word_headings(block, page, headings);
                    }
                }
            }
        }
        Block::Image(_) | Block::Chart(_) | Block::PageBreak | Block::SectionBreak(_) => {}
    }
}

fn normalized_heading_title(text: &str) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    text.chars().take(160).collect()
}

fn word_page_sizes(model: &rwml::DocModel, layout: &rwml::LayoutPages) -> Vec<(f32, f32)> {
    let page_count = layout.pages.max(1);
    let final_page = model.setup.page;
    let mut sizes = vec![(final_page.width_pt.max(1.0), final_page.height_pt.max(1.0)); page_count];
    let mut section_start = 0;
    for (block_index, block) in model.blocks.iter().enumerate() {
        let Block::SectionBreak(setup) = block else {
            continue;
        };
        let size = (setup.page.width_pt.max(1.0), setup.page.height_pt.max(1.0));
        for page_index in section_start..block_index {
            if let Some(page_number) = layout
                .block_pages
                .get(page_index)
                .copied()
                .flatten()
                .and_then(|page| page.checked_sub(1))
                && let Some(page_size) = sizes.get_mut(page_number)
            {
                *page_size = size;
            }
        }
        section_start = block_index.saturating_add(1);
    }
    sizes
}

fn append_word_block_text(block: &Block, output: &mut String) {
    match block {
        Block::Paragraph(paragraph) => {
            for run in &paragraph.runs {
                output.extend(
                    run.text
                        .chars()
                        .filter(|character| *character != crate::docx::BLANK_PARAGRAPH_MARKER),
                );
            }
            output.push('\n');
        }
        Block::Table(table) => {
            for row in &table.rows {
                for cell in &row.cells {
                    for block in &cell.blocks {
                        append_word_block_text(block, output);
                    }
                    output.push('\t');
                }
                output.push('\n');
            }
        }
        Block::Image(_) | Block::Chart(_) | Block::SectionBreak(_) => {}
        Block::PageBreak => output.push('\n'),
    }
}

fn extract_presentation_pages_with_outline(
    path: &Path,
) -> Result<(Vec<DocumentPage>, Vec<DocumentHeading>), ScanError> {
    let bytes = std::fs::read(path).map_err(|error| ScanError::io(path, error))?;
    let presentation = parse_presentation(&bytes, &Default::default())
        .map_err(|error| ScanError::archive(path, error.to_string()))?;
    let width = (presentation.size.width_emu as f64 / 12_700.0) as f32;
    let height = (presentation.size.height_emu as f64 / 12_700.0) as f32;
    let pages = presentation
        .slides
        .iter()
        .map(|slide| {
            let mut text = String::new();
            for node in &slide.nodes {
                append_pptx_node_text(node, &mut text);
            }
            text
        })
        .collect::<Vec<_>>();
    if pages.is_empty() {
        return Err(ScanError::extraction(
            path,
            "presentation contains no slides",
        ));
    }
    let outline = pages
        .iter()
        .enumerate()
        .map(|(index, text)| {
            let title = text
                .lines()
                .map(str::trim)
                .find(|line| !line.is_empty())
                .map(normalized_heading_title)
                .unwrap_or_default();
            let title = if title.is_empty() {
                format!("Slide {}", index + 1)
            } else {
                title
            };
            DocumentHeading::new(title, u32::try_from(index + 1).unwrap_or(u32::MAX), 1)
        })
        .collect();
    Ok((
        document_pages(pages, width.max(1.0), height.max(1.0)),
        outline,
    ))
}

fn append_pptx_node_text(node: &SlideNode, output: &mut String) {
    match node {
        SlideNode::Shape { paragraphs, .. } => append_pptx_paragraphs(paragraphs, output),
        SlideNode::Group { children, .. } => {
            for child in children {
                append_pptx_node_text(child, output);
            }
        }
        SlideNode::Table { rows, .. } => {
            for row in rows {
                for cell in row {
                    append_pptx_cell(cell, output);
                    output.push('\t');
                }
                output.push('\n');
            }
        }
        SlideNode::Chart { title, .. } => {
            if let Some(title) = title {
                output.push_str(title);
                output.push('\n');
            }
        }
        SlideNode::Image { .. } | SlideNode::Media { .. } | SlideNode::Unknown { .. } => {}
    }
}

fn append_pptx_cell(cell: &TableCell, output: &mut String) {
    append_pptx_paragraphs(&cell.paragraphs, output);
}

fn append_pptx_paragraphs(paragraphs: &[TextParagraph], output: &mut String) {
    for paragraph in paragraphs {
        for run in &paragraph.runs {
            output.push_str(&run.text);
        }
        output.push('\n');
    }
}

fn extract_spreadsheet_pages(path: &Path) -> Result<Vec<DocumentPage>, ScanError> {
    super::spreadsheet::extract_spreadsheet_pages(path)
}

fn extract_access_pages(path: &Path) -> Result<Vec<DocumentPage>, ScanError> {
    let mut reader =
        PageReader::open(path).map_err(|error| ScanError::archive(path, error.to_string()))?;
    let catalog =
        read_catalog(&mut reader).map_err(|error| ScanError::archive(path, error.to_string()))?;
    let mut pages = Vec::new();
    for entry in catalog
        .iter()
        .filter(|entry| entry.object_type == ObjectType::Table && !entry.name.starts_with("MSys"))
    {
        let table = match read_table_def(&mut reader, &entry.name, entry.table_page) {
            Ok(table) => table,
            Err(_) => continue,
        };
        let rows = match read_table_rows(&mut reader, &table) {
            Ok(rows) => rows,
            Err(_) => continue,
        };
        let mut text = String::with_capacity(rows.rows.len().saturating_mul(64));
        text.push_str(&entry.name);
        text.push('\n');
        for column in &table.columns {
            text.push_str(&column.name);
            text.push('\t');
        }
        text.push('\n');
        for row in rows.rows {
            for value in row {
                text.push_str(&access_value(&value));
                text.push('\t');
            }
            text.push('\n');
        }
        pages.push(text);
    }

    if let Ok(queries) = read_queries(&mut reader) {
        let mut text = String::new();
        for query in queries {
            text.push_str(&query.name);
            text.push('\n');
            text.push_str(&query_to_sql(&query));
            text.push('\n');
        }
        if !text.trim().is_empty() {
            pages.push(text);
        }
    }

    if pages.is_empty() {
        return Err(ScanError::extraction(
            path,
            "Access database contains no readable tables or queries",
        ));
    }
    Ok(document_pages(pages, 1200.0, 800.0))
}

fn access_value(value: &AccessValue) -> String {
    match value {
        AccessValue::Null => String::new(),
        AccessValue::Bool(value) => value.to_string(),
        AccessValue::Byte(value) => value.to_string(),
        AccessValue::Int(value) => value.to_string(),
        AccessValue::Long(value) => value.to_string(),
        AccessValue::BigInt(value) => value.to_string(),
        AccessValue::Float(value) => value.to_string(),
        AccessValue::Double(value) => value.to_string(),
        AccessValue::Text(value)
        | AccessValue::Money(value)
        | AccessValue::Numeric(value)
        | AccessValue::Guid(value)
        | AccessValue::DateTimeExtended(value) => value.clone(),
        AccessValue::Binary(value) => format!("<binary:{} bytes>", value.len()),
        AccessValue::Timestamp(value) => value.to_string(),
        _ => format!("{value:?}"),
    }
}

fn extract_project_pages(path: &Path) -> Result<Vec<DocumentPage>, ScanError> {
    let helper = project_helper_executable();
    extract_project_pages_with_helper(path, &helper)
}

fn extract_project_pages_with_helper(
    path: &Path,
    helper: &Path,
) -> Result<Vec<DocumentPage>, ScanError> {
    let output = hidden_command(helper).arg(path).output().map_err(|error| {
        ScanError::engine(
            "Project helper",
            format!("could not start {}: {error}", helper.display()),
        )
    })?;
    if !output.status.success() {
        let message = String::from_utf8_lossy(&output.stderr);
        let message = message.trim();
        return Err(ScanError::extraction(
            path,
            if message.is_empty() {
                format!("Project helper exited with {}", output.status)
            } else {
                message.to_owned()
            },
        ));
    }
    let text = String::from_utf8(output.stdout)
        .map_err(|error| ScanError::extraction(path, error.to_string()))?;
    if text.lines().count() <= 1 {
        return Err(ScanError::extraction(
            path,
            "Project file contains no readable tasks",
        ));
    }
    Ok(document_pages(vec![text], 1200.0, 800.0))
}

fn extract_rtf_page(path: &Path) -> Result<Vec<DocumentPage>, ScanError> {
    let raw = std::fs::read(path).map_err(|error| ScanError::io(path, error))?;
    let text = String::from_utf8_lossy(&raw);
    let mut output = String::with_capacity(text.len() / 2);
    let mut chars = text.chars().peekable();
    while let Some(character) = chars.next() {
        match character {
            '\\' => {
                let mut control = String::new();
                while let Some(next) = chars.peek().copied() {
                    if next.is_ascii_alphabetic() {
                        control.push(next);
                        chars.next();
                    } else {
                        break;
                    }
                }
                match control.as_str() {
                    "par" | "line" => output.push('\n'),
                    "tab" => output.push('\t'),
                    "u" => {
                        let mut number = String::new();
                        while let Some(next) = chars.peek().copied() {
                            if next.is_ascii_digit() || next == '-' {
                                number.push(next);
                                chars.next();
                            } else {
                                break;
                            }
                        }
                        if let Ok(value) = number.parse::<i32>() {
                            let codepoint = if value < 0 {
                                i64::from(value) + 65_536
                            } else {
                                i64::from(value)
                            };
                            if let Some(character) =
                                u32::try_from(codepoint).ok().and_then(char::from_u32)
                            {
                                output.push(character);
                            }
                        }
                    }
                    _ => {}
                }
                while let Some(next) = chars.peek().copied() {
                    if next == ' ' || next == '\r' || next == '\n' {
                        chars.next();
                    } else {
                        break;
                    }
                }
            }
            '{' | '}' => {}
            _ => output.push(character),
        }
    }
    if output.trim().is_empty() {
        return Err(ScanError::extraction(path, "RTF document contains no text"));
    }
    Ok(document_pages(vec![output], 612.0, 792.0))
}

fn document_pages(texts: Vec<String>, width: f32, height: f32) -> Vec<DocumentPage> {
    texts
        .into_iter()
        .enumerate()
        .map(|(index, text)| DocumentPage {
            page_number: u32::try_from(index + 1).unwrap_or(u32::MAX),
            width,
            height,
            text,
            source: PageSource::Converted,
            table: None,
        })
        .collect()
}

fn document_pages_with_sizes(texts: Vec<String>, sizes: &[(f32, f32)]) -> Vec<DocumentPage> {
    texts
        .into_iter()
        .enumerate()
        .map(|(index, text)| {
            let (width, height) = sizes.get(index).copied().unwrap_or((595.0, 842.0));
            DocumentPage {
                page_number: u32::try_from(index + 1).unwrap_or(u32::MAX),
                width,
                height,
                text,
                source: PageSource::Converted,
                table: None,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORD_FIXTURE: &[u8] = include_bytes!("../../tests/fixtures/word-source.docx");
    const PRESENTATION_FIXTURE: &[u8] = include_bytes!("../../tests/fixtures/slides.pptx");
    const SPREADSHEET_FIXTURE: &[u8] = include_bytes!("../../tests/fixtures/excel-source.xlsx");

    fn write_fixture(name: &str, bytes: &[u8]) -> (tempfile::TempDir, std::path::PathBuf) {
        let directory = tempfile::tempdir().expect("fixture workspace");
        let path = directory.path().join(name);
        std::fs::write(&path, bytes).expect("write fixture");
        (directory, path)
    }

    #[test]
    fn rtf_control_words_become_searchable_text() {
        let directory = tempfile::tempdir().expect("rtf workspace");
        let path = directory.path().join("note.rtf");
        std::fs::write(&path, br"{\rtf1\ansi WORDNEEDLE\par second line}").expect("write rtf");

        let pages = extract_word_pages(&path).expect("extract rtf");

        assert_eq!(pages.len(), 1);
        assert!(pages[0].text.contains("WORDNEEDLE"));
        assert!(pages[0].text.contains("second line"));
    }

    #[test]
    fn access_values_preserve_text_and_describe_binary_payloads() {
        assert_eq!(
            access_value(&AccessValue::Text("customer".to_owned())),
            "customer"
        );
        assert_eq!(
            access_value(&AccessValue::Binary(vec![1, 2, 3])),
            "<binary:3 bytes>"
        );
    }

    #[test]
    fn docx_fixture_exposes_word_needle_without_libreoffice() {
        let (_directory, path) = write_fixture("word.docx", WORD_FIXTURE);

        let pages = extract_word_pages(&path).expect("extract Word fixture");

        assert!(!pages.is_empty());
        assert!(pages.iter().any(|page| page.text.contains("WORDNEEDLE")));
    }

    #[test]
    fn word_outline_preserves_heading_levels_and_pages() {
        let model = rwml::DocModel {
            blocks: vec![
                heading_paragraph("Chapter 1", 1),
                heading_paragraph("Section 1.1", 2),
                heading_paragraph("Chapter 2", 1),
            ],
            ..Default::default()
        };
        let layout = rwml::LayoutPages {
            pages: 3,
            block_pages: vec![Some(1), Some(2), Some(3)],
            page_fields: Vec::new(),
        };

        let outline = word_outline(&model, &layout);

        assert_eq!(outline.len(), 2);
        assert_eq!(outline[0].title(), "Chapter 1");
        assert_eq!(outline[0].page(), 1);
        assert_eq!(outline[0].children().len(), 1);
        assert_eq!(outline[0].children()[0].title(), "Section 1.1");
        assert_eq!(outline[0].children()[0].page(), 2);
        assert_eq!(outline[1].title(), "Chapter 2");
        assert_eq!(outline[1].page(), 3);
    }

    #[test]
    fn word_font_priority_prefers_regular_liberation_faces_before_secondary_faces() {
        let mut paths = [
            Path::new("LiberationMono-Bold.ttf"),
            Path::new("NotoSansSC-Regular.otf"),
            Path::new("LiberationSerif-Regular.ttf"),
            Path::new("LiberationSans-Regular.ttf"),
            Path::new("LiberationSans-Bold.ttf"),
        ];
        paths.sort_by_key(|path| font_path_priority(path));

        let names = paths
            .iter()
            .map(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or_default()
            })
            .collect::<Vec<_>>();
        assert_eq!(
            names,
            vec![
                "LiberationSans-Regular.ttf",
                "LiberationSerif-Regular.ttf",
                "NotoSansSC-Regular.otf",
                "LiberationSans-Bold.ttf",
                "LiberationMono-Bold.ttf",
            ]
        );
    }

    #[test]
    fn word_page_sizes_follow_section_and_final_page_setup() {
        let mut model = rwml::DocModel::default();
        model.setup.page.width_pt = 612.0;
        model.setup.page.height_pt = 792.0;
        model.blocks = vec![
            Block::PageBreak,
            Block::SectionBreak(rwml::SectionSetup {
                page: rwml::PageSetup {
                    width_pt: 450.0,
                    height_pt: 400.0,
                    ..Default::default()
                },
                ..Default::default()
            }),
            Block::PageBreak,
            Block::PageBreak,
        ];
        let layout = rwml::LayoutPages {
            pages: 2,
            block_pages: vec![Some(1), Some(2), Some(2), Some(2)],
            page_fields: Vec::new(),
        };

        let sizes = word_page_sizes(&model, &layout);

        assert_eq!(sizes, vec![(450.0, 400.0), (612.0, 792.0)]);
    }

    #[test]
    fn pptx_fixture_exposes_each_slide_and_title_outline() {
        let (_directory, path) = write_fixture("slides.pptx", PRESENTATION_FIXTURE);

        let (pages, outline) =
            extract_presentation_pages_with_outline(&path).expect("extract presentation fixture");

        assert_eq!(pages.len(), 2);
        assert!(pages.iter().any(|page| page.text.contains("SLIDENEEDLE")));
        assert_eq!(
            outline
                .iter()
                .map(|heading| (heading.title(), heading.page()))
                .collect::<Vec<_>>(),
            vec![
                ("SLIDENEEDLE presentation search", 1),
                ("SLIDENEEDLE second slide", 2),
            ]
        );
    }

    fn heading_paragraph(title: &str, level: u8) -> Block {
        let mut paragraph = rwml::Paragraph::default();
        paragraph.props.heading_level = Some(level);
        paragraph.runs.push(rwml::Run {
            text: title.to_owned(),
            ..Default::default()
        });
        Block::Paragraph(paragraph)
    }

    #[test]
    fn xlsx_fixture_exposes_cell_text_without_libreoffice() {
        let (_directory, path) = write_fixture("excel.xlsx", SPREADSHEET_FIXTURE);

        let pages = extract_spreadsheet_pages(&path).expect("extract spreadsheet fixture");

        assert_eq!(pages.len(), 1);
        assert!(pages[0].text.contains("EXCELNEEDLE"));
        assert!(pages[0].text.contains('\t'));
    }

    #[test]
    fn access_fixture_exposes_table_text_when_configured() {
        let Some(path) =
            std::env::var_os("FIND_PLUS_ACCESS_TEST_FILE").map(std::path::PathBuf::from)
        else {
            return;
        };

        let pages = extract_access_pages(&path).expect("extract Access fixture");

        assert!(!pages.is_empty());
        eprintln!(
            "{}",
            pages[0].text.lines().take(3).collect::<Vec<_>>().join("\n")
        );
    }

    #[test]
    fn project_fixture_exposes_task_rows_when_configured() {
        let Some(path) =
            std::env::var_os("FIND_PLUS_PROJECT_TEST_FILE").map(std::path::PathBuf::from)
        else {
            return;
        };
        let Some(helper) =
            std::env::var_os("FIND_PLUS_PROJECT_HELPER").map(std::path::PathBuf::from)
        else {
            return;
        };

        let pages =
            extract_project_pages_with_helper(&path, &helper).expect("extract Project fixture");

        assert_eq!(pages.len(), 1);
        assert!(pages[0].text.lines().count() > 1);
        eprintln!(
            "{}",
            pages[0].text.lines().take(4).collect::<Vec<_>>().join("\n")
        );
    }

    #[cfg(unix)]
    #[test]
    fn project_helper_output_becomes_a_table_page() {
        use std::os::unix::fs::PermissionsExt;

        let directory = tempfile::tempdir().expect("project workspace");
        let helper = directory.path().join("project-helper");
        std::fs::write(
            &helper,
            b"#!/bin/sh\nprintf 'ID\\tOutline\\tName\\tStart\\tFinish\\tComplete\\tWBS\\n1\\t1\\tLaunch\\t2026-12-01\\t2026-12-02\\t50\\t1.1\\n'\n",
        )
        .expect("write helper");
        let mut permissions = std::fs::metadata(&helper)
            .expect("helper metadata")
            .permissions();
        permissions.set_mode(0o755);
        std::fs::set_permissions(&helper, permissions).expect("set helper permissions");
        let project = directory.path().join("project.mpp");
        std::fs::write(&project, b"fixture").expect("write project");

        let pages =
            extract_project_pages_with_helper(&project, &helper).expect("extract helper output");

        assert_eq!(pages.len(), 1);
        assert_eq!(pages[0].page_number, 1);
        assert!(pages[0].text.contains("Launch"));
        assert!(pages[0].text.contains("1.1"));
    }

    #[test]
    fn missing_project_helper_reports_an_engine_error() {
        let directory = tempfile::tempdir().expect("project workspace");
        let project = directory.path().join("project.mpp");
        std::fs::write(&project, b"fixture").expect("write project");
        let helper = directory.path().join("missing-helper");

        let error = extract_project_pages_with_helper(&project, &helper)
            .expect_err("missing helper must fail");

        assert!(matches!(
            error,
            ScanError::Engine {
                engine: "Project helper",
                ..
            }
        ));
    }
}
