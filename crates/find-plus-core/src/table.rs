//! Structured, read-only spreadsheet data for styled table previews.

/// An RGBA color with channels in display order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RgbaColor {
    red: u8,
    green: u8,
    blue: u8,
    alpha: u8,
}

impl RgbaColor {
    /// Creates a color from RGBA channels.
    pub const fn new(red: u8, green: u8, blue: u8, alpha: u8) -> Self {
        Self {
            red,
            green,
            blue,
            alpha,
        }
    }

    /// Creates an opaque color from RGB channels.
    pub const fn rgb(red: u8, green: u8, blue: u8) -> Self {
        Self::new(red, green, blue, 255)
    }

    /// Returns the red channel.
    pub const fn red(self) -> u8 {
        self.red
    }

    /// Returns the green channel.
    pub const fn green(self) -> u8 {
        self.green
    }

    /// Returns the blue channel.
    pub const fn blue(self) -> u8 {
        self.blue
    }

    /// Returns the alpha channel.
    pub const fn alpha(self) -> u8 {
        self.alpha
    }

    /// Returns all channels as RGBA bytes.
    pub const fn channels(self) -> [u8; 4] {
        [self.red, self.green, self.blue, self.alpha]
    }

    /// Returns whether the color has no saturation and is black or white.
    pub const fn is_neutral(self) -> bool {
        self.red == self.green && self.green == self.blue
    }
}

/// Horizontal text alignment in a spreadsheet cell.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TableHorizontalAlignment {
    /// Use the spreadsheet default for the value kind.
    #[default]
    General,
    /// Align to the leading edge.
    Left,
    /// Align to the center.
    Center,
    /// Align to the trailing edge.
    Right,
    /// Justify wrapped text.
    Justify,
    /// Distribute wrapped text.
    Distributed,
}

/// Vertical text alignment in a spreadsheet cell.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TableVerticalAlignment {
    /// Align to the top edge.
    Top,
    /// Align to the vertical center.
    Center,
    /// Align to the bottom edge.
    #[default]
    Bottom,
    /// Justify wrapped text vertically.
    Justify,
    /// Distribute wrapped text vertically.
    Distributed,
}

/// One visible side of a cell border.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TableBorder {
    color: RgbaColor,
    width_px: f32,
    style: TableBorderStyle,
}

/// The stroke pattern used by one visible side of a cell border.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TableBorderStyle {
    /// A continuous line.
    #[default]
    Solid,
    /// A dashed line.
    Dashed,
    /// A dotted line.
    Dotted,
    /// Two parallel lines.
    Double,
}

impl TableBorder {
    /// Creates a solid cell border.
    pub const fn new(color: RgbaColor, width_px: f32) -> Self {
        Self {
            color,
            width_px,
            style: TableBorderStyle::Solid,
        }
    }

    /// Sets the border stroke pattern.
    pub const fn with_style(mut self, style: TableBorderStyle) -> Self {
        self.style = style;
        self
    }

    /// Returns the border color.
    pub const fn color(self) -> RgbaColor {
        self.color
    }

    /// Returns the border width in logical pixels.
    pub const fn width_px(self) -> f32 {
        self.width_px
    }

    /// Returns the border stroke pattern.
    pub const fn style(self) -> TableBorderStyle {
        self.style
    }
}

/// Four directional borders for a spreadsheet cell.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TableBorders {
    left: Option<TableBorder>,
    right: Option<TableBorder>,
    top: Option<TableBorder>,
    bottom: Option<TableBorder>,
}

impl TableBorders {
    /// Creates directional cell borders.
    pub const fn new(
        left: Option<TableBorder>,
        right: Option<TableBorder>,
        top: Option<TableBorder>,
        bottom: Option<TableBorder>,
    ) -> Self {
        Self {
            left,
            right,
            top,
            bottom,
        }
    }

    /// Returns the left border.
    pub const fn left(self) -> Option<TableBorder> {
        self.left
    }

    /// Returns the right border.
    pub const fn right(self) -> Option<TableBorder> {
        self.right
    }

    /// Returns the top border.
    pub const fn top(self) -> Option<TableBorder> {
        self.top
    }

    /// Returns the bottom border.
    pub const fn bottom(self) -> Option<TableBorder> {
        self.bottom
    }

    /// Returns whether all four sides are empty.
    pub const fn is_empty(self) -> bool {
        self.left.is_none() && self.right.is_none() && self.top.is_none() && self.bottom.is_none()
    }
}

/// Visual properties applied to one spreadsheet cell.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TableCellStyle {
    fill: Option<RgbaColor>,
    text_color: Option<RgbaColor>,
    font_family: Option<String>,
    font_size_px: Option<f32>,
    number_format: Option<String>,
    bold: bool,
    italic: bool,
    underline: bool,
    strikethrough: bool,
    horizontal_alignment: TableHorizontalAlignment,
    vertical_alignment: TableVerticalAlignment,
    wrap_text: bool,
    borders: TableBorders,
}

impl TableCellStyle {
    /// Sets the cell fill color.
    pub fn with_fill(mut self, color: RgbaColor) -> Self {
        self.fill = Some(color);
        self
    }

    /// Sets the text color.
    pub fn with_text_color(mut self, color: RgbaColor) -> Self {
        self.text_color = Some(color);
        self
    }

    /// Sets the source font family.
    pub fn with_font_family(mut self, family: impl Into<String>) -> Self {
        let family = family.into();
        if !family.trim().is_empty() {
            self.font_family = Some(family);
        }
        self
    }

    /// Sets the font size in logical pixels.
    pub fn with_font_size_px(mut self, size: f32) -> Self {
        self.font_size_px = Some(size.max(1.0));
        self
    }

    /// Sets the source number format code.
    pub fn with_number_format(mut self, format: impl Into<String>) -> Self {
        let format = format.into();
        if !format.trim().is_empty() {
            self.number_format = Some(format);
        }
        self
    }

    /// Enables bold text.
    pub const fn with_bold(mut self) -> Self {
        self.bold = true;
        self
    }

    /// Enables italic text.
    pub const fn with_italic(mut self) -> Self {
        self.italic = true;
        self
    }

    /// Enables underlining.
    pub const fn with_underline(mut self) -> Self {
        self.underline = true;
        self
    }

    /// Enables strikethrough.
    pub const fn with_strikethrough(mut self) -> Self {
        self.strikethrough = true;
        self
    }

    /// Sets horizontal text alignment.
    pub const fn with_horizontal_alignment(mut self, alignment: TableHorizontalAlignment) -> Self {
        self.horizontal_alignment = alignment;
        self
    }

    /// Sets vertical text alignment.
    pub const fn with_vertical_alignment(mut self, alignment: TableVerticalAlignment) -> Self {
        self.vertical_alignment = alignment;
        self
    }

    /// Enables text wrapping.
    pub const fn with_wrap_text(mut self) -> Self {
        self.wrap_text = true;
        self
    }

    /// Sets all directional borders.
    pub const fn with_borders(mut self, borders: TableBorders) -> Self {
        self.borders = borders;
        self
    }

    /// Returns the cell fill color.
    pub const fn fill(&self) -> Option<RgbaColor> {
        self.fill
    }

    /// Returns the text color.
    pub const fn text_color(&self) -> Option<RgbaColor> {
        self.text_color
    }

    /// Returns the source font family.
    pub fn font_family(&self) -> Option<&str> {
        self.font_family.as_deref()
    }

    /// Returns the font size in logical pixels.
    pub const fn font_size_px(&self) -> Option<f32> {
        self.font_size_px
    }

    /// Returns the source number format code.
    pub fn number_format(&self) -> Option<&str> {
        self.number_format.as_deref()
    }

    /// Returns whether the text is bold.
    pub const fn is_bold(&self) -> bool {
        self.bold
    }

    /// Returns whether the text is italic.
    pub const fn is_italic(&self) -> bool {
        self.italic
    }

    /// Returns whether the text is underlined.
    pub const fn is_underlined(&self) -> bool {
        self.underline
    }

    /// Returns whether the text is struck through.
    pub const fn is_struck_through(&self) -> bool {
        self.strikethrough
    }

    /// Returns horizontal text alignment.
    pub const fn horizontal_alignment(&self) -> TableHorizontalAlignment {
        self.horizontal_alignment
    }

    /// Returns vertical text alignment.
    pub const fn vertical_alignment(&self) -> TableVerticalAlignment {
        self.vertical_alignment
    }

    /// Returns whether text wrapping is enabled.
    pub const fn wraps_text(&self) -> bool {
        self.wrap_text
    }

    /// Returns directional borders.
    pub const fn borders(&self) -> TableBorders {
        self.borders
    }
}

/// The semantic kind of a spreadsheet value.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TableCellKind {
    /// Text or an unknown scalar.
    #[default]
    Text,
    /// A numeric value.
    Number,
    /// A boolean value.
    Boolean,
    /// A spreadsheet error value.
    Error,
    /// A date or time value.
    Date,
}

/// One non-empty or visibly styled cell in a worksheet.
#[derive(Debug, Clone, PartialEq)]
pub struct TableCell {
    row: u32,
    column: u32,
    row_span: u32,
    column_span: u32,
    text: String,
    kind: TableCellKind,
    style: TableCellStyle,
}

impl TableCell {
    /// Creates a cell at an absolute zero-based worksheet coordinate.
    pub fn new(
        row: u32,
        column: u32,
        text: impl Into<String>,
        kind: TableCellKind,
        style: TableCellStyle,
    ) -> Self {
        Self {
            row,
            column,
            row_span: 1,
            column_span: 1,
            text: text.into(),
            kind,
            style,
        }
    }

    /// Sets the merged row and column spans.
    pub fn with_span(mut self, row_span: u32, column_span: u32) -> Self {
        self.row_span = row_span.max(1);
        self.column_span = column_span.max(1);
        self
    }

    /// Returns the absolute zero-based row index.
    pub const fn row(&self) -> u32 {
        self.row
    }

    /// Returns the absolute zero-based column index.
    pub const fn column(&self) -> u32 {
        self.column
    }

    /// Returns the merged row span.
    pub const fn row_span(&self) -> u32 {
        self.row_span
    }

    /// Returns the merged column span.
    pub const fn column_span(&self) -> u32 {
        self.column_span
    }

    /// Returns the formatted display text.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Returns the semantic value kind.
    pub const fn kind(&self) -> TableCellKind {
        self.kind
    }

    /// Returns the cell style.
    pub const fn style(&self) -> &TableCellStyle {
        &self.style
    }
}

/// Width and absolute index of one worksheet column.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TableColumn {
    index: u32,
    width_px: f32,
}

impl TableColumn {
    /// Creates a column.
    pub const fn new(index: u32, width_px: f32) -> Self {
        Self { index, width_px }
    }

    /// Returns the absolute zero-based column index.
    pub const fn index(self) -> u32 {
        self.index
    }

    /// Returns the column width in logical pixels.
    pub const fn width_px(self) -> f32 {
        self.width_px
    }
}

/// Height and absolute index of one worksheet row.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TableRow {
    index: u32,
    height_px: f32,
}

impl TableRow {
    /// Creates a row.
    pub const fn new(index: u32, height_px: f32) -> Self {
        Self { index, height_px }
    }

    /// Returns the absolute zero-based row index.
    pub const fn index(self) -> u32 {
        self.index
    }

    /// Returns the row height in logical pixels.
    pub const fn height_px(self) -> f32 {
        self.height_px
    }
}

/// A structured worksheet used by the styled table viewer.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TablePage {
    name: String,
    origin_row: u32,
    origin_column: u32,
    columns: Vec<TableColumn>,
    rows: Vec<TableRow>,
    cells: Vec<TableCell>,
}

impl TablePage {
    /// Creates an empty worksheet with a display name.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }

    /// Sets the absolute top-left origin of the captured range.
    pub fn with_origin(mut self, row: u32, column: u32) -> Self {
        self.origin_row = row;
        self.origin_column = column;
        self
    }

    /// Sets the worksheet columns.
    pub fn with_columns(mut self, columns: Vec<TableColumn>) -> Self {
        self.columns = columns;
        self
    }

    /// Sets the worksheet rows.
    pub fn with_rows(mut self, rows: Vec<TableRow>) -> Self {
        self.rows = rows;
        self
    }

    /// Sets the captured cells.
    pub fn with_cells(mut self, cells: Vec<TableCell>) -> Self {
        self.cells = cells;
        self
    }

    /// Returns the worksheet name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns the absolute zero-based top row.
    pub const fn origin_row(&self) -> u32 {
        self.origin_row
    }

    /// Returns the absolute zero-based left column.
    pub const fn origin_column(&self) -> u32 {
        self.origin_column
    }

    /// Returns the captured columns.
    pub fn columns(&self) -> &[TableColumn] {
        &self.columns
    }

    /// Returns the captured rows.
    pub fn rows(&self) -> &[TableRow] {
        &self.rows
    }

    /// Returns the captured cells.
    pub fn cells(&self) -> &[TableCell] {
        &self.cells
    }
}
