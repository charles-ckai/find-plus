//! Selectable page-object models shared by PDF, Word, and PowerPoint viewers.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::ops::Range;

use betteroffice_pptx::{
    DisplayTextParagraph as PptTextParagraph, DisplayTextRun as PptTextRun,
    GradientStop as PptGradientStop, GradientType as PptGradientType, Paint as PptPaint,
    Presentation, Primitive, Stroke as PptStroke, SurfaceDisplayList, TextAlign, TextAnchor,
};
use ooxml_drawingml::GeometryPathCommand;
use pdfium_render::prelude::{
    PdfAction, PdfColor, PdfFontWeight, PdfLink, PdfPage, PdfPageAnnotationCommon,
    PdfPageObjectCommon, PdfPageObjectsCommon, PdfPathFillMode, PdfPathSegmentType,
    PdfPathSegments,
};

use crate::clipboard::{
    ClipboardBundle, ClipboardError, ClipboardImage, ClipboardPaint, ClipboardPart, ClipboardShape,
    ClipboardStroke, ClipboardTable, ClipboardTableCell, ClipboardTextAlignment, ClipboardTextBody,
    ClipboardTextParagraph, ClipboardTextRun,
};
use crate::table::{
    RgbaColor, TableBorder, TableBorders, TableCellKind, TableCellStyle, TableColumn,
    TableHorizontalAlignment, TableRow, TableVerticalAlignment,
};

const MAX_BITMAP_PIXELS: u64 = 40_000_000;

/// A normalized page-object rectangle with its origin at the top-left.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PageObjectBounds {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

impl PageObjectBounds {
    /// Creates a normalized rectangle clamped to the page.
    pub fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        let x = finite_or_zero(x).clamp(0.0, 1.0);
        let y = finite_or_zero(y).clamp(0.0, 1.0);
        let width = finite_or_zero(width).clamp(0.0, 1.0 - x);
        let height = finite_or_zero(height).clamp(0.0, 1.0 - y);
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// Returns the normalized left edge.
    pub const fn x(self) -> f32 {
        self.x
    }

    /// Returns the normalized top edge.
    pub const fn y(self) -> f32 {
        self.y
    }

    /// Returns the normalized width.
    pub const fn width(self) -> f32 {
        self.width
    }

    /// Returns the normalized height.
    pub const fn height(self) -> f32 {
        self.height
    }

    /// Returns whether the rectangle has a positive area.
    pub fn is_visible(self) -> bool {
        self.width > 0.0005 && self.height > 0.0005
    }

    /// Returns whether a normalized point lies inside this rectangle.
    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= self.x && x <= self.x + self.width && y >= self.y && y <= self.y + self.height
    }

    /// Returns whether two normalized rectangles overlap.
    pub fn intersects(self, other: Self) -> bool {
        self.x < other.x + other.width
            && self.x + self.width > other.x
            && self.y < other.y + other.height
            && self.y + self.height > other.y
    }

    /// Returns the smallest rectangle containing both inputs.
    pub fn union(self, other: Self) -> Self {
        let left = self.x.min(other.x);
        let top = self.y.min(other.y);
        let right = (self.x + self.width).max(other.x + other.width);
        let bottom = (self.y + self.height).max(other.y + other.height);
        Self::new(left, top, right - left, bottom - top)
    }
}

/// The visible kind of a selectable page object.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageObjectKind {
    /// Editable text.
    Text,
    /// A structured table.
    Table,
    /// A bitmap picture.
    Image,
    /// A vector shape.
    Shape,
    /// A chart or other complex graphic with a bitmap/vector fallback.
    Chart,
    /// A placeholder or annotation that is selected as a complete object.
    Annotation,
    /// A composite or vendor-specific object copied through its rendered crop.
    Complex,
}

/// The rich content carried by a selectable page object.
#[derive(Debug, Clone, PartialEq)]
pub enum PageObjectContent {
    /// Rich text runs.
    Text(ClipboardTextBody),
    /// A styled table.
    Table(ClipboardTable),
    /// A vector shape.
    Shape(ClipboardShape),
    /// An image object; its pixels may live on [`PageObject::bitmap`].
    Image,
    /// A complex object copied through the rendered page crop.
    Fallback,
}

/// One selectable object on a rendered page.
#[derive(Debug, Clone, PartialEq)]
pub struct PageObject {
    id: String,
    kind: PageObjectKind,
    bounds: PageObjectBounds,
    label: Option<String>,
    content: PageObjectContent,
    bitmap: Option<ClipboardImage>,
}

impl PageObject {
    /// Creates a selectable page object.
    pub fn new(
        id: impl Into<String>,
        kind: PageObjectKind,
        bounds: PageObjectBounds,
        content: PageObjectContent,
    ) -> Self {
        Self {
            id: id.into(),
            kind,
            bounds,
            label: None,
            content,
            bitmap: None,
        }
    }

    /// Sets an alternative-text label.
    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        let label = label.into();
        if !label.trim().is_empty() {
            self.label = Some(label);
        }
        self
    }

    /// Sets an extracted bitmap.
    pub fn with_bitmap(mut self, bitmap: ClipboardImage) -> Self {
        self.bitmap = Some(bitmap);
        self
    }

    /// Returns the stable page-local object identifier.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Returns the object kind.
    pub const fn kind(&self) -> PageObjectKind {
        self.kind
    }

    /// Returns the normalized bounds.
    pub const fn bounds(&self) -> PageObjectBounds {
        self.bounds
    }

    /// Returns alternative text or the source object name.
    pub fn label(&self) -> Option<&str> {
        self.label.as_deref()
    }

    /// Returns the rich content.
    pub const fn content(&self) -> &PageObjectContent {
        &self.content
    }

    /// Returns the extracted bitmap when the source provided one.
    pub const fn bitmap(&self) -> Option<&ClipboardImage> {
        self.bitmap.as_ref()
    }
}

/// One selectable character or ligature positioned on a rendered page.
#[derive(Debug, Clone, PartialEq)]
pub struct PageTextGlyph {
    text: char,
    bounds: PageObjectBounds,
}

impl PageTextGlyph {
    /// Creates a positioned text glyph.
    pub const fn new(text: char, bounds: PageObjectBounds) -> Self {
        Self { text, bounds }
    }

    /// Returns the Unicode character or ligature.
    pub const fn text(&self) -> char {
        self.text
    }

    /// Returns the normalized glyph bounds.
    pub const fn bounds(&self) -> PageObjectBounds {
        self.bounds
    }
}

/// One visual line in a page's selectable text layer.
#[derive(Debug, Clone, PartialEq)]
pub struct PageTextLine {
    glyph_start: usize,
    glyph_end: usize,
    bounds: PageObjectBounds,
    text: String,
}

impl PageTextLine {
    fn new(glyph_start: usize, glyph_end: usize, bounds: PageObjectBounds, text: String) -> Self {
        Self {
            glyph_start,
            glyph_end,
            bounds,
            text,
        }
    }

    /// Returns the half-open glyph range covered by this line.
    pub fn glyph_range(&self) -> Range<usize> {
        self.glyph_start..self.glyph_end
    }

    /// Returns the normalized visual bounds of the line.
    pub const fn bounds(&self) -> PageObjectBounds {
        self.bounds
    }

    /// Returns the line text without its terminating newline.
    pub fn text(&self) -> &str {
        &self.text
    }
}

/// The destination of a clickable page link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageLinkTarget {
    /// A one-based page in the current document.
    Page(u32),
    /// A target that should be opened outside the document viewer.
    Uri(String),
}

/// A clickable link region on a rendered page.
#[derive(Debug, Clone, PartialEq)]
pub struct PageLink {
    bounds: PageObjectBounds,
    target: PageLinkTarget,
}

impl PageLink {
    /// Creates a clickable link region.
    pub const fn new(bounds: PageObjectBounds, target: PageLinkTarget) -> Self {
        Self { bounds, target }
    }

    /// Returns the normalized clickable bounds.
    pub const fn bounds(&self) -> PageObjectBounds {
        self.bounds
    }

    /// Returns the link destination.
    pub const fn target(&self) -> &PageLinkTarget {
        &self.target
    }
}

/// Selectable objects for one rendered page.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PageObjectPage {
    page_number: u32,
    width: f32,
    height: f32,
    objects: Vec<PageObject>,
    text_glyphs: Vec<PageTextGlyph>,
    text_lines: Vec<PageTextLine>,
    links: Vec<PageLink>,
}

impl PageObjectPage {
    /// Creates an empty page-object collection.
    pub fn new(page_number: u32, width: f32, height: f32) -> Self {
        Self {
            page_number,
            width: width.max(1.0),
            height: height.max(1.0),
            objects: Vec::new(),
            text_glyphs: Vec::new(),
            text_lines: Vec::new(),
            links: Vec::new(),
        }
    }

    /// Replaces the selectable objects.
    pub fn with_objects(mut self, objects: impl IntoIterator<Item = PageObject>) -> Self {
        self.objects = objects.into_iter().collect();
        self
    }

    /// Replaces the positioned character layer used for text selection and highlighting.
    pub fn with_text_layer(
        mut self,
        glyphs: impl IntoIterator<Item = PageTextGlyph>,
        lines: impl IntoIterator<Item = PageTextLine>,
    ) -> Self {
        self.text_glyphs = glyphs.into_iter().collect();
        self.text_lines = lines.into_iter().collect();
        self
    }

    /// Replaces the clickable links on the page.
    pub fn with_links(mut self, links: impl IntoIterator<Item = PageLink>) -> Self {
        self.links = links.into_iter().collect();
        self
    }

    /// Returns the one-based page number.
    pub const fn page_number(&self) -> u32 {
        self.page_number
    }

    /// Returns the page width in source units.
    pub const fn width(&self) -> f32 {
        self.width
    }

    /// Returns the page height in source units.
    pub const fn height(&self) -> f32 {
        self.height
    }

    /// Returns the selectable objects in paint/z order.
    pub fn objects(&self) -> &[PageObject] {
        &self.objects
    }

    /// Returns positioned characters in reading order.
    pub fn text_glyphs(&self) -> &[PageTextGlyph] {
        &self.text_glyphs
    }

    /// Returns visual text lines that map back to glyph ranges.
    pub fn text_lines(&self) -> &[PageTextLine] {
        &self.text_lines
    }

    /// Returns clickable links in PDF annotation order.
    pub fn links(&self) -> &[PageLink] {
        &self.links
    }

    /// Returns the topmost link containing a normalized point.
    pub fn link_at(&self, x: f32, y: f32) -> Option<&PageLink> {
        self.links
            .iter()
            .rev()
            .find(|link| link.bounds().contains(x, y))
    }

    /// Returns the selected text for a half-open glyph range.
    pub fn selected_text(&self, selected: Range<usize>) -> String {
        let start = selected.start.min(self.text_glyphs.len());
        let end = selected.end.min(self.text_glyphs.len()).max(start);
        self.text_glyphs[start..end]
            .iter()
            .map(|glyph| glyph.text)
            .collect()
    }

    /// Returns whether the page contains any selectable objects.
    pub fn is_empty(&self) -> bool {
        self.objects.is_empty()
    }

    /// Builds a rich clipboard bundle for the selected object indexes.
    ///
    /// When `selected` is empty, the rendered page bitmap is copied as a whole.
    pub fn clipboard_bundle(
        &self,
        selected: &[usize],
        page_image: Option<&ClipboardImage>,
    ) -> Result<ClipboardBundle, ClipboardError> {
        let mut selected = selected.to_vec();
        selected.sort_unstable();
        selected.dedup();
        let objects = selected
            .iter()
            .filter_map(|index| self.objects.get(*index))
            .collect::<Vec<_>>();
        if objects.is_empty() {
            return page_image
                .cloned()
                .map(ClipboardBundle::from_image)
                .ok_or(ClipboardError::EmptySelection);
        }
        let bounds = objects
            .iter()
            .map(|object| object.bounds())
            .reduce(|left, right| left.union(right))
            .unwrap_or_default();
        let crop = page_image.and_then(|image| crop_normalized(image, bounds).ok());

        if objects.len() == 1 {
            let object = objects[0];
            return match object.content() {
                PageObjectContent::Text(body) if object.kind() == PageObjectKind::Annotation => {
                    ClipboardBundle::from_parts(&[ClipboardPart::Text(body.clone())], crop)
                }
                PageObjectContent::Text(body) => Ok(ClipboardBundle::from_text_body(body.clone())),
                PageObjectContent::Table(table) => ClipboardBundle::from_table(table),
                PageObjectContent::Shape(shape) => {
                    ClipboardBundle::from_shapes(std::slice::from_ref(shape), crop)
                }
                PageObjectContent::Image | PageObjectContent::Fallback => object
                    .bitmap()
                    .cloned()
                    .or(crop)
                    .map(ClipboardBundle::from_image)
                    .ok_or(ClipboardError::EmptySelection),
            };
        }

        let mut parts = Vec::new();
        let mut image_only = true;
        for object in &objects {
            match object.content() {
                PageObjectContent::Text(body) => {
                    image_only = false;
                    parts.push(ClipboardPart::Text(body.clone()));
                }
                PageObjectContent::Table(table) => {
                    image_only = false;
                    parts.push(ClipboardPart::Table(table.clone()));
                }
                PageObjectContent::Shape(shape) => {
                    image_only = false;
                    parts.push(ClipboardPart::Shape(shape.clone()));
                }
                PageObjectContent::Image | PageObjectContent::Fallback => {}
            }
        }
        if image_only {
            if objects.len() == 1
                && let Some(bitmap) = objects[0].bitmap().cloned()
            {
                return Ok(ClipboardBundle::from_image(bitmap));
            }
            return crop
                .map(ClipboardBundle::from_image)
                .ok_or(ClipboardError::EmptySelection);
        }
        ClipboardBundle::from_parts(&parts, crop)
    }
}

pub(crate) fn page_objects_from_pdf_page(
    page: &PdfPage<'_>,
    page_number: u32,
    anchor_pages: &BTreeMap<String, u32>,
) -> Result<PageObjectPage, String> {
    let page_width = page.width().value.max(1.0);
    let page_height = page.height().value.max(1.0);
    let mut objects = Vec::new();
    for (index, object) in page.objects().iter().enumerate() {
        let Ok(quad) = object.bounds() else {
            continue;
        };
        let rect = quad.to_rect();
        let bounds = normalized_pdf_rect(rect, page_width, page_height);
        if !bounds.is_visible() {
            continue;
        }
        let id = format!("pdf-object-{index}");
        if let Some(text_object) = object.as_text_object() {
            let text = text_object
                .text()
                .replace(crate::docx::BLANK_PARAGRAPH_MARKER, "");
            if text.trim().is_empty() {
                continue;
            }
            let font = text_object.font();
            let family = font_family_name(&font.name(), &font.family());
            let size_pt = text_object.scaled_font_size().value.clamp(1.0, 400.0);
            let bold =
                font.weight().ok().is_some_and(is_bold_font_weight) || font.is_bold_reenforced();
            let italic = font.is_italic();
            let color = object.fill_color().ok().map(pdf_color_to_rgba);
            let paragraphs = text
                .split('\n')
                .map(|line| {
                    let mut run = ClipboardTextRun::new(line.trim_end_matches('\r'))
                        .with_font_family(family.clone())
                        .with_font_size_pt(size_pt);
                    if let Some(color) = color {
                        run = run.color(color);
                    }
                    if bold {
                        run = run.bold();
                    }
                    if italic {
                        run = run.italic();
                    }
                    ClipboardTextParagraph::new([run])
                })
                .collect::<Vec<_>>();
            let body = ClipboardTextBody::new(paragraphs);
            let label = text
                .lines()
                .find(|line| !line.trim().is_empty())
                .map(|line| truncate_label(line.trim(), 80));
            let mut output = PageObject::new(
                id,
                PageObjectKind::Text,
                bounds,
                PageObjectContent::Text(body),
            );
            if let Some(label) = label {
                output = output.with_label(label);
            }
            objects.push(output);
        } else if let Some(image_object) = object.as_image_object() {
            let bitmap = image_object
                .get_raw_image()
                .ok()
                .and_then(dynamic_image_to_clipboard);
            let mut output =
                PageObject::new(id, PageObjectKind::Image, bounds, PageObjectContent::Image);
            if let Some(bitmap) = bitmap {
                output = output.with_bitmap(bitmap);
            }
            objects.push(output);
        } else if let Some(path_object) = object.as_path_object() {
            let shape_x = rect.left().value;
            let shape_y = page_height - rect.top().value;
            let shape_width = rect.width().value.max(0.01);
            let shape_height = rect.height().value.max(0.01);
            let path_data = pdf_path_to_svg(path_object.segments(), rect, page_height);
            if path_data.is_empty() {
                continue;
            }
            let fill = path_object
                .fill_mode()
                .ok()
                .filter(|mode| !matches!(mode, PdfPathFillMode::None))
                .and_then(|_| object.fill_color().ok())
                .filter(|color| color.alpha() > 0)
                .map(|color| ClipboardPaint::Solid(pdf_color_to_rgba(color)));
            let stroke = object
                .stroke_width()
                .ok()
                .zip(object.stroke_color().ok())
                .filter(|(width, color)| width.value > 0.05 && color.alpha() > 0)
                .map(|(width, color)| ClipboardStroke::new(pdf_color_to_rgba(color), width.value));
            let mut shape =
                ClipboardShape::new(shape_x, shape_y, shape_width, shape_height, path_data);
            if let Some(fill) = fill {
                shape = shape.fill(fill);
            }
            if let Some(stroke) = stroke {
                shape = shape.stroke(stroke);
            }
            objects.push(PageObject::new(
                id,
                PageObjectKind::Shape,
                bounds,
                PageObjectContent::Shape(shape),
            ));
        } else if let Some(form) = object.as_x_object_form_object() {
            let _ = form;
            objects.push(PageObject::new(
                id,
                PageObjectKind::Complex,
                bounds,
                PageObjectContent::Fallback,
            ));
        } else if object.as_shading_object().is_some() {
            objects.push(PageObject::new(
                id,
                PageObjectKind::Chart,
                bounds,
                PageObjectContent::Fallback,
            ));
        } else {
            objects.push(
                PageObject::new(
                    id,
                    PageObjectKind::Complex,
                    bounds,
                    PageObjectContent::Fallback,
                )
                .with_label(format!("{:?}", object.object_type())),
            );
        }
    }
    for (index, annotation) in page.annotations().iter().enumerate() {
        let Ok(rect) = annotation.bounds() else {
            continue;
        };
        let bounds = normalized_pdf_rect(rect, page_width, page_height);
        if !bounds.is_visible() {
            continue;
        }
        let id = format!("pdf-annotation-{index}");
        let contents = annotation.contents().unwrap_or_default();
        let label = format!("{:?}", annotation.annotation_type());
        if contents.trim().is_empty() {
            objects.push(
                PageObject::new(
                    id,
                    PageObjectKind::Annotation,
                    bounds,
                    PageObjectContent::Fallback,
                )
                .with_label(label),
            );
        } else {
            objects.push(
                PageObject::new(
                    id,
                    PageObjectKind::Annotation,
                    bounds,
                    PageObjectContent::Text(ClipboardTextBody::styled(&contents, "Calibri", 11.0)),
                )
                .with_label(label),
            );
        }
    }
    let (glyphs, lines) = pdf_text_layer(page, page_width, page_height);
    let links = pdf_page_links(page, page_width, page_height, anchor_pages);
    Ok(PageObjectPage::new(page_number, page_width, page_height)
        .with_objects(objects)
        .with_text_layer(glyphs, lines)
        .with_links(links))
}

fn pdf_page_links(
    page: &PdfPage<'_>,
    page_width: f32,
    page_height: f32,
    anchor_pages: &BTreeMap<String, u32>,
) -> Vec<PageLink> {
    page.links()
        .iter()
        .filter_map(|link| {
            let bounds = link
                .rect()
                .ok()
                .map(|rect| normalized_pdf_rect(rect, page_width, page_height))
                .filter(|bounds| bounds.is_visible())?;
            let target = pdf_link_target(&link, anchor_pages)?;
            Some(PageLink::new(bounds, target))
        })
        .collect()
}

fn pdf_link_target(
    link: &PdfLink<'_>,
    anchor_pages: &BTreeMap<String, u32>,
) -> Option<PageLinkTarget> {
    if let Some(page_index) = link
        .destination()
        .and_then(|destination| destination.page_index().ok())
    {
        return pdf_page_target(page_index);
    }
    match link.action()? {
        PdfAction::LocalDestination(action) => {
            let page_index = action.destination().ok()?.page_index().ok()?;
            pdf_page_target(page_index)
        }
        PdfAction::Uri(action) => {
            let uri = action.uri().ok()?;
            if let Some(anchor) = uri.strip_prefix('#') {
                anchor_pages
                    .get(anchor.trim())
                    .copied()
                    .map(PageLinkTarget::Page)
            } else {
                (!uri.trim().is_empty()).then_some(PageLinkTarget::Uri(uri))
            }
        }
        PdfAction::RemoteDestination(_)
        | PdfAction::EmbeddedDestination(_)
        | PdfAction::Launch(_)
        | PdfAction::Unsupported(_) => None,
    }
}

fn pdf_page_target(page_index: i32) -> Option<PageLinkTarget> {
    let page_index = page_index.checked_add(1)?;
    u32::try_from(page_index)
        .ok()
        .filter(|page| *page > 0)
        .map(PageLinkTarget::Page)
}

fn pdf_text_layer(
    page: &PdfPage<'_>,
    page_width: f32,
    page_height: f32,
) -> (Vec<PageTextGlyph>, Vec<PageTextLine>) {
    let Ok(text) = page.text() else {
        return (Vec::new(), Vec::new());
    };
    let mut glyphs = Vec::with_capacity(usize::try_from(text.len().max(0)).unwrap_or(0));
    let mut lines = Vec::new();
    let mut line_start = 0_usize;
    let mut line_bounds: Option<PageObjectBounds> = None;
    let mut line_text = String::new();

    for character in text.chars().iter() {
        let Some(value) = character.unicode_char() else {
            continue;
        };
        if value == '\0' || value == crate::docx::BLANK_PARAGRAPH_MARKER {
            continue;
        }
        let bounds = character
            .tight_bounds()
            .or_else(|_| character.loose_bounds())
            .ok()
            .map(|rect| normalized_pdf_rect(rect, page_width, page_height))
            .unwrap_or_default();
        let index = glyphs.len();
        glyphs.push(PageTextGlyph::new(value, bounds));
        if matches!(value, '\n' | '\r') {
            if index > line_start || !line_text.is_empty() {
                lines.push(PageTextLine::new(
                    line_start,
                    index,
                    line_bounds.unwrap_or_default(),
                    std::mem::take(&mut line_text),
                ));
            }
            line_start = index.saturating_add(1);
            line_bounds = None;
            continue;
        }
        line_text.push(value);
        if bounds.is_visible() {
            line_bounds = Some(match line_bounds {
                Some(current) => current.union(bounds),
                None => bounds,
            });
        }
    }
    if glyphs.len() > line_start || !line_text.is_empty() {
        lines.push(PageTextLine::new(
            line_start,
            glyphs.len(),
            line_bounds.unwrap_or_default(),
            line_text,
        ));
    }
    (glyphs, lines)
}

pub(crate) fn page_objects_from_pptx_slide(
    presentation: &Presentation,
    display_list: &SurfaceDisplayList,
    page_number: u32,
) -> PageObjectPage {
    let width = display_list.width.max(1.0);
    let height = display_list.height.max(1.0);
    let mut groups: Vec<PrimitiveGroup<'_>> = Vec::new();
    let mut group_indexes = HashMap::<String, usize>::new();
    for primitive in &display_list.primitives {
        let Some(info) = primitive_bounds(primitive) else {
            continue;
        };
        let key = info
            .shape_id
            .clone()
            .unwrap_or_else(|| format!("object-{}", info.object_id));
        let group_index = if info.shape_id.is_some() {
            if let Some(index) = group_indexes.get(&key).copied() {
                index
            } else {
                let index = groups.len();
                groups.push(PrimitiveGroup::new(key.clone()));
                group_indexes.insert(key, index);
                index
            }
        } else {
            let index = groups.len();
            groups.push(PrimitiveGroup::new(key));
            index
        };
        groups[group_index].push(primitive, info);
    }

    let objects = groups
        .into_iter()
        .filter_map(|group| {
            let bounds = PageObjectBounds::new(
                (group.min_x / width).max(0.0),
                (group.min_y / height).max(0.0),
                ((group.max_x - group.min_x) / width).max(0.0),
                ((group.max_y - group.min_y) / height).max(0.0),
            );
            if !bounds.is_visible() {
                return None;
            }
            let alt_text = group
                .shape_id
                .as_deref()
                .and_then(|shape_id| display_list.alt_text.get(shape_id));
            let label = group
                .label
                .clone()
                .or_else(|| alt_text.and_then(|text| text.title.clone()))
                .or_else(|| alt_text.and_then(|text| text.description.clone()));
            let id = group.shape_id.clone().unwrap_or_else(|| group.key.clone());

            if let Some(table_primitive) = group
                .primitives
                .iter()
                .copied()
                .find(|primitive| matches!(primitive, Primitive::Table { .. }))
            {
                let mut output = if let Some(table) = pptx_table_to_clipboard(table_primitive) {
                    PageObject::new(
                        id,
                        PageObjectKind::Table,
                        bounds,
                        PageObjectContent::Table(table),
                    )
                } else {
                    PageObject::new(
                        id,
                        PageObjectKind::Table,
                        bounds,
                        PageObjectContent::Fallback,
                    )
                };
                if let Some(label) = label {
                    output = output.with_label(label);
                }
                return Some(output);
            }

            if let Some(chart) = group
                .primitives
                .iter()
                .copied()
                .find(|primitive| matches!(primitive, Primitive::Chart { .. }))
            {
                let chart_label = primitive_label(chart).map(str::to_owned).or(label);
                let mut output = PageObject::new(
                    id,
                    PageObjectKind::Chart,
                    bounds,
                    PageObjectContent::Fallback,
                );
                if let Some(label) = chart_label {
                    output = output.with_label(label);
                }
                return Some(output);
            }

            if let Some(image_primitive) = group
                .primitives
                .iter()
                .copied()
                .find(|primitive| matches!(primitive, Primitive::Image { .. }))
            {
                let bitmap = match image_primitive {
                    Primitive::Image {
                        asset_id: Some(asset_id),
                        effects,
                        crop,
                        destination,
                        tile,
                        path,
                        stroke,
                        shadow,
                        transform,
                        ..
                    } if effects.is_empty()
                        && crop.is_whole()
                        && destination.is_none()
                        && tile.is_none()
                        && path.is_none()
                        && stroke.is_none()
                        && shadow.is_none()
                        && transform.rotation_deg.abs() < f32::EPSILON
                        && !transform.flip_h
                        && !transform.flip_v =>
                    {
                        pptx_asset_bitmap(presentation, asset_id)
                    }
                    _ => None,
                };
                let mut output =
                    PageObject::new(id, PageObjectKind::Image, bounds, PageObjectContent::Image);
                if let Some(label) =
                    label.or_else(|| primitive_label(image_primitive).map(str::to_owned))
                {
                    output = output.with_label(label);
                }
                if let Some(bitmap) = bitmap {
                    output = output.with_bitmap(bitmap);
                }
                return Some(output);
            }

            let text = pptx_group_text_body(&group.primitives);
            if let Some(shape_primitive) = group
                .primitives
                .iter()
                .copied()
                .find(|primitive| matches!(primitive, Primitive::Shape { .. }))
            {
                let mut output = if pptx_shape_round_trips(shape_primitive)
                    && let Some(shape) = pptx_shape(shape_primitive, text)
                {
                    PageObject::new(
                        id,
                        PageObjectKind::Shape,
                        bounds,
                        PageObjectContent::Shape(shape),
                    )
                } else {
                    PageObject::new(
                        id,
                        PageObjectKind::Shape,
                        bounds,
                        PageObjectContent::Fallback,
                    )
                };
                if let Some(label) =
                    label.or_else(|| primitive_label(shape_primitive).map(str::to_owned))
                {
                    output = output.with_label(label);
                }
                return Some(output);
            }

            if let Some(text) = text {
                let mut output = PageObject::new(
                    id,
                    PageObjectKind::Text,
                    bounds,
                    PageObjectContent::Text(text),
                );
                if let Some(label) = label {
                    output = output.with_label(label);
                }
                return Some(output);
            }
            if group
                .primitives
                .iter()
                .any(|primitive| matches!(primitive, Primitive::Placeholder { .. }))
            {
                let mut output = PageObject::new(
                    id,
                    PageObjectKind::Annotation,
                    bounds,
                    PageObjectContent::Fallback,
                );
                if let Some(label) = label {
                    output = output.with_label(label);
                }
                return Some(output);
            }
            let mut output = PageObject::new(
                id,
                PageObjectKind::Complex,
                bounds,
                PageObjectContent::Fallback,
            );
            if let Some(label) = label {
                output = output.with_label(label);
            }
            Some(output)
        })
        .collect::<Vec<_>>();
    let page = PageObjectPage::new(page_number, width, height).with_objects(objects);
    with_approximate_text_layer(page)
}

fn with_approximate_text_layer(mut page: PageObjectPage) -> PageObjectPage {
    let mut glyphs = Vec::new();
    let mut lines = Vec::new();
    for object in &page.objects {
        let text = match object.content() {
            PageObjectContent::Text(body) => Some(body),
            PageObjectContent::Shape(shape) => shape.text_body(),
            _ => None,
        };
        let Some(body) = text else {
            continue;
        };
        let raw = body.plain_text();
        let text_lines = raw
            .lines()
            .filter(|line| !line.trim().is_empty())
            .collect::<Vec<_>>();
        if text_lines.is_empty() {
            continue;
        }
        let bounds = object.bounds();
        let line_height = bounds.height() / text_lines.len() as f32;
        for (line_index, text_line) in text_lines.into_iter().enumerate() {
            let line_top = bounds.y() + line_height * line_index as f32;
            let line_bounds =
                PageObjectBounds::new(bounds.x(), line_top, bounds.width(), line_height);
            let weights = text_line
                .chars()
                .map(approximate_character_width)
                .collect::<Vec<_>>();
            let total_weight = weights.iter().sum::<f32>().max(1.0);
            let glyph_start = glyphs.len();
            let mut cursor = bounds.x();
            for (character, weight) in text_line.chars().zip(weights) {
                let width = bounds.width() * weight / total_weight;
                let glyph_bounds = PageObjectBounds::new(cursor, line_top, width, line_height);
                glyphs.push(PageTextGlyph::new(character, glyph_bounds));
                cursor += width;
            }
            let glyph_end = glyphs.len();
            lines.push(PageTextLine::new(
                glyph_start,
                glyph_end,
                line_bounds,
                text_line.to_owned(),
            ));
            glyphs.push(PageTextGlyph::new('\n', PageObjectBounds::default()));
        }
    }
    if !glyphs.is_empty() {
        page.text_glyphs = glyphs;
        page.text_lines = lines;
    }
    page
}

fn approximate_character_width(character: char) -> f32 {
    if character.is_whitespace() {
        0.35
    } else if (character as u32) >= 0x2E80 {
        1.0
    } else if character.is_ascii_uppercase() {
        0.72
    } else {
        0.58
    }
}

#[derive(Debug, Clone)]
struct PrimitiveInfo {
    shape_id: Option<String>,
    object_id: u32,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    label: Option<String>,
}

#[derive(Debug)]
struct PrimitiveGroup<'a> {
    key: String,
    shape_id: Option<String>,
    primitives: Vec<&'a Primitive>,
    min_x: f32,
    min_y: f32,
    max_x: f32,
    max_y: f32,
    label: Option<String>,
}

impl<'a> PrimitiveGroup<'a> {
    fn new(key: String) -> Self {
        Self {
            key,
            shape_id: None,
            primitives: Vec::new(),
            min_x: f32::INFINITY,
            min_y: f32::INFINITY,
            max_x: f32::NEG_INFINITY,
            max_y: f32::NEG_INFINITY,
            label: None,
        }
    }

    fn push(&mut self, primitive: &'a Primitive, info: PrimitiveInfo) {
        if self.shape_id.is_none() {
            self.shape_id = info.shape_id;
        }
        if self.label.is_none() {
            self.label = info.label;
        }
        self.min_x = self.min_x.min(info.x);
        self.min_y = self.min_y.min(info.y);
        self.max_x = self.max_x.max(info.x + info.width);
        self.max_y = self.max_y.max(info.y + info.height);
        self.primitives.push(primitive);
    }
}

fn primitive_bounds(primitive: &Primitive) -> Option<PrimitiveInfo> {
    let shape_id = primitive_shape_id(primitive).map(str::to_owned);
    let object_id = primitive_object_id(primitive);
    let (x, y, width, height) = primitive_rect(primitive)?;
    let label = primitive_label(primitive).map(str::to_owned);
    Some(PrimitiveInfo {
        shape_id,
        object_id,
        x,
        y,
        width,
        height,
        label,
    })
}

fn primitive_shape_id(primitive: &Primitive) -> Option<&str> {
    match primitive {
        Primitive::Shape { shape_id, .. }
        | Primitive::Image { shape_id, .. }
        | Primitive::TextBox { shape_id, .. }
        | Primitive::Placeholder { shape_id, .. }
        | Primitive::Chart { shape_id, .. }
        | Primitive::Table { shape_id, .. } => shape_id.as_deref(),
    }
}

fn primitive_object_id(primitive: &Primitive) -> u32 {
    match primitive {
        Primitive::Shape { object_id, .. }
        | Primitive::Image { object_id, .. }
        | Primitive::TextBox { object_id, .. }
        | Primitive::Placeholder { object_id, .. }
        | Primitive::Chart { object_id, .. }
        | Primitive::Table { object_id, .. } => *object_id,
    }
}

fn primitive_rect(primitive: &Primitive) -> Option<(f32, f32, f32, f32)> {
    match primitive {
        Primitive::Shape { x, y, w, h, .. }
        | Primitive::Image { x, y, w, h, .. }
        | Primitive::TextBox { x, y, w, h, .. }
        | Primitive::Placeholder { x, y, w, h, .. }
        | Primitive::Chart { x, y, w, h, .. }
        | Primitive::Table { x, y, w, h, .. } => Some((*x, *y, *w, *h)),
    }
}

fn primitive_label(primitive: &Primitive) -> Option<&str> {
    match primitive {
        Primitive::Shape { name, .. }
        | Primitive::Image { name, .. }
        | Primitive::Chart { name, .. }
        | Primitive::Table { name, .. } => (!name.is_empty()).then_some(name.as_str()),
        Primitive::Placeholder { name, label, .. } => (!name.is_empty())
            .then_some(name.as_str())
            .or(label.as_deref()),
        Primitive::TextBox { .. } => None,
    }
}

fn pptx_group_text_body(primitives: &[&Primitive]) -> Option<ClipboardTextBody> {
    let mut paragraphs = Vec::new();
    for primitive in primitives {
        let Primitive::TextBox {
            paragraphs: source,
            lines,
            ..
        } = primitive
        else {
            continue;
        };
        if !source.is_empty() {
            paragraphs.extend(source.iter().map(pptx_paragraph_to_clipboard));
        } else if !lines.is_empty() {
            paragraphs.extend(lines.iter().map(|line| {
                ClipboardTextParagraph::new(line.runs.iter().map(|run| {
                    let mut output = ClipboardTextRun::new(run.text.clone())
                        .with_font_family(run.font_family.clone())
                        .with_font_size_pt(run.font_size_px * 0.75);
                    if let Some(color) = parse_hex_color(&run.color) {
                        output = output.color(color);
                    }
                    if run.bold {
                        output = output.bold();
                    }
                    if run.italic {
                        output = output.italic();
                    }
                    if run.underline {
                        output = output.underline();
                    }
                    if run.strike.is_some() {
                        output = output.strikethrough();
                    }
                    output
                }))
            }));
        }
    }
    (!paragraphs.is_empty()).then(|| ClipboardTextBody::new(paragraphs))
}

fn pptx_paragraph_to_clipboard(paragraph: &PptTextParagraph) -> ClipboardTextParagraph {
    let runs = paragraph
        .runs
        .iter()
        .map(pptx_text_run_to_clipboard)
        .collect::<Vec<_>>();
    let mut output = ClipboardTextParagraph::new(runs);
    if let Some(alignment) = paragraph.align {
        output = output.alignment(match alignment {
            TextAlign::Left => ClipboardTextAlignment::Left,
            TextAlign::Center => ClipboardTextAlignment::Center,
            TextAlign::Right => ClipboardTextAlignment::Right,
            TextAlign::Justify => ClipboardTextAlignment::Justify,
        });
    }
    output
}

fn pptx_text_run_to_clipboard(run: &PptTextRun) -> ClipboardTextRun {
    let mut output = ClipboardTextRun::new(run.text.clone())
        .with_font_family(run.font_family.clone())
        .with_font_size_pt(run.font_size_pt);
    if let Some(color) = parse_hex_color(&run.color) {
        output = output.color(color);
    }
    if run.bold {
        output = output.bold();
    }
    if run.italic {
        output = output.italic();
    }
    if run.underline {
        output = output.underline();
    }
    output
}

fn pptx_shape(primitive: &Primitive, text: Option<ClipboardTextBody>) -> Option<ClipboardShape> {
    let Primitive::Shape {
        name,
        x,
        y,
        w,
        h,
        path,
        fill,
        stroke,
        transform,
        ..
    } = primitive
    else {
        return None;
    };
    let mut shape = ClipboardShape::new(*x, *y, *w, *h, normalized_geometry_path(path, *w, *h))
        .name(name.clone())
        .rotation_deg(transform.rotation_deg);
    if let Some(fill) = ppt_paint(fill.as_ref()) {
        shape = shape.fill(fill);
    }
    if let Some(stroke) = ppt_stroke(stroke.as_ref()) {
        shape = shape.stroke(stroke);
    }
    if transform.flip_h {
        shape = shape.flip_horizontal();
    }
    if transform.flip_v {
        shape = shape.flip_vertical();
    }
    if let Some(text) = text {
        shape = shape.text(text);
    }
    Some(shape)
}

fn pptx_shape_round_trips(primitive: &Primitive) -> bool {
    let Primitive::Shape {
        clip,
        even_odd,
        fill,
        stroke,
        shadow,
        ..
    } = primitive
    else {
        return false;
    };
    if clip.is_some() || *even_odd || shadow.is_some() {
        return false;
    }
    if matches!(
        fill,
        Some(PptPaint::Gradient {
            gradient_type,
            ..
        }) if !matches!(gradient_type, PptGradientType::Linear)
    ) {
        return false;
    }
    !stroke.as_ref().is_some_and(|stroke| {
        stroke.paint.is_some() || stroke.head_end.is_some() || stroke.tail_end.is_some()
    })
}

fn normalized_geometry_path(commands: &[GeometryPathCommand], width: f32, height: f32) -> String {
    let mut output = String::new();
    for command in commands {
        match command {
            GeometryPathCommand::Move { x, y } => {
                let _ = write!(
                    output,
                    "M{} {} ",
                    number(*x as f32 * width),
                    number(*y as f32 * height)
                );
            }
            GeometryPathCommand::Line { x, y } => {
                let _ = write!(
                    output,
                    "L{} {} ",
                    number(*x as f32 * width),
                    number(*y as f32 * height)
                );
            }
            GeometryPathCommand::Quad { cpx, cpy, x, y } => {
                let _ = write!(
                    output,
                    "Q{} {} {} {} ",
                    number(*cpx as f32 * width),
                    number(*cpy as f32 * height),
                    number(*x as f32 * width),
                    number(*y as f32 * height)
                );
            }
            GeometryPathCommand::Cubic {
                cp1x,
                cp1y,
                cp2x,
                cp2y,
                x,
                y,
            } => {
                let _ = write!(
                    output,
                    "C{} {} {} {} {} {} ",
                    number(*cp1x as f32 * width),
                    number(*cp1y as f32 * height),
                    number(*cp2x as f32 * width),
                    number(*cp2y as f32 * height),
                    number(*x as f32 * width),
                    number(*y as f32 * height)
                );
            }
            GeometryPathCommand::Close => output.push_str("Z "),
        }
    }
    if output.is_empty() {
        format!("M0 0 H{} V{} H0 Z", number(width), number(height))
    } else {
        output.trim_end().to_owned()
    }
}

fn ppt_paint(paint: Option<&PptPaint>) -> Option<ClipboardPaint> {
    match paint? {
        PptPaint::Solid { color } => parse_hex_color(color).map(ClipboardPaint::Solid),
        PptPaint::Gradient {
            angle_deg, stops, ..
        } => {
            let stops = stops
                .iter()
                .filter_map(|stop| {
                    let PptGradientStop { position, color } = stop;
                    Some(crate::clipboard::ClipboardGradientStop::new(
                        *position,
                        parse_hex_color(color)?,
                    ))
                })
                .collect::<Vec<_>>();
            (!stops.is_empty()).then_some(ClipboardPaint::LinearGradient {
                angle_deg: *angle_deg,
                stops,
            })
        }
    }
}

fn ppt_stroke(stroke: Option<&PptStroke>) -> Option<ClipboardStroke> {
    let stroke = stroke?;
    let color = parse_hex_color(&stroke.color)?;
    let mut output = ClipboardStroke::new(color, stroke.width);
    if stroke.dashed {
        output = output.dashed();
    }
    Some(output)
}

fn pptx_table_to_clipboard(primitive: &Primitive) -> Option<ClipboardTable> {
    let Primitive::Table {
        name,
        x,
        y,
        w,
        h,
        primitives,
        grid: Some(grid),
        ..
    } = primitive
    else {
        return None;
    };
    if grid.rows == 0 || grid.columns == 0 {
        return None;
    }
    let row_count = grid.rows as usize;
    let column_count = grid.columns as usize;
    let mut rects = BTreeMap::new();
    let mut column_samples = vec![Vec::<f32>::new(); column_count];
    let mut row_samples = vec![Vec::<f32>::new(); row_count];
    for cell in &grid.cells {
        let rect = table_cell_rect(
            PptxCellBounds {
                row: cell.row,
                column: cell.column,
                row_span: cell.row_span,
                column_span: cell.column_span,
                primitive_range: cell.primitives,
            },
            primitives,
            (*x, *y, *w, *h),
            (row_count, column_count),
        );
        if cell.column_span == 1 {
            column_samples[cell.column as usize].push(rect.2);
        }
        if cell.row_span == 1 {
            row_samples[cell.row as usize].push(rect.3);
        }
        rects.insert((cell.row, cell.column), rect);
    }
    let column_widths = normalize_dimension_samples(column_samples, *w, column_count);
    let row_heights = normalize_dimension_samples(row_samples, *h, row_count);
    let columns = column_widths
        .iter()
        .enumerate()
        .map(|(index, width)| TableColumn::new(index as u32, *width))
        .collect::<Vec<_>>();
    let rows = row_heights
        .iter()
        .enumerate()
        .map(|(index, height)| TableRow::new(index as u32, *height))
        .collect::<Vec<_>>();
    let mut cells = Vec::with_capacity(grid.cells.len());
    for cell in &grid.cells {
        let rect = rects.get(&(cell.row, cell.column)).copied().unwrap_or((
            *x,
            *y,
            *w / column_count as f32,
            *h / row_count as f32,
        ));
        let [start, end] = cell.primitives;
        let cell_primitives = primitives
            .get(start as usize..end as usize)
            .unwrap_or_default();
        let body = pptx_group_text_body(&cell_primitives.iter().collect::<Vec<_>>());
        let mut style = TableCellStyle::default();
        if let Some(fill) = table_cell_fill(primitives, rect) {
            style = style.with_fill(fill);
        }
        style = style.with_borders(table_cell_borders(primitives, rect));
        if let Some(first_run) = body
            .as_ref()
            .and_then(|body| body.paragraphs().first())
            .and_then(|paragraph| paragraph.runs().first())
        {
            if let Some(family) = first_run.font_family() {
                style = style.with_font_family(family);
            }
            if let Some(size) = first_run.font_size_pt() {
                style = style.with_font_size_px(size * 96.0 / 72.0);
            }
            if let Some(color) = first_run.text_color() {
                style = style.with_text_color(color);
            }
            if first_run.is_bold() {
                style = style.with_bold();
            }
            if first_run.is_italic() {
                style = style.with_italic();
            }
            if first_run.is_underlined() {
                style = style.with_underline();
            }
            if first_run.is_struck_through() {
                style = style.with_strikethrough();
            }
        }
        if let Some(paragraph) = body.as_ref().and_then(|body| body.paragraphs().first()) {
            style = style.with_horizontal_alignment(match paragraph.horizontal_alignment() {
                ClipboardTextAlignment::Left => TableHorizontalAlignment::Left,
                ClipboardTextAlignment::Center => TableHorizontalAlignment::Center,
                ClipboardTextAlignment::Right => TableHorizontalAlignment::Right,
                ClipboardTextAlignment::Justify => TableHorizontalAlignment::Justify,
            });
        }
        if let Some(anchor) = cell_primitives
            .iter()
            .find_map(|primitive| match primitive {
                Primitive::TextBox { anchor, .. } => Some(*anchor),
                _ => None,
            })
        {
            style = style.with_vertical_alignment(match anchor {
                TextAnchor::Top => TableVerticalAlignment::Top,
                TextAnchor::Center => TableVerticalAlignment::Center,
                TextAnchor::Bottom => TableVerticalAlignment::Bottom,
            });
        }
        let text = body
            .as_ref()
            .map(ClipboardTextBody::plain_text)
            .unwrap_or_default();
        let mut output =
            ClipboardTableCell::new(cell.row, cell.column, text, TableCellKind::Text, style)
                .with_span(cell.row_span, cell.column_span);
        if let Some(body) = body {
            output = output.with_rich_text(body);
        }
        cells.push(output);
    }
    Some(
        ClipboardTable::new((!name.is_empty()).then(|| name.clone()))
            .with_columns(columns)
            .with_rows(rows)
            .with_cells(cells),
    )
}

#[derive(Debug, Clone, Copy)]
struct PptxCellBounds {
    row: u32,
    column: u32,
    row_span: u32,
    column_span: u32,
    primitive_range: [u32; 2],
}

fn table_cell_rect(
    cell: PptxCellBounds,
    primitives: &[Primitive],
    table: (f32, f32, f32, f32),
    grid: (usize, usize),
) -> (f32, f32, f32, f32) {
    let PptxCellBounds {
        row,
        column,
        row_span,
        column_span,
        primitive_range,
    } = cell;
    let [start, end] = primitive_range;
    let (table_x, table_y, table_width, table_height) = table;
    let (rows, columns) = grid;
    let candidates = primitives
        .get(start as usize..end as usize)
        .unwrap_or_default();
    if let Some(rect) = candidates.iter().find_map(|primitive| match primitive {
        Primitive::TextBox { x, y, w, h, .. } => Some((*x, *y, *w, *h)),
        _ => None,
    }) {
        return rect;
    }
    if let Some(rect) = candidates.iter().find_map(primitive_rect) {
        return rect;
    }
    let width = table_width / columns.max(1) as f32 * column_span as f32;
    let height = table_height / rows.max(1) as f32 * row_span as f32;
    (
        table_x + table_width / columns.max(1) as f32 * column as f32,
        table_y + table_height / rows.max(1) as f32 * row as f32,
        width,
        height,
    )
}

fn normalize_dimension_samples(samples: Vec<Vec<f32>>, total: f32, count: usize) -> Vec<f32> {
    let fallback = total / count.max(1) as f32;
    let mut values = samples
        .into_iter()
        .map(|samples| {
            if samples.is_empty() {
                fallback
            } else {
                samples.iter().sum::<f32>() / samples.len() as f32
            }
        })
        .collect::<Vec<_>>();
    let sum = values.iter().sum::<f32>();
    if sum > 0.0 {
        let scale = total / sum;
        for value in &mut values {
            *value *= scale;
        }
    }
    values
}

fn table_cell_fill(primitives: &[Primitive], rect: (f32, f32, f32, f32)) -> Option<RgbaColor> {
    let (x, y, width, height) = rect;
    let center_x = x + width / 2.0;
    let center_y = y + height / 2.0;
    primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::Shape {
                x: sx,
                y: sy,
                w: sw,
                h: sh,
                fill: Some(fill),
                ..
            } if *sw > 3.0
                && *sh > 3.0
                && center_x >= *sx
                && center_x <= *sx + *sw
                && center_y >= *sy
                && center_y <= *sy + *sh =>
            {
                match fill {
                    PptPaint::Solid { color } => parse_hex_color(color),
                    PptPaint::Gradient { stops, .. } => {
                        stops.first().and_then(|stop| parse_hex_color(&stop.color))
                    }
                }
            }
            _ => None,
        })
        .next_back()
}

fn table_cell_borders(primitives: &[Primitive], rect: (f32, f32, f32, f32)) -> TableBorders {
    let (x, y, width, height) = rect;
    let mut left = None;
    let mut right = None;
    let mut top = None;
    let mut bottom = None;
    for primitive in primitives {
        let Primitive::Shape {
            x: sx,
            y: sy,
            w: sw,
            h: sh,
            fill,
            stroke,
            ..
        } = primitive
        else {
            continue;
        };
        let Some(color) = stroke
            .as_ref()
            .and_then(|stroke| parse_hex_color(&stroke.color))
            .or_else(|| match fill {
                Some(PptPaint::Solid { color }) => parse_hex_color(color),
                _ => None,
            })
        else {
            continue;
        };
        let line_width = stroke
            .as_ref()
            .map(|stroke| stroke.width)
            .unwrap_or_else(|| (*sw).min(*sh))
            .clamp(0.5, 8.0);
        let border = TableBorder::new(color, line_width);
        if *sh <= 3.0 && *sw >= width * 0.5 {
            if (*sy - y).abs() <= 2.5 {
                top = Some(border);
            }
            if (*sy + *sh - (y + height)).abs() <= 2.5 {
                bottom = Some(border);
            }
        }
        if *sw <= 3.0 && *sh >= height * 0.5 {
            if (*sx - x).abs() <= 2.5 {
                left = Some(border);
            }
            if (*sx + *sw - (x + width)).abs() <= 2.5 {
                right = Some(border);
            }
        }
    }
    TableBorders::new(left, right, top, bottom)
}

fn pptx_asset_bitmap(presentation: &Presentation, asset_id: &str) -> Option<ClipboardImage> {
    let bytes = presentation.media_bytes(asset_id).ok()?;
    let image = image::load_from_memory(&bytes).ok()?.into_rgba8();
    let (width, height) = image.dimensions();
    if u64::from(width).saturating_mul(u64::from(height)) > MAX_BITMAP_PIXELS {
        return None;
    }
    ClipboardImage::from_rgba(width, height, image.into_raw()).ok()
}

fn dynamic_image_to_clipboard(image: image::DynamicImage) -> Option<ClipboardImage> {
    let image = image.into_rgba8();
    let (width, height) = image.dimensions();
    if u64::from(width).saturating_mul(u64::from(height)) > MAX_BITMAP_PIXELS {
        return None;
    }
    ClipboardImage::from_rgba(width, height, image.into_raw()).ok()
}

fn normalized_pdf_rect(
    rect: pdfium_render::prelude::PdfRect,
    page_width: f32,
    page_height: f32,
) -> PageObjectBounds {
    let x = rect.left().value / page_width;
    let y = 1.0 - rect.top().value / page_height;
    let width = rect.width().value / page_width;
    let height = rect.height().value / page_height;
    PageObjectBounds::new(x, y, width, height)
}

fn pdf_color_to_rgba(color: PdfColor) -> RgbaColor {
    RgbaColor::new(color.red(), color.green(), color.blue(), color.alpha())
}

fn is_bold_font_weight(weight: PdfFontWeight) -> bool {
    matches!(
        weight,
        PdfFontWeight::Weight600
            | PdfFontWeight::Weight700Bold
            | PdfFontWeight::Weight800
            | PdfFontWeight::Weight900
    ) || matches!(weight, PdfFontWeight::Custom(value) if value >= 600)
}

fn font_family_name(name: &str, family: &str) -> String {
    let name = name.trim();
    let name = name
        .split_once('+')
        .map_or(name, |(_, suffix)| suffix)
        .trim();
    if !name.is_empty() {
        return name.to_owned();
    }
    let family = family.trim();
    if !family.is_empty() {
        return family.to_owned();
    }
    "Calibri".to_owned()
}

fn pdf_path_to_svg(
    segments: pdfium_render::prelude::PdfPagePathObjectSegments<'_>,
    rect: pdfium_render::prelude::PdfRect,
    page_height: f32,
) -> String {
    let origin_x = rect.left().value;
    let origin_y = page_height - rect.top().value;
    let mut output = String::new();
    let mut bezier = Vec::<(f32, f32)>::new();
    for segment in segments.iter() {
        let (x, y) = segment.point();
        let local_x = x.value - origin_x;
        let local_y = (page_height - y.value) - origin_y;
        match segment.segment_type() {
            PdfPathSegmentType::MoveTo => {
                flush_bezier_polyline(&mut output, &mut bezier);
                let _ = write!(output, "M{} {} ", number(local_x), number(local_y));
            }
            PdfPathSegmentType::LineTo => {
                flush_bezier_polyline(&mut output, &mut bezier);
                let _ = write!(output, "L{} {} ", number(local_x), number(local_y));
            }
            PdfPathSegmentType::BezierTo => {
                bezier.push((local_x, local_y));
                if bezier.len() == 3 {
                    let _ = write!(
                        output,
                        "C{} {} {} {} {} {} ",
                        number(bezier[0].0),
                        number(bezier[0].1),
                        number(bezier[1].0),
                        number(bezier[1].1),
                        number(bezier[2].0),
                        number(bezier[2].1)
                    );
                    bezier.clear();
                }
            }
            PdfPathSegmentType::Unknown => {}
        }
        if segment.is_close() {
            flush_bezier_polyline(&mut output, &mut bezier);
            output.push_str("Z ");
        }
    }
    flush_bezier_polyline(&mut output, &mut bezier);
    output.trim_end().to_owned()
}

fn flush_bezier_polyline(output: &mut String, bezier: &mut Vec<(f32, f32)>) {
    for (x, y) in bezier.drain(..) {
        let _ = write!(output, "L{} {} ", number(x), number(y));
    }
}

fn parse_hex_color(value: &str) -> Option<RgbaColor> {
    let value = value.trim().strip_prefix('#').unwrap_or(value.trim());
    match value.len() {
        6 => Some(RgbaColor::rgb(
            u8::from_str_radix(&value[0..2], 16).ok()?,
            u8::from_str_radix(&value[2..4], 16).ok()?,
            u8::from_str_radix(&value[4..6], 16).ok()?,
        )),
        8 => Some(RgbaColor::new(
            u8::from_str_radix(&value[0..2], 16).ok()?,
            u8::from_str_radix(&value[2..4], 16).ok()?,
            u8::from_str_radix(&value[4..6], 16).ok()?,
            u8::from_str_radix(&value[6..8], 16).ok()?,
        )),
        _ => None,
    }
}

fn crop_normalized(
    image: &ClipboardImage,
    bounds: PageObjectBounds,
) -> Result<ClipboardImage, ClipboardError> {
    let x = (bounds.x() * image.width() as f32).floor().max(0.0) as u32;
    let y = (bounds.y() * image.height() as f32).floor().max(0.0) as u32;
    let right = ((bounds.x() + bounds.width()) * image.width() as f32)
        .ceil()
        .clamp(0.0, image.width() as f32) as u32;
    let bottom = ((bounds.y() + bounds.height()) * image.height() as f32)
        .ceil()
        .clamp(0.0, image.height() as f32) as u32;
    image.cropped(x, y, right.saturating_sub(x), bottom.saturating_sub(y))
}

fn number(value: f32) -> String {
    if !value.is_finite() {
        "0".to_owned()
    } else {
        format!("{value:.3}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    }
}

fn finite_or_zero(value: f32) -> f32 {
    if value.is_finite() { value } else { 0.0 }
}

fn truncate_label(value: &str, max_chars: usize) -> String {
    let mut chars = value.chars();
    let label = chars.by_ref().take(max_chars).collect::<String>();
    if chars.next().is_some() {
        format!("{label}…")
    } else {
        label
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clipboard::{
        ClipboardGradientStop, ClipboardShape, ClipboardStroke, ClipboardTextRun, TableSelection,
    };

    #[test]
    fn normalized_bounds_hit_test_and_union_page_objects() {
        let first = PageObjectBounds::new(0.1, 0.2, 0.3, 0.2);
        let second = PageObjectBounds::new(0.5, 0.3, 0.4, 0.5);
        let union = first.union(second);
        assert!(first.contains(0.2, 0.3));
        assert!(!second.intersects(first));
        assert!((union.x() - 0.1).abs() < 0.0001);
        assert!((union.width() - 0.8).abs() < 0.0001);
    }

    #[test]
    fn clipboard_bundle_copies_single_shape_as_svg_and_cropped_fallback() {
        let bitmap = ClipboardImage::from_rgba(100, 100, vec![255; 100 * 100 * 4]).expect("bitmap");
        let shape = ClipboardShape::new(10.0, 20.0, 40.0, 30.0, "M0 0 H40 V30 H0 Z")
            .fill(ClipboardPaint::LinearGradient {
                angle_deg: Some(90.0),
                stops: vec![
                    ClipboardGradientStop::new(0.0, RgbaColor::rgb(0, 0, 0)),
                    ClipboardGradientStop::new(1.0, RgbaColor::rgb(255, 255, 255)),
                ],
            })
            .stroke(ClipboardStroke::new(RgbaColor::rgb(10, 20, 30), 2.0))
            .text(ClipboardTextBody::new([ClipboardTextParagraph::new([
                ClipboardTextRun::new("Label").bold(),
            ])]));
        let page = PageObjectPage::new(1, 100.0, 100.0).with_objects([PageObject::new(
            "shape-1",
            PageObjectKind::Shape,
            PageObjectBounds::new(0.1, 0.2, 0.4, 0.3),
            PageObjectContent::Shape(shape),
        )]);
        let bundle = page
            .clipboard_bundle(&[0], Some(&bitmap))
            .expect("clipboard bundle");
        assert!(
            bundle
                .svg()
                .is_some_and(|svg| svg.contains("<linearGradient"))
        );
        assert!(bundle.image().is_some());
        assert_eq!(bundle.image().expect("crop").width(), 40);
        assert_eq!(bundle.image().expect("crop").height(), 30);
    }

    #[test]
    fn clipboard_bundle_copies_table_selection() {
        let table = ClipboardTable::from_table_page(
            &crate::table::TablePage::new("Sheet")
                .with_columns(vec![TableColumn::new(0, 80.0)])
                .with_rows(vec![TableRow::new(0, 20.0)])
                .with_cells(vec![crate::table::TableCell::new(
                    0,
                    0,
                    "42",
                    TableCellKind::Number,
                    TableCellStyle::default(),
                )]),
            TableSelection::between(0, 0, 0, 0),
        );
        let page = PageObjectPage::new(1, 100.0, 100.0).with_objects([PageObject::new(
            "table-1",
            PageObjectKind::Table,
            PageObjectBounds::new(0.0, 0.0, 0.8, 0.2),
            PageObjectContent::Table(table),
        )]);
        let bundle = page.clipboard_bundle(&[0], None).expect("table bundle");
        assert_eq!(bundle.plain_text(), "42");
        assert!(bundle.html_fragment().contains("<table"));
        assert!(bundle.rtf().contains("\\trowd"));
    }

    #[test]
    fn clipboard_bundle_keeps_annotation_text_and_visible_crop_fallback() {
        let bitmap = ClipboardImage::from_rgba(100, 100, vec![255; 100 * 100 * 4]).expect("bitmap");
        let page = PageObjectPage::new(1, 100.0, 100.0).with_objects([PageObject::new(
            "annotation-1",
            PageObjectKind::Annotation,
            PageObjectBounds::new(0.2, 0.3, 0.3, 0.2),
            PageObjectContent::Text(ClipboardTextBody::styled("Reviewer note", "Calibri", 11.0)),
        )]);

        let bundle = page
            .clipboard_bundle(&[0], Some(&bitmap))
            .expect("annotation bundle");

        assert_eq!(bundle.plain_text(), "Reviewer note");
        assert!(bundle.html_fragment().contains("Reviewer note"));
        let crop = bundle.image().expect("annotation crop");
        assert_eq!((crop.width(), crop.height()), (30, 20));
    }

    #[test]
    fn pptx_every_primitive_becomes_a_selectable_page_object() {
        let list: SurfaceDisplayList = serde_json::from_str(
            r##"{
              "contractVersion": 2,
              "width": 800,
              "height": 600,
              "primitives": [
                {"kind":"shape","objectId":1,"shapeId":"s-shape","name":"Editable shape","x":10,"y":10,"w":100,"h":80,"geometry":"rect","path":[]},
                {"kind":"image","objectId":2,"shapeId":"s-image","name":"Picture","x":130,"y":10,"w":100,"h":80},
                {"kind":"textBox","objectId":3,"shapeId":"s-text","x":10,"y":110,"w":200,"h":40,"anchor":"top","paragraphs":[{"level":0,"runs":[{"text":"Title text","fontFamily":"Calibri","fontSizePt":14,"color":"#112233","bold":true}]}]},
                {"kind":"table","objectId":4,"shapeId":"s-table","name":"Complex table","x":250,"y":10,"w":200,"h":100,"label":"Table without grid","primitives":[]},
                {"kind":"chart","objectId":5,"shapeId":"s-chart","name":"Chart","x":10,"y":170,"w":200,"h":120,"label":"Chart summary","primitives":[]},
                {"kind":"placeholder","objectId":6,"shapeId":"s-placeholder","name":"Placeholder","x":240,"y":170,"w":180,"h":100}
              ]
            }"##,
        )
        .expect("display list");
        let bytes = include_bytes!("../tests/fixtures/slides.pptx");
        let presentation = Presentation::open(bytes).expect("presentation");
        let page = page_objects_from_pptx_slide(&presentation, &list, 1);

        assert_eq!(page.objects().len(), 6);
        let kinds = page
            .objects()
            .iter()
            .map(|object| (object.id(), object.kind(), object.content()))
            .collect::<Vec<_>>();
        assert_eq!(kinds[0].1, PageObjectKind::Shape);
        assert!(matches!(kinds[0].2, PageObjectContent::Shape(_)));
        assert_eq!(kinds[1].1, PageObjectKind::Image);
        assert_eq!(kinds[2].1, PageObjectKind::Text);
        assert_eq!(kinds[3].1, PageObjectKind::Table);
        assert_eq!(kinds[3].2, &PageObjectContent::Fallback);
        assert_eq!(kinds[4].1, PageObjectKind::Chart);
        assert_eq!(kinds[4].2, &PageObjectContent::Fallback);
        assert_eq!(kinds[5].1, PageObjectKind::Annotation);
        assert_eq!(kinds[5].2, &PageObjectContent::Fallback);

        let bitmap = ClipboardImage::from_rgba(80, 60, vec![255; 80 * 60 * 4]).expect("bitmap");
        let selected = (0..page.objects().len()).collect::<Vec<_>>();
        let bundle = page
            .clipboard_bundle(&selected, Some(&bitmap))
            .expect("all-object bundle");
        assert!(bundle.plain_text().contains("Title text"));
        assert!(bundle.svg().is_some());
        assert!(bundle.image().is_some());
    }

    #[test]
    fn pptx_display_list_table_becomes_editable_clipboard_table() {
        let list: SurfaceDisplayList = serde_json::from_str(
            r##"{
              "contractVersion": 2,
              "width": 800,
              "height": 600,
              "primitives": [{
                "kind": "table",
                "objectId": 10,
                "shapeId": "slide:table",
                "name": "Revenue table",
                "x": 100,
                "y": 100,
                "w": 250,
                "h": 100,
                "label": "Table, 2 rows, 2 columns",
                "primitives": [
                  {"kind":"textBox","objectId":1,"x":100,"y":100,"w":150,"h":50,"anchor":"center","paragraphs":[{"level":0,"runs":[{"text":"A","fontFamily":"Calibri","fontSizePt":12,"color":"#FFFFFF","bold":true}]}]},
                  {"kind":"textBox","objectId":2,"x":250,"y":100,"w":100,"h":50,"anchor":"center","paragraphs":[{"level":0,"runs":[{"text":"B","fontFamily":"Calibri","fontSizePt":12,"color":"#FFFFFF"}]}]},
                  {"kind":"textBox","objectId":3,"x":100,"y":150,"w":150,"h":50,"anchor":"center","paragraphs":[{"level":0,"runs":[{"text":"C","fontFamily":"Calibri","fontSizePt":12,"color":"#000000"}]}]},
                  {"kind":"textBox","objectId":4,"x":250,"y":150,"w":100,"h":50,"anchor":"center","paragraphs":[{"level":0,"runs":[{"text":"D","fontFamily":"Calibri","fontSizePt":12,"color":"#000000"}]}]}
                ],
                "grid": {
                  "rows": 2,
                  "columns": 2,
                  "cells": [
                    {"row":0,"column":0,"rowSpan":1,"columnSpan":1,"primitives":[0,1]},
                    {"row":0,"column":1,"rowSpan":1,"columnSpan":1,"primitives":[1,2]},
                    {"row":1,"column":0,"rowSpan":1,"columnSpan":1,"primitives":[2,3]},
                    {"row":1,"column":1,"rowSpan":1,"columnSpan":1,"primitives":[3,4]}
                  ]
                }
              }]
            }"##,
        )
        .expect("display list");

        let table = pptx_table_to_clipboard(&list.primitives[0]).expect("clipboard table");
        assert_eq!(table.rows().len(), 2);
        assert_eq!(table.columns().len(), 2);
        assert_eq!(
            table
                .columns()
                .iter()
                .map(|column| column.width_px())
                .collect::<Vec<_>>(),
            vec![150.0, 100.0]
        );
        assert_eq!(
            table
                .cells()
                .iter()
                .map(ClipboardTableCell::text)
                .collect::<Vec<_>>(),
            vec!["A", "B", "C", "D"]
        );
        assert!(table.cells()[0].style().is_bold());
        let bundle = ClipboardBundle::from_table(&table).expect("rich table bundle");
        assert!(bundle.plain_text().contains("A\tB"));
        assert!(bundle.html_fragment().contains("<table"));
        assert!(bundle.rtf().contains("\\trowd"));
    }
}
