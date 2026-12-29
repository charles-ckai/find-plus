use std::fmt::Write as _;

use crate::clipboard::{
    ClipboardPart, ClipboardTable, ClipboardTableCell, ClipboardTextAlignment, ClipboardTextBody,
    ClipboardTextParagraph, ClipboardTextRun,
};
use crate::table::{
    RgbaColor, TableBorder, TableBorderStyle, TableCellKind, TableCellStyle,
    TableHorizontalAlignment, TableVerticalAlignment,
};

pub(super) fn render_text_body(body: &ClipboardTextBody) -> String {
    let mut writer = RtfWriter::default();
    let mut content = String::new();
    render_paragraphs(&mut writer, &mut content, body.paragraphs(), None);
    writer.finish(&content)
}

pub(super) fn render_table(table: &ClipboardTable) -> String {
    if table.is_empty() {
        return String::new();
    }
    let mut writer = RtfWriter::default();
    let mut content = String::new();
    let grid = table.grid();
    let column_edges = column_edges_twips(table);

    for (row_index, row) in table.rows().iter().enumerate() {
        let row_height = px_to_twips(row.height_px()).max(180);
        let _ = write!(content, "\\trowd\\trgaph108\\trleft0\\trrh{row_height}");
        for column_index in 0..table.columns().len() {
            let cell = grid
                .get(row_index)
                .and_then(|row| row.get(column_index))
                .copied()
                .flatten();
            if let Some(cell) = cell {
                let first_column = cell.column() as usize == column_index;
                let first_row = cell.row() as usize == row_index;
                let last_column =
                    cell.column() as usize + cell.column_span() as usize - 1 == column_index;
                let last_row = cell.row() as usize + cell.row_span() as usize - 1 == row_index;
                if let Some(fill) = cell
                    .style()
                    .fill()
                    .and_then(|color| writer.color_index(Some(color)))
                {
                    let _ = write!(content, "\\clcbpat{fill}");
                }
                match cell.style().vertical_alignment() {
                    TableVerticalAlignment::Top => content.push_str("\\clvertalt"),
                    TableVerticalAlignment::Center
                    | TableVerticalAlignment::Justify
                    | TableVerticalAlignment::Distributed => content.push_str("\\clvertalc"),
                    TableVerticalAlignment::Bottom => content.push_str("\\clvertalb"),
                }
                let borders = cell.style().borders();
                if first_column {
                    push_cell_border(&mut writer, &mut content, "l", borders.left());
                }
                if last_column {
                    push_cell_border(&mut writer, &mut content, "r", borders.right());
                }
                if first_row {
                    push_cell_border(&mut writer, &mut content, "t", borders.top());
                }
                if last_row {
                    push_cell_border(&mut writer, &mut content, "b", borders.bottom());
                }
                if first_column && cell.column_span() > 1 {
                    content.push_str("\\clmgf");
                } else if !first_column {
                    content.push_str("\\clmrg");
                }
                if first_row && cell.row_span() > 1 {
                    content.push_str("\\clvmgf");
                } else if !first_row {
                    content.push_str("\\clvmrg");
                }
            }
            let _ = write!(content, "\\cellx{}", column_edges[column_index + 1]);
        }

        for column_index in 0..table.columns().len() {
            let cell = grid
                .get(row_index)
                .and_then(|row| row.get(column_index))
                .copied()
                .flatten();
            let _ = write!(
                content,
                "\\pard\\intbl\\itap1{}",
                cell_paragraph_prefix(cell, row_index, column_index)
            );
            if let Some(cell) = cell
                && cell.row() as usize == row_index
                && cell.column() as usize == column_index
            {
                render_cell_content(&mut writer, &mut content, cell);
            }
            content.push_str("\\cell");
        }
        content.push_str("\\row");
    }
    content.push_str("\\pard\\par");
    writer.finish(&content)
}

pub(super) fn render_part(part: &ClipboardPart) -> String {
    match part {
        ClipboardPart::Text(body) => render_text_body(body),
        ClipboardPart::Table(table) => render_table(table),
        ClipboardPart::Shape(shape) => shape.text_body().map(render_text_body).unwrap_or_default(),
    }
}

#[derive(Debug)]
struct RtfWriter {
    fonts: Vec<String>,
    colors: Vec<RgbaColor>,
}

impl Default for RtfWriter {
    fn default() -> Self {
        Self {
            fonts: vec!["Calibri".to_owned()],
            colors: Vec::new(),
        }
    }
}

impl RtfWriter {
    fn font_index(&mut self, family: Option<&str>) -> usize {
        let Some(family) = family.map(str::trim).filter(|family| !family.is_empty()) else {
            return 0;
        };
        self.fonts
            .iter()
            .position(|candidate| candidate.eq_ignore_ascii_case(family))
            .unwrap_or_else(|| {
                self.fonts.push(family.to_owned());
                self.fonts.len() - 1
            })
    }

    fn color_index(&mut self, color: Option<RgbaColor>) -> Option<usize> {
        let color = color.filter(|color| color.alpha() > 0)?;
        let index = self
            .colors
            .iter()
            .position(|candidate| *candidate == color)
            .unwrap_or_else(|| {
                self.colors.push(color);
                self.colors.len() - 1
            });
        Some(index + 1)
    }

    fn finish(&self, content: &str) -> String {
        let mut output = String::from("{\\rtf1\\ansi\\ansicpg1252\\deff0\\uc1");
        output.push_str("{\\fonttbl");
        for (index, family) in self.fonts.iter().enumerate() {
            let _ = write!(output, "{{\\f{index} ");
            push_rtf_escaped(&mut output, family);
            output.push_str(";}");
        }
        output.push('}');
        if !self.colors.is_empty() {
            output.push_str("{\\colortbl ;");
            for color in &self.colors {
                let _ = write!(
                    output,
                    "\\red{}\\green{}\\blue{};",
                    color.red(),
                    color.green(),
                    color.blue()
                );
            }
            output.push('}');
        }
        output.push_str("{\\*\\generator find+;}");
        output.push_str(content);
        output.push('}');
        output
    }
}

fn render_paragraphs(
    writer: &mut RtfWriter,
    output: &mut String,
    paragraphs: &[ClipboardTextParagraph],
    default_alignment: Option<ClipboardTextAlignment>,
) {
    for (index, paragraph) in paragraphs.iter().enumerate() {
        if index > 0 {
            output.push_str("\\par ");
        }
        let alignment = default_alignment.unwrap_or_else(|| paragraph.horizontal_alignment());
        let _ = write!(
            output,
            "\\pard{}\\sb{}\\sa{}",
            alignment_control(alignment),
            px_to_twips(paragraph.space_before()),
            px_to_twips(paragraph.space_after())
        );
        render_runs(writer, output, paragraph.runs());
    }
}

fn render_cell_content(writer: &mut RtfWriter, output: &mut String, cell: &ClipboardTableCell) {
    if let Some(body) = cell.rich_text()
        && !body.paragraphs().is_empty()
    {
        for (index, paragraph) in body.paragraphs().iter().enumerate() {
            if index > 0 {
                output.push_str("\\par ");
            }
            let _ = write!(
                output,
                "\\pard\\intbl\\itap1{}\\sb{}\\sa{}",
                alignment_control(paragraph.horizontal_alignment()),
                px_to_twips(paragraph.space_before()),
                px_to_twips(paragraph.space_after())
            );
            render_runs(writer, output, paragraph.runs());
        }
        return;
    }
    let style = cell.style();
    push_run_controls(writer, output, style, cell.kind());
    let text = cell.text().replace("\r\n", "\n").replace('\n', "\u{000b}");
    push_rtf_escaped(output, &text);
}

fn render_runs(writer: &mut RtfWriter, output: &mut String, runs: &[ClipboardTextRun]) {
    for run in runs {
        output.push('{');
        if let Some(family) = run.font_family() {
            let _ = write!(output, "\\f{}", writer.font_index(Some(family)));
        }
        if let Some(size) = run.font_size_pt() {
            let _ = write!(output, "\\fs{}", (size * 2.0).round().max(2.0) as i32);
        }
        if let Some(color) = writer.color_index(run.text_color()) {
            let _ = write!(output, "\\cf{color}");
        }
        if run.is_bold() {
            output.push_str("\\b");
        }
        if run.is_italic() {
            output.push_str("\\i");
        }
        if run.is_underlined() {
            output.push_str("\\ul");
        }
        if run.is_struck_through() {
            output.push_str("\\strike");
        }
        if let Some(background) = writer.color_index(run.background_color()) {
            let _ = write!(output, "\\highlight{background}");
        }
        push_rtf_escaped(output, run.text());
        output.push('}');
    }
}

fn push_run_controls(
    writer: &mut RtfWriter,
    output: &mut String,
    style: &TableCellStyle,
    kind: TableCellKind,
) {
    let font = writer.font_index(style.font_family());
    let _ = write!(output, "\\f{font}");
    let size = style
        .font_size_px()
        .map(|px| (px * 1.5).round() as i32)
        .unwrap_or(22);
    let _ = write!(output, "\\fs{}", size.max(2));
    if let Some(color) = writer.color_index(style.text_color()) {
        let _ = write!(output, "\\cf{color}");
    }
    if style.is_bold() {
        output.push_str("\\b");
    }
    if style.is_italic() {
        output.push_str("\\i");
    }
    if style.is_underlined() {
        output.push_str("\\ul");
    }
    if style.is_struck_through() {
        output.push_str("\\strike");
    }
    let alignment = match style.horizontal_alignment() {
        TableHorizontalAlignment::General => match kind {
            TableCellKind::Number | TableCellKind::Date => ClipboardTextAlignment::Right,
            TableCellKind::Boolean | TableCellKind::Error => ClipboardTextAlignment::Center,
            TableCellKind::Text => ClipboardTextAlignment::Left,
        },
        TableHorizontalAlignment::Left => ClipboardTextAlignment::Left,
        TableHorizontalAlignment::Center => ClipboardTextAlignment::Center,
        TableHorizontalAlignment::Right => ClipboardTextAlignment::Right,
        TableHorizontalAlignment::Justify | TableHorizontalAlignment::Distributed => {
            ClipboardTextAlignment::Justify
        }
    };
    let _ = write!(output, "{}", alignment_control(alignment));
}

fn cell_paragraph_prefix(
    cell: Option<&ClipboardTableCell>,
    row_index: usize,
    column_index: usize,
) -> String {
    let alignment = cell
        .filter(|cell| cell.row() as usize == row_index || cell.column() as usize == column_index)
        .map(|cell| {
            let style = cell.style();
            match style.horizontal_alignment() {
                TableHorizontalAlignment::General => match cell.kind() {
                    TableCellKind::Number | TableCellKind::Date => ClipboardTextAlignment::Right,
                    TableCellKind::Boolean | TableCellKind::Error => ClipboardTextAlignment::Center,
                    TableCellKind::Text => ClipboardTextAlignment::Left,
                },
                TableHorizontalAlignment::Left => ClipboardTextAlignment::Left,
                TableHorizontalAlignment::Center => ClipboardTextAlignment::Center,
                TableHorizontalAlignment::Right => ClipboardTextAlignment::Right,
                TableHorizontalAlignment::Justify | TableHorizontalAlignment::Distributed => {
                    ClipboardTextAlignment::Justify
                }
            }
        })
        .unwrap_or(ClipboardTextAlignment::Left);
    alignment_control(alignment).to_owned()
}

fn push_cell_border(
    writer: &mut RtfWriter,
    output: &mut String,
    side: &str,
    border: Option<TableBorder>,
) {
    let Some(border) = border else {
        return;
    };
    let Some(color) = writer.color_index(Some(border.color())) else {
        return;
    };
    let pattern = match border.style() {
        TableBorderStyle::Solid => "\\brdrs",
        TableBorderStyle::Dashed => "\\brdrdash",
        TableBorderStyle::Dotted => "\\brdrdot",
        TableBorderStyle::Double => "\\brdrdb",
    };
    let width = px_to_twips(border.width_px()).max(5);
    let _ = write!(
        output,
        "\\clbrdr{side}{pattern}\\brdrw{width}\\brdrcf{color}"
    );
}

fn alignment_control(alignment: ClipboardTextAlignment) -> &'static str {
    match alignment {
        ClipboardTextAlignment::Left => "\\ql",
        ClipboardTextAlignment::Center => "\\qc",
        ClipboardTextAlignment::Right => "\\qr",
        ClipboardTextAlignment::Justify => "\\qj",
    }
}

fn column_edges_twips(table: &ClipboardTable) -> Vec<u32> {
    let mut edges: Vec<u32> = Vec::with_capacity(table.columns().len() + 1);
    edges.push(0);
    for column in table.columns() {
        let previous = edges.last().copied().unwrap_or(0);
        edges.push(previous.saturating_add(px_to_twips(column.width_px()).max(120)));
    }
    edges
}

fn px_to_twips(px: f32) -> u32 {
    if !px.is_finite() || px <= 0.0 {
        return 0;
    }
    (px * 15.0).round().min(f32::from(u16::MAX)) as u32
}

fn push_rtf_escaped(output: &mut String, value: &str) {
    let mut chars = value.chars().peekable();
    while let Some(character) = chars.next() {
        match character {
            '\\' => output.push_str("\\\\"),
            '{' => output.push_str("\\{"),
            '}' => output.push_str("\\}"),
            '\n' => output.push_str("\\line "),
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    let _ = chars.next();
                    output.push_str("\\line ");
                }
            }
            '\t' => output.push_str("\\tab "),
            '\u{000b}' => output.push_str("\\line "),
            character if character.is_ascii() && !character.is_ascii_control() => {
                output.push(character);
            }
            character => {
                for unit in character.encode_utf16(&mut [0; 2]).iter().copied() {
                    let signed = if unit > 0x7fff {
                        i32::from(unit) - 0x1_0000
                    } else {
                        i32::from(unit)
                    };
                    let _ = write!(output, "\\u{signed}?");
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clipboard::{ClipboardShape, ClipboardTable, ClipboardTextRun, TableSelection};
    use crate::table::{
        RgbaColor, TableBorder, TableBorders, TableCell, TableCellKind, TableCellStyle,
        TableColumn, TablePage, TableRow,
    };

    #[test]
    fn rtf_escapes_unicode_braces_and_backslashes() {
        let mut output = String::new();
        push_rtf_escaped(&mut output, "中文 \\path {x}\nnext");
        assert!(output.contains("\\u20013?"));
        assert!(output.contains("\\\\path \\{x\\}"));
        assert!(output.contains("\\line next"));
    }

    #[test]
    fn rtf_table_keeps_cell_shading_borders_and_merged_spans() {
        let table = ClipboardTable::from_table_page(
            &TablePage::new("Summary")
                .with_columns(vec![TableColumn::new(0, 160.0), TableColumn::new(1, 80.0)])
                .with_rows(vec![TableRow::new(0, 24.0), TableRow::new(1, 24.0)])
                .with_cells(
                    [
                        TableCell::new(
                            0,
                            0,
                            "收入",
                            TableCellKind::Text,
                            TableCellStyle::default()
                                .with_fill(RgbaColor::rgb(31, 78, 120))
                                .with_text_color(RgbaColor::rgb(255, 255, 255))
                                .with_bold()
                                .with_borders(TableBorders::new(
                                    Some(TableBorder::new(RgbaColor::rgb(255, 255, 255), 1.0)),
                                    None,
                                    Some(TableBorder::new(RgbaColor::rgb(255, 255, 255), 1.0)),
                                    None,
                                )),
                        )
                        .with_span(1, 2),
                        TableCell::new(
                            1,
                            0,
                            "42",
                            TableCellKind::Number,
                            TableCellStyle::default(),
                        ),
                        TableCell::new(1, 1, "OK", TableCellKind::Text, TableCellStyle::default()),
                    ]
                    .to_vec(),
                ),
            TableSelection::between(0, 0, 1, 1),
        );
        let rtf = render_table(&table);
        assert!(rtf.starts_with("{\\rtf1"));
        assert!(rtf.contains("\\trowd"));
        assert!(rtf.contains("\\clcbpat1"));
        assert!(rtf.contains("\\clmgf"));
        assert!(rtf.contains("\\clmrg"));
        assert!(rtf.contains("\\brdrw15"));
        assert!(rtf.contains("\\b"));
        assert!(rtf.contains("\\u25910?"));
        assert!(rtf.contains("\\row"));
    }

    #[test]
    fn text_rtf_preserves_runs_and_alignment() {
        let body =
            ClipboardTextBody::new([ClipboardTextParagraph::new([ClipboardTextRun::new("Alpha")
                .with_font_family("Arial")
                .with_font_size_pt(16.0)
                .color(RgbaColor::rgb(1, 2, 3))
                .italic()
                .underline()])
            .alignment(ClipboardTextAlignment::Center)]);
        let rtf = render_text_body(&body);
        assert!(rtf.contains("{\\fonttbl{\\f0 Calibri;}{\\f1 Arial;}}"));
        assert!(rtf.contains("\\qc"));
        assert!(rtf.contains("\\fs32"));
        assert!(rtf.contains("\\i"));
        assert!(rtf.contains("\\ul"));
    }

    #[test]
    fn render_part_handles_shapes_and_tables() {
        let shape = ClipboardShape::new(0.0, 0.0, 10.0, 10.0, "M0 0 H10 V10 Z")
            .text(ClipboardTextBody::plain("Shape label"));
        let rtf = render_part(&ClipboardPart::Shape(shape));
        assert!(rtf.contains("Shape label"));
    }
}
