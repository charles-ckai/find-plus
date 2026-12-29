use std::collections::BTreeMap;

use find_plus_core::{
    ClipboardError, ClipboardTable, ClipboardTableCell, DocumentPage, TableCell, TableCellKind,
    TableCellStyle, TableColumn, TablePage, TableRow, TableSelection,
};

pub(crate) const TABLE_ROW_HEADER_WIDTH: f32 = 56.0;
pub(crate) const TABLE_COLUMN_HEADER_HEIGHT: f32 = 28.0;
pub(crate) const TABLE_MIN_COLUMN_WIDTH: f32 = 24.0;
pub(crate) const TABLE_MAX_COLUMN_WIDTH: f32 = 800.0;
pub(crate) const TABLE_AUTO_COLUMN_WIDTH_MAX: f32 = 480.0;
pub(crate) const TABLE_MIN_ROW_HEIGHT: f32 = 16.0;
pub(crate) const TABLE_MAX_ROW_HEIGHT: f32 = 400.0;
pub(crate) const TABLE_DEFAULT_FONT_SIZE_PX: f32 = 14.0;
pub(crate) const TABLE_TEXT_LINE_HEIGHT: f32 = 1.2;
pub(crate) const TABLE_CELL_HORIZONTAL_PADDING: f32 = 16.0;
pub(crate) const TABLE_CELL_VERTICAL_PADDING: f32 = 4.0;
pub(crate) const TABLE_RESIZE_HANDLE_SIZE: f32 = 8.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TableHit {
    Cell { row: u32, column: u32 },
    Row(u32),
    Column(u32),
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TableSelectionAnchor {
    Cell { row: u32, column: u32 },
    Row(u32),
    Column(u32),
    All,
}

impl From<TableHit> for TableSelectionAnchor {
    fn from(hit: TableHit) -> Self {
        match hit {
            TableHit::Cell { row, column } => Self::Cell { row, column },
            TableHit::Row(row) => Self::Row(row),
            TableHit::Column(column) => Self::Column(column),
            TableHit::All => Self::All,
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct TableHitGrid {
    pub(crate) column_edges: Vec<f32>,
    pub(crate) row_edges: Vec<f32>,
    pub(crate) column_indices: Vec<u32>,
    pub(crate) row_indices: Vec<u32>,
    pub(crate) row_header_width: f32,
    pub(crate) column_header_height: f32,
}

impl TableHitGrid {
    pub(crate) fn hit(&self, x: f32, y: f32) -> Option<TableHit> {
        let in_row_header = x < self.row_header_width;
        let in_column_header = y < self.column_header_height;
        if in_row_header && in_column_header {
            return Some(TableHit::All);
        }
        if in_column_header {
            return self.column_at(x).map(TableHit::Column);
        }
        if in_row_header {
            return self.row_at(y).map(TableHit::Row);
        }
        let row = self.row_at(y)?;
        let column = self.column_at(x)?;
        Some(TableHit::Cell { row, column })
    }

    pub(crate) fn select_hit(&self, hit: TableHit) -> Option<TableSelection> {
        let first_row = *self.row_indices.first()?;
        let last_row = *self.row_indices.last()?;
        let first_column = *self.column_indices.first()?;
        let last_column = *self.column_indices.last()?;
        Some(match hit {
            TableHit::Cell { row, column } => TableSelection::between(row, column, row, column),
            TableHit::Row(row) => TableSelection::between(row, first_column, row, last_column),
            TableHit::Column(column) => {
                TableSelection::between(first_row, column, last_row, column)
            }
            TableHit::All => {
                TableSelection::between(first_row, first_column, last_row, last_column)
            }
        })
    }

    pub(crate) fn extend_selection(
        &self,
        anchor: TableSelectionAnchor,
        hit: TableHit,
    ) -> Option<TableSelection> {
        let first_row = *self.row_indices.first()?;
        let last_row = *self.row_indices.last()?;
        let first_column = *self.column_indices.first()?;
        let last_column = *self.column_indices.last()?;
        Some(match (anchor, hit) {
            (
                TableSelectionAnchor::Cell {
                    row: anchor_row,
                    column: anchor_column,
                },
                TableHit::Cell { row, column },
            ) => TableSelection::between(anchor_row, anchor_column, row, column),
            (TableSelectionAnchor::Row(anchor_row), TableHit::Row(row)) => TableSelection::between(
                anchor_row.min(row),
                first_column,
                anchor_row.max(row),
                last_column,
            ),
            (TableSelectionAnchor::Column(anchor_column), TableHit::Column(column)) => {
                TableSelection::between(
                    first_row,
                    anchor_column.min(column),
                    last_row,
                    anchor_column.max(column),
                )
            }
            (TableSelectionAnchor::All, _) | (_, TableHit::All) => {
                TableSelection::between(first_row, first_column, last_row, last_column)
            }
            _ => return self.select_hit(hit),
        })
    }

    pub(crate) fn row_at(&self, y: f32) -> Option<u32> {
        self.row_edges
            .windows(2)
            .position(|edges| y >= edges[0] && y < edges[1])
            .and_then(|index| self.row_indices.get(index).copied())
    }

    pub(crate) fn column_at(&self, x: f32) -> Option<u32> {
        self.column_edges
            .windows(2)
            .position(|edges| x >= edges[0] && x < edges[1])
            .and_then(|index| self.column_indices.get(index).copied())
    }

    pub(crate) fn column_width_at(&self, position: usize) -> Option<f32> {
        let left = *self.column_edges.get(position)?;
        let right = *self.column_edges.get(position + 1)?;
        Some((right - left).max(0.0))
    }

    pub(crate) fn row_height_at(&self, position: usize) -> Option<f32> {
        let top = *self.row_edges.get(position)?;
        let bottom = *self.row_edges.get(position + 1)?;
        Some((bottom - top).max(0.0))
    }

    pub(crate) fn column_position(&self, index: u32) -> Option<usize> {
        self.column_indices
            .iter()
            .position(|candidate| *candidate == index)
    }

    pub(crate) fn row_position(&self, index: u32) -> Option<usize> {
        self.row_indices
            .iter()
            .position(|candidate| *candidate == index)
    }
}

pub(crate) fn table_hit_grid(
    page: Option<&DocumentPage>,
    column_overrides: &BTreeMap<(u32, u32), f32>,
    row_overrides: &BTreeMap<(u32, u32), f32>,
) -> Option<TableHitGrid> {
    let page = page?;
    if let Some(table) = page.table.as_ref() {
        return structured_table_hit_grid(table, page.page_number, column_overrides, row_overrides);
    }
    plain_table_hit_grid(page, column_overrides, row_overrides)
}

pub(crate) fn structured_table_match_cell(
    table: &TablePage,
    geometry: &TableHitGrid,
    byte_start: u64,
    byte_end: u64,
) -> Option<(usize, usize)> {
    let rows = table.rows();
    let columns = table.columns();
    if rows.is_empty() || columns.is_empty() {
        return None;
    }
    let cells = table
        .cells()
        .iter()
        .map(|cell| ((cell.row(), cell.column()), cell))
        .collect::<BTreeMap<_, _>>();
    let match_end = byte_end.max(byte_start);
    let mut byte_cursor = 0_u64;
    let mut fallback = None;
    for (row_position, row) in rows.iter().enumerate() {
        for (column_position, column) in columns.iter().enumerate() {
            if column_position > 0 {
                byte_cursor = byte_cursor.saturating_add(1);
            }
            let Some(cell) = cells.get(&(row.index(), column.index())) else {
                continue;
            };
            let cell_start = byte_cursor;
            let cell_end = byte_cursor.saturating_add(cell.text().len() as u64);
            byte_cursor = cell_end;
            if byte_start < cell_end && match_end > cell_start {
                let position = (
                    geometry.row_position(cell.row()).unwrap_or(row_position),
                    geometry
                        .column_position(cell.column())
                        .unwrap_or(column_position),
                );
                if byte_start >= cell_start {
                    return Some(position);
                }
                fallback = fallback.or(Some(position));
            }
        }
        byte_cursor = byte_cursor.saturating_add(1);
        if byte_cursor > match_end {
            break;
        }
    }
    fallback
}

fn structured_table_hit_grid(
    table: &TablePage,
    page_number: u32,
    column_overrides: &BTreeMap<(u32, u32), f32>,
    row_overrides: &BTreeMap<(u32, u32), f32>,
) -> Option<TableHitGrid> {
    let columns = table.columns();
    let rows = table.rows();
    if columns.is_empty() || rows.is_empty() {
        return None;
    }
    let mut column_widths = columns
        .iter()
        .map(|column| clamp_table_column_width(column.width_px()))
        .collect::<Vec<_>>();
    let mut row_heights = rows
        .iter()
        .map(|row| clamp_table_row_height(row.height_px()))
        .collect::<Vec<_>>();
    let origin_row = table.origin_row();
    let origin_column = table.origin_column();

    for cell in table.cells() {
        let font_size = table_cell_font_size(cell);
        let line_height = table_text_line_height(font_size);
        if let Some(row_position) = table_axis_position(cell.row(), origin_row, rows.len()) {
            let row_span = usize::try_from(cell.row_span()).unwrap_or(1).max(1);
            ensure_table_span_size(
                &mut row_heights,
                row_position,
                row_span,
                line_height + TABLE_CELL_VERTICAL_PADDING + 2.0,
                TABLE_MAX_ROW_HEIGHT,
            );
        }
        if cell.style().wraps_text() || cell.text().trim().is_empty() {
            continue;
        }
        let required_width = table_text_width_px(cell.text(), font_size, cell.style().is_bold())
            + TABLE_CELL_HORIZONTAL_PADDING
            + 2.0;
        if let Some(column_position) =
            table_axis_position(cell.column(), origin_column, columns.len())
        {
            let column_span = usize::try_from(cell.column_span()).unwrap_or(1).max(1);
            ensure_table_span_size(
                &mut column_widths,
                column_position,
                column_span,
                required_width,
                TABLE_AUTO_COLUMN_WIDTH_MAX,
            );
        }
    }
    for (position, column) in columns.iter().enumerate() {
        if let Some(width) = column_overrides.get(&(page_number, column.index())) {
            column_widths[position] = clamp_table_column_width(*width);
        }
    }

    for cell in table.cells() {
        if !cell.style().wraps_text() || cell.text().trim().is_empty() {
            continue;
        }
        let Some(column_position) =
            table_axis_position(cell.column(), origin_column, columns.len())
        else {
            continue;
        };
        let column_span = usize::try_from(cell.column_span()).unwrap_or(1).max(1);
        let column_end = column_position
            .saturating_add(column_span)
            .min(column_widths.len());
        if column_end <= column_position {
            continue;
        }
        let available_width = (column_widths[column_position..column_end]
            .iter()
            .sum::<f32>()
            - TABLE_CELL_HORIZONTAL_PADDING)
            .max(1.0);
        let font_size = table_cell_font_size(cell);
        let line_count = table_wrapped_line_count(
            cell.text(),
            available_width,
            font_size,
            cell.style().is_bold(),
        );
        let required_height = line_count as f32 * table_text_line_height(font_size)
            + TABLE_CELL_VERTICAL_PADDING
            + 2.0;
        if let Some(row_position) = table_axis_position(cell.row(), origin_row, rows.len()) {
            let row_span = usize::try_from(cell.row_span()).unwrap_or(1).max(1);
            ensure_table_span_size(
                &mut row_heights,
                row_position,
                row_span,
                required_height,
                TABLE_MAX_ROW_HEIGHT,
            );
        }
    }
    for (position, row) in rows.iter().enumerate() {
        if let Some(height) = row_overrides.get(&(page_number, row.index())) {
            row_heights[position] = clamp_table_row_height(*height);
        }
    }

    Some(TableHitGrid {
        column_edges: table_axis_edges(TABLE_ROW_HEADER_WIDTH, &column_widths),
        row_edges: table_axis_edges(TABLE_COLUMN_HEADER_HEIGHT, &row_heights),
        column_indices: columns.iter().map(|column| column.index()).collect(),
        row_indices: rows.iter().map(|row| row.index()).collect(),
        row_header_width: TABLE_ROW_HEADER_WIDTH,
        column_header_height: TABLE_COLUMN_HEADER_HEIGHT,
    })
}

fn plain_table_hit_grid(
    page: &DocumentPage,
    column_overrides: &BTreeMap<(u32, u32), f32>,
    row_overrides: &BTreeMap<(u32, u32), f32>,
) -> Option<TableHitGrid> {
    let mut row_count = 0_usize;
    let mut column_count = 1_usize;
    let mut column_widths = Vec::<f32>::new();
    for line in page.text.lines().take(4000) {
        row_count += 1;
        let fields = line.split('\t').collect::<Vec<_>>();
        column_count = column_count.max(fields.len());
        if column_widths.len() < fields.len() {
            column_widths.resize(fields.len(), 180.0);
        }
        for (index, field) in fields.iter().enumerate() {
            let required = table_text_width_px(field, TABLE_DEFAULT_FONT_SIZE_PX, false)
                + TABLE_CELL_HORIZONTAL_PADDING
                + 2.0;
            column_widths[index] =
                column_widths[index].max(required.min(TABLE_AUTO_COLUMN_WIDTH_MAX));
        }
    }
    if row_count == 0 {
        return None;
    }
    column_widths.resize(column_count, 180.0);
    for (position, width) in column_widths.iter_mut().enumerate() {
        let index = u32::try_from(position).unwrap_or(u32::MAX);
        if let Some(override_width) = column_overrides.get(&(page.page_number, index)) {
            *width = clamp_table_column_width(*override_width);
        }
    }
    let mut row_heights = vec![24.0; row_count];
    for (position, height) in row_heights.iter_mut().enumerate() {
        let index = u32::try_from(position).unwrap_or(u32::MAX);
        if let Some(override_height) = row_overrides.get(&(page.page_number, index)) {
            *height = clamp_table_row_height(*override_height);
        }
    }
    Some(TableHitGrid {
        column_edges: table_axis_edges(TABLE_ROW_HEADER_WIDTH, &column_widths),
        row_edges: table_axis_edges(0.0, &row_heights),
        column_indices: (0..u32::try_from(column_count).unwrap_or(u32::MAX)).collect(),
        row_indices: (0..u32::try_from(row_count).unwrap_or(u32::MAX)).collect(),
        row_header_width: TABLE_ROW_HEADER_WIDTH,
        column_header_height: 0.0,
    })
}

fn table_axis_position(index: u32, origin: u32, length: usize) -> Option<usize> {
    index
        .checked_sub(origin)
        .and_then(|position| usize::try_from(position).ok())
        .filter(|position| *position < length)
}

fn table_axis_edges(start: f32, sizes: &[f32]) -> Vec<f32> {
    let mut edges = Vec::with_capacity(sizes.len() + 1);
    edges.push(start);
    let mut cursor = start;
    for size in sizes {
        cursor += *size;
        edges.push(cursor);
    }
    edges
}

fn ensure_table_span_size(
    sizes: &mut [f32],
    start: usize,
    span: usize,
    required: f32,
    maximum: f32,
) {
    let end = start.saturating_add(span.max(1)).min(sizes.len());
    if start >= end {
        return;
    }
    let current = sizes[start..end].iter().sum::<f32>();
    if current >= required {
        return;
    }
    let last = end - 1;
    let allowed = (maximum - sizes[last]).max(0.0);
    sizes[last] += (required - current).min(allowed);
}

pub(crate) fn clamp_table_column_width(width: f32) -> f32 {
    if width.is_finite() {
        width.clamp(TABLE_MIN_COLUMN_WIDTH, TABLE_MAX_COLUMN_WIDTH)
    } else {
        TABLE_MIN_COLUMN_WIDTH
    }
}

pub(crate) fn clamp_table_row_height(height: f32) -> f32 {
    if height.is_finite() {
        height.clamp(TABLE_MIN_ROW_HEIGHT, TABLE_MAX_ROW_HEIGHT)
    } else {
        TABLE_MIN_ROW_HEIGHT
    }
}

fn table_cell_font_size(cell: &TableCell) -> f32 {
    cell.style()
        .font_size_px()
        .unwrap_or(TABLE_DEFAULT_FONT_SIZE_PX)
        .clamp(6.0, 96.0)
}

pub(crate) fn table_text_line_height(font_size_px: f32) -> f32 {
    font_size_px * TABLE_TEXT_LINE_HEIGHT
}

pub(crate) fn table_text_width_px(text: &str, font_size_px: f32, bold: bool) -> f32 {
    let width = text
        .split('\n')
        .map(|line| table_single_line_text_width_px(line, font_size_px))
        .fold(0.0_f32, f32::max);
    if bold { width * 1.04 } else { width }
}

fn table_single_line_text_width_px(line: &str, font_size_px: f32) -> f32 {
    line.chars().map(table_character_width_factor).sum::<f32>() * font_size_px
}

fn table_character_width_factor(character: char) -> f32 {
    if character.is_whitespace() {
        0.32
    } else if character.is_ascii_uppercase()
        || matches!(character, 'M' | 'W' | '@' | '#' | '%' | '&')
    {
        0.72
    } else if character.is_ascii() {
        0.58
    } else if table_is_wide_character(character) {
        1.0
    } else {
        0.9
    }
}

fn table_is_wide_character(character: char) -> bool {
    matches!(
        character as u32,
        0x1100..=0x115F
            | 0x2E80..=0xA4CF
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFE30..=0xFE6F
            | 0xFF00..=0xFF60
            | 0xFFE0..=0xFFE6
            | 0x1F300..=0x1FAFF
    )
}

fn table_wrapped_line_count(
    text: &str,
    available_width: f32,
    font_size_px: f32,
    bold: bool,
) -> usize {
    let bold_factor = if bold { 1.04 } else { 1.0 };
    text.split('\n')
        .map(|line| {
            let width = table_single_line_text_width_px(line, font_size_px) * bold_factor;
            if width <= available_width {
                1
            } else {
                (width / available_width).ceil().max(1.0) as usize
            }
        })
        .sum::<usize>()
        .max(1)
}

pub(crate) fn table_page_with_geometry(table: &TablePage, geometry: &TableHitGrid) -> TablePage {
    table
        .clone()
        .with_columns(
            table
                .columns()
                .iter()
                .enumerate()
                .filter_map(|(position, column)| {
                    geometry
                        .column_width_at(position)
                        .map(|width| TableColumn::new(column.index(), width))
                })
                .collect(),
        )
        .with_rows(
            table
                .rows()
                .iter()
                .enumerate()
                .filter_map(|(position, row)| {
                    geometry
                        .row_height_at(position)
                        .map(|height| TableRow::new(row.index(), height))
                })
                .collect(),
        )
}

pub(crate) fn table_select_all(
    page: &DocumentPage,
    column_overrides: &BTreeMap<(u32, u32), f32>,
    row_overrides: &BTreeMap<(u32, u32), f32>,
) -> Option<TableSelection> {
    if let Some(table) = page.table.as_ref() {
        if table.rows().is_empty() || table.columns().is_empty() {
            return None;
        }
        return Some(TableSelection::all(table));
    }
    let grid = table_hit_grid(Some(page), column_overrides, row_overrides)?;
    grid.select_hit(TableHit::All)
}

pub(crate) fn expand_table_selection_for_merges(
    page: Option<&DocumentPage>,
    selection: TableSelection,
) -> TableSelection {
    let Some(table) = page.and_then(|page| page.table.as_ref()) else {
        return selection;
    };
    let mut output = selection;
    loop {
        let mut changed = false;
        for cell in table.cells() {
            let cell_end_row = cell.row().saturating_add(cell.row_span().saturating_sub(1));
            let cell_end_column = cell
                .column()
                .saturating_add(cell.column_span().saturating_sub(1));
            let overlaps = cell.row() <= output.last_row()
                && cell_end_row >= output.first_row()
                && cell.column() <= output.last_column()
                && cell_end_column >= output.first_column();
            if !overlaps {
                continue;
            }
            let first_row = output.first_row().min(cell.row());
            let last_row = output.last_row().max(cell_end_row);
            let first_column = output.first_column().min(cell.column());
            let last_column = output.last_column().max(cell_end_column);
            let expanded = TableSelection::between(first_row, first_column, last_row, last_column);
            if expanded != output {
                output = expanded;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    output
}

pub(crate) fn plain_table_clipboard(
    page: &DocumentPage,
    selection: Option<TableSelection>,
) -> Result<ClipboardTable, ClipboardError> {
    let rows = page.text.lines().take(4000).collect::<Vec<_>>();
    if rows.is_empty() {
        return Err(ClipboardError::EmptySelection);
    }
    let column_count = rows
        .iter()
        .map(|line| line.split('\t').count())
        .max()
        .unwrap_or(1)
        .max(1);
    let selection = selection.unwrap_or_else(|| {
        TableSelection::between(
            0,
            0,
            u32::try_from(rows.len() - 1).unwrap_or(0),
            u32::try_from(column_count - 1).unwrap_or(0),
        )
    });
    let first_row = usize::try_from(selection.first_row())
        .unwrap_or(0)
        .min(rows.len() - 1);
    let last_row = usize::try_from(selection.last_row())
        .unwrap_or(rows.len() - 1)
        .min(rows.len() - 1);
    let first_column = usize::try_from(selection.first_column())
        .unwrap_or(0)
        .min(column_count - 1);
    let last_column = usize::try_from(selection.last_column())
        .unwrap_or(column_count - 1)
        .min(column_count - 1);
    let row_count = last_row.saturating_sub(first_row).saturating_add(1);
    let column_count = last_column.saturating_sub(first_column).saturating_add(1);
    let columns = (0..column_count)
        .map(|index| TableColumn::new(index as u32, 180.0))
        .collect::<Vec<_>>();
    let row_layout = (0..row_count)
        .map(|index| TableRow::new(index as u32, 24.0))
        .collect::<Vec<_>>();
    let mut cells = Vec::new();
    for relative_row in 0..row_count {
        let line = rows[first_row + relative_row];
        let fields = line.split('\t').collect::<Vec<_>>();
        for relative_column in 0..column_count {
            let text = fields
                .get(first_column + relative_column)
                .copied()
                .unwrap_or_default();
            if text.is_empty() {
                continue;
            }
            cells.push(ClipboardTableCell::new(
                relative_row as u32,
                relative_column as u32,
                text,
                TableCellKind::Text,
                TableCellStyle::default(),
            ));
        }
    }
    Ok(ClipboardTable::new(None)
        .with_columns(columns)
        .with_rows(row_layout)
        .with_cells(cells))
}

#[cfg(test)]
mod tests {
    use super::*;
    use find_plus_core::PageSource;

    fn page(width: f32, height: f32) -> DocumentPage {
        DocumentPage {
            page_number: 1,
            width,
            height,
            text: String::new(),
            source: PageSource::Converted,
            table: None,
        }
    }

    #[test]
    fn table_geometry_auto_fits_text_and_applies_resize_overrides() {
        let table = TablePage::new("Sheet")
            .with_columns(vec![TableColumn::new(0, 48.0), TableColumn::new(1, 48.0)])
            .with_rows(vec![TableRow::new(0, 17.0)])
            .with_cells(vec![
                TableCell::new(
                    0,
                    0,
                    "EXCELNEEDLE",
                    TableCellKind::Text,
                    TableCellStyle::default().with_font_size_px(14.67),
                ),
                TableCell::new(
                    0,
                    1,
                    "local spreadsheet search",
                    TableCellKind::Text,
                    TableCellStyle::default(),
                ),
            ]);
        let mut document_page = page(1200.0, 800.0);
        document_page.table = Some(table);

        let geometry = table_hit_grid(Some(&document_page), &BTreeMap::new(), &BTreeMap::new())
            .expect("table geometry");
        let first_width = geometry.column_width_at(0).expect("first column");
        let second_width = geometry.column_width_at(1).expect("second column");
        let row_height = geometry.row_height_at(0).expect("first row");
        assert!(first_width >= table_text_width_px("EXCELNEEDLE", 14.67, false));
        assert!(second_width >= table_text_width_px("local spreadsheet search", 14.0, false));
        assert!(row_height >= table_text_line_height(14.67));

        let mut column_overrides = BTreeMap::new();
        column_overrides.insert((1, 0), 240.0);
        let mut row_overrides = BTreeMap::new();
        row_overrides.insert((1, 0), 38.0);
        let resized = table_hit_grid(Some(&document_page), &column_overrides, &row_overrides)
            .expect("resized geometry");
        assert!((resized.column_width_at(0).expect("column") - 240.0).abs() < 0.01);
        assert!((resized.row_height_at(0).expect("row") - 38.0).abs() < 0.01);
        let clipboard_table =
            table_page_with_geometry(document_page.table.as_ref().expect("table"), &resized);
        assert!((clipboard_table.columns()[0].width_px() - 240.0).abs() < 0.01);
        assert!((clipboard_table.rows()[0].height_px() - 38.0).abs() < 0.01);
    }

    #[test]
    fn table_geometry_clamps_dragged_dimensions() {
        let table = TablePage::new("Sheet")
            .with_columns(vec![TableColumn::new(0, 80.0)])
            .with_rows(vec![TableRow::new(0, 24.0)])
            .with_cells(Vec::new());
        let mut document_page = page(1200.0, 800.0);
        document_page.table = Some(table);
        let mut column_overrides = BTreeMap::new();
        column_overrides.insert((1, 0), 1.0);
        let mut row_overrides = BTreeMap::new();
        row_overrides.insert((1, 0), 10_000.0);

        let geometry = table_hit_grid(Some(&document_page), &column_overrides, &row_overrides)
            .expect("clamped geometry");
        assert!(
            (geometry.column_width_at(0).expect("column") - TABLE_MIN_COLUMN_WIDTH).abs() < 0.01
        );
        assert!((geometry.row_height_at(0).expect("row") - TABLE_MAX_ROW_HEIGHT).abs() < 0.01);
    }

    #[test]
    fn table_match_cell_maps_multiline_offsets_and_repeated_matches() {
        let table = TablePage::new("Sheet")
            .with_columns(vec![
                TableColumn::new(0, 80.0),
                TableColumn::new(1, 80.0),
                TableColumn::new(2, 120.0),
            ])
            .with_rows(vec![
                TableRow::new(0, 24.0),
                TableRow::new(1, 24.0),
                TableRow::new(2, 24.0),
            ])
            .with_cells(vec![
                TableCell::new(
                    0,
                    0,
                    "first\nmulti-line\ncell",
                    TableCellKind::Text,
                    TableCellStyle::default(),
                ),
                TableCell::new(
                    0,
                    2,
                    "UNIQUEMARK early",
                    TableCellKind::Text,
                    TableCellStyle::default(),
                ),
                TableCell::new(
                    2,
                    2,
                    "UNIQUEMARK late",
                    TableCellKind::Text,
                    TableCellStyle::default(),
                ),
            ]);
        let mut document_page = page(1200.0, 800.0);
        document_page.table = Some(table);
        let geometry = table_hit_grid(Some(&document_page), &BTreeMap::new(), &BTreeMap::new())
            .expect("table geometry");
        let table = document_page.table.as_ref().expect("table");

        // Reconstruct the row-major text layout used by the spreadsheet scanner.
        let text = "first\nmulti-line\ncell\t\tUNIQUEMARK early\n\t\t\n\t\tUNIQUEMARK late\n";
        let first = text.find("UNIQUEMARK").expect("first match") as u64;
        let second = text.rfind("UNIQUEMARK").expect("second match") as u64;
        assert_eq!(
            structured_table_match_cell(table, &geometry, first, first + 10),
            Some((0, 2))
        );
        assert_eq!(
            structured_table_match_cell(table, &geometry, second, second + 10),
            Some((2, 2))
        );
    }
}
