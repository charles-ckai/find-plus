//! Cross-application rich clipboard payloads.
//!
//! The model separates semantic content from the operating-system clipboard.
//! Serializers emit the standard interchange formats understood by Word,
//! Excel, and PowerPoint: UTF-8 HTML, RTF, TSV, PNG, and SVG.

mod html;
mod rtf;
mod svg;

use std::collections::{BTreeMap, BTreeSet};
use std::io::Cursor;

use image::{ImageEncoder, ImageFormat};
use thiserror::Error;

use crate::table::{RgbaColor, TableCellKind, TableCellStyle, TableColumn, TablePage, TableRow};

/// Errors produced while preparing a rich clipboard payload.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ClipboardError {
    /// The image dimensions have a zero edge.
    #[error("clipboard image dimensions must be non-zero")]
    EmptyImage,
    /// The RGBA buffer does not match its declared dimensions.
    #[error("clipboard image has {actual} byte(s), expected {expected} for {width}x{height} RGBA")]
    InvalidImageLength {
        /// Declared width.
        width: u32,
        /// Declared height.
        height: u32,
        /// Expected byte length.
        expected: usize,
        /// Actual byte length.
        actual: usize,
    },
    /// PNG encoding failed.
    #[error("could not encode clipboard image: {0}")]
    ImageEncoding(String),
    /// The caller asked to copy no content.
    #[error("there is no selected content to copy")]
    EmptySelection,
}

/// The primary payload represented by a clipboard bundle.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ClipboardContentKind {
    /// One or more styled text runs.
    Text,
    /// A structured table accepted by Word, Excel, and PowerPoint.
    Table,
    /// A bitmap pasted as a picture object.
    Image,
    /// One or more vector shapes pasted as editable vector graphics.
    Shape,
    /// A selection mixing text, tables, images, or shapes.
    #[default]
    Mixed,
}

/// A clipboard image with both encoded PNG and RGBA representations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipboardImage {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
    png: Vec<u8>,
}

impl ClipboardImage {
    /// Creates a clipboard image from tightly packed RGBA pixels.
    pub fn from_rgba(width: u32, height: u32, rgba: Vec<u8>) -> Result<Self, ClipboardError> {
        if width == 0 || height == 0 {
            return Err(ClipboardError::EmptyImage);
        }
        let expected = usize::try_from(width)
            .ok()
            .and_then(|width| {
                usize::try_from(height)
                    .ok()
                    .and_then(|height| width.checked_mul(height))
            })
            .and_then(|pixels| pixels.checked_mul(4))
            .ok_or(ClipboardError::EmptyImage)?;
        if rgba.len() != expected {
            return Err(ClipboardError::InvalidImageLength {
                width,
                height,
                expected,
                actual: rgba.len(),
            });
        }
        let mut png = Cursor::new(Vec::new());
        image::codecs::png::PngEncoder::new(&mut png)
            .write_image(&rgba, width, height, image::ExtendedColorType::Rgba8)
            .map_err(|error| ClipboardError::ImageEncoding(error.to_string()))?;
        Ok(Self {
            width,
            height,
            rgba,
            png: png.into_inner(),
        })
    }

    /// Decodes PNG bytes into a clipboard image.
    pub fn from_png_bytes(bytes: &[u8]) -> Result<Self, ClipboardError> {
        let image = image::load_from_memory_with_format(bytes, ImageFormat::Png)
            .map_err(|error| ClipboardError::ImageEncoding(error.to_string()))?
            .into_rgba8();
        let (width, height) = image.dimensions();
        Self::from_rgba(width, height, image.into_raw())
    }

    /// Returns the image width.
    pub const fn width(&self) -> u32 {
        self.width
    }

    /// Returns the image height.
    pub const fn height(&self) -> u32 {
        self.height
    }

    /// Returns tightly packed RGBA pixels.
    pub fn rgba(&self) -> &[u8] {
        &self.rgba
    }

    /// Returns the PNG encoding.
    pub fn png_bytes(&self) -> &[u8] {
        &self.png
    }

    /// Returns a cropped image in pixel coordinates.
    pub fn cropped(&self, x: u32, y: u32, width: u32, height: u32) -> Result<Self, ClipboardError> {
        let x = x.min(self.width);
        let y = y.min(self.height);
        let width = width.min(self.width.saturating_sub(x));
        let height = height.min(self.height.saturating_sub(y));
        if width == 0 || height == 0 {
            return Err(ClipboardError::EmptyImage);
        }
        let stride = usize::try_from(self.width)
            .ok()
            .and_then(|value| value.checked_mul(4))
            .ok_or(ClipboardError::EmptyImage)?;
        let row_bytes = usize::try_from(width)
            .ok()
            .and_then(|value| value.checked_mul(4))
            .ok_or(ClipboardError::EmptyImage)?;
        let mut output = Vec::with_capacity(row_bytes.saturating_mul(height as usize));
        for row in 0..height {
            let start = usize::try_from(y + row)
                .ok()
                .and_then(|row| row.checked_mul(stride))
                .and_then(|start| start.checked_add(usize::try_from(x).ok()?.checked_mul(4)?))
                .ok_or(ClipboardError::EmptyImage)?;
            let end = start
                .checked_add(row_bytes)
                .ok_or(ClipboardError::EmptyImage)?;
            output.extend_from_slice(&self.rgba[start..end]);
        }
        Self::from_rgba(width, height, output)
    }
}

/// Horizontal alignment for a rich-text paragraph.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ClipboardTextAlignment {
    /// Leading edge.
    #[default]
    Left,
    /// Center.
    Center,
    /// Trailing edge.
    Right,
    /// Both edges.
    Justify,
}

/// One uniformly styled run of text.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ClipboardTextRun {
    text: String,
    font_family: Option<String>,
    font_size_pt: Option<f32>,
    color: Option<RgbaColor>,
    background: Option<RgbaColor>,
    bold: bool,
    italic: bool,
    underline: bool,
    strikethrough: bool,
    href: Option<String>,
}

impl ClipboardTextRun {
    /// Creates a plain text run.
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }

    /// Sets the font family.
    pub fn with_font_family(mut self, family: impl Into<String>) -> Self {
        let family = family.into();
        if !family.trim().is_empty() {
            self.font_family = Some(family);
        }
        self
    }

    /// Sets the font size in points.
    pub fn with_font_size_pt(mut self, size: f32) -> Self {
        if size.is_finite() && size > 0.0 {
            self.font_size_pt = Some(size);
        }
        self
    }

    /// Sets the text color.
    pub const fn color(mut self, color: RgbaColor) -> Self {
        self.color = Some(color);
        self
    }

    /// Sets the text background color.
    pub const fn background(mut self, color: RgbaColor) -> Self {
        self.background = Some(color);
        self
    }

    /// Enables bold text.
    pub const fn bold(mut self) -> Self {
        self.bold = true;
        self
    }

    /// Enables italic text.
    pub const fn italic(mut self) -> Self {
        self.italic = true;
        self
    }

    /// Enables underline.
    pub const fn underline(mut self) -> Self {
        self.underline = true;
        self
    }

    /// Enables strikethrough.
    pub const fn strikethrough(mut self) -> Self {
        self.strikethrough = true;
        self
    }

    /// Sets the destination URL.
    pub fn href(mut self, href: impl Into<String>) -> Self {
        let href = href.into();
        if !href.trim().is_empty() {
            self.href = Some(href);
        }
        self
    }

    /// Returns the run text.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Returns the font family.
    pub fn font_family(&self) -> Option<&str> {
        self.font_family.as_deref()
    }

    /// Returns the font size in points.
    pub const fn font_size_pt(&self) -> Option<f32> {
        self.font_size_pt
    }

    /// Returns the text color.
    pub const fn text_color(&self) -> Option<RgbaColor> {
        self.color
    }

    /// Returns the background color.
    pub const fn background_color(&self) -> Option<RgbaColor> {
        self.background
    }

    /// Returns whether the run is bold.
    pub const fn is_bold(&self) -> bool {
        self.bold
    }

    /// Returns whether the run is italic.
    pub const fn is_italic(&self) -> bool {
        self.italic
    }

    /// Returns whether the run is underlined.
    pub const fn is_underlined(&self) -> bool {
        self.underline
    }

    /// Returns whether the run is struck through.
    pub const fn is_struck_through(&self) -> bool {
        self.strikethrough
    }

    /// Returns the destination URL.
    pub fn href_value(&self) -> Option<&str> {
        self.href.as_deref()
    }
}

/// One rich-text paragraph.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ClipboardTextParagraph {
    runs: Vec<ClipboardTextRun>,
    alignment: ClipboardTextAlignment,
    space_before_pt: f32,
    space_after_pt: f32,
}

impl ClipboardTextParagraph {
    /// Creates a paragraph from runs.
    pub fn new(runs: impl IntoIterator<Item = ClipboardTextRun>) -> Self {
        Self {
            runs: runs.into_iter().collect(),
            ..Self::default()
        }
    }

    /// Creates a paragraph from one plain string.
    pub fn plain(text: impl Into<String>) -> Self {
        Self::new([ClipboardTextRun::new(text)])
    }

    /// Sets horizontal alignment.
    pub const fn alignment(mut self, alignment: ClipboardTextAlignment) -> Self {
        self.alignment = alignment;
        self
    }

    /// Sets the space before the paragraph in points.
    pub fn space_before_pt(mut self, points: f32) -> Self {
        if points.is_finite() {
            self.space_before_pt = points.max(0.0);
        }
        self
    }

    /// Sets the space after the paragraph in points.
    pub fn space_after_pt(mut self, points: f32) -> Self {
        if points.is_finite() {
            self.space_after_pt = points.max(0.0);
        }
        self
    }

    /// Returns the runs.
    pub fn runs(&self) -> &[ClipboardTextRun] {
        &self.runs
    }

    /// Returns the horizontal alignment.
    pub const fn horizontal_alignment(&self) -> ClipboardTextAlignment {
        self.alignment
    }

    /// Returns the space before the paragraph in points.
    pub const fn space_before(&self) -> f32 {
        self.space_before_pt
    }

    /// Returns the space after the paragraph in points.
    pub const fn space_after(&self) -> f32 {
        self.space_after_pt
    }

    /// Returns the concatenated plain text.
    pub fn plain_text(&self) -> String {
        let mut output = String::new();
        for run in &self.runs {
            output.push_str(run.text());
        }
        output
    }
}

/// A rich-text body containing one or more paragraphs.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ClipboardTextBody {
    paragraphs: Vec<ClipboardTextParagraph>,
}

impl ClipboardTextBody {
    /// Creates a body from paragraphs.
    pub fn new(paragraphs: impl IntoIterator<Item = ClipboardTextParagraph>) -> Self {
        Self {
            paragraphs: paragraphs.into_iter().collect(),
        }
    }

    /// Creates one paragraph per line, preserving empty lines.
    pub fn plain(text: &str) -> Self {
        Self::new(
            text.split('\n')
                .map(|line| ClipboardTextParagraph::plain(line.trim_end_matches('\r'))),
        )
    }

    /// Creates a single-run body with an explicit font family and point size.
    pub fn styled(text: &str, font_family: &str, font_size_pt: f32) -> Self {
        Self::new(text.split('\n').map(|line| {
            ClipboardTextParagraph::new([ClipboardTextRun::new(line.trim_end_matches('\r'))
                .with_font_family(font_family)
                .with_font_size_pt(font_size_pt)])
        }))
    }

    /// Returns the paragraphs.
    pub fn paragraphs(&self) -> &[ClipboardTextParagraph] {
        &self.paragraphs
    }

    /// Returns true when no paragraph contains visible text.
    pub fn is_empty(&self) -> bool {
        self.paragraphs
            .iter()
            .all(|paragraph| paragraph.runs().iter().all(|run| run.text().is_empty()))
    }

    /// Returns paragraphs joined by line feeds.
    pub fn plain_text(&self) -> String {
        let mut output = String::new();
        for (index, paragraph) in self.paragraphs.iter().enumerate() {
            if index > 0 {
                output.push('\n');
            }
            output.push_str(&paragraph.plain_text());
        }
        output
    }
}

/// A solid color or linear gradient fill.
#[derive(Debug, Clone, PartialEq)]
pub enum ClipboardPaint {
    /// A solid color.
    Solid(RgbaColor),
    /// A linear gradient.
    LinearGradient {
        /// Direction in degrees.
        angle_deg: Option<f32>,
        /// Ordered color stops in the range 0..=1.
        stops: Vec<ClipboardGradientStop>,
    },
}

/// One color stop in a gradient paint.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClipboardGradientStop {
    position: f32,
    color: RgbaColor,
}

impl ClipboardGradientStop {
    /// Creates a gradient stop.
    pub fn new(position: f32, color: RgbaColor) -> Self {
        Self {
            position: position.clamp(0.0, 1.0),
            color,
        }
    }

    /// Returns the normalized position.
    pub const fn position(self) -> f32 {
        self.position
    }

    /// Returns the color.
    pub const fn color(self) -> RgbaColor {
        self.color
    }
}

/// A shape outline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClipboardStroke {
    color: RgbaColor,
    width: f32,
    dashed: bool,
}

impl ClipboardStroke {
    /// Creates a solid outline.
    pub fn new(color: RgbaColor, width: f32) -> Self {
        Self {
            color,
            width: width.max(0.0),
            dashed: false,
        }
    }

    /// Enables a dashed outline.
    pub const fn dashed(mut self) -> Self {
        self.dashed = true;
        self
    }

    /// Returns the outline color.
    pub const fn color(self) -> RgbaColor {
        self.color
    }

    /// Returns the outline width.
    pub const fn width(self) -> f32 {
        self.width
    }

    /// Returns whether the outline is dashed.
    pub const fn is_dashed(self) -> bool {
        self.dashed
    }
}

/// A vector shape copied as an editable graphic.
#[derive(Debug, Clone, PartialEq)]
pub struct ClipboardShape {
    name: Option<String>,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    path: String,
    fill: Option<ClipboardPaint>,
    stroke: Option<ClipboardStroke>,
    text: Option<ClipboardTextBody>,
    rotation_deg: f32,
    flip_horizontal: bool,
    flip_vertical: bool,
}

impl ClipboardShape {
    /// Creates a shape with an SVG path in local coordinates.
    pub fn new(x: f32, y: f32, width: f32, height: f32, path: impl Into<String>) -> Self {
        Self {
            name: None,
            x,
            y,
            width: width.max(1.0),
            height: height.max(1.0),
            path: path.into(),
            fill: None,
            stroke: None,
            text: None,
            rotation_deg: 0.0,
            flip_horizontal: false,
            flip_vertical: false,
        }
    }

    /// Sets the accessible shape name.
    pub fn name(mut self, name: impl Into<String>) -> Self {
        let name = name.into();
        if !name.trim().is_empty() {
            self.name = Some(name);
        }
        self
    }

    /// Sets the shape fill.
    pub fn fill(mut self, fill: ClipboardPaint) -> Self {
        self.fill = Some(fill);
        self
    }

    /// Sets the shape outline.
    pub const fn stroke(mut self, stroke: ClipboardStroke) -> Self {
        self.stroke = Some(stroke);
        self
    }

    /// Sets editable text rendered inside the shape.
    pub fn text(mut self, text: ClipboardTextBody) -> Self {
        self.text = Some(text);
        self
    }

    /// Sets the rotation in degrees.
    pub fn rotation_deg(mut self, degrees: f32) -> Self {
        if degrees.is_finite() {
            self.rotation_deg = degrees;
        }
        self
    }

    /// Flips the shape horizontally.
    pub const fn flip_horizontal(mut self) -> Self {
        self.flip_horizontal = true;
        self
    }

    /// Flips the shape vertically.
    pub const fn flip_vertical(mut self) -> Self {
        self.flip_vertical = true;
        self
    }

    /// Returns the shape name.
    pub fn name_value(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// Returns the horizontal position.
    pub const fn x(&self) -> f32 {
        self.x
    }

    /// Returns the vertical position.
    pub const fn y(&self) -> f32 {
        self.y
    }

    /// Returns the width.
    pub const fn width(&self) -> f32 {
        self.width
    }

    /// Returns the height.
    pub const fn height(&self) -> f32 {
        self.height
    }

    /// Returns the SVG path in local coordinates.
    pub fn path(&self) -> &str {
        &self.path
    }

    /// Returns the fill.
    pub const fn fill_paint(&self) -> Option<&ClipboardPaint> {
        self.fill.as_ref()
    }

    /// Returns the outline.
    pub const fn stroke_style(&self) -> Option<ClipboardStroke> {
        self.stroke
    }

    /// Returns editable shape text.
    pub const fn text_body(&self) -> Option<&ClipboardTextBody> {
        self.text.as_ref()
    }

    /// Returns the rotation in degrees.
    pub const fn rotation(&self) -> f32 {
        self.rotation_deg
    }

    /// Returns whether the shape is flipped horizontally.
    pub const fn is_flipped_horizontally(&self) -> bool {
        self.flip_horizontal
    }

    /// Returns whether the shape is flipped vertically.
    pub const fn is_flipped_vertically(&self) -> bool {
        self.flip_vertical
    }
}

/// One cell inside a clipboard table.
#[derive(Debug, Clone, PartialEq)]
pub struct ClipboardTableCell {
    row: u32,
    column: u32,
    row_span: u32,
    column_span: u32,
    text: String,
    rich_text: Option<ClipboardTextBody>,
    kind: TableCellKind,
    style: TableCellStyle,
}

impl ClipboardTableCell {
    /// Creates a table cell at a table-relative coordinate.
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
            rich_text: None,
            kind,
            style,
        }
    }

    /// Sets merged spans.
    pub const fn with_span(mut self, row_span: u32, column_span: u32) -> Self {
        self.row_span = if row_span == 0 { 1 } else { row_span };
        self.column_span = if column_span == 0 { 1 } else { column_span };
        self
    }

    /// Sets runtime formatting for the cell text.
    pub fn with_rich_text(mut self, body: ClipboardTextBody) -> Self {
        self.rich_text = Some(body);
        self
    }

    /// Returns the table-relative row.
    pub const fn row(&self) -> u32 {
        self.row
    }

    /// Returns the table-relative column.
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

    /// Returns the display text.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Returns rich text runs when the source provides them.
    pub const fn rich_text(&self) -> Option<&ClipboardTextBody> {
        self.rich_text.as_ref()
    }

    /// Returns the semantic value kind.
    pub const fn kind(&self) -> TableCellKind {
        self.kind
    }

    /// Returns the cell style.
    pub const fn style(&self) -> &TableCellStyle {
        &self.style
    }

    /// Returns the text or rich-text content as plain text.
    pub fn plain_text(&self) -> String {
        self.rich_text
            .as_ref()
            .map(ClipboardTextBody::plain_text)
            .unwrap_or_else(|| self.text.clone())
    }
}

/// A rectangular selection in absolute worksheet coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableSelection {
    first_row: u32,
    first_column: u32,
    last_row: u32,
    last_column: u32,
}

impl TableSelection {
    /// Creates a normalized selection spanning two corners.
    pub fn between(first_row: u32, first_column: u32, last_row: u32, last_column: u32) -> Self {
        Self {
            first_row: first_row.min(last_row),
            first_column: first_column.min(last_column),
            last_row: first_row.max(last_row),
            last_column: first_column.max(last_column),
        }
    }

    /// Selects every captured row and column in a table.
    pub fn all(table: &TablePage) -> Self {
        let first_row = table
            .rows()
            .iter()
            .map(|row| row.index())
            .min()
            .unwrap_or(table.origin_row());
        let last_row = table
            .rows()
            .iter()
            .map(|row| row.index())
            .max()
            .unwrap_or(first_row);
        let first_column = table
            .columns()
            .iter()
            .map(|column| column.index())
            .min()
            .unwrap_or(table.origin_column());
        let last_column = table
            .columns()
            .iter()
            .map(|column| column.index())
            .max()
            .unwrap_or(first_column);
        Self::between(first_row, first_column, last_row, last_column)
    }

    /// Returns the first selected row.
    pub const fn first_row(self) -> u32 {
        self.first_row
    }

    /// Returns the first selected column.
    pub const fn first_column(self) -> u32 {
        self.first_column
    }

    /// Returns the last selected row.
    pub const fn last_row(self) -> u32 {
        self.last_row
    }

    /// Returns the last selected column.
    pub const fn last_column(self) -> u32 {
        self.last_column
    }
}

/// A structured table ready for rich clipboard serialization.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ClipboardTable {
    name: Option<String>,
    columns: Vec<TableColumn>,
    rows: Vec<TableRow>,
    cells: Vec<ClipboardTableCell>,
}

impl ClipboardTable {
    /// Creates an empty table.
    pub fn new(name: Option<String>) -> Self {
        Self {
            name,
            ..Self::default()
        }
    }

    /// Replaces the columns.
    pub fn with_columns(mut self, columns: impl IntoIterator<Item = TableColumn>) -> Self {
        self.columns = columns.into_iter().collect();
        self
    }

    /// Replaces the rows.
    pub fn with_rows(mut self, rows: impl IntoIterator<Item = TableRow>) -> Self {
        self.rows = rows.into_iter().collect();
        self
    }

    /// Replaces the cells.
    pub fn with_cells(mut self, cells: impl IntoIterator<Item = ClipboardTableCell>) -> Self {
        self.cells = cells.into_iter().collect();
        self
    }

    /// Extracts a styled, rectangular selection from a worksheet table.
    pub fn from_table_page(table: &TablePage, selection: TableSelection) -> Self {
        let columns = table
            .columns()
            .iter()
            .copied()
            .filter(|column| {
                column.index() >= selection.first_column && column.index() <= selection.last_column
            })
            .collect::<Vec<_>>();
        let rows = table
            .rows()
            .iter()
            .copied()
            .filter(|row| row.index() >= selection.first_row && row.index() <= selection.last_row)
            .collect::<Vec<_>>();
        if columns.is_empty() || rows.is_empty() {
            return Self::new(Some(table.name().to_owned()));
        }
        let row_positions = rows
            .iter()
            .enumerate()
            .map(|(position, row)| (row.index(), u32::try_from(position).unwrap_or(u32::MAX)))
            .collect::<BTreeMap<_, _>>();
        let column_positions = columns
            .iter()
            .enumerate()
            .map(|(position, column)| (column.index(), u32::try_from(position).unwrap_or(u32::MAX)))
            .collect::<BTreeMap<_, _>>();

        let mut provided = BTreeMap::<(u32, u32), ClipboardTableCell>::new();
        let mut covered = BTreeSet::<(u32, u32)>::new();
        for cell in table.cells() {
            let cell_row_end = cell.row().saturating_add(cell.row_span().saturating_sub(1));
            let cell_column_end = cell
                .column()
                .saturating_add(cell.column_span().saturating_sub(1));
            if cell_row_end < selection.first_row
                || cell.row() > selection.last_row
                || cell_column_end < selection.first_column
                || cell.column() > selection.last_column
            {
                continue;
            }
            let start_row = cell.row().max(selection.first_row);
            let start_column = cell.column().max(selection.first_column);
            let end_row = cell_row_end.min(selection.last_row);
            let end_column = cell_column_end.min(selection.last_column);
            let Some(&relative_row) = row_positions.get(&start_row) else {
                continue;
            };
            let Some(&relative_column) = column_positions.get(&start_column) else {
                continue;
            };
            let row_span = end_row.saturating_sub(start_row).saturating_add(1);
            let column_span = end_column.saturating_sub(start_column).saturating_add(1);
            let output = ClipboardTableCell::new(
                relative_row,
                relative_column,
                cell.text(),
                cell.kind(),
                cell.style().clone(),
            )
            .with_span(row_span, column_span);
            provided.insert((relative_row, relative_column), output);
            for row in relative_row..relative_row.saturating_add(row_span) {
                for column in relative_column..relative_column.saturating_add(column_span) {
                    if (row, column) != (relative_row, relative_column) {
                        covered.insert((row, column));
                    }
                }
            }
        }
        let row_count = u32::try_from(rows.len()).unwrap_or(u32::MAX);
        let column_count = u32::try_from(columns.len()).unwrap_or(u32::MAX);
        for row in 0..row_count {
            for column in 0..column_count {
                if covered.contains(&(row, column)) || provided.contains_key(&(row, column)) {
                    continue;
                }
                provided.insert(
                    (row, column),
                    ClipboardTableCell::new(
                        row,
                        column,
                        String::new(),
                        TableCellKind::Text,
                        TableCellStyle::default(),
                    ),
                );
            }
        }
        Self::new(Some(table.name().to_owned()))
            .with_columns(columns)
            .with_rows(rows)
            .with_cells(provided.into_values())
    }

    /// Returns the sheet name.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// Returns the table columns.
    pub fn columns(&self) -> &[TableColumn] {
        &self.columns
    }

    /// Returns the table rows.
    pub fn rows(&self) -> &[TableRow] {
        &self.rows
    }

    /// Returns the cells in deterministic row-major order.
    pub fn cells(&self) -> &[ClipboardTableCell] {
        &self.cells
    }

    /// Returns true when the table has no selectable grid.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty() || self.columns.is_empty()
    }

    /// Serializes the selected grid as spreadsheet-compatible TSV.
    pub fn plain_text(&self) -> String {
        let anchors = self
            .cells
            .iter()
            .map(|cell| ((cell.row(), cell.column()), cell))
            .collect::<BTreeMap<_, _>>();
        let mut lines = Vec::with_capacity(self.rows.len());
        for row in 0..u32::try_from(self.rows.len()).unwrap_or(u32::MAX) {
            let mut fields = Vec::with_capacity(self.columns.len());
            for column in 0..u32::try_from(self.columns.len()).unwrap_or(u32::MAX) {
                let text = anchors
                    .get(&(row, column))
                    .map(|cell| cell.plain_text())
                    .unwrap_or_default();
                fields.push(tsv_escape(&text));
            }
            lines.push(fields.join("\t"));
        }
        lines.join("\r\n")
    }

    fn grid(&self) -> Vec<Vec<Option<&ClipboardTableCell>>> {
        let row_count = self.rows.len();
        let column_count = self.columns.len();
        let mut grid = vec![vec![None; column_count]; row_count];
        for cell in &self.cells {
            let row = cell.row() as usize;
            let column = cell.column() as usize;
            if row >= row_count || column >= column_count {
                continue;
            }
            for row_offset in 0..cell.row_span() as usize {
                for column_offset in 0..cell.column_span() as usize {
                    let target_row = row + row_offset;
                    let target_column = column + column_offset;
                    if let Some(slot) = grid
                        .get_mut(target_row)
                        .and_then(|row| row.get_mut(target_column))
                    {
                        *slot = Some(cell);
                    }
                }
            }
        }
        grid
    }
}

/// A semantic part included in a multi-object clipboard selection.
#[derive(Debug, Clone, PartialEq)]
pub enum ClipboardPart {
    /// Rich text.
    Text(ClipboardTextBody),
    /// A structured table.
    Table(ClipboardTable),
    /// A vector shape.
    Shape(ClipboardShape),
}

/// A multi-format payload ready for the system clipboard.
#[derive(Debug, Clone, PartialEq)]
pub struct ClipboardBundle {
    kind: ClipboardContentKind,
    plain_text: String,
    html: String,
    rtf: String,
    svg: Option<String>,
    image: Option<ClipboardImage>,
}

impl ClipboardBundle {
    /// Creates a rich-text bundle.
    pub fn text(text: &str, monospace: bool) -> Self {
        let font_family = if monospace { "Consolas" } else { "Calibri" };
        let body = ClipboardTextBody::styled(text, font_family, 11.0);
        Self::from_text_body(body)
    }

    /// Creates a rich-text bundle from a structured body.
    pub fn from_text_body(body: ClipboardTextBody) -> Self {
        let plain_text = body.plain_text();
        let html = html::render_text_body(&body);
        let rtf = rtf::render_text_body(&body);
        Self {
            kind: ClipboardContentKind::Text,
            plain_text,
            html,
            rtf,
            svg: None,
            image: None,
        }
    }

    /// Creates a rich table bundle.
    pub fn from_table(table: &ClipboardTable) -> Result<Self, ClipboardError> {
        if table.is_empty() {
            return Err(ClipboardError::EmptySelection);
        }
        Ok(Self {
            kind: ClipboardContentKind::Table,
            plain_text: table.plain_text(),
            html: html::render_table(table),
            rtf: rtf::render_table(table),
            svg: None,
            image: None,
        })
    }

    /// Creates a bitmap bundle.
    pub fn from_image(image: ClipboardImage) -> Self {
        Self {
            kind: ClipboardContentKind::Image,
            plain_text: String::new(),
            html: String::new(),
            rtf: String::new(),
            svg: None,
            image: Some(image),
        }
    }

    /// Creates a vector clipboard bundle from standalone SVG markup.
    pub fn from_svg(svg: impl Into<String>) -> Self {
        Self {
            kind: ClipboardContentKind::Shape,
            plain_text: String::new(),
            html: String::new(),
            rtf: String::new(),
            svg: Some(svg.into()),
            image: None,
        }
    }

    /// Creates a vector-shape bundle with an optional bitmap fallback.
    pub fn from_shapes(
        shapes: &[ClipboardShape],
        image: Option<ClipboardImage>,
    ) -> Result<Self, ClipboardError> {
        if shapes.is_empty() {
            return Err(ClipboardError::EmptySelection);
        }
        let plain_text = shapes
            .iter()
            .filter_map(|shape| shape.text_body().map(ClipboardTextBody::plain_text))
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        let svg = Some(svg::render_document(shapes));
        let html = html::render_shapes(shapes);
        let paragraphs = shapes
            .iter()
            .filter_map(|shape| shape.text_body())
            .flat_map(|body| body.paragraphs().iter().cloned())
            .collect::<Vec<_>>();
        let rtf = if paragraphs.is_empty() {
            String::new()
        } else {
            rtf::render_text_body(&ClipboardTextBody::new(paragraphs))
        };
        Ok(Self {
            kind: ClipboardContentKind::Shape,
            plain_text,
            html,
            rtf,
            svg,
            image,
        })
    }

    /// Creates a mixed-object bundle.
    pub fn from_parts(
        parts: &[ClipboardPart],
        image: Option<ClipboardImage>,
    ) -> Result<Self, ClipboardError> {
        if parts.is_empty() {
            return image
                .map(Self::from_image)
                .ok_or(ClipboardError::EmptySelection);
        }
        if parts.len() == 1 {
            return match &parts[0] {
                ClipboardPart::Text(body) => {
                    let mut bundle = Self::from_text_body(body.clone());
                    bundle.image = image;
                    Ok(bundle)
                }
                ClipboardPart::Table(table) => {
                    let mut bundle = Self::from_table(table)?;
                    bundle.image = image;
                    Ok(bundle)
                }
                ClipboardPart::Shape(shape) => {
                    let mut bundle = Self::from_shapes(std::slice::from_ref(shape), image)?;
                    bundle.kind = ClipboardContentKind::Shape;
                    Ok(bundle)
                }
            };
        }
        let only_shapes = parts
            .iter()
            .all(|part| matches!(part, ClipboardPart::Shape(_)));
        if only_shapes {
            let shapes = parts
                .iter()
                .filter_map(|part| match part {
                    ClipboardPart::Shape(shape) => Some(shape.clone()),
                    _ => None,
                })
                .collect::<Vec<_>>();
            return Self::from_shapes(&shapes, image);
        }
        let plain_text = parts
            .iter()
            .map(part_plain_text)
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n");
        let html = parts
            .iter()
            .map(html::render_part)
            .collect::<Vec<_>>()
            .join("");
        let shapes = parts
            .iter()
            .filter_map(|part| match part {
                ClipboardPart::Shape(shape) => Some(shape.clone()),
                _ => None,
            })
            .collect::<Vec<_>>();
        let svg = (!shapes.is_empty()).then(|| svg::render_document(&shapes));
        let rtf = parts.iter().map(rtf::render_part).collect::<String>();
        Ok(Self {
            kind: if parts
                .iter()
                .all(|part| matches!(part, ClipboardPart::Table(_)))
            {
                ClipboardContentKind::Table
            } else if parts
                .iter()
                .all(|part| matches!(part, ClipboardPart::Text(_)))
            {
                ClipboardContentKind::Text
            } else {
                ClipboardContentKind::Mixed
            },
            plain_text,
            html,
            rtf,
            svg,
            image,
        })
    }

    /// Returns the primary semantic kind.
    pub const fn kind(&self) -> ClipboardContentKind {
        self.kind
    }

    /// Returns plain-text fallback content.
    pub fn plain_text(&self) -> &str {
        &self.plain_text
    }

    /// Returns an HTML fragment suitable for Word, Excel, and PowerPoint.
    pub fn html_fragment(&self) -> &str {
        &self.html
    }

    /// Returns a complete UTF-8 HTML document.
    pub fn html_document(&self) -> String {
        html::document(&self.html)
    }

    /// Returns a Windows CF_HTML payload with exact byte offsets.
    pub fn cf_html(&self) -> Option<String> {
        (!self.html.is_empty()).then(|| html::cf_html(&self.html))
    }

    /// Returns RTF source accepted by Word and most Office text surfaces.
    pub fn rtf(&self) -> &str {
        &self.rtf
    }

    /// Returns an SVG document for vector selections.
    pub fn svg(&self) -> Option<&str> {
        self.svg.as_deref()
    }

    /// Returns a bitmap fallback or image payload.
    pub const fn image(&self) -> Option<&ClipboardImage> {
        self.image.as_ref()
    }
}

fn part_plain_text(part: &ClipboardPart) -> String {
    match part {
        ClipboardPart::Text(body) => body.plain_text(),
        ClipboardPart::Table(table) => table.plain_text(),
        ClipboardPart::Shape(shape) => shape
            .text_body()
            .map(ClipboardTextBody::plain_text)
            .unwrap_or_default(),
    }
}

fn tsv_escape(value: &str) -> String {
    if value.contains(['\t', '\r', '\n', '"']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_semantic_part_keeps_bitmap_fallback_for_composite_selection() {
        let bitmap = ClipboardImage::from_rgba(2, 2, vec![255; 16]).expect("bitmap");
        let text = ClipboardTextBody::styled("Caption", "Calibri", 11.0);
        let bundle =
            ClipboardBundle::from_parts(&[ClipboardPart::Text(text)], Some(bitmap.clone()))
                .expect("mixed bundle");

        assert_eq!(bundle.kind(), ClipboardContentKind::Text);
        assert_eq!(bundle.plain_text(), "Caption");
        assert_eq!(bundle.image(), Some(&bitmap));
        assert!(bundle.html_fragment().contains("Caption"));
    }
}
