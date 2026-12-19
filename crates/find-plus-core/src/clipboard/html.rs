use std::fmt::Write as _;

use crate::clipboard::{
    ClipboardPart, ClipboardShape, ClipboardTable, ClipboardTableCell, ClipboardTextBody,
    ClipboardTextParagraph, ClipboardTextRun,
};
use crate::table::{
    RgbaColor, TableBorder, TableBorderStyle, TableCellKind, TableHorizontalAlignment,
    TableVerticalAlignment,
};

pub(super) fn render_text_body(body: &ClipboardTextBody) -> String {
    let mut output = String::from(
        "<div style=\"font-family:'Calibri',Arial,sans-serif;font-size:11pt;color:#000000;\">",
    );
    for paragraph in body.paragraphs() {
        write_paragraph(&mut output, paragraph);
    }
    output.push_str("</div>");
    output
}

pub(super) fn render_table(table: &ClipboardTable) -> String {
    let grid = table.grid();
    let total_width_pt = table
        .columns()
        .iter()
        .map(|column| px_to_pt(column.width_px()))
        .sum::<f32>();
    let mut output = String::new();
    let _ = write!(
        output,
        "<table cellspacing=\"0\" cellpadding=\"0\" border=\"0\" \
         style=\"border-collapse:collapse;table-layout:fixed;width:{:.2}pt;\">",
        total_width_pt.max(1.0)
    );
    output.push_str("<colgroup>");
    for column in table.columns() {
        let _ = write!(
            output,
            "<col style=\"width:{:.2}pt;\">",
            px_to_pt(column.width_px()).max(1.0)
        );
    }
    output.push_str("</colgroup>");

    for (row_index, row) in table.rows().iter().enumerate() {
        let _ = write!(
            output,
            "<tr style=\"height:{:.2}pt;\">",
            px_to_pt(row.height_px()).max(1.0)
        );
        for column_index in 0..table.columns().len() {
            let Some(cell) = grid
                .get(row_index)
                .and_then(|row| row.get(column_index))
                .copied()
                .flatten()
            else {
                output.push_str("<td style=\"border:none;padding:2px 4px;\"></td>");
                continue;
            };
            if cell.row() as usize != row_index || cell.column() as usize != column_index {
                continue;
            }
            output.push_str("<td");
            if cell.row_span() > 1 {
                let _ = write!(output, " rowspan=\"{}\"", cell.row_span());
            }
            if cell.column_span() > 1 {
                let _ = write!(output, " colspan=\"{}\"", cell.column_span());
            }
            let _ = write!(output, " style=\"{}\">", cell_css(cell));
            write_cell_content(&mut output, cell);
            output.push_str("</td>");
        }
        output.push_str("</tr>");
    }
    output.push_str("</table>");
    output
}

pub(super) fn render_shapes(shapes: &[ClipboardShape]) -> String {
    if shapes.is_empty() {
        return String::new();
    }
    format!(
        "<div class=\"findplus-shapes\">{}</div>",
        super::svg::render_document(shapes)
    )
}

pub(super) fn render_part(part: &ClipboardPart) -> String {
    match part {
        ClipboardPart::Text(body) => render_text_body(body),
        ClipboardPart::Table(table) => render_table(table),
        ClipboardPart::Shape(shape) => render_shapes(std::slice::from_ref(shape)),
    }
}

pub(super) fn document(fragment: &str) -> String {
    format!(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\">\
         <title>find+ clipboard</title><style>\
         body{{font-family:Calibri,Arial,sans-serif;font-size:11pt;color:#000000;}}\
         table{{border-collapse:collapse;}}\
         </style></head><body>{fragment}</body></html>"
    )
}

pub(super) fn cf_html(fragment: &str) -> String {
    const CONTEXT_START: &str =
        "<html><head><meta charset=\"utf-8\"></head><body>\r\n<!--StartFragment-->";
    const CONTEXT_END: &str = "<!--EndFragment-->\r\n</body></html>";

    let placeholder = format!(
        "Version:0.9\r\nStartHTML:{:010}\r\nEndHTML:{:010}\r\nStartFragment:{:010}\r\nEndFragment:{:010}\r\n",
        0, 0, 0, 0
    );
    let start_html = placeholder.len();
    let start_fragment = start_html + CONTEXT_START.len();
    let end_fragment = start_fragment + fragment.len();
    let end_html = end_fragment + CONTEXT_END.len();
    let header = format!(
        "Version:0.9\r\nStartHTML:{:010}\r\nEndHTML:{:010}\r\nStartFragment:{:010}\r\nEndFragment:{:010}\r\n",
        start_html, end_html, start_fragment, end_fragment
    );

    let mut output = String::with_capacity(end_html);
    output.push_str(&header);
    output.push_str(CONTEXT_START);
    output.push_str(fragment);
    output.push_str(CONTEXT_END);
    output
}

fn write_cell_content(output: &mut String, cell: &ClipboardTableCell) {
    if let Some(body) = cell.rich_text() {
        for (index, paragraph) in body.paragraphs().iter().enumerate() {
            if index > 0 {
                output.push_str("<br>");
            }
            write_runs(output, paragraph.runs());
        }
        return;
    }
    let escaped = escape_html_text(cell.text()).replace("\r\n", "\n");
    output.push_str(&escaped.replace('\n', "<br>"));
}

fn write_paragraph(output: &mut String, paragraph: &ClipboardTextParagraph) {
    let alignment = match paragraph.horizontal_alignment() {
        crate::clipboard::ClipboardTextAlignment::Left => "left",
        crate::clipboard::ClipboardTextAlignment::Center => "center",
        crate::clipboard::ClipboardTextAlignment::Right => "right",
        crate::clipboard::ClipboardTextAlignment::Justify => "justify",
    };
    let _ = write!(
        output,
        "<p style=\"margin:0;text-align:{alignment};padding-top:{:.2}pt;padding-bottom:{:.2}pt;\">",
        paragraph.space_before(),
        paragraph.space_after()
    );
    write_runs(output, paragraph.runs());
    output.push_str("</p>");
}

fn write_runs(output: &mut String, runs: &[ClipboardTextRun]) {
    for run in runs {
        let linked = run.href_value().is_some();
        if let Some(href) = run.href_value() {
            let _ = write!(
                output,
                "<a href=\"{}\" style=\"color:inherit;\">",
                escape_html_attr(href)
            );
        }
        let style = run_css(run);
        if !style.is_empty() {
            let _ = write!(output, "<span style=\"{style}\">");
        }
        let text = escape_html_text(run.text()).replace("\r\n", "\n");
        output.push_str(&text.replace('\n', "<br>"));
        if !style.is_empty() {
            output.push_str("</span>");
        }
        if linked {
            output.push_str("</a>");
        }
    }
}

fn run_css(run: &ClipboardTextRun) -> String {
    let mut declarations = Vec::new();
    if let Some(family) = run.font_family() {
        declarations.push(format!("font-family:{};", css_font_family(family)));
    }
    if let Some(size) = run.font_size_pt() {
        declarations.push(format!("font-size:{size:.2}pt;"));
    }
    if let Some(color) = run.text_color().and_then(css_color) {
        declarations.push(format!("color:{color};"));
    }
    if let Some(background) = run.background_color().and_then(css_color) {
        declarations.push(format!("background-color:{background};"));
    }
    if run.is_bold() {
        declarations.push("font-weight:bold;".to_owned());
    }
    if run.is_italic() {
        declarations.push("font-style:italic;".to_owned());
    }
    let mut decorations = Vec::new();
    if run.is_underlined() {
        decorations.push("underline");
    }
    if run.is_struck_through() {
        decorations.push("line-through");
    }
    if !decorations.is_empty() {
        declarations.push(format!("text-decoration:{};", decorations.join(" ")));
    }
    declarations.concat()
}

fn cell_css(cell: &ClipboardTableCell) -> String {
    let style = cell.style();
    let mut declarations = vec![
        "padding:2px 4px;".to_owned(),
        "box-sizing:border-box;".to_owned(),
    ];
    if let Some(fill) = style.fill().and_then(css_color) {
        declarations.push(format!("background-color:{fill};"));
    }
    if let Some(color) = style.text_color().and_then(css_color) {
        declarations.push(format!("color:{color};"));
    }
    if let Some(family) = style.font_family() {
        declarations.push(format!("font-family:{};", css_font_family(family)));
    } else {
        declarations.push("font-family:Calibri,Arial,sans-serif;".to_owned());
    }
    let size_pt = style
        .font_size_px()
        .map(px_to_pt)
        .filter(|size| size.is_finite() && *size > 0.0)
        .unwrap_or(11.0);
    declarations.push(format!("font-size:{size_pt:.2}pt;"));
    if style.is_bold() {
        declarations.push("font-weight:bold;".to_owned());
    }
    if style.is_italic() {
        declarations.push("font-style:italic;".to_owned());
    }
    let mut decorations = Vec::new();
    if style.is_underlined() {
        decorations.push("underline");
    }
    if style.is_struck_through() {
        decorations.push("line-through");
    }
    if !decorations.is_empty() {
        declarations.push(format!("text-decoration:{};", decorations.join(" ")));
    }

    let horizontal = match style.horizontal_alignment() {
        TableHorizontalAlignment::General => match cell.kind() {
            TableCellKind::Number | TableCellKind::Date => TableHorizontalAlignment::Right,
            TableCellKind::Boolean | TableCellKind::Error => TableHorizontalAlignment::Center,
            TableCellKind::Text => TableHorizontalAlignment::Left,
        },
        alignment => alignment,
    };
    let horizontal_css = match horizontal {
        TableHorizontalAlignment::General | TableHorizontalAlignment::Left => "left",
        TableHorizontalAlignment::Center => "center",
        TableHorizontalAlignment::Right => "right",
        TableHorizontalAlignment::Justify | TableHorizontalAlignment::Distributed => "justify",
    };
    declarations.push(format!("text-align:{horizontal_css};"));
    let vertical_css = match style.vertical_alignment() {
        TableVerticalAlignment::Top => "top",
        TableVerticalAlignment::Center
        | TableVerticalAlignment::Justify
        | TableVerticalAlignment::Distributed => "middle",
        TableVerticalAlignment::Bottom => "bottom",
    };
    declarations.push(format!("vertical-align:{vertical_css};"));
    declarations.push(
        if style.wraps_text() {
            "white-space:normal;"
        } else {
            "white-space:nowrap;"
        }
        .to_owned(),
    );

    let borders = style.borders();
    push_border_css(&mut declarations, "left", borders.left());
    push_border_css(&mut declarations, "right", borders.right());
    push_border_css(&mut declarations, "top", borders.top());
    push_border_css(&mut declarations, "bottom", borders.bottom());

    if let Some(format) = style.number_format()
        && !format.trim().is_empty()
        && !format.eq_ignore_ascii_case("General")
        && matches!(cell.kind(), TableCellKind::Number | TableCellKind::Date)
    {
        let format = css_quote_content(format);
        declarations.push(format!("mso-number-format:'{format}';"));
    }
    declarations.concat()
}

fn push_border_css(declarations: &mut Vec<String>, side: &str, border: Option<TableBorder>) {
    let Some(border) = border else {
        declarations.push(format!("border-{side}:none;"));
        return;
    };
    let Some(color) = css_color(border.color()) else {
        declarations.push(format!("border-{side}:none;"));
        return;
    };
    let width = px_to_pt(border.width_px()).max(0.25);
    let style = match border.style() {
        TableBorderStyle::Solid => "solid",
        TableBorderStyle::Dashed => "dashed",
        TableBorderStyle::Dotted => "dotted",
        TableBorderStyle::Double => "double",
    };
    declarations.push(format!("border-{side}:{width:.2}pt {style} {color};"));
}

fn css_font_family(family: &str) -> String {
    let escaped = escape_html_attr(family.trim());
    if escaped.contains('\'') {
        format!("\"{escaped}\",sans-serif")
    } else {
        format!("'{escaped}',sans-serif")
    }
}

fn css_color(color: RgbaColor) -> Option<String> {
    if color.alpha() == 0 {
        return None;
    }
    if color.alpha() == 255 {
        Some(format!(
            "#{:02x}{:02x}{:02x}",
            color.red(),
            color.green(),
            color.blue()
        ))
    } else {
        Some(format!(
            "rgba({},{},{},{:.3})",
            color.red(),
            color.green(),
            color.blue(),
            f32::from(color.alpha()) / 255.0
        ))
    }
}

fn px_to_pt(px: f32) -> f32 {
    px * 0.75
}

fn css_quote_content(value: &str) -> String {
    value.replace('\\', "\\\\").replace('\'', "\\'")
}

fn escape_html_text(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            _ => output.push(character),
        }
    }
    output
}

fn escape_html_attr(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            '"' => output.push_str("&quot;"),
            '\'' => output.push_str("&#39;"),
            _ => output.push(character),
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clipboard::{ClipboardImage, ClipboardTextRun, TableSelection};
    use crate::table::{
        RgbaColor, TableBorder, TableBorderStyle, TableBorders, TableCell, TableCellKind,
        TableCellStyle, TableColumn, TablePage, TableRow,
    };

    #[test]
    fn table_html_preserves_merges_styles_and_excel_number_formats() {
        let table = ClipboardTable::from_table_page(
            &TablePage::new("Summary")
                .with_columns(vec![TableColumn::new(0, 160.0), TableColumn::new(1, 80.0)])
                .with_rows(vec![TableRow::new(0, 24.0)])
                .with_cells(
                    [TableCell::new(
                        0,
                        0,
                        "Revenue",
                        TableCellKind::Number,
                        TableCellStyle::default()
                            .with_fill(RgbaColor::rgb(31, 78, 120))
                            .with_text_color(RgbaColor::rgb(255, 255, 255))
                            .with_font_family("Calibri")
                            .with_font_size_px(18.0)
                            .with_number_format("#,##0.00")
                            .with_bold()
                            .with_borders(TableBorders::new(
                                Some(TableBorder::new(RgbaColor::rgb(0, 0, 0), 1.0)),
                                None,
                                Some(
                                    TableBorder::new(RgbaColor::rgb(0, 0, 0), 1.0)
                                        .with_style(TableBorderStyle::Double),
                                ),
                                None,
                            )),
                    )
                    .with_span(1, 2)]
                    .to_vec(),
                ),
            TableSelection::between(0, 0, 0, 1),
        );

        let bundle = crate::clipboard::ClipboardBundle::from_table(&table).expect("table bundle");
        let html = bundle.html_fragment();
        assert!(html.contains("colspan=\"2\""));
        assert!(html.contains("background-color:#1f4e78;"));
        assert!(html.contains("font-weight:bold;"));
        assert!(html.contains("mso-number-format:'#,##0.00';"));
        assert!(html.contains("border-top:0.75pt double #000000;"));
        assert_eq!(bundle.plain_text(), "Revenue\t");
    }

    #[test]
    fn cf_html_offsets_address_utf8_fragment_bytes() {
        let fragment = "<p>你好 &amp; <b>World</b></p>";
        let payload = cf_html(fragment);
        let start_html = field(&payload, "StartHTML").expect("StartHTML");
        let end_html = field(&payload, "EndHTML").expect("EndHTML");
        let start_fragment = field(&payload, "StartFragment").expect("StartFragment");
        let end_fragment = field(&payload, "EndFragment").expect("EndFragment");

        assert_eq!(&payload[start_fragment..end_fragment], fragment);
        assert!(payload[start_html..end_html].starts_with("<html>"));
        assert!(payload[start_html..end_html].ends_with("</body></html>"));
    }

    fn field(payload: &str, name: &str) -> Option<usize> {
        let prefix = format!("{name}:");
        payload
            .lines()
            .find_map(|line| line.strip_prefix(&prefix))
            .and_then(|value| value.trim().parse().ok())
    }

    #[test]
    fn rich_runs_keep_text_styles_and_links() {
        let body = ClipboardTextBody::new([ClipboardTextParagraph::new([
            ClipboardTextRun::new("Bold ")
                .with_font_family("Calibri")
                .with_font_size_pt(14.0)
                .color(RgbaColor::rgb(0x1f, 0x4e, 0x78))
                .bold(),
            ClipboardTextRun::new("link")
                .underline()
                .href("https://example.com/?a=1&b=2"),
        ])]);
        let html = render_text_body(&body);
        assert!(html.contains("font-weight:bold;"));
        assert!(html.contains("color:#1f4e78;"));
        assert!(html.contains("href=\"https://example.com/?a=1&amp;b=2\""));
    }

    #[test]
    fn image_bundle_stays_a_bitmap_with_png_bytes() {
        let image =
            ClipboardImage::from_rgba(2, 1, vec![255, 0, 0, 255, 0, 0, 255, 255]).expect("image");
        let bundle = crate::clipboard::ClipboardBundle::from_image(image);
        assert!(bundle.image().is_some());
        assert!(
            bundle
                .image()
                .expect("image")
                .png_bytes()
                .starts_with(b"\x89PNG")
        );
    }
}
