//! Pure Rust extraction for Word, PowerPoint, Excel, and Access files.

use std::path::Path;
use std::process::Command;

use calamine::{Data, Reader, open_workbook_auto};
use jetdb::{
    ObjectType, PageReader, Value as AccessValue, query_to_sql, read_catalog, read_queries,
    read_table_def, read_table_rows,
};
use rust_pptx::{SlideNode, TableCell, TextParagraph, parse_presentation};
use rwml::Block;

use super::ScanError;
use crate::formats::FormatFamily;
use crate::model::{DocumentPage, PageSource};
use crate::runtime_paths::{font_dir, project_helper_executable};

pub(super) fn extract(path: &Path, family: FormatFamily) -> Result<Vec<DocumentPage>, ScanError> {
    match family {
        FormatFamily::Word => extract_word_pages(path),
        FormatFamily::Presentation => extract_presentation_pages(path),
        FormatFamily::Spreadsheet => extract_spreadsheet_pages(path),
        FormatFamily::AccessDatabase => extract_access_pages(path),
        FormatFamily::ProjectPlan => extract_project_pages(path),
        _ => Err(ScanError::unsupported(path)),
    }
}

pub(crate) fn font_files() -> Result<Vec<Vec<u8>>, std::io::Error> {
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
    paths.sort();
    paths.dedup();

    let mut fonts = Vec::new();
    for path in paths {
        if path.is_file() {
            fonts.push(std::fs::read(path)?);
        }
    }
    Ok(fonts)
}

fn extract_word_pages(path: &Path) -> Result<Vec<DocumentPage>, ScanError> {
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default();
    if extension.eq_ignore_ascii_case("rtf") {
        return extract_rtf_page(path);
    }

    let bytes = std::fs::read(path).map_err(|error| ScanError::io(path, error))?;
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
        if page_text.iter().any(|text| !text.trim().is_empty()) {
            return Ok(document_pages(page_text, 595.0, 842.0));
        }
    }

    let text = document.text();
    if text.trim().is_empty() {
        return Err(ScanError::extraction(
            path,
            "Word document contains no searchable text",
        ));
    }
    Ok(document_pages(vec![text], 595.0, 842.0))
}

fn append_word_block_text(block: &Block, output: &mut String) {
    match block {
        Block::Paragraph(paragraph) => {
            for run in &paragraph.runs {
                output.push_str(&run.text);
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

fn extract_presentation_pages(path: &Path) -> Result<Vec<DocumentPage>, ScanError> {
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
    Ok(document_pages(pages, width.max(1.0), height.max(1.0)))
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
    let mut workbook =
        open_workbook_auto(path).map_err(|error| ScanError::archive(path, error.to_string()))?;
    let sheet_names = workbook.sheet_names().to_owned();
    let mut pages = Vec::with_capacity(sheet_names.len().max(1));
    for sheet_name in sheet_names {
        let Ok(range) = workbook.worksheet_range(&sheet_name) else {
            continue;
        };
        let mut text = String::with_capacity(range.get_size().0.saturating_mul(32));
        text.push_str(&sheet_name);
        text.push('\n');
        for row in range.rows() {
            for (index, cell) in row.iter().enumerate() {
                if index > 0 {
                    text.push('\t');
                }
                text.push_str(&spreadsheet_cell(cell));
            }
            text.push('\n');
        }
        pages.push(text);
    }
    if pages.is_empty() {
        return Err(ScanError::extraction(
            path,
            "spreadsheet contains no readable worksheets",
        ));
    }
    Ok(document_pages(pages, 1200.0, 800.0))
}

fn spreadsheet_cell(cell: &Data) -> String {
    match cell {
        Data::Int(value) => value.to_string(),
        Data::Float(value) => value.to_string(),
        Data::String(value) => value.clone(),
        Data::Bool(value) => value.to_string(),
        Data::DateTime(value) => value.to_string(),
        Data::DateTimeIso(value) | Data::DurationIso(value) => value.clone(),
        Data::Error(error) => format!("#ERROR:{error:?}"),
        Data::Empty => String::new(),
    }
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
    let output = Command::new(helper).arg(path).output().map_err(|error| {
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
    fn pptx_fixture_exposes_each_slide_without_libreoffice() {
        let (_directory, path) = write_fixture("slides.pptx", PRESENTATION_FIXTURE);

        let pages = extract_presentation_pages(&path).expect("extract presentation fixture");

        assert_eq!(pages.len(), 2);
        assert!(pages.iter().any(|page| page.text.contains("SLIDENEEDLE")));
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
