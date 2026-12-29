use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufReader, Cursor, Read};
use std::path::Path;

use calamine::{
    Border, BorderStyle, Data, ExcelDateTime, HorizontalAlignment, Reader, StyleRange,
    VerticalAlignment, open_workbook_auto,
};
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader as XmlReader, XmlVersion};
use zip::ZipArchive;

use crate::model::{DocumentPage, PageSource};
use crate::scanner::ScanError;
use crate::table::{
    RgbaColor, TableBorder, TableBorderStyle, TableBorders, TableCell, TableCellKind,
    TableCellStyle, TableColumn, TableHorizontalAlignment, TablePage, TableRow,
    TableVerticalAlignment,
};

const MAX_ROWS: u32 = 4_000;
const MAX_COLUMNS: u32 = 128;
const MAX_CELLS: usize = 200_000;
const DEFAULT_COLUMN_WIDTH_PX: f32 = 64.0;
const DEFAULT_ROW_HEIGHT_PX: f32 = 20.0;

pub(crate) fn extract_spreadsheet_pages(path: &Path) -> Result<Vec<DocumentPage>, ScanError> {
    let mut workbook =
        open_workbook_auto(path).map_err(|error| ScanError::archive(path, error.to_string()))?;
    let layouts = read_ooxml_layouts(path).unwrap_or_default();
    let sheet_names = workbook.sheet_names().to_owned();
    let mut pages = Vec::with_capacity(sheet_names.len().max(1));
    for sheet_name in sheet_names {
        let Ok(range) = workbook.worksheet_range(&sheet_name) else {
            continue;
        };
        let styles = workbook.worksheet_style(&sheet_name).ok();
        let layout = layouts.get(&sheet_name);
        let (table, text) = build_table_page(&sheet_name, &range, styles.as_ref(), layout);
        pages.push(DocumentPage {
            page_number: u32::try_from(pages.len() + 1).unwrap_or(u32::MAX),
            width: 1200.0,
            height: 800.0,
            text,
            source: PageSource::Converted,
            table: Some(table),
        });
    }
    if pages.is_empty() {
        return Err(ScanError::extraction(
            path,
            "spreadsheet contains no readable worksheets",
        ));
    }
    Ok(pages)
}

fn build_table_page(
    sheet_name: &str,
    range: &calamine::Range<Data>,
    styles: Option<&StyleRange>,
    layout: Option<&SheetLayout>,
) -> (TablePage, String) {
    let data_bounds = range.start().zip(range.end());
    let style_bounds = styles.and_then(|styles| styles.start().zip(styles.end()));
    let merge_bounds = layout.and_then(|layout| {
        layout
            .merges
            .iter()
            .map(|merge| {
                (
                    merge.start_row,
                    merge.start_col,
                    merge.end_row,
                    merge.end_col,
                )
            })
            .reduce(|left, right| {
                (
                    left.0.min(right.0),
                    left.1.min(right.1),
                    left.2.max(right.2),
                    left.3.max(right.3),
                )
            })
    });
    let mut bounds = [
        data_bounds.map(|(start, end)| (start.0, start.1, end.0, end.1)),
        style_bounds.map(|(start, end)| (start.0, start.1, end.0, end.1)),
        merge_bounds,
    ]
    .into_iter()
    .flatten();
    let Some(first) = bounds.next() else {
        return (TablePage::new(sheet_name), String::new());
    };
    let (origin_row, origin_column, max_row, max_column) = bounds.fold(first, |acc, next| {
        (
            acc.0.min(next.0),
            acc.1.min(next.1),
            acc.2.max(next.2),
            acc.3.max(next.3),
        )
    });

    let column_count = max_column
        .saturating_sub(origin_column)
        .saturating_add(1)
        .clamp(1, MAX_COLUMNS);
    let column_count_usize = usize::try_from(column_count).unwrap_or(1);
    let rows_by_cells = (MAX_CELLS / column_count_usize).max(1);
    let row_count = max_row
        .saturating_sub(origin_row)
        .saturating_add(1)
        .clamp(1, MAX_ROWS)
        .min(u32::try_from(rows_by_cells).unwrap_or(MAX_ROWS));
    let last_row = origin_row.saturating_add(row_count.saturating_sub(1));
    let last_column = origin_column.saturating_add(column_count.saturating_sub(1));

    let mut merge_origins = HashMap::new();
    let mut covered = HashSet::new();
    if let Some(layout) = layout {
        for merge in &layout.merges {
            if merge.start_row < origin_row
                || merge.start_col < origin_column
                || merge.start_row > last_row
                || merge.start_col > last_column
            {
                continue;
            }
            let end_row = merge.end_row.min(last_row);
            let end_column = merge.end_col.min(last_column);
            let row_span = end_row.saturating_sub(merge.start_row).saturating_add(1);
            let column_span = end_column.saturating_sub(merge.start_col).saturating_add(1);
            if row_span <= 1 && column_span <= 1 {
                continue;
            }
            merge_origins.insert((merge.start_row, merge.start_col), (row_span, column_span));
            for row in merge.start_row..=end_row {
                for column in merge.start_col..=end_column {
                    if (row, column) != (merge.start_row, merge.start_col) {
                        covered.insert((row, column));
                    }
                }
            }
        }
    }

    let columns = (origin_column..=last_column)
        .map(|column| {
            let width = layout.map_or(DEFAULT_COLUMN_WIDTH_PX, |layout| {
                layout.column_width_px(column)
            });
            TableColumn::new(column, width)
        })
        .collect::<Vec<_>>();
    let rows = (origin_row..=last_row)
        .map(|row| {
            let height = layout.map_or(DEFAULT_ROW_HEIGHT_PX, |layout| layout.row_height_px(row));
            TableRow::new(row, height)
        })
        .collect::<Vec<_>>();

    let data_origin = range.start();
    let mut cells = Vec::new();
    let mut text = String::new();
    for row in origin_row..=last_row {
        for column in origin_column..=last_column {
            if column > origin_column {
                text.push('\t');
            }
            if covered.contains(&(row, column)) {
                continue;
            }
            let data = data_origin.and_then(|(start_row, start_column)| {
                let relative_row = usize::try_from(row.checked_sub(start_row)?).ok()?;
                let relative_column = usize::try_from(column.checked_sub(start_column)?).ok()?;
                range.get((relative_row, relative_column))
            });
            let style = styles.and_then(|styles| styles.get((row, column)));
            let number_format = style
                .and_then(|style| style.number_format.as_ref())
                .map(|format| format.format_code.as_str());
            let (cell_text, kind) = data.map_or_else(
                || (String::new(), TableCellKind::Text),
                |data| format_cell_value(data, number_format),
            );
            let visible_style = style.is_some_and(calamine::Style::has_visible_properties);
            if cell_text.is_empty() && !visible_style {
                continue;
            }
            let (row_span, column_span) =
                merge_origins.get(&(row, column)).copied().unwrap_or((1, 1));
            text.push_str(&cell_text);
            cells.push(
                TableCell::new(row, column, cell_text, kind, table_cell_style(style))
                    .with_span(row_span, column_span),
            );
        }
        text.push('\n');
    }

    (
        TablePage::new(sheet_name)
            .with_origin(origin_row, origin_column)
            .with_columns(columns)
            .with_rows(rows)
            .with_cells(cells),
        text,
    )
}

fn table_cell_style(style: Option<&calamine::Style>) -> TableCellStyle {
    let Some(style) = style else {
        return TableCellStyle::default();
    };
    let mut output = TableCellStyle::default();
    if let Some(font) = &style.font {
        if let Some(name) = &font.name {
            output = output.with_font_family(name.clone());
        }
        if font.is_bold() {
            output = output.with_bold();
        }
        if font.is_italic() {
            output = output.with_italic();
        }
        if font.has_underline() {
            output = output.with_underline();
        }
        if font.has_strikethrough() {
            output = output.with_strikethrough();
        }
        if let Some(color) = font.color {
            output = output.with_text_color(table_color(color));
        }
        if let Some(size) = font.size.filter(|size| *size > 0.0) {
            let size_px = (size * 96.0 / 72.0) as f32;
            output = output.with_font_size_px(size_px.clamp(6.0, 96.0));
        }
    }
    if let Some(fill) = &style.fill
        && fill.is_visible()
        && let Some(color) = fill.get_color()
    {
        output = output.with_fill(table_color(color));
    }
    if let Some(alignment) = &style.alignment {
        output = output
            .with_horizontal_alignment(table_horizontal_alignment(alignment.horizontal))
            .with_vertical_alignment(table_vertical_alignment(alignment.vertical));
        if alignment.wrap_text {
            output = output.with_wrap_text();
        }
    }
    if let Some(borders) = &style.borders {
        output = output.with_borders(TableBorders::new(
            table_border(&borders.left),
            table_border(&borders.right),
            table_border(&borders.top),
            table_border(&borders.bottom),
        ));
    }
    if let Some(number_format) = &style.number_format {
        output = output.with_number_format(number_format.format_code.clone());
    }
    output
}

fn table_color(color: calamine::Color) -> RgbaColor {
    RgbaColor::new(color.red, color.green, color.blue, color.alpha)
}

fn table_horizontal_alignment(alignment: HorizontalAlignment) -> TableHorizontalAlignment {
    match alignment {
        HorizontalAlignment::Left => TableHorizontalAlignment::Left,
        HorizontalAlignment::Center | HorizontalAlignment::CenterContinuous => {
            TableHorizontalAlignment::Center
        }
        HorizontalAlignment::Right => TableHorizontalAlignment::Right,
        HorizontalAlignment::Justify => TableHorizontalAlignment::Justify,
        HorizontalAlignment::Distributed => TableHorizontalAlignment::Distributed,
        _ => TableHorizontalAlignment::General,
    }
}

fn table_vertical_alignment(alignment: VerticalAlignment) -> TableVerticalAlignment {
    match alignment {
        VerticalAlignment::Top => TableVerticalAlignment::Top,
        VerticalAlignment::Center => TableVerticalAlignment::Center,
        VerticalAlignment::Justify => TableVerticalAlignment::Justify,
        VerticalAlignment::Distributed => TableVerticalAlignment::Distributed,
        _ => TableVerticalAlignment::Bottom,
    }
}

fn table_border(border: &Border) -> Option<TableBorder> {
    if !border.is_visible() {
        return None;
    }
    let width_px = match border.style {
        BorderStyle::Medium
        | BorderStyle::MediumDashed
        | BorderStyle::DashDot
        | BorderStyle::MediumDashDot
        | BorderStyle::DashDotDot
        | BorderStyle::MediumDashDotDot
        | BorderStyle::SlantDashDot => 2.0,
        BorderStyle::Thick | BorderStyle::Double => 3.0,
        _ => 1.0,
    };
    let style = match border.style {
        BorderStyle::Dotted => TableBorderStyle::Dotted,
        BorderStyle::Dashed
        | BorderStyle::MediumDashed
        | BorderStyle::DashDot
        | BorderStyle::MediumDashDot
        | BorderStyle::DashDotDot
        | BorderStyle::MediumDashDotDot
        | BorderStyle::SlantDashDot => TableBorderStyle::Dashed,
        BorderStyle::Double => TableBorderStyle::Double,
        _ => TableBorderStyle::Solid,
    };
    let color = border
        .color
        .map(table_color)
        .unwrap_or_else(|| RgbaColor::rgb(0, 0, 0));
    Some(TableBorder::new(color, width_px).with_style(style))
}

fn format_cell_value(data: &Data, number_format: Option<&str>) -> (String, TableCellKind) {
    match data {
        Data::Int(value) => (
            format_excel_number(*value as f64, number_format),
            TableCellKind::Number,
        ),
        Data::Float(value) => (
            format_excel_number(*value, number_format),
            TableCellKind::Number,
        ),
        Data::String(value) => (value.clone(), TableCellKind::Text),
        Data::Bool(value) => (
            if *value { "TRUE" } else { "FALSE" }.to_owned(),
            TableCellKind::Boolean,
        ),
        Data::DateTime(value) => (
            format_excel_datetime(value, number_format),
            TableCellKind::Date,
        ),
        Data::DateTimeIso(value) => (value.clone(), TableCellKind::Date),
        Data::DurationIso(value) => (value.clone(), TableCellKind::Number),
        Data::Error(value) => (value.to_string(), TableCellKind::Error),
        Data::Empty => (String::new(), TableCellKind::Text),
    }
}

fn format_excel_datetime(value: &ExcelDateTime, number_format: Option<&str>) -> String {
    if value.is_duration() {
        let total_seconds = (value.as_f64() * 86_400.0).round().max(0.0) as u64;
        let hours = total_seconds / 3_600;
        let minutes = (total_seconds % 3_600) / 60;
        let seconds = total_seconds % 60;
        return format!("{hours:02}:{minutes:02}:{seconds:02}");
    }
    let (year, month, day, hour, minute, second, _) = value.to_ymd_hms_milli();
    let format = number_format.unwrap_or_default().to_ascii_lowercase();
    let has_date = format.contains('y') || format.contains('d');
    let has_time = format.contains('h') || format.contains('s');
    match (has_date, has_time) {
        (false, true) => format!("{hour:02}:{minute:02}:{second:02}"),
        (true, true) => format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}"),
        _ => format!("{year:04}-{month:02}-{day:02}"),
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct NumberPattern {
    has_placeholder: bool,
    decimals: usize,
    thousands: bool,
    percent: bool,
}

fn format_excel_number(value: f64, number_format: Option<&str>) -> String {
    let format = number_format.unwrap_or("General").trim();
    if format.is_empty() || format.eq_ignore_ascii_case("General") {
        return value.to_string();
    }
    let first_section = format.split(';').next().unwrap_or(format);
    let pattern = numeric_pattern(first_section);
    if !pattern.has_placeholder {
        return value.to_string();
    }
    let scaled = if pattern.percent {
        value * 100.0
    } else {
        value
    };
    let mut formatted = format!("{scaled:.decimals$}", decimals = pattern.decimals);
    if pattern.thousands {
        formatted = group_thousands(&formatted);
    }
    if pattern.percent {
        formatted.push('%');
    }
    formatted
}

fn numeric_pattern(format: &str) -> NumberPattern {
    let mut pattern = NumberPattern::default();
    let mut quoted = false;
    let mut brackets = 0_u8;
    let mut after_decimal = false;
    let mut chars = format.chars();
    while let Some(character) = chars.next() {
        match character {
            '"' => quoted = !quoted,
            '[' if !quoted => brackets = brackets.saturating_add(1),
            ']' if !quoted => brackets = brackets.saturating_sub(1),
            '\\' | '_' | '*' if !quoted && brackets == 0 => {
                let _ = chars.next();
            }
            _ if quoted || brackets > 0 => {}
            '0' | '#' | '?' => {
                pattern.has_placeholder = true;
                if after_decimal {
                    pattern.decimals = pattern.decimals.saturating_add(1);
                }
            }
            '.' => after_decimal = true,
            ',' => pattern.thousands = true,
            '%' => pattern.percent = true,
            _ => {}
        }
    }
    pattern
}

fn group_thousands(value: &str) -> String {
    let (sign, value) = value
        .strip_prefix('-')
        .map_or(("", value), |value| ("-", value));
    let (integer, fraction) = value
        .split_once('.')
        .map_or((value, None), |(integer, fraction)| {
            (integer, Some(fraction))
        });
    let mut grouped = String::with_capacity(integer.len() + integer.len() / 3);
    for (index, character) in integer.chars().rev().enumerate() {
        if index > 0 && index % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(character);
    }
    let integer = grouped.chars().rev().collect::<String>();
    match fraction {
        Some(fraction) => format!("{sign}{integer}.{fraction}"),
        None => format!("{sign}{integer}"),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CellRange {
    start_row: u32,
    start_col: u32,
    end_row: u32,
    end_col: u32,
}

#[derive(Debug, Clone)]
struct SheetLayout {
    default_row_height_pt: f32,
    column_widths: HashMap<u32, f32>,
    row_heights: HashMap<u32, f32>,
    merges: Vec<CellRange>,
}

impl Default for SheetLayout {
    fn default() -> Self {
        Self {
            default_row_height_pt: 15.0,
            column_widths: HashMap::new(),
            row_heights: HashMap::new(),
            merges: Vec::new(),
        }
    }
}

impl SheetLayout {
    fn column_width_px(&self, column: u32) -> f32 {
        let width = self.column_widths.get(&column).copied().unwrap_or(8.43);
        ((width * 7.0) + 5.0).clamp(40.0, 800.0)
    }

    fn row_height_px(&self, row: u32) -> f32 {
        let height_pt = self
            .row_heights
            .get(&row)
            .copied()
            .unwrap_or(self.default_row_height_pt);
        (height_pt * 96.0 / 72.0).clamp(16.0, 240.0)
    }
}

fn read_ooxml_layouts(path: &Path) -> Result<HashMap<String, SheetLayout>, std::io::Error> {
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default();
    if !extension.eq_ignore_ascii_case("xlsx") && !extension.eq_ignore_ascii_case("xlsm") {
        return Ok(HashMap::new());
    }
    let file = File::open(path)?;
    let mut archive = ZipArchive::new(BufReader::new(file)).map_err(std::io::Error::other)?;
    let relationships = read_workbook_relationships(&mut archive);
    let sheets = read_workbook_sheets(&mut archive);
    let mut layouts = HashMap::with_capacity(sheets.len());
    for (name, relationship_id) in sheets {
        let Some(part_name) = relationships.get(&relationship_id) else {
            continue;
        };
        if let Ok(layout) = read_sheet_layout(&mut archive, part_name) {
            layouts.insert(name, layout);
        }
    }
    Ok(layouts)
}

fn read_zip_bytes(
    archive: &mut ZipArchive<BufReader<File>>,
    name: &str,
) -> Result<Vec<u8>, std::io::Error> {
    let mut entry = archive
        .by_name(name)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
    let mut bytes = Vec::with_capacity(usize::try_from(entry.size()).unwrap_or(0));
    entry.read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn read_workbook_relationships(
    archive: &mut ZipArchive<BufReader<File>>,
) -> HashMap<String, String> {
    let Ok(bytes) = read_zip_bytes(archive, "xl/_rels/workbook.xml.rels") else {
        return HashMap::new();
    };
    let mut reader = XmlReader::from_reader(Cursor::new(bytes));
    let mut buffer = Vec::new();
    let mut relationships = HashMap::new();
    loop {
        match reader.read_event_into(&mut buffer) {
            Ok(Event::Start(element)) | Ok(Event::Empty(element))
                if element.local_name().as_ref() == "Relationship" =>
            {
                if let (Some(id), Some(target)) =
                    (attribute(&element, "Id"), attribute(&element, "Target"))
                {
                    relationships.insert(id, normalize_relationship_target(&target));
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buffer.clear();
    }
    relationships
}

fn read_workbook_sheets(archive: &mut ZipArchive<BufReader<File>>) -> Vec<(String, String)> {
    let Ok(bytes) = read_zip_bytes(archive, "xl/workbook.xml") else {
        return Vec::new();
    };
    let mut reader = XmlReader::from_reader(Cursor::new(bytes));
    let mut buffer = Vec::new();
    let mut sheets = Vec::new();
    loop {
        match reader.read_event_into(&mut buffer) {
            Ok(Event::Start(element)) | Ok(Event::Empty(element))
                if element.local_name().as_ref() == "sheet" =>
            {
                if let (Some(name), Some(id)) =
                    (attribute(&element, "name"), attribute(&element, "id"))
                {
                    sheets.push((name, id));
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buffer.clear();
    }
    sheets
}

fn read_sheet_layout(
    archive: &mut ZipArchive<BufReader<File>>,
    part_name: &str,
) -> Result<SheetLayout, std::io::Error> {
    let bytes = read_zip_bytes(archive, part_name)?;
    let mut reader = XmlReader::from_reader(Cursor::new(bytes));
    let mut buffer = Vec::new();
    let mut layout = SheetLayout::default();
    loop {
        match reader.read_event_into(&mut buffer) {
            Ok(Event::Start(element)) | Ok(Event::Empty(element)) => {
                match element.local_name().as_ref() {
                    "sheetFormatPr" => {
                        if let Some(height) = attribute(&element, "defaultRowHeight")
                            .and_then(|value| value.parse::<f32>().ok())
                            .filter(|height| *height > 0.0)
                        {
                            layout.default_row_height_pt = height;
                        }
                    }
                    "col" => {
                        let min = attribute(&element, "min")
                            .and_then(|value| value.parse::<u32>().ok())
                            .and_then(|value| value.checked_sub(1));
                        let max = attribute(&element, "max")
                            .and_then(|value| value.parse::<u32>().ok())
                            .and_then(|value| value.checked_sub(1));
                        let width = attribute(&element, "width")
                            .and_then(|value| value.parse::<f32>().ok())
                            .filter(|width| *width > 0.0);
                        if let (Some(min), Some(max), Some(width)) = (min, max, width) {
                            for column in min..=max.min(MAX_COLUMNS.saturating_sub(1)) {
                                layout.column_widths.insert(column, width);
                            }
                        }
                    }
                    "row" => {
                        let row = attribute(&element, "r")
                            .and_then(|value| value.parse::<u32>().ok())
                            .and_then(|value| value.checked_sub(1));
                        let height = attribute(&element, "ht")
                            .and_then(|value| value.parse::<f32>().ok())
                            .filter(|height| *height > 0.0);
                        if let (Some(row), Some(height)) = (row, height) {
                            layout.row_heights.insert(row, height);
                        }
                    }
                    "mergeCell" => {
                        if let Some(range) =
                            attribute(&element, "ref").and_then(|value| parse_cell_range(&value))
                        {
                            layout.merges.push(range);
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buffer.clear();
    }
    Ok(layout)
}

fn attribute(element: &BytesStart<'_>, name: &str) -> Option<String> {
    let attribute = element
        .attributes()
        .with_checks(false)
        .flatten()
        .find(|attribute| attribute.key.local_name().as_ref() == name)?;
    Some(
        attribute
            .normalized_value(XmlVersion::Implicit1_0)
            .map(|value| value.into_owned())
            .unwrap_or_else(|_| attribute.value.to_string()),
    )
}

fn normalize_relationship_target(target: &str) -> String {
    let target = target.trim();
    if let Some(target) = target.strip_prefix('/') {
        return target.to_owned();
    }
    let mut parts = vec!["xl"];
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    parts.join("/")
}

fn parse_cell_range(value: &str) -> Option<CellRange> {
    if let Some((start, end)) = value.split_once(':') {
        let (start_row, start_col) = parse_cell_reference(start)?;
        let (end_row, end_col) = parse_cell_reference(end)?;
        Some(CellRange {
            start_row: start_row.min(end_row),
            start_col: start_col.min(end_col),
            end_row: start_row.max(end_row),
            end_col: start_col.max(end_col),
        })
    } else {
        let (row, col) = parse_cell_reference(value)?;
        Some(CellRange {
            start_row: row,
            start_col: col,
            end_row: row,
            end_col: col,
        })
    }
}

fn parse_cell_reference(value: &str) -> Option<(u32, u32)> {
    let mut column = 0_u32;
    let mut row = 0_u32;
    let mut has_column = false;
    let mut has_row = false;
    for character in value.trim().chars() {
        if character == '$' {
            continue;
        }
        if character.is_ascii_alphabetic() && !has_row {
            has_column = true;
            column = column
                .checked_mul(26)?
                .checked_add(character.to_ascii_uppercase() as u32 - 'A' as u32 + 1)?;
        } else if character.is_ascii_digit() {
            has_row = true;
            row = row.checked_mul(10)?.checked_add(character.to_digit(10)?)?;
        } else {
            return None;
        }
    }
    (has_column && has_row).then_some((row.checked_sub(1)?, column.checked_sub(1)?))
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use super::*;

    #[test]
    fn number_pattern_formats_fixed_decimals_and_thousands() {
        assert_eq!(format_excel_number(1250000.5, Some("0.00")), "1250000.50");
        assert_eq!(
            format_excel_number(1250000.5, Some("#,##0.00")),
            "1,250,000.50"
        );
        assert_eq!(format_excel_number(1.0, Some("0")), "1");
    }

    #[test]
    fn spreadsheet_errors_use_excel_display_text() {
        assert_eq!(
            format_cell_value(&Data::Error(calamine::CellErrorType::Div0), Some("General")),
            ("#DIV/0!".to_owned(), TableCellKind::Error)
        );
        assert_eq!(
            format_cell_value(&Data::Bool(true), None),
            ("TRUE".to_owned(), TableCellKind::Boolean)
        );
    }

    #[test]
    fn cell_reference_parser_uses_zero_based_coordinates() {
        assert_eq!(parse_cell_reference("A1"), Some((0, 0)));
        assert_eq!(parse_cell_reference("$D$13"), Some((12, 3)));
        assert_eq!(
            parse_cell_range("A1:F1"),
            Some(CellRange {
                start_row: 0,
                start_col: 0,
                end_row: 0,
                end_col: 5,
            })
        );
    }

    #[test]
    fn relationship_targets_resolve_inside_the_package() {
        assert_eq!(
            normalize_relationship_target("worksheets/sheet1.xml"),
            "xl/worksheets/sheet1.xml"
        );
        assert_eq!(
            normalize_relationship_target("/xl/worksheets/sheet2.xml"),
            "xl/worksheets/sheet2.xml"
        );
    }

    #[test]
    fn structured_workbook_preserves_merges_styles_number_formats_and_errors() {
        let directory = tempfile::tempdir().expect("workbook directory");
        let path = directory.path().join("workbook.xlsx");
        std::fs::write(&path, test_workbook()).expect("write workbook");

        let pages = extract_spreadsheet_pages(&path).expect("extract workbook");

        assert_eq!(pages.len(), 1);
        let table = pages[0].table.as_ref().expect("structured worksheet");
        assert_eq!(table.name(), "Summary");
        assert!(
            pages[0]
                .text
                .starts_with("COMPLEXEXCELNEEDLE Annual Operating Summary")
        );

        let title = table.cells().first().expect("title cell");
        assert_eq!(title.text(), "COMPLEXEXCELNEEDLE Annual Operating Summary");
        assert_eq!((title.row_span(), title.column_span()), (1, 4));
        assert_eq!(
            title.style().fill().map(RgbaColor::channels),
            Some([31, 78, 120, 255])
        );
        assert!(title.style().is_bold());
        assert_eq!(title.style().font_family(), Some("Calibri"));
        assert_eq!(
            title.style().text_color().map(RgbaColor::channels),
            Some([255, 255, 255, 255])
        );
        assert_eq!(
            title.style().horizontal_alignment(),
            TableHorizontalAlignment::Center
        );

        let widths = table
            .columns()
            .iter()
            .map(|column| column.width_px())
            .collect::<Vec<_>>();
        assert_eq!(widths, vec![173.0, 117.0, 117.0, 425.0]);
        assert_eq!(table.rows()[0].height_px(), 40.0);

        let budget = table
            .cells()
            .iter()
            .find(|cell| (cell.row(), cell.column()) == (2, 1))
            .expect("formatted budget");
        assert_eq!(budget.text(), "1250000.50");
        assert_eq!(budget.style().number_format(), Some("0.00"));
        assert_eq!(budget.kind(), TableCellKind::Number);

        let error = table
            .cells()
            .iter()
            .find(|cell| (cell.row(), cell.column()) == (2, 2))
            .expect("error cell");
        assert_eq!(error.text(), "#DIV/0!");
        assert_eq!(error.kind(), TableCellKind::Error);

        let boolean = table
            .cells()
            .iter()
            .find(|cell| (cell.row(), cell.column()) == (3, 1))
            .expect("boolean cell");
        assert_eq!(boolean.text(), "TRUE");
        assert_eq!(boolean.kind(), TableCellKind::Boolean);
    }

    fn test_workbook() -> Vec<u8> {
        let content_types = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>
  <Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>
  <Override PartName="/xl/sharedStrings.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml"/>
  <Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>
</Types>"#;
        let root_relationships = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>
</Relationships>"#;
        let workbook = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"
 xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <sheets><sheet name="Summary" sheetId="1" r:id="rId1"/></sheets>
</workbook>"#;
        let workbook_relationships = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>
  <Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="sharedStrings.xml"/>
</Relationships>"#;
        let shared_strings = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="8" uniqueCount="8">
  <si><t>COMPLEXEXCELNEEDLE Annual Operating Summary</t></si>
  <si><t>Department</t></si>
  <si><t>Budget</t></si>
  <si><t>Actual</t></si>
  <si><t>Status</t></si>
  <si><t>Operations</t></si>
  <si><t>Approved</t></si>
  <si><t>Checked</t></si>
</sst>"#;
        let styles = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <fonts count="2">
    <font><sz val="11"/><name val="Calibri"/></font>
    <font><b/><sz val="11"/><color rgb="FFFFFFFF"/><name val="Calibri"/></font>
  </fonts>
  <fills count="3">
    <fill><patternFill patternType="none"/></fill>
    <fill><patternFill patternType="gray125"/></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FF1F4E78"/><bgColor indexed="64"/></patternFill></fill>
  </fills>
  <borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders>
  <cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>
  <cellXfs count="3">
    <xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/>
    <xf numFmtId="0" fontId="1" fillId="2" borderId="0" xfId="0" applyFont="1" applyFill="1" applyAlignment="1">
      <alignment horizontal="center" vertical="center"/>
    </xf>
    <xf numFmtId="2" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/>
  </cellXfs>
</styleSheet>"#;
        let sheet = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <dimension ref="A1:D4"/>
  <sheetFormatPr defaultRowHeight="18"/>
  <cols>
    <col min="1" max="1" width="24" customWidth="1"/>
    <col min="2" max="3" width="16" customWidth="1"/>
    <col min="4" max="4" width="60" customWidth="1"/>
  </cols>
  <sheetData>
    <row r="1" ht="30" customHeight="1">
      <c r="A1" s="1" t="s"><v>0</v></c>
    </row>
    <row r="2" ht="24" customHeight="1">
      <c r="A2" s="1" t="s"><v>1</v></c>
      <c r="B2" s="1" t="s"><v>2</v></c>
      <c r="C2" s="1" t="s"><v>3</v></c>
      <c r="D2" s="1" t="s"><v>4</v></c>
    </row>
    <row r="3" ht="22" customHeight="1">
      <c r="A3" t="s"><v>5</v></c>
      <c r="B3" s="2"><v>1250000.5</v></c>
      <c r="C3" t="e"><v>#DIV/0!</v></c>
      <c r="D3" t="s"><v>6</v></c>
    </row>
    <row r="4" ht="22" customHeight="1">
      <c r="A4" t="s"><v>7</v></c>
      <c r="B4" t="b"><v>1</v></c>
    </row>
  </sheetData>
  <mergeCells count="1"><mergeCell ref="A1:D1"/></mergeCells>
</worksheet>"#;

        let cursor = Cursor::new(Vec::new());
        let mut writer = zip::ZipWriter::new(cursor);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (name, bytes) in [
            ("[Content_Types].xml", content_types.as_bytes()),
            ("_rels/.rels", root_relationships.as_bytes()),
            ("xl/workbook.xml", workbook.as_bytes()),
            (
                "xl/_rels/workbook.xml.rels",
                workbook_relationships.as_bytes(),
            ),
            ("xl/styles.xml", styles.as_bytes()),
            ("xl/sharedStrings.xml", shared_strings.as_bytes()),
            ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
        ] {
            writer
                .start_file(name, options)
                .expect("start workbook entry");
            writer.write_all(bytes).expect("write workbook entry");
        }
        writer.finish().expect("finish workbook").into_inner()
    }
}
