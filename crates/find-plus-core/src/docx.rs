//! WordprocessingML compatibility preparation before `rwml` layout and rendering.
//!
//! The preparation keeps the source package intact unless a compatibility rewrite
//! is required. It corrects three classes of preview differences that otherwise
//! come from the underlying OOXML-to-PDF pipeline:
//!
//! - inline pictures are sized from `wp:extent` rather than their intrinsic DPI;
//! - `mc:AlternateContent` wrappers are resolved to one concrete branch;
//! - tracked insertions and deletions stay visible with the usual underline and
//!   strike-through cues.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Cursor, Read, Write as _};
use std::str;

use image::imageops::FilterType;
use quick_xml::events::{BytesEnd, BytesStart, BytesText, Event};
use quick_xml::{Reader, Writer};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const WORD_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const PACKAGE_RELS_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const MAX_PART_BYTES: usize = 64 * 1024 * 1024;
const MAX_TOTAL_UNCOMPRESSED_BYTES: u64 = 512 * 1024 * 1024;
const MAX_XML_DEPTH: usize = 256;
const MAX_IMAGE_DIMENSION: u32 = 8192;
const MAX_IMAGE_PIXELS: u64 = 40_000_000;
const WHITE_BORDER: &str = "FFFFFF";
const INSERTION_COLOR: &str = "1B7F3B";
const DELETION_COLOR: &str = "C62828";
pub(crate) const BLANK_PARAGRAPH_MARKER: char = '\u{200B}';
const BLANK_PARAGRAPH_MARKER_TEXT: &str = "\u{200B}";

/// Errors that can prevent a DOCX package from being prepared.
#[derive(Debug, thiserror::Error)]
pub(crate) enum DocxPrepareError {
    /// The ZIP package could not be read or written.
    #[error("Word package archive error: {0}")]
    Archive(#[from] zip::result::ZipError),
    /// A WordprocessingML part was not well-formed XML.
    #[error("WordprocessingML XML error: {0}")]
    Xml(#[from] quick_xml::Error),
    /// An image could not be decoded or resized.
    #[error("Word embedded image error: {0}")]
    Image(#[from] image::ImageError),
    /// An I/O operation failed while preparing the package.
    #[error("Word package I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// A package part or image exceeded the preview safety limits.
    #[error("Word package exceeds the supported preview limits")]
    LimitExceeded,
}

/// Prepares a DOCX package for `rwml` layout and PDF rendering.
pub(crate) fn prepare_docx(bytes: &[u8]) -> Result<Vec<u8>, DocxPrepareError> {
    let mut package = DocxPackage::read(bytes)?;
    let style_defaults =
        WordStyleDefaults::parse(package.entries.get("word/styles.xml").map(Vec::as_slice));
    let document_events = package
        .entries
        .get("word/document.xml")
        .filter(|xml| xml.len() <= MAX_PART_BYTES)
        .map(|xml| parse_events(xml))
        .transpose()?;
    let page_content_size = document_events.as_deref().and_then(page_content_size_px);
    let body_content_size = document_events
        .as_deref()
        .filter(|events| is_single_column_section(events))
        .and(page_content_size);
    let mut changed = false;
    let content_parts = package.content_parts();
    for part_name in content_parts {
        let Some(xml) = package.entries.get(&part_name).cloned() else {
            continue;
        };
        if xml.len() > MAX_PART_BYTES {
            return Err(DocxPrepareError::LimitExceeded);
        }
        let content_size_px = if part_name == "word/document.xml" {
            body_content_size
        } else {
            page_content_size
        };
        changed |=
            package.transform_content_part(&part_name, &xml, &style_defaults, content_size_px)?;
    }
    for part_name in package.font_parts() {
        let Some(xml) = package.entries.get(&part_name).cloned() else {
            continue;
        };
        if xml.len() > MAX_PART_BYTES {
            return Err(DocxPrepareError::LimitExceeded);
        }
        changed |= package.rewrite_fonts_only(&part_name, &xml)?;
    }
    if !changed {
        return Ok(bytes.to_vec());
    }
    package.write()
}

#[derive(Debug)]
struct DocxPackage {
    entries: BTreeMap<String, Vec<u8>>,
    resized_media: HashMap<(String, u32, u32, u32, u32), String>,
    next_media_id: u32,
}

impl DocxPackage {
    fn read(bytes: &[u8]) -> Result<Self, DocxPrepareError> {
        let mut archive = ZipArchive::new(Cursor::new(bytes))?;
        let mut entries = BTreeMap::new();
        let mut total_size = 0_u64;
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index)?;
            let name = entry.name()?.into_owned();
            if name.is_empty() || name.ends_with('/') {
                continue;
            }
            let declared_size = entry.size();
            if declared_size > MAX_PART_BYTES as u64 {
                return Err(DocxPrepareError::LimitExceeded);
            }
            total_size = total_size.saturating_add(declared_size);
            if total_size > MAX_TOTAL_UNCOMPRESSED_BYTES {
                return Err(DocxPrepareError::LimitExceeded);
            }
            let mut content = Vec::with_capacity(usize::try_from(declared_size).unwrap_or(0));
            entry.read_to_end(&mut content)?;
            if content.len() > MAX_PART_BYTES {
                return Err(DocxPrepareError::LimitExceeded);
            }
            entries.insert(name, content);
        }
        Ok(Self {
            entries,
            resized_media: HashMap::new(),
            next_media_id: 0,
        })
    }

    fn write(self) -> Result<Vec<u8>, DocxPrepareError> {
        let cursor = Cursor::new(Vec::new());
        let mut writer = ZipWriter::new(cursor);
        let options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .unix_permissions(0o644);
        for (name, bytes) in self.entries {
            writer.start_file(name, options)?;
            writer.write_all(&bytes)?;
        }
        Ok(writer.finish()?.into_inner())
    }

    fn content_parts(&self) -> Vec<String> {
        self.entries
            .keys()
            .filter(|name| is_word_content_part(name))
            .cloned()
            .collect()
    }

    fn font_parts(&self) -> Vec<String> {
        self.entries
            .keys()
            .filter(|name| matches!(name.as_str(), "word/styles.xml" | "word/theme/theme1.xml"))
            .cloned()
            .collect()
    }

    fn transform_content_part(
        &mut self,
        part_name: &str,
        xml: &[u8],
        style_defaults: &WordStyleDefaults,
        content_size_px: Option<(u32, u32)>,
    ) -> Result<bool, DocxPrepareError> {
        let rels_name = rels_name_for(part_name);
        let mut relationships = RelationshipFile::parse(part_name, self.entries.get(&rels_name));
        let events = parse_events(xml)?;
        let mut context = PartContext {
            part_name,
            package: self,
            relationships: &mut relationships,
            style_defaults,
            revision: None,
            image_alignment: ImageAlignment::Left,
            in_table: 0,
            in_textbox: 0,
            content_size_px,
        };
        let mut index = 0;
        let transformed = transform_sequence(&events, &mut index, &mut context, 0);
        let output = write_events(&transformed)?;
        let mut changed = false;
        if output != xml {
            self.entries.insert(part_name.to_owned(), output);
            changed = true;
        }
        if relationships.has_additions() {
            let rels_bytes = relationships.to_xml();
            self.entries.insert(rels_name, rels_bytes);
            changed = true;
        }
        Ok(changed)
    }

    fn rewrite_fonts_only(
        &mut self,
        part_name: &str,
        xml: &[u8],
    ) -> Result<bool, DocxPrepareError> {
        let events = parse_events(xml)?;
        let transformed = rewrite_font_events(&events);
        let output = write_events(&transformed)?;
        if output != xml {
            self.entries.insert(part_name.to_owned(), output);
            return Ok(true);
        }
        Ok(false)
    }

    fn ensure_resized_media(
        &mut self,
        original_path: &str,
        original_bytes: &[u8],
        width: u32,
        height: u32,
        canvas_width: u32,
        offset_x: u32,
    ) -> Option<String> {
        let key = (
            original_path.to_owned(),
            width,
            height,
            canvas_width,
            offset_x,
        );
        if let Some(path) = self.resized_media.get(&key) {
            return Some(path.clone());
        }
        if width == 0
            || height == 0
            || width > MAX_IMAGE_DIMENSION
            || height > MAX_IMAGE_DIMENSION
            || u64::from(width).saturating_mul(u64::from(height)) > MAX_IMAGE_PIXELS
        {
            return None;
        }
        let decoded = image::load_from_memory(original_bytes).ok()?;
        let needs_resize = decoded.width() != width || decoded.height() != height;
        let needs_canvas = canvas_width > width || offset_x > 0;
        if needs_resize || needs_canvas {
            let resized = decoded.resize_exact(width, height, FilterType::Lanczos3);
            let canvas = if needs_canvas {
                let canvas_width = canvas_width.max(width);
                let offset_x = offset_x.min(canvas_width.saturating_sub(width));
                let mut canvas = image::RgbaImage::from_pixel(
                    canvas_width,
                    height,
                    image::Rgba([255, 255, 255, 0]),
                );
                let resized_rgba = resized.to_rgba8();
                image::imageops::overlay(&mut canvas, &resized_rgba, i64::from(offset_x), 0);
                for y in 0..height {
                    if offset_x > 0 {
                        let mut edge = *resized_rgba.get_pixel(0, y);
                        edge.0[3] = 0;
                        for x in 0..offset_x {
                            canvas.put_pixel(x, y, edge);
                        }
                    }
                    let content_end = offset_x.saturating_add(width);
                    if content_end < canvas_width {
                        let mut edge = *resized_rgba.get_pixel(width.saturating_sub(1), y);
                        edge.0[3] = 0;
                        for x in content_end..canvas_width {
                            canvas.put_pixel(x, y, edge);
                        }
                    }
                }
                image::DynamicImage::ImageRgba8(canvas)
            } else {
                resized
            };
            let (encoded, extension) = encode_image(&canvas, original_bytes)?;
            loop {
                self.next_media_id = self.next_media_id.saturating_add(1);
                let path = format!(
                    "word/media/find-plus-resized-{}.{}",
                    self.next_media_id, extension
                );
                if self.entries.contains_key(&path) {
                    continue;
                }
                self.entries.insert(path.clone(), encoded);
                self.resized_media.insert(key, path.clone());
                return Some(path);
            }
        }
        self.resized_media.insert(key, original_path.to_owned());
        Some(original_path.to_owned())
    }
}

struct PartContext<'a> {
    part_name: &'a str,
    package: &'a mut DocxPackage,
    relationships: &'a mut RelationshipFile,
    style_defaults: &'a WordStyleDefaults,
    revision: Option<RevisionStyle>,
    image_alignment: ImageAlignment,
    in_table: usize,
    in_textbox: usize,
    content_size_px: Option<(u32, u32)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RevisionStyle {
    Insertion,
    Deletion,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum ImageAlignment {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone)]
struct RelationshipInfo {
    id: String,
    rel_type: String,
    /// Target as written in the relationship part.
    target: String,
    /// Target resolved to a package-relative path.
    resolved_target: Option<String>,
    target_mode: Option<String>,
}

#[derive(Debug, Default)]
struct RelationshipFile {
    entries: Vec<RelationshipInfo>,
    by_id: HashMap<String, usize>,
    added: Vec<RelationshipInfo>,
    used_ids: HashSet<String>,
    resized_ids: HashMap<(String, u32, u32, u32, u32), String>,
    next_id: u32,
}

impl RelationshipFile {
    fn parse(part_name: &str, bytes: Option<&Vec<u8>>) -> Self {
        let mut file = Self::default();
        let Some(bytes) = bytes else {
            return file;
        };
        let Ok(xml) = str::from_utf8(bytes) else {
            return file;
        };
        let Ok(document) = roxmltree::Document::parse(xml) else {
            return file;
        };
        for node in document
            .root_element()
            .children()
            .filter(|node| node.is_element() && node.tag_name().name() == "Relationship")
        {
            let Some(id) = node.attribute("Id") else {
                continue;
            };
            let Some(rel_type) = node.attribute("Type") else {
                continue;
            };
            let Some(target) = node.attribute("Target") else {
                continue;
            };
            let target_mode = node.attribute("TargetMode");
            let resolved_target = (target_mode != Some("External"))
                .then(|| resolve_relationship_target(part_name, target))
                .flatten();
            let index = file.entries.len();
            file.entries.push(RelationshipInfo {
                id: id.to_owned(),
                rel_type: rel_type.to_owned(),
                target: target.to_owned(),
                resolved_target,
                target_mode: target_mode.map(str::to_owned),
            });
            file.by_id.insert(id.to_owned(), index);
            file.used_ids.insert(id.to_owned());
        }
        file
    }

    fn has_additions(&self) -> bool {
        !self.added.is_empty()
    }

    fn add_image_relationship(
        &mut self,
        part_name: &str,
        rel_type: &str,
        media_path: &str,
    ) -> String {
        let target = relative_package_target(part_name, media_path);
        loop {
            self.next_id = self.next_id.saturating_add(1);
            let id = format!("rIdFindPlus{}", self.next_id);
            if !self.used_ids.insert(id.clone()) {
                continue;
            }
            self.added.push(RelationshipInfo {
                id: id.clone(),
                rel_type: rel_type.to_owned(),
                target: target.clone(),
                resolved_target: Some(media_path.to_owned()),
                target_mode: None,
            });
            return id;
        }
    }

    fn to_xml(&self) -> Vec<u8> {
        let mut writer = Writer::new(Cursor::new(Vec::new()));
        let _ = writer.write_event(Event::Decl(quick_xml::events::BytesDecl::new(
            "1.0",
            Some("UTF-8"),
            Some("yes"),
        )));
        let mut root = BytesStart::new("Relationships");
        root.push_attribute(("xmlns", PACKAGE_RELS_NS));
        let _ = writer.write_event(Event::Start(root));
        for relationship in self.entries.iter().chain(self.added.iter()) {
            let mut element = BytesStart::new("Relationship");
            let id = xml_escape_attribute(&relationship.id);
            let rel_type = xml_escape_attribute(&relationship.rel_type);
            let target = xml_escape_attribute(&relationship.target);
            element.push_attribute(("Id", id.as_str()));
            element.push_attribute(("Type", rel_type.as_str()));
            if relationship.target_mode.as_deref() == Some("External") {
                element.push_attribute(("Target", target.as_str()));
                element.push_attribute(("TargetMode", "External"));
            } else {
                element.push_attribute(("Target", target.as_str()));
            }
            let _ = writer.write_event(Event::Empty(element));
        }
        let _ = writer.write_event(Event::End(BytesEnd::new("Relationships")));
        writer.into_inner().into_inner()
    }
}

fn parse_events(xml: &[u8]) -> Result<Vec<Event<'static>>, DocxPrepareError> {
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut events = Vec::new();
    loop {
        let event = reader.read_event_into(&mut buffer)?;
        match event {
            Event::Eof => break,
            other => events.push(other.into_owned()),
        }
        buffer.clear();
    }
    Ok(events)
}

fn write_events(events: &[Event<'static>]) -> Result<Vec<u8>, DocxPrepareError> {
    let cursor = Cursor::new(Vec::new());
    let mut writer = Writer::new(cursor);
    for event in events {
        writer.write_event(event.clone())?;
    }
    Ok(writer.into_inner().into_inner())
}

fn transform_sequence(
    events: &[Event<'static>],
    index: &mut usize,
    context: &mut PartContext<'_>,
    depth: usize,
) -> Vec<Event<'static>> {
    if depth > MAX_XML_DEPTH {
        let remaining = events.get(*index..).unwrap_or_default().to_vec();
        *index = events.len();
        return remaining;
    }
    let mut output = Vec::new();
    while *index < events.len() {
        match events[*index].clone() {
            Event::End(_) => {
                *index += 1;
                break;
            }
            Event::Start(start) => {
                *index += 1;
                let name = local_name(start.name().as_ref()).to_owned();
                match name.as_str() {
                    "AlternateContent" => {
                        let (branches, next) = split_alternate_children(events, *index);
                        *index = next;
                        if let Some(branch) = choose_alternate_branch(&branches) {
                            let mut branch_index = 0;
                            let mut selected = transform_sequence(
                                branch.events.as_slice(),
                                &mut branch_index,
                                context,
                                depth + 1,
                            );
                            let namespaces = namespace_attributes(&start)
                                .into_iter()
                                .chain(branch.namespaces.iter().cloned())
                                .collect::<Vec<_>>();
                            add_namespaces_to_first(&mut selected, &namespaces);
                            output.extend(selected);
                        }
                    }
                    "ins" | "moveTo" | "del" | "moveFrom" => {
                        let previous = context.revision;
                        context.revision = if matches!(name.as_str(), "del" | "moveFrom") {
                            Some(RevisionStyle::Deletion)
                        } else {
                            Some(RevisionStyle::Insertion)
                        };
                        let inner = transform_sequence(events, index, context, depth + 1);
                        context.revision = previous;
                        output.extend(inner);
                    }
                    _ => {
                        let mut start_output = rewrite_start_element(&start);
                        let previous_alignment = context.image_alignment;
                        if name == "p"
                            && let Some(end) = matching_end(events, *index - 1)
                        {
                            context.image_alignment =
                                paragraph_image_alignment(&events[*index..end]);
                        }
                        if name == "tbl" {
                            context.in_table = context.in_table.saturating_add(1);
                        }
                        if name == "txbxContent" {
                            context.in_textbox = context.in_textbox.saturating_add(1);
                        }
                        let mut inner = transform_sequence(events, index, context, depth + 1);
                        if name == "tbl" {
                            context.in_table = context.in_table.saturating_sub(1);
                        }
                        if name == "txbxContent" {
                            context.in_textbox = context.in_textbox.saturating_sub(1);
                        }
                        if name == "p" {
                            context.image_alignment = previous_alignment;
                        }
                        match name.as_str() {
                            "r" => {
                                apply_revision_style(&start_output, &mut inner, context.revision)
                            }
                            "delText" if context.revision == Some(RevisionStyle::Deletion) => {
                                start_output = rename_element(&start_output, "t");
                            }
                            "drawing" | "pict" => {
                                resize_images_in_subtree(&mut inner, context);
                            }
                            "tbl" => {
                                ensure_table_borders(
                                    &start_output,
                                    &mut inner,
                                    &context.style_defaults.bordered_table_styles,
                                );
                            }
                            "tblBorders" => {
                                normalize_table_borders(&start_output, &mut inner);
                            }
                            _ => {}
                        }
                        if name == "p" {
                            apply_default_paragraph_spacing(
                                &start_output,
                                &mut inner,
                                context.style_defaults,
                            );
                            if paragraph_is_toc(&inner, context.style_defaults) {
                                remove_toc_hyperlink_style(
                                    &mut inner,
                                    &context.style_defaults.hyperlink_character_styles,
                                );
                            }
                            preserve_blank_paragraph_line(&start_output, &mut inner);
                        }
                        let end_name = if name == "delText"
                            && context.revision == Some(RevisionStyle::Deletion)
                        {
                            renamed_name(start_output.name().as_ref(), "t")
                        } else {
                            start_output.name().as_ref().to_owned()
                        };
                        output.push(Event::Start(start_output));
                        output.extend(inner);
                        output.push(Event::End(BytesEnd::new(end_name)));
                    }
                }
            }
            Event::Empty(start) => {
                *index += 1;
                let name = local_name(start.name().as_ref()).to_owned();
                if name == "tblBorders" {
                    output.push(Event::Start(rewrite_start_element(&start)));
                    output.extend(default_border_sides(&start));
                    output.push(Event::End(BytesEnd::new(start.name().as_ref().to_owned())));
                } else {
                    output.push(Event::Empty(rewrite_start_element(&start)));
                }
            }
            other => {
                *index += 1;
                output.push(other);
            }
        }
    }
    output
}

#[derive(Debug)]
struct AlternateBranch {
    name: String,
    namespaces: Vec<(String, String)>,
    events: Vec<Event<'static>>,
}

fn split_alternate_children(
    events: &[Event<'static>],
    start: usize,
) -> (Vec<AlternateBranch>, usize) {
    let mut branches = Vec::new();
    let mut index = start;
    while index < events.len() {
        match &events[index] {
            Event::Start(element)
                if matches!(local_name(element.name().as_ref()), "Choice" | "Fallback") =>
            {
                let name = local_name(element.name().as_ref()).to_owned();
                let namespaces = namespace_attributes(element);
                if let Some(end) = matching_end(events, index) {
                    branches.push(AlternateBranch {
                        name,
                        namespaces,
                        events: events[index + 1..end].to_vec(),
                    });
                    index = end + 1;
                } else {
                    index = events.len();
                    break;
                }
            }
            Event::Empty(element)
                if matches!(local_name(element.name().as_ref()), "Choice" | "Fallback") =>
            {
                branches.push(AlternateBranch {
                    name: local_name(element.name().as_ref()).to_owned(),
                    namespaces: namespace_attributes(element),
                    events: Vec::new(),
                });
                index += 1;
            }
            Event::End(element) if local_name(element.name().as_ref()) == "AlternateContent" => {
                index += 1;
                break;
            }
            _ => index += 1,
        }
    }
    (branches, index)
}

fn choose_alternate_branch(branches: &[AlternateBranch]) -> Option<&AlternateBranch> {
    branches
        .iter()
        .max_by_key(|branch| (alternate_branch_score(branch), branch.name == "Choice"))
}

fn alternate_branch_score(branch: &AlternateBranch) -> i32 {
    let mut score = if branch.name == "Choice" { 5 } else { 0 };
    for event in &branch.events {
        let name = match event {
            Event::Start(element) | Event::Empty(element) => element.name(),
            _ => continue,
        };
        score += match local_name(name.as_ref()) {
            "txbxContent" => 100,
            "blip" | "imagedata" | "pic" => 80,
            "chart" => 60,
            "drawing" => 50,
            "t" => 2,
            _ => 0,
        };
    }
    score
}

fn matching_end(events: &[Event<'static>], start: usize) -> Option<usize> {
    let mut depth = 0_usize;
    for (index, event) in events.iter().enumerate().skip(start) {
        match event {
            Event::Start(_) => depth = depth.saturating_add(1),
            Event::End(_) => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
    }
    None
}

fn apply_revision_style(
    run: &BytesStart<'static>,
    inner: &mut Vec<Event<'static>>,
    revision: Option<RevisionStyle>,
) {
    let Some(revision) = revision else {
        return;
    };
    let prefix = run
        .name()
        .as_ref()
        .rsplit_once(':')
        .map(|(prefix, _)| prefix.to_owned());
    let rpr_name = prefixed(prefix.as_deref(), "rPr");
    let mut rpr_index = None;
    let mut depth = 0_usize;
    for (index, event) in inner.iter().enumerate() {
        match event {
            Event::Start(element) if depth == 0 && element.name().as_ref() == rpr_name => {
                rpr_index = Some(index);
                break;
            }
            Event::Empty(element) if depth == 0 && element.name().as_ref() == rpr_name => {
                let mut start = element.to_owned();
                start.set_name(rpr_name.as_str());
                inner[index] = Event::Start(start);
                inner.insert(index + 1, make_end(&rpr_name));
                rpr_index = Some(index);
                break;
            }
            Event::Start(_) => depth = depth.saturating_add(1),
            Event::End(_) => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    if let Some(index) = rpr_index {
        if let Some(end) = matching_end(inner, index) {
            let mut properties = inner[index + 1..end].to_vec();
            add_revision_properties(&mut properties, prefix.as_deref(), revision);
            inner.splice(index + 1..end, properties);
        }
    } else {
        let mut properties = vec![make_start(&rpr_name)];
        add_revision_properties(&mut properties, prefix.as_deref(), revision);
        properties.push(make_end(&rpr_name));
        let insertion = inner
            .iter()
            .position(|event| !is_ignorable_whitespace(event))
            .unwrap_or(inner.len());
        inner.splice(insertion..insertion, properties);
    }
}

fn add_revision_properties(
    properties: &mut Vec<Event<'static>>,
    prefix: Option<&str>,
    revision: RevisionStyle,
) {
    let color = match revision {
        RevisionStyle::Insertion => INSERTION_COLOR,
        RevisionStyle::Deletion => DELETION_COLOR,
    };
    let has_color = direct_child_exists(properties, "color");
    if !has_color {
        properties.push(border_side_empty(prefix, "color", &[("val", color)]));
    }
    match revision {
        RevisionStyle::Insertion => {
            if !direct_child_exists(properties, "u") {
                properties.push(border_side_empty(prefix, "u", &[("val", "single")]));
            }
        }
        RevisionStyle::Deletion => {
            if !direct_child_exists(properties, "strike") {
                properties.push(border_side_empty(prefix, "strike", &[("val", "true")]));
            }
        }
    }
}

fn direct_child_exists(events: &[Event<'static>], local: &str) -> bool {
    let mut depth = 0_usize;
    for event in events {
        match event {
            Event::Start(element) => {
                if depth == 0 && local_name(element.name().as_ref()) == local {
                    return true;
                }
                depth = depth.saturating_add(1);
            }
            Event::Empty(element) if depth == 0 && local_name(element.name().as_ref()) == local => {
                return true;
            }
            Event::End(_) => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    false
}

fn resize_images_in_subtree(events: &mut Vec<Event<'static>>, context: &mut PartContext<'_>) {
    let mut target = None;
    let mut image_index = None;
    for (index, event) in events.iter().enumerate() {
        match event {
            Event::Start(element) | Event::Empty(element) => {
                let name = local_name(element.name().as_ref()).to_owned();
                if name == "extent" && target.is_none() {
                    let cx =
                        attribute_value(element, "cx").and_then(|value| value.parse::<i64>().ok());
                    let cy =
                        attribute_value(element, "cy").and_then(|value| value.parse::<i64>().ok());
                    if let (Some(cx), Some(cy)) = (cx, cy) {
                        target = emu_dimensions_to_pixels(cx, cy);
                    }
                } else if name == "shape" && target.is_none() {
                    target = attribute_value(element, "style")
                        .and_then(|style| vml_style_dimensions_to_pixels(&style));
                }
                if image_index.is_none()
                    && ((name == "blip" && attribute_value(element, "embed").is_some())
                        || (name == "imagedata"
                            && (attribute_value(element, "id").is_some()
                                || attribute_value(element, "relid").is_some())))
                {
                    image_index = Some(index);
                }
            }
            _ => {}
        }
    }
    let (Some((width, height)), Some(image_index)) = (target, image_index) else {
        return;
    };
    let Some(Event::Start(element) | Event::Empty(element)) = events.get_mut(image_index) else {
        return;
    };
    let name = local_name(element.name().as_ref()).to_owned();
    let (attr_local, original_id) = if name == "blip" {
        (
            "embed",
            attribute_value(element, "embed").unwrap_or_default(),
        )
    } else {
        let id = attribute_value(element, "id")
            .or_else(|| attribute_value(element, "relid"))
            .unwrap_or_default();
        ("id", id)
    };
    if original_id.is_empty() {
        return;
    }
    let (canvas_width, offset_x) = image_canvas(context, width, height);
    let Some(new_id) =
        resize_relationship_image(context, &original_id, width, height, canvas_width, offset_x)
    else {
        return;
    };
    if new_id != original_id {
        let replacement = rewrite_element_attributes(element, |key, value| {
            let key_local = local_name(key);
            ((key_local == attr_local || (name == "imagedata" && key_local == "relid"))
                && value == original_id)
                .then(|| new_id.clone())
        });
        if let Some(slot) = events.get_mut(image_index) {
            *slot = match slot {
                Event::Start(_) => Event::Start(replacement),
                Event::Empty(_) => Event::Empty(replacement),
                _ => return,
            };
        }
    }
}

fn resize_relationship_image(
    context: &mut PartContext<'_>,
    original_id: &str,
    width: u32,
    height: u32,
    canvas_width: u32,
    offset_x: u32,
) -> Option<String> {
    let cache_key = (
        original_id.to_owned(),
        width,
        height,
        canvas_width,
        offset_x,
    );
    if let Some(existing) = context.relationships.resized_ids.get(&cache_key) {
        return Some(existing.clone());
    }
    let relationship_index = *context.relationships.by_id.get(original_id)?;
    let relationship = context
        .relationships
        .entries
        .get(relationship_index)?
        .clone();
    if relationship.target_mode.as_deref() == Some("External") {
        return None;
    }
    let original_path = relationship.resolved_target?;
    let original_bytes = context.package.entries.get(&original_path)?.clone();
    let dimensions = image::ImageReader::new(Cursor::new(original_bytes.as_slice()))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()?;
    if dimensions == (width, height) && canvas_width == width && offset_x == 0 {
        context
            .relationships
            .resized_ids
            .insert(cache_key, original_id.to_owned());
        return Some(original_id.to_owned());
    }
    let new_media = context.package.ensure_resized_media(
        &original_path,
        &original_bytes,
        width,
        height,
        canvas_width,
        offset_x,
    )?;
    if new_media == original_path {
        context
            .relationships
            .resized_ids
            .insert(cache_key, original_id.to_owned());
        return Some(original_id.to_owned());
    }
    let new_id = context.relationships.add_image_relationship(
        context.part_name,
        &relationship.rel_type,
        &new_media,
    );
    context
        .relationships
        .resized_ids
        .insert(cache_key, new_id.clone());
    Some(new_id)
}

fn image_canvas(context: &PartContext<'_>, width: u32, height: u32) -> (u32, u32) {
    if context.in_table > 0 || context.in_textbox > 0 {
        return (width, 0);
    }
    let Some((content_width, content_height)) = context.content_size_px else {
        return (width, 0);
    };
    if height > content_height || content_width <= width {
        return (width, 0);
    }
    match context.image_alignment {
        ImageAlignment::Left => (content_width, 0),
        ImageAlignment::Center => (width, 0),
        ImageAlignment::Right => (content_width, content_width - width),
    }
}

fn paragraph_image_alignment(events: &[Event<'static>]) -> ImageAlignment {
    let Some((start, end)) = direct_child_range(events, "pPr") else {
        return ImageAlignment::Left;
    };
    let Some(value) = direct_child_attribute(&events[start + 1..end], "jc", "val") else {
        return ImageAlignment::Left;
    };
    match value.as_str() {
        "center" => ImageAlignment::Center,
        "right" | "end" => ImageAlignment::Right,
        _ => ImageAlignment::Left,
    }
}

fn page_content_size_px(events: &[Event<'static>]) -> Option<(u32, u32)> {
    let mut sections = events.iter().enumerate().filter_map(|(index, event)| {
        let element = match event {
            Event::Start(element) | Event::Empty(element) => element,
            _ => return None,
        };
        (local_name(element.name().as_ref()) == "sectPr").then_some((index, event))
    });
    let (index, event) = sections.next()?;
    if sections.next().is_some() {
        return None;
    }
    let section_events = match event {
        Event::Start(_) => &events[index + 1..matching_end(events, index)?],
        Event::Empty(_) => &[][..],
        _ => return None,
    };
    let page_size = section_events.iter().find_map(|event| match event {
        Event::Start(element) | Event::Empty(element)
            if local_name(element.name().as_ref()) == "pgSz" =>
        {
            Some(element)
        }
        _ => None,
    })?;
    let page_width = attribute_value(page_size, "w")?.parse::<i64>().ok()?;
    let page_height = attribute_value(page_size, "h")?.parse::<i64>().ok()?;
    let page_margins = section_events.iter().find_map(|event| match event {
        Event::Start(element) | Event::Empty(element)
            if local_name(element.name().as_ref()) == "pgMar" =>
        {
            Some(element)
        }
        _ => None,
    });
    let margin = |name: &str| {
        page_margins
            .and_then(|margins| attribute_value(margins, name))
            .and_then(|value| value.parse::<i64>().ok())
            .unwrap_or(1_440)
    };
    let left = margin("left");
    let right = margin("right");
    let top = margin("top");
    let bottom = margin("bottom");
    let width = page_width.checked_sub(left)?.checked_sub(right)?;
    let height = page_height.checked_sub(top)?.checked_sub(bottom)?;
    if width <= 0 || height <= 0 {
        return None;
    }
    let width_px = ((width as f64) / 15.0).round();
    let height_px = ((height as f64) / 15.0).round();
    Some((
        rounded_dimension(width_px)?.min(MAX_IMAGE_DIMENSION),
        rounded_dimension(height_px)?.min(MAX_IMAGE_DIMENSION),
    ))
}

fn is_single_column_section(events: &[Event<'static>]) -> bool {
    !events.iter().any(|event| {
        let element = match event {
            Event::Start(element) | Event::Empty(element) => element,
            _ => return false,
        };
        local_name(element.name().as_ref()) == "cols"
            && attribute_value(element, "num")
                .and_then(|value| value.parse::<u32>().ok())
                .is_some_and(|columns| columns > 1)
    })
}

fn ensure_table_borders(
    table: &BytesStart<'static>,
    children: &mut Vec<Event<'static>>,
    bordered_styles: &HashSet<String>,
) {
    let prefix = prefix_of(table.name().as_ref()).map(str::to_owned);
    let tbl_pr_name = prefixed(prefix.as_deref(), "tblPr");
    let tbl_pr = ensure_direct_child_start(children, "tblPr", &tbl_pr_name);
    if let Some((start, end)) = tbl_pr {
        let body = &children[start + 1..end];
        if direct_child_exists(body, "tblBorders") {
            return;
        }
        let table_style = direct_child_attribute(body, "tblStyle", "val");
        if table_style
            .as_deref()
            .is_some_and(|style| bordered_styles.contains(style))
        {
            return;
        }
        let border = default_table_borders(prefix.as_deref());
        let insertion = border_insertion_index(&children[start + 1..end])
            .map_or(end, |offset| start + 1 + offset);
        children.splice(insertion..insertion, border);
    } else {
        let mut properties = vec![make_start(&tbl_pr_name)];
        properties.extend(default_table_borders(prefix.as_deref()));
        properties.push(make_end(&tbl_pr_name));
        let insertion = children
            .iter()
            .position(|event| !is_ignorable_whitespace(event))
            .unwrap_or(children.len());
        children.splice(insertion..insertion, properties);
    }
}

fn apply_default_paragraph_spacing(
    paragraph: &BytesStart<'static>,
    children: &mut Vec<Event<'static>>,
    defaults: &WordStyleDefaults,
) {
    let prefix = prefix_of(paragraph.name().as_ref()).map(str::to_owned);
    let ppr_name = prefixed(prefix.as_deref(), "pPr");
    let ppr_range = ensure_direct_child_start(children, "pPr", &ppr_name);
    if let Some((start, end)) = ppr_range {
        let body = &children[start + 1..end];
        let paragraph_style = direct_child_attribute(body, "pStyle", "val");
        let preserve_toc_spacing = paragraph_is_toc(children, defaults);
        let preserve_line_spacing = preserve_toc_spacing
            || paragraph_style
                .as_ref()
                .is_some_and(|style| defaults.line_spaced_paragraph_styles.contains(style))
            || defaults.default_line_spacing;
        let preserve_after_spacing = preserve_toc_spacing
            || paragraph_style
                .as_ref()
                .is_some_and(|style| defaults.after_spaced_paragraph_styles.contains(style))
            || defaults.default_after_spacing;
        if let Some(spacing_index) = direct_child_event_index(body, "spacing") {
            let mut attributes = Vec::new();
            if !preserve_line_spacing {
                attributes.push(("line", "280"));
                attributes.push(("lineRule", "auto"));
            }
            if !preserve_after_spacing {
                attributes.push(("after", "0"));
            }
            if attributes.is_empty() {
                return;
            }
            let mut spacing = match &body[spacing_index] {
                Event::Start(element) | Event::Empty(element) => element.clone(),
                _ => return,
            };
            let existing = spacing
                .attributes()
                .with_checks(false)
                .flatten()
                .map(|attribute| local_name(attribute.key.as_ref()).to_owned())
                .collect::<HashSet<_>>();
            let attributes = attributes
                .into_iter()
                .filter(|(key, _)| {
                    !existing.contains(*key)
                        && !(*key == "after"
                            && (existing.contains("after") || existing.contains("afterLines")))
                })
                .collect::<Vec<_>>();
            if attributes.is_empty() {
                return;
            }
            add_element_attributes(&mut spacing, prefix.as_deref(), &attributes);
            let replacement = match &children[start + 1 + spacing_index] {
                Event::Start(_) => Event::Start(spacing),
                Event::Empty(_) => Event::Empty(spacing),
                _ => return,
            };
            children[start + 1 + spacing_index] = replacement;
            return;
        }
        let mut attributes = Vec::new();
        if !preserve_line_spacing {
            attributes.push(("line", "280"));
            attributes.push(("lineRule", "auto"));
        }
        if !preserve_after_spacing {
            attributes.push(("after", "0"));
        }
        if !attributes.is_empty() {
            let mut spacing = BytesStart::new(prefixed(prefix.as_deref(), "spacing"));
            add_element_attributes(&mut spacing, prefix.as_deref(), &attributes);
            let insertion = paragraph_spacing_insertion_index(&children[start + 1..end])
                .map_or(end, |offset| start + 1 + offset);
            children.insert(insertion, Event::Empty(spacing));
        }
    } else {
        if defaults.default_line_spacing && defaults.default_after_spacing {
            return;
        }
        let mut attributes = Vec::new();
        if !defaults.default_line_spacing {
            attributes.push(("line", "280"));
            attributes.push(("lineRule", "auto"));
        }
        if !defaults.default_after_spacing {
            attributes.push(("after", "0"));
        }
        let mut properties = vec![make_start(&ppr_name)];
        let mut spacing = BytesStart::new(prefixed(prefix.as_deref(), "spacing"));
        add_element_attributes(&mut spacing, prefix.as_deref(), &attributes);
        properties.push(Event::Empty(spacing));
        properties.push(make_end(&ppr_name));
        let insertion = children
            .iter()
            .position(|event| !is_ignorable_whitespace(event))
            .unwrap_or(children.len());
        children.splice(insertion..insertion, properties);
    }
}

fn paragraph_is_toc(children: &[Event<'static>], defaults: &WordStyleDefaults) -> bool {
    if let Some((start, end)) = direct_child_range(children, "pPr")
        && direct_child_attribute(&children[start + 1..end], "pStyle", "val")
            .is_some_and(|style| defaults.toc_paragraph_styles.contains(&style))
    {
        return true;
    }
    children.iter().any(|event| {
        let element = match event {
            Event::Start(element) | Event::Empty(element)
                if local_name(element.name().as_ref()) == "hyperlink" =>
            {
                element
            }
            _ => return false,
        };
        attribute_value(element, "anchor")
            .is_some_and(|anchor| anchor.trim().to_ascii_lowercase().starts_with("_toc"))
    })
}

fn remove_toc_hyperlink_style(
    events: &mut Vec<Event<'static>>,
    hyperlink_styles: &HashSet<String>,
) {
    if hyperlink_styles.is_empty() {
        return;
    }
    let mut output = Vec::with_capacity(events.len());
    let mut index = 0_usize;
    while index < events.len() {
        let event = events[index].clone();
        match &event {
            Event::Start(element)
                if matches!(local_name(element.name().as_ref()), "p" | "txbxContent") =>
            {
                let Some(end) = matching_end(events, index) else {
                    output.push(event);
                    index += 1;
                    continue;
                };
                output.extend(events[index..=end].iter().cloned());
                index = end + 1;
            }
            Event::Start(element) if local_name(element.name().as_ref()) == "rPr" => {
                let Some(end) = matching_end(events, index) else {
                    output.push(event);
                    index += 1;
                    continue;
                };
                output.extend(remove_hyperlink_rstyle(
                    &events[index..=end],
                    hyperlink_styles,
                ));
                index = end + 1;
            }
            _ => {
                output.push(event);
                index += 1;
            }
        }
    }
    *events = output;
}

fn remove_hyperlink_rstyle(
    properties: &[Event<'static>],
    hyperlink_styles: &HashSet<String>,
) -> Vec<Event<'static>> {
    let Some((start, end)) = matching_start_end(properties, 0) else {
        return properties.to_vec();
    };
    let mut output = Vec::with_capacity(properties.len());
    output.extend(properties[..=start].iter().cloned());
    let mut index = start + 1;
    while index < end {
        let remove = match &properties[index] {
            Event::Start(element) | Event::Empty(element)
                if local_name(element.name().as_ref()) == "rStyle" =>
            {
                attribute_value(element, "val")
                    .is_some_and(|style| hyperlink_styles.contains(&style))
            }
            _ => false,
        };
        if remove {
            if matches!(&properties[index], Event::Start(_))
                && let Some(item_end) = matching_end(properties, index)
            {
                index = item_end + 1;
            } else {
                index += 1;
            }
            continue;
        }
        output.push(properties[index].clone());
        index += 1;
    }
    output.extend(properties[end..].iter().cloned());
    output
}

fn matching_start_end(events: &[Event<'static>], start: usize) -> Option<(usize, usize)> {
    let event = events.get(start)?;
    if !matches!(event, Event::Start(_)) {
        return None;
    }
    matching_end(events, start).map(|end| (start, end))
}

fn preserve_blank_paragraph_line(
    paragraph: &BytesStart<'static>,
    children: &mut Vec<Event<'static>>,
) {
    if !paragraph_needs_blank_line(children) {
        return;
    }
    let prefix = prefix_of(paragraph.name().as_ref()).map(str::to_owned);
    let run_properties = paragraph_mark_run_properties(children).unwrap_or_default();
    let run_name = prefixed(prefix.as_deref(), "r");
    let text_name = prefixed(prefix.as_deref(), "t");
    let mut text = BytesStart::new(text_name.clone());
    text.push_attribute(("xml:space", "preserve"));
    children.push(make_start(&run_name));
    children.extend(run_properties);
    children.push(Event::Start(text));
    children.push(Event::Text(BytesText::new(BLANK_PARAGRAPH_MARKER_TEXT)));
    children.push(make_end(&text_name));
    children.push(make_end(&run_name));
}

fn paragraph_needs_blank_line(events: &[Event<'static>]) -> bool {
    let mut in_text = false;
    for event in events {
        match event {
            Event::Start(element) => {
                let element_name = element.name();
                let name = local_name(element_name.as_ref());
                match name {
                    "t" => in_text = true,
                    "sectPr" | "drawing" | "pict" | "object" | "chart" | "sym" => return false,
                    "br" if attribute_value(element, "type")
                        .is_some_and(|kind| matches!(kind.as_str(), "page" | "column")) =>
                    {
                        return false;
                    }
                    _ => {}
                }
            }
            Event::Empty(element) => {
                let element_name = element.name();
                let name = local_name(element_name.as_ref());
                if matches!(
                    name,
                    "sectPr" | "drawing" | "pict" | "object" | "chart" | "sym"
                ) || (name == "br"
                    && attribute_value(element, "type")
                        .is_some_and(|kind| matches!(kind.as_str(), "page" | "column")))
                {
                    return false;
                }
            }
            Event::Text(text) if in_text => {
                if text.chars().any(|character| !character.is_whitespace()) {
                    return false;
                }
            }
            Event::CData(text)
                if in_text
                    && text
                        .as_ref()
                        .chars()
                        .any(|character| !character.is_whitespace()) =>
            {
                return false;
            }
            Event::End(element) if local_name(element.name().as_ref()) == "t" => {
                in_text = false;
            }
            _ => {}
        }
    }
    true
}

fn paragraph_mark_run_properties(events: &[Event<'static>]) -> Option<Vec<Event<'static>>> {
    if let Some((start, end)) = direct_child_range(events, "pPr") {
        let properties = &events[start + 1..end];
        if let Some((start, end)) = direct_child_range(properties, "rPr") {
            return Some(properties[start..=end].to_vec());
        }
    }
    let mut depth = 0_usize;
    for (index, event) in events.iter().enumerate() {
        match event {
            Event::Start(element) if depth == 0 && local_name(element.name().as_ref()) == "r" => {
                let end = matching_end(events, index)?;
                let body = &events[index + 1..end];
                if let Some((start, end)) = direct_child_range(body, "rPr") {
                    return Some(body[start..=end].to_vec());
                }
            }
            Event::Start(_) => depth = depth.saturating_add(1),
            Event::End(_) => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    None
}

fn paragraph_spacing_insertion_index(events: &[Event<'static>]) -> Option<usize> {
    let mut depth = 0_usize;
    for (index, event) in events.iter().enumerate() {
        match event {
            Event::Start(element) if depth == 0 => {
                if matches!(
                    local_name(element.name().as_ref()),
                    "ind"
                        | "contextualSpacing"
                        | "mirrorIndents"
                        | "suppressOverlap"
                        | "jc"
                        | "textDirection"
                        | "textAlignment"
                        | "textboxTightWrap"
                        | "outlineLvl"
                        | "divId"
                        | "cnfStyle"
                        | "rPr"
                        | "sectPr"
                        | "pPrChange"
                ) {
                    return Some(index);
                }
                depth = depth.saturating_add(1);
            }
            Event::Empty(element) if depth == 0 => {
                if matches!(
                    local_name(element.name().as_ref()),
                    "ind"
                        | "contextualSpacing"
                        | "mirrorIndents"
                        | "suppressOverlap"
                        | "jc"
                        | "textDirection"
                        | "textAlignment"
                        | "textboxTightWrap"
                        | "outlineLvl"
                        | "divId"
                        | "cnfStyle"
                        | "rPr"
                        | "sectPr"
                        | "pPrChange"
                ) {
                    return Some(index);
                }
            }
            Event::Start(_) => {
                depth = depth.saturating_add(1);
            }
            Event::End(_) => {
                depth = depth.saturating_sub(1);
            }
            _ => {}
        }
    }
    None
}

fn add_element_attributes(
    element: &mut BytesStart<'static>,
    prefix: Option<&str>,
    attributes: &[(&str, &str)],
) {
    let existing = element
        .attributes()
        .with_checks(false)
        .flatten()
        .map(|attribute| local_name(attribute.key.as_ref()).to_owned())
        .collect::<HashSet<_>>();
    for (key, value) in attributes {
        if existing.contains(*key) {
            continue;
        }
        let key = prefixed(prefix, key);
        element.push_attribute((key.as_str(), *value));
    }
}

fn normalize_table_borders(borders: &BytesStart<'static>, children: &mut Vec<Event<'static>>) {
    let prefix = prefix_of(borders.name().as_ref()).map(str::to_owned);
    let mut present = HashSet::new();
    let mut output = Vec::with_capacity(children.len() + 6);
    let mut index = 0_usize;
    while index < children.len() {
        let event = children[index].clone();
        match &event {
            Event::Start(element) | Event::Empty(element) => {
                let local = local_name(element.name().as_ref()).to_owned();
                if is_table_border_side(&local) {
                    present.insert(local.clone());
                    let value = attribute_value(element, "val").unwrap_or_default();
                    let size = attribute_value(element, "sz")
                        .and_then(|value| value.parse::<u32>().ok())
                        .unwrap_or(0);
                    if matches!(value.as_str(), "" | "nil" | "none") && size == 0 {
                        output.push(white_border_side(prefix.as_deref(), &local));
                        if matches!(event, Event::Start(_))
                            && let Some(end) = matching_end(children, index)
                        {
                            index = end + 1;
                            continue;
                        }
                    } else {
                        output.push(event);
                    }
                } else {
                    output.push(event);
                }
            }
            _ => output.push(event),
        }
        index += 1;
    }
    for side in ["top", "left", "bottom", "right", "insideH", "insideV"] {
        if !present.contains(side) {
            output.push(white_border_side(prefix.as_deref(), side));
        }
    }
    *children = output;
}

fn default_table_borders(prefix: Option<&str>) -> Vec<Event<'static>> {
    let borders_name = prefixed(prefix, "tblBorders");
    let mut events = vec![make_start(&borders_name)];
    events.extend(default_border_sides_with_prefix(prefix));
    events.push(make_end(&borders_name));
    events
}

fn default_border_sides(element: &BytesStart<'static>) -> Vec<Event<'static>> {
    default_border_sides_with_prefix(prefix_of(element.name().as_ref()))
}

fn default_border_sides_with_prefix(prefix: Option<&str>) -> Vec<Event<'static>> {
    ["top", "left", "bottom", "right", "insideH", "insideV"]
        .into_iter()
        .map(|side| white_border_side(prefix, side))
        .collect()
}

fn white_border_side(prefix: Option<&str>, side: &str) -> Event<'static> {
    border_side_empty(
        prefix,
        side,
        &[
            ("val", "single"),
            ("sz", "1"),
            ("space", "0"),
            ("color", WHITE_BORDER),
        ],
    )
}

fn border_side_empty(
    prefix: Option<&str>,
    local: &str,
    attributes: &[(&str, &str)],
) -> Event<'static> {
    let mut element = BytesStart::new(prefixed(prefix, local));
    for (key, value) in attributes {
        let key = prefixed(prefix, key);
        element.push_attribute((key.as_str(), *value));
    }
    Event::Empty(element)
}

fn border_insertion_index(events: &[Event<'static>]) -> Option<usize> {
    let mut depth = 0_usize;
    for (index, event) in events.iter().enumerate() {
        match event {
            Event::Start(element) if depth == 0 => {
                if matches!(
                    local_name(element.name().as_ref()),
                    "shd"
                        | "tblLayout"
                        | "tblCellMar"
                        | "tblLook"
                        | "tblCaption"
                        | "tblDescription"
                        | "tblPrChange"
                ) {
                    return Some(index);
                }
                depth = depth.saturating_add(1);
            }
            Event::Empty(element)
                if depth == 0
                    && matches!(
                        local_name(element.name().as_ref()),
                        "shd"
                            | "tblLayout"
                            | "tblCellMar"
                            | "tblLook"
                            | "tblCaption"
                            | "tblDescription"
                            | "tblPrChange"
                    ) =>
            {
                return Some(index);
            }
            Event::End(_) => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    None
}

fn direct_child_range(events: &[Event<'static>], name: &str) -> Option<(usize, usize)> {
    let mut depth = 0_usize;
    for (index, event) in events.iter().enumerate() {
        match event {
            Event::Start(element) if depth == 0 && local_name(element.name().as_ref()) == name => {
                return matching_end(events, index).map(|end| (index, end));
            }
            Event::Start(_) => depth = depth.saturating_add(1),
            Event::End(_) => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    None
}

fn direct_child_event_index(events: &[Event<'static>], name: &str) -> Option<usize> {
    let mut depth = 0_usize;
    for (index, event) in events.iter().enumerate() {
        match event {
            Event::Start(element) if depth == 0 => {
                if local_name(element.name().as_ref()) == name {
                    return Some(index);
                }
                depth = depth.saturating_add(1);
            }
            Event::Empty(element) if depth == 0 && local_name(element.name().as_ref()) == name => {
                return Some(index);
            }
            Event::Start(_) => depth = depth.saturating_add(1),
            Event::End(_) => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    None
}

fn ensure_direct_child_start(
    children: &mut Vec<Event<'static>>,
    name: &str,
    qualified_name: &str,
) -> Option<(usize, usize)> {
    if let Some(range) = direct_child_range(children, name) {
        return Some(range);
    }
    let index = direct_child_event_index(children, name)?;
    let Event::Empty(element) = &children[index] else {
        return None;
    };
    let mut start = element.clone();
    start.set_name(qualified_name);
    children[index] = Event::Start(start);
    children.insert(index + 1, make_end(qualified_name));
    Some((index, index + 1))
}

fn direct_child_attribute(
    events: &[Event<'static>],
    child: &str,
    attribute: &str,
) -> Option<String> {
    let mut depth = 0_usize;
    for event in events {
        match event {
            Event::Start(element) | Event::Empty(element)
                if depth == 0 && local_name(element.name().as_ref()) == child =>
            {
                return attribute_value(element, attribute);
            }
            Event::Start(_) => depth = depth.saturating_add(1),
            Event::End(_) => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    None
}

fn rewrite_font_events(events: &[Event<'static>]) -> Vec<Event<'static>> {
    let mut output = Vec::with_capacity(events.len());
    for event in events {
        match event {
            Event::Start(element) => {
                output.push(Event::Start(rewrite_start_element(element)));
            }
            Event::Empty(element) => {
                output.push(Event::Empty(rewrite_start_element(element)));
            }
            Event::End(_) => {
                output.push(event.clone());
            }
            _ => {
                output.push(event.clone());
            }
        }
    }
    output
}

fn rewrite_start_element(element: &BytesStart<'static>) -> BytesStart<'static> {
    let local = local_name(element.name().as_ref()).to_owned();
    rewrite_element_attributes(element, |key, value| {
        let key_local = local_name(key);
        if local == "rFonts" && matches!(key_local, "ascii" | "hAnsi" | "eastAsia" | "cs") {
            return font_alias(value).map(str::to_owned);
        }
        if key_local == "typeface" {
            return font_alias(value).map(str::to_owned);
        }
        None
    })
}

fn rename_element(element: &BytesStart<'static>, local: &str) -> BytesStart<'static> {
    let mut renamed = element.clone();
    let name = renamed_name(element.name().as_ref(), local);
    renamed.set_name(&name);
    renamed
}

fn renamed_name(name: &str, local: &str) -> String {
    match prefix_of(name) {
        Some(prefix) => format!("{prefix}:{local}"),
        None => local.to_owned(),
    }
}

fn rewrite_element_attributes(
    element: &BytesStart<'static>,
    mut transform: impl FnMut(&str, &str) -> Option<String>,
) -> BytesStart<'static> {
    let mut output = BytesStart::new(element.name().as_ref().to_owned());
    for attribute in element.attributes().with_checks(false).flatten() {
        let key = attribute.key.as_ref();
        let value = attribute.value.as_ref();
        if let Some(replacement) = transform(key, value) {
            output.push_attribute((key, replacement.as_str()));
        } else {
            output.push_attribute((key, value));
        }
    }
    output
}

fn namespace_attributes(element: &BytesStart<'static>) -> Vec<(String, String)> {
    element
        .attributes()
        .with_checks(false)
        .flatten()
        .filter_map(|attribute| {
            let key = attribute.key.as_ref();
            (key == "xmlns" || key.starts_with("xmlns:"))
                .then(|| (key.to_owned(), attribute.value.into_owned()))
        })
        .collect()
}

fn add_namespaces_to_first(events: &mut [Event<'static>], namespaces: &[(String, String)]) {
    if namespaces.is_empty() {
        return;
    }
    for event in events {
        let element = match event {
            Event::Start(element) | Event::Empty(element) => element,
            _ => continue,
        };
        let existing = element
            .attributes()
            .with_checks(false)
            .flatten()
            .map(|attribute| attribute.key.as_ref().to_owned())
            .collect::<HashSet<_>>();
        let mut rebuilt = BytesStart::new(element.name().as_ref().to_owned());
        for (key, value) in namespaces {
            if !existing.contains(key) {
                rebuilt.push_attribute((key.as_str(), value.as_str()));
            }
        }
        for attribute in element.attributes().with_checks(false).flatten() {
            rebuilt.push_attribute((attribute.key.as_ref(), attribute.value.as_ref()));
        }
        *element = rebuilt;
        return;
    }
}

fn attribute_value(element: &BytesStart<'_>, name: &str) -> Option<String> {
    element
        .attributes()
        .with_checks(false)
        .flatten()
        .find(|attribute| local_name(attribute.key.as_ref()) == name)
        .map(|attribute| attribute.value.into_owned())
}

fn emu_dimensions_to_pixels(cx: i64, cy: i64) -> Option<(u32, u32)> {
    if cx <= 0 || cy <= 0 {
        return None;
    }
    rounded_dimension(cx as f64 / 9_525.0)
        .zip(rounded_dimension(cy as f64 / 9_525.0))
        .filter(|(width, height)| *width > 0 && *height > 0)
}

fn vml_style_dimensions_to_pixels(style: &str) -> Option<(u32, u32)> {
    let mut width = None;
    let mut height = None;
    for declaration in style.split(';') {
        let Some((name, value)) = declaration.split_once(':') else {
            continue;
        };
        match name.trim().to_ascii_lowercase().as_str() {
            "width" => width = vml_length_to_pixels(value.trim()),
            "height" => height = vml_length_to_pixels(value.trim()),
            _ => {}
        }
    }
    width.zip(height)
}

fn vml_length_to_pixels(value: &str) -> Option<u32> {
    let value = value.trim().to_ascii_lowercase();
    let (number, scale) = if let Some(number) = value.strip_suffix("pt") {
        (number, 96.0 / 72.0)
    } else if let Some(number) = value.strip_suffix("in") {
        (number, 96.0)
    } else if let Some(number) = value.strip_suffix("cm") {
        (number, 96.0 / 2.54)
    } else if let Some(number) = value.strip_suffix("mm") {
        (number, 96.0 / 25.4)
    } else if let Some(number) = value.strip_suffix("px") {
        (number, 1.0)
    } else {
        (value.as_str(), 96.0 / 72.0)
    };
    let number = number.trim().parse::<f64>().ok()?;
    rounded_dimension(number * scale).filter(|pixels| *pixels > 0)
}

fn rounded_dimension(value: f64) -> Option<u32> {
    let rounded = value.round();
    (rounded.is_finite() && rounded >= 0.0 && rounded <= f64::from(u32::MAX))
        .then_some(rounded as u32)
}

fn encode_image(image: &image::DynamicImage, original: &[u8]) -> Option<(Vec<u8>, &'static str)> {
    if original.starts_with(&[0xFF, 0xD8]) && !image.color().has_alpha() {
        let mut bytes = Vec::new();
        let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 90);
        if encoder.encode_image(image).is_ok() {
            return Some((bytes, "jpg"));
        }
    }
    let mut bytes = Vec::new();
    image
        .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
        .ok()?;
    Some((bytes, "png"))
}

#[derive(Debug, Default)]
struct WordStyleDefaults {
    bordered_table_styles: HashSet<String>,
    line_spaced_paragraph_styles: HashSet<String>,
    after_spaced_paragraph_styles: HashSet<String>,
    toc_paragraph_styles: HashSet<String>,
    hyperlink_character_styles: HashSet<String>,
    default_line_spacing: bool,
    default_after_spacing: bool,
}

impl WordStyleDefaults {
    fn parse(styles_xml: Option<&[u8]>) -> Self {
        let Some(styles_xml) = styles_xml.filter(|xml| xml.len() <= MAX_PART_BYTES) else {
            return Self::default();
        };
        Self::parse_bytes(styles_xml)
    }

    fn parse_bytes(styles_xml: &[u8]) -> Self {
        let Ok(xml) = str::from_utf8(styles_xml) else {
            return Self::default();
        };
        let Ok(document) = roxmltree::Document::parse(xml) else {
            return Self::default();
        };
        let default_spacing = document
            .descendants()
            .find(|node| node.is_element() && node.tag_name().name() == "pPrDefault")
            .and_then(|node| {
                node.descendants()
                    .find(|child| child.is_element() && child.tag_name().name() == "spacing")
            });
        let default_line_spacing =
            default_spacing.is_some_and(|spacing| spacing.attribute((WORD_NS, "line")).is_some());
        let default_after_spacing = default_spacing.is_some_and(|spacing| {
            spacing.attribute((WORD_NS, "after")).is_some()
                || spacing.attribute((WORD_NS, "afterLines")).is_some()
        });
        let mut table_definitions = HashMap::new();
        for style in document.descendants().filter(|node| {
            node.is_element()
                && node.tag_name().name() == "style"
                && node.attribute((WORD_NS, "type")) == Some("table")
        }) {
            let Some(id) = style.attribute((WORD_NS, "styleId")) else {
                continue;
            };
            let based_on = style
                .children()
                .find(|node| node.is_element() && node.tag_name().name() == "basedOn")
                .and_then(|node| node.attribute((WORD_NS, "val")))
                .map(str::to_owned);
            let has_borders = style
                .descendants()
                .filter(|node| node.is_element() && node.tag_name().name() == "tblBorders")
                .flat_map(|borders| borders.children())
                .filter(|node| node.is_element())
                .any(|side| {
                    let value = side.attribute((WORD_NS, "val")).unwrap_or_default();
                    let size = side
                        .attribute((WORD_NS, "sz"))
                        .and_then(|value| value.parse::<u32>().ok())
                        .unwrap_or(0);
                    !matches!(value, "" | "nil" | "none") || size > 0
                });
            table_definitions.insert(id.to_owned(), (based_on, has_borders));
        }
        let mut bordered = table_definitions
            .iter()
            .filter_map(|(id, (_, has_borders))| has_borders.then_some(id.clone()))
            .collect::<HashSet<_>>();
        close_style_dependencies(&table_definitions, &mut bordered);

        let mut line_definitions = HashMap::new();
        let mut after_definitions = HashMap::new();
        let mut toc_paragraph_styles = HashSet::new();
        for style in document.descendants().filter(|node| {
            node.is_element()
                && node.tag_name().name() == "style"
                && node.attribute((WORD_NS, "type")) == Some("paragraph")
        }) {
            let Some(id) = style.attribute((WORD_NS, "styleId")) else {
                continue;
            };
            if paragraph_style_is_toc(id, style_name(style).as_deref()) {
                toc_paragraph_styles.insert(id.to_owned());
            }
            let based_on = style
                .children()
                .find(|node| node.is_element() && node.tag_name().name() == "basedOn")
                .and_then(|node| node.attribute((WORD_NS, "val")))
                .map(str::to_owned);
            let spacing = style
                .children()
                .find(|node| node.is_element() && node.tag_name().name() == "pPr")
                .and_then(|paragraph_properties| {
                    paragraph_properties
                        .children()
                        .find(|node| node.is_element() && node.tag_name().name() == "spacing")
                });
            let has_line_spacing =
                spacing.is_some_and(|spacing| spacing.attribute((WORD_NS, "line")).is_some());
            let has_after_spacing = spacing.is_some_and(|spacing| {
                spacing.attribute((WORD_NS, "after")).is_some()
                    || spacing.attribute((WORD_NS, "afterLines")).is_some()
            });
            line_definitions.insert(id.to_owned(), (based_on.clone(), has_line_spacing));
            after_definitions.insert(id.to_owned(), (based_on, has_after_spacing));
        }
        let mut line_spaced = line_definitions
            .iter()
            .filter_map(|(id, (_, has_line_spacing))| has_line_spacing.then_some(id.clone()))
            .collect::<HashSet<_>>();
        close_style_dependencies(&line_definitions, &mut line_spaced);
        let mut after_spaced = after_definitions
            .iter()
            .filter_map(|(id, (_, has_after_spacing))| has_after_spacing.then_some(id.clone()))
            .collect::<HashSet<_>>();
        close_style_dependencies(&after_definitions, &mut after_spaced);
        let hyperlink_character_styles = document
            .descendants()
            .filter(|node| {
                node.is_element()
                    && node.tag_name().name() == "style"
                    && node.attribute((WORD_NS, "type")) == Some("character")
            })
            .filter_map(|style| {
                let id = style.attribute((WORD_NS, "styleId"))?;
                (id.trim().eq_ignore_ascii_case("hyperlink")
                    || style_name(style)
                        .is_some_and(|name| name.trim().eq_ignore_ascii_case("hyperlink")))
                .then(|| id.to_owned())
            })
            .collect();

        Self {
            bordered_table_styles: bordered,
            line_spaced_paragraph_styles: line_spaced,
            after_spaced_paragraph_styles: after_spaced,
            toc_paragraph_styles,
            hyperlink_character_styles,
            default_line_spacing,
            default_after_spacing,
        }
    }
}

fn style_name(style: roxmltree::Node<'_, '_>) -> Option<String> {
    style
        .children()
        .find(|node| node.is_element() && node.tag_name().name() == "name")
        .and_then(|node| node.attribute((WORD_NS, "val")))
        .map(str::to_owned)
}

fn paragraph_style_is_toc(id: &str, name: Option<&str>) -> bool {
    let id = id.trim().to_ascii_lowercase();
    let id_matches = id.strip_prefix("toc").is_some_and(|suffix| {
        suffix.is_empty() || suffix.chars().all(|character| character.is_ascii_digit())
    });
    let name_matches = name.is_some_and(|name| {
        let name = name.trim().to_ascii_lowercase();
        let suffix = name
            .strip_prefix("toc ")
            .or_else(|| name.strip_prefix("toc"));
        suffix.is_none_or(str::is_empty)
            || suffix.is_some_and(|value| value.chars().all(|ch| ch.is_ascii_digit()))
    });
    id_matches || name_matches
}

fn close_style_dependencies(
    definitions: &HashMap<String, (Option<String>, bool)>,
    enabled: &mut HashSet<String>,
) {
    loop {
        let mut changed = false;
        for (id, (based_on, _)) in definitions {
            if !enabled.contains(id)
                && based_on
                    .as_ref()
                    .is_some_and(|parent| enabled.contains(parent))
                && enabled.insert(id.clone())
            {
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
}

fn font_alias(name: &str) -> Option<&'static str> {
    let normalized = name
        .chars()
        .filter(|character| !character.is_whitespace() && *character != '-' && *character != '_')
        .flat_map(char::to_lowercase)
        .collect::<String>();
    match normalized.as_str() {
        "arial" | "arialnarrow" | "helvetica" | "helveticaneue" | "calibri" | "calibrilight"
        | "aptos" | "aptosdisplay" | "aptosnarrow" | "segoeui" | "tahoma" | "verdana"
        | "trebuchetms" | "centurygothic" | "gillsans" | "lucidasans" | "lucidagrande"
        | "roboto" | "opensans" | "liberationsans" => Some("Liberation Sans"),
        "timesnewroman" | "cambria" | "georgia" | "garamond" | "palatinolinotype"
        | "bookantiqua" | "liberationserif" => Some("Liberation Serif"),
        "couriernew" | "consolas" | "lucidaconsole" | "menlo" | "monaco" | "liberationmono" => {
            Some("Liberation Mono")
        }
        "microsoftyahei" | "microsoftyaheiui" | "pingfangsc" | "pingfangtc" | "simsun"
        | "nsimsun" | "simhei" | "dengxian" | "fangsong" | "kaiti" | "notosanssc"
        | "notosanscjksc" | "notosanscjk" | "msgothic" | "meiryo" | "yugothic" | "malgungothic"
        | "batang" | "gulim" => Some("Noto Sans SC"),
        _ => None,
    }
}

fn is_word_content_part(name: &str) -> bool {
    matches!(
        name,
        "word/document.xml" | "word/footnotes.xml" | "word/endnotes.xml" | "word/comments.xml"
    ) || ((name.starts_with("word/header") || name.starts_with("word/footer"))
        && name.ends_with(".xml"))
}

fn rels_name_for(part_name: &str) -> String {
    let (directory, file) = part_name.rsplit_once('/').unwrap_or(("", part_name));
    if directory.is_empty() {
        format!("_rels/{file}.rels")
    } else {
        format!("{directory}/_rels/{file}.rels")
    }
}

fn resolve_relationship_target(part_name: &str, target: &str) -> Option<String> {
    let target = target.trim();
    if let Some(absolute) = target.strip_prefix('/') {
        return normalize_package_path(absolute);
    }
    let directory = part_name
        .rsplit_once('/')
        .map_or("", |(directory, _)| directory);
    let combined = if directory.is_empty() {
        target.to_owned()
    } else {
        format!("{directory}/{target}")
    };
    normalize_package_path(&combined)
}

fn normalize_package_path(path: &str) -> Option<String> {
    let mut parts = Vec::new();
    for segment in path.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            segment => parts.push(segment),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

fn relative_package_target(part_name: &str, target_path: &str) -> String {
    let from = part_name
        .rsplit_once('/')
        .map_or("", |(directory, _)| directory);
    let from_parts = from
        .split('/')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>();
    let target_parts = target_path
        .split('/')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>();
    let mut common = 0_usize;
    while common < from_parts.len()
        && common < target_parts.len()
        && from_parts[common] == target_parts[common]
    {
        common += 1;
    }
    let mut parts = vec![".."; from_parts.len().saturating_sub(common)];
    parts.extend(target_parts.into_iter().skip(common));
    parts.join("/")
}

fn make_start(name: &str) -> Event<'static> {
    Event::Start(BytesStart::new(name.to_owned()))
}

fn make_end(name: &str) -> Event<'static> {
    Event::End(BytesEnd::new(name.to_owned()))
}

fn is_ignorable_whitespace(event: &Event<'static>) -> bool {
    matches!(event, Event::Text(text) if text.as_ref().trim().is_empty())
}

fn local_name(name: &str) -> &str {
    name.rsplit_once(':').map_or(name, |(_, local)| local)
}

fn prefix_of(name: &str) -> Option<&str> {
    name.rsplit_once(':').map(|(prefix, _)| prefix)
}

fn prefixed(prefix: Option<&str>, local: &str) -> String {
    match prefix {
        Some(prefix) => format!("{prefix}:{local}"),
        None => local.to_owned(),
    }
}

fn xml_escape_attribute(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            _ => escaped.push(character),
        }
    }
    escaped
}

fn is_table_border_side(name: &str) -> bool {
    matches!(
        name,
        "top" | "left" | "bottom" | "right" | "insideH" | "insideV"
    )
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::io::Cursor;

    use super::*;

    const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    const DOCUMENT_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
 xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"
 xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"
 xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"
 xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"
 xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"
 xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape">
  <w:body>
    <w:p>
      <w:pPr><w:spacing w:after="100"/></w:pPr>
      <w:ins w:id="1"><w:r><w:t xml:space="preserve">ADDED </w:t></w:r></w:ins>
      <w:del w:id="2"><w:r><w:delText>REMOVED</w:delText></w:r></w:del>
      <w:r>
        <w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/></w:rPr>
        <w:t>Font alias</w:t>
      </w:r>
    </w:p>
    <w:p>
      <w:r>
        <mc:AlternateContent>
          <mc:Choice Requires="wps">
            <w:drawing>
              <wp:inline>
                <wp:extent cx="1000000" cy="500000"/>
                <a:graphic>
                  <a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture">
                    <pic:pic>
                      <pic:nvPicPr><pic:cNvPr id="0" name="test.png"/><pic:cNvPicPr/></pic:nvPicPr>
                      <pic:blipFill>
                        <a:blip r:embed="rIdImage"/>
                        <a:stretch><a:fillRect/></a:stretch>
                      </pic:blipFill>
                      <pic:spPr>
                        <a:xfrm><a:off x="0" y="0"/><a:ext cx="1000000" cy="500000"/></a:xfrm>
                        <a:prstGeom prst="rect"><a:avLst/></a:prstGeom>
                      </pic:spPr>
                    </pic:pic>
                  </a:graphicData>
                </a:graphic>
              </wp:inline>
            </w:drawing>
          </mc:Choice>
          <mc:Fallback><w:r><w:t>fallback image</w:t></w:r></mc:Fallback>
        </mc:AlternateContent>
      </w:r>
    </w:p>
    <w:p>
      <w:r>
        <mc:AlternateContent>
          <mc:Choice Requires="wps">
            <w:drawing>
              <wp:inline>
                <wp:extent cx="1000000" cy="500000"/>
                <a:graphic>
                  <a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape">
                    <wps:wsp>
                      <wps:txbx>
                        <w:txbxContent>
                          <w:p><w:r><w:t>IN TEXTBOX</w:t></w:r></w:p>
                        </w:txbxContent>
                      </wps:txbx>
                      <wps:bodyPr/>
                    </wps:wsp>
                  </a:graphicData>
                </a:graphic>
              </wp:inline>
            </w:drawing>
          </mc:Choice>
          <mc:Fallback><w:r><w:t>[textbox]</w:t></w:r></mc:Fallback>
        </mc:AlternateContent>
      </w:r>
    </w:p>
    <w:p>
      <w:pPr><w:pStyle w:val="Spaced"/></w:pPr>
      <w:r><w:t>Styled spacing</w:t></w:r>
    </w:p>
    <w:p>
      <w:pPr/>
      <w:r><w:t>Empty properties</w:t></w:r>
    </w:p>
    <w:p>
      <w:pPr>
        <w:rPr><w:sz w:val="40"/><w:szCs w:val="40"/></w:rPr>
      </w:pPr>
    </w:p>
    <w:p>
      <w:pPr><w:pStyle w:val="TOC1"/></w:pPr>
      <w:hyperlink w:anchor="Target">
        <w:r><w:rPr><w:rStyle w:val="Hyperlink"/></w:rPr><w:t>TOC entry</w:t></w:r>
        <w:r><w:tab/></w:r>
        <w:r><w:t>2</w:t></w:r>
      </w:hyperlink>
    </w:p>
    <w:p>
      <w:hyperlink w:anchor="Target">
        <w:r><w:rPr><w:rStyle w:val="Hyperlink"/></w:rPr><w:t>Body link</w:t></w:r>
      </w:hyperlink>
    </w:p>
    <w:tbl>
      <w:tr><w:tc><w:p><w:r><w:t>A1</w:t></w:r></w:p></w:tc></w:tr>
    </w:tbl>
    <w:tbl>
      <w:tblPr>
        <w:tblBorders>
          <w:top w:val="single" w:sz="4" w:space="0" w:color="000000"/>
          <w:left w:val="single" w:sz="4" w:space="0" w:color="000000"/>
          <w:bottom w:val="single" w:sz="4" w:space="0" w:color="000000"/>
          <w:right w:val="single" w:sz="4" w:space="0" w:color="000000"/>
          <w:insideH w:val="single" w:sz="4" w:space="0" w:color="000000"/>
          <w:insideV w:val="single" w:sz="4" w:space="0" w:color="000000"/>
        </w:tblBorders>
      </w:tblPr>
      <w:tr><w:tc><w:p><w:r><w:t>B1</w:t></w:r></w:p></w:tc></w:tr>
    </w:tbl>
    <w:sectPr>
      <w:pgSz w:w="12240" w:h="15840"/>
      <w:pgMar w:top="1440" w:right="1800" w:bottom="1440" w:left="1800"/>
    </w:sectPr>
  </w:body>
</w:document>"#;

    const STYLES_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:docDefaults>
    <w:pPrDefault/>
    <w:rPrDefault>
      <w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/></w:rPr>
    </w:rPrDefault>
  </w:docDefaults>
  <w:style w:type="paragraph" w:default="1" w:styleId="Normal">
    <w:name w:val="Normal"/>
  </w:style>
  <w:style w:type="paragraph" w:styleId="Spaced">
    <w:name w:val="Spaced"/>
    <w:pPr><w:spacing w:after="240" w:line="360" w:lineRule="auto"/></w:pPr>
  </w:style>
  <w:style w:type="paragraph" w:styleId="TOC1">
    <w:name w:val="toc 1"/>
    <w:pPr>
      <w:tabs><w:tab w:val="right" w:leader="dot" w:pos="9000"/></w:tabs>
      <w:ind w:left="420"/>
    </w:pPr>
  </w:style>
  <w:style w:type="character" w:styleId="Hyperlink">
    <w:name w:val="Hyperlink"/>
    <w:rPr><w:color w:val="0563C1"/><w:u w:val="single"/></w:rPr>
  </w:style>
</w:styles>"#;

    const THEME_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Test">
  <a:themeElements>
    <a:fontScheme name="Test">
      <a:majorFont><a:latin typeface="Calibri"/></a:majorFont>
      <a:minorFont><a:latin typeface="Times New Roman"/></a:minorFont>
    </a:fontScheme>
  </a:themeElements>
</a:theme>"#;

    #[test]
    fn prepared_docx_resolves_textboxes_and_resizes_inline_images() {
        let original = test_docx();
        let package = DocxPackage::read(&original).expect("read test package");
        assert!(
            package
                .content_parts()
                .contains(&"word/document.xml".to_owned())
        );
        let prepared = prepare_docx(&original).expect("prepare test package");
        assert_ne!(prepared, original, "prepared package should be rewritten");
        let entries = zip_entries(&prepared);
        let document_xml =
            String::from_utf8(entries["word/document.xml"].clone()).expect("document XML is UTF-8");

        assert!(!document_xml.contains("AlternateContent"));
        assert!(!document_xml.contains("[textbox]"));
        assert!(!document_xml.contains("fallback image"));
        assert!(document_xml.contains("IN TEXTBOX"));

        let document =
            roxmltree::Document::parse(&document_xml).expect("parse prepared document XML");
        let blip = document
            .descendants()
            .find(|node| node.is_element() && node.tag_name().name() == "blip")
            .expect("image blip");
        let relationship_id = blip
            .attribute((R_NS, "embed"))
            .expect("image relationship id");
        assert!(relationship_id.starts_with("rIdFindPlus"));

        let relationships_xml = String::from_utf8(entries["word/_rels/document.xml.rels"].clone())
            .expect("relationship XML is UTF-8");
        let relationships =
            roxmltree::Document::parse(&relationships_xml).expect("parse relationships XML");
        let relationship = relationships
            .descendants()
            .find(|node| {
                node.is_element()
                    && node.tag_name().name() == "Relationship"
                    && node.attribute("Id") == Some(relationship_id)
            })
            .expect("resized image relationship");
        let target = relationship
            .attribute("Target")
            .expect("relationship target");
        let media_path = format!("word/{target}");
        let media = entries
            .get(&media_path)
            .expect("resized image exists in package");
        let resized = image::load_from_memory(media)
            .expect("decode resized image")
            .to_rgba8();
        assert_eq!((resized.width(), resized.height()), (576, 52));
        assert_eq!(resized.get_pixel(0, 0).0, [32, 96, 220, 255]);
        let padding = resized.get_pixel(110, 0).0;
        assert_eq!(padding, [32, 96, 220, 0]);

        let document = rwml::Document::open(&prepared).expect("open prepared DOCX");
        assert!(document.text().contains("IN TEXTBOX"));
        assert!(document.text().contains("REMOVED"));
        assert!(
            document
                .images()
                .iter()
                .any(|image| { image.width_px == Some(576) && image.height_px == Some(52) })
        );
    }

    #[test]
    fn prepared_docx_keeps_revision_visual_semantics() {
        let original = test_docx();
        let prepared = prepare_docx(&original).expect("prepare test package");
        let document = rwml::Document::open(&prepared).expect("open prepared DOCX");
        let model = document.model();
        let paragraph = model
            .blocks
            .iter()
            .find_map(|block| match block {
                rwml::Block::Paragraph(paragraph) => Some(paragraph),
                _ => None,
            })
            .expect("first paragraph");

        let inserted = paragraph
            .runs
            .iter()
            .find(|run| run.text.contains("ADDED"))
            .expect("inserted run");
        assert!(inserted.props.underline);
        assert_eq!(
            inserted.props.color,
            Some(rwml::Color::rgb(0x1B, 0x7F, 0x3B))
        );

        let deleted = paragraph
            .runs
            .iter()
            .find(|run| run.text.contains("REMOVED"))
            .expect("deleted run");
        assert!(deleted.props.strike);
        assert_eq!(
            deleted.props.color,
            Some(rwml::Color::rgb(0xC6, 0x28, 0x28))
        );

        let document_xml = String::from_utf8(zip_entries(&prepared)["word/document.xml"].clone())
            .expect("document XML is UTF-8");
        assert!(!document_xml.contains("<w:ins "));
        assert!(!document_xml.contains("<w:del "));
        assert!(!document_xml.contains("delText"));
    }

    #[test]
    fn prepared_docx_preserves_line_and_after_spacing_rules() {
        let original = test_docx();
        let prepared = prepare_docx(&original).expect("prepare test package");
        let entries = zip_entries(&prepared);
        let document_xml =
            String::from_utf8(entries["word/document.xml"].clone()).expect("document XML is UTF-8");
        let document =
            roxmltree::Document::parse(&document_xml).expect("parse prepared document XML");

        let revision_spacing = paragraph_spacing(&document, |paragraph| {
            paragraph_text(paragraph).contains("ADDED")
        })
        .expect("revision paragraph spacing");
        assert_eq!(revision_spacing.attribute((WORD_NS, "after")), Some("100"));
        assert_eq!(revision_spacing.attribute((WORD_NS, "line")), Some("280"));
        assert_eq!(
            revision_spacing.attribute((WORD_NS, "lineRule")),
            Some("auto")
        );
        let revision_paragraph = revision_spacing
            .ancestors()
            .find(|node| node.is_element() && node.tag_name().name() == "p")
            .expect("revision paragraph");
        assert_eq!(
            revision_paragraph
                .children()
                .find(|node| node.is_element() && node.tag_name().name() == "pPr")
                .expect("revision pPr")
                .children()
                .filter(|node| node.is_element() && node.tag_name().name() == "spacing")
                .count(),
            1
        );

        let image_spacing = paragraph_spacing(&document, |paragraph| {
            paragraph
                .descendants()
                .any(|node| node.is_element() && node.tag_name().name() == "blip")
        })
        .expect("image paragraph spacing");
        assert_eq!(image_spacing.attribute((WORD_NS, "after")), Some("0"));
        assert_eq!(image_spacing.attribute((WORD_NS, "line")), Some("280"));

        assert!(
            paragraph_spacing(&document, |paragraph| {
                paragraph_text(paragraph).contains("Styled spacing")
            })
            .is_none()
        );

        let empty_properties = document
            .descendants()
            .find(|node| {
                node.is_element()
                    && node.tag_name().name() == "p"
                    && paragraph_text(*node).contains("Empty properties")
            })
            .expect("empty properties paragraph");
        let paragraph_properties = empty_properties
            .children()
            .filter(|node| node.is_element() && node.tag_name().name() == "pPr")
            .collect::<Vec<_>>();
        assert_eq!(paragraph_properties.len(), 1);
        let spacing = paragraph_properties[0]
            .children()
            .find(|node| node.is_element() && node.tag_name().name() == "spacing")
            .expect("inserted paragraph spacing");
        assert_eq!(spacing.attribute((WORD_NS, "line")), Some("280"));
        assert_eq!(spacing.attribute((WORD_NS, "after")), Some("0"));
    }

    #[test]
    fn prepared_docx_hides_default_table_borders_and_aliases_word_fonts() {
        let original = test_docx();
        let prepared = prepare_docx(&original).expect("prepare test package");
        let document = rwml::Document::open(&prepared).expect("open prepared DOCX");
        let model = document.model();
        let tables = model
            .blocks
            .iter()
            .filter_map(|block| match block {
                rwml::Block::Table(table) => Some(table),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(tables.len(), 2);
        assert_eq!(
            tables[0].border_color,
            Some(rwml::Color::rgb(255, 255, 255))
        );
        assert_eq!(tables[0].border_size_eighths, Some(1));
        assert_eq!(tables[1].border_color, Some(rwml::Color::rgb(0, 0, 0)));
        assert_eq!(tables[1].border_size_eighths, Some(4));

        let first_paragraph = model
            .blocks
            .iter()
            .find_map(|block| match block {
                rwml::Block::Paragraph(paragraph) => Some(paragraph),
                _ => None,
            })
            .expect("first paragraph");
        let font_run = first_paragraph
            .runs
            .iter()
            .find(|run| run.text.contains("Font alias"))
            .expect("font alias run");
        assert_eq!(font_run.props.font.as_deref(), Some("Liberation Sans"));

        let entries = zip_entries(&prepared);
        let styles = String::from_utf8(entries["word/styles.xml"].clone()).expect("styles XML");
        let theme = String::from_utf8(entries["word/theme/theme1.xml"].clone()).expect("theme XML");
        assert!(styles.contains("Liberation Sans"));
        assert!(!styles.contains("w:ascii=\"Calibri\""));
        assert!(theme.contains("typeface=\"Liberation Sans\""));
        assert!(theme.contains("typeface=\"Liberation Serif\""));
        assert!(!theme.contains("typeface=\"Calibri\""));
        assert!(!theme.contains("typeface=\"Times New Roman\""));
    }

    #[test]
    fn prepared_docx_preserves_blank_lines_and_toc_visual_styles() {
        let original = test_docx();
        let prepared = prepare_docx(&original).expect("prepare test package");
        let document = rwml::Document::open(&prepared).expect("open prepared DOCX");
        let model = document.model();
        let paragraphs = model
            .blocks
            .iter()
            .filter_map(|block| match block {
                rwml::Block::Paragraph(paragraph) => Some(paragraph),
                _ => None,
            })
            .collect::<Vec<_>>();

        let blank = paragraphs
            .iter()
            .find(|paragraph| {
                paragraph.runs.len() == 1 && paragraph.runs[0].text == BLANK_PARAGRAPH_MARKER_TEXT
            })
            .expect("blank paragraph keeps a zero-width layout marker");
        assert_eq!(blank.runs[0].props.size_half_pt, Some(40));

        let toc = paragraphs
            .iter()
            .find(|paragraph| {
                paragraph
                    .runs
                    .iter()
                    .any(|run| run.text.contains("TOC entry"))
            })
            .expect("TOC paragraph");
        let toc_run = toc
            .runs
            .iter()
            .find(|run| run.text.contains("TOC entry"))
            .expect("TOC entry run");
        assert!(!toc_run.props.underline);
        assert_eq!(toc_run.props.color, None);
        assert!(matches!(
            &toc_run.field,
            rwml::FieldRole::Hyperlink { url } if url == "#Target"
        ));

        let body = paragraphs
            .iter()
            .find(|paragraph| {
                paragraph
                    .runs
                    .iter()
                    .any(|run| run.text.contains("Body link"))
            })
            .expect("ordinary hyperlink paragraph");
        let body_run = body
            .runs
            .iter()
            .find(|run| run.text.contains("Body link"))
            .expect("ordinary hyperlink run");
        assert!(body_run.props.underline);
        assert_eq!(
            body_run.props.color,
            Some(rwml::Color::rgb(0x05, 0x63, 0xC1))
        );

        let prepared_entries = zip_entries(&prepared);
        let document_xml = String::from_utf8(prepared_entries["word/document.xml"].clone())
            .expect("prepared document XML");
        let document_xml =
            roxmltree::Document::parse(&document_xml).expect("parse prepared document XML");
        let toc_xml = document_xml
            .descendants()
            .find(|node| {
                node.is_element()
                    && node.tag_name().name() == "p"
                    && paragraph_text(*node).contains("TOC entry")
            })
            .expect("TOC paragraph XML");
        let toc_spacing = toc_xml
            .children()
            .find(|node| node.is_element() && node.tag_name().name() == "pPr")
            .and_then(|properties| {
                properties
                    .children()
                    .find(|node| node.is_element() && node.tag_name().name() == "spacing")
            });
        assert!(
            toc_spacing.is_none(),
            "TOC paragraphs must keep their Word spacing instead of receiving body defaults"
        );
    }

    #[test]
    fn vml_style_dimensions_ignore_unrelated_declarations() {
        assert_eq!(
            vml_style_dimensions_to_pixels("position:absolute;width:72pt;height:36pt"),
            Some((96, 48))
        );
    }

    fn paragraph_spacing<'a>(
        document: &'a roxmltree::Document<'_>,
        predicate: impl Fn(roxmltree::Node<'a, '_>) -> bool,
    ) -> Option<roxmltree::Node<'a, 'a>> {
        document
            .descendants()
            .find(|node| node.is_element() && node.tag_name().name() == "p" && predicate(*node))
            .and_then(|paragraph| {
                paragraph
                    .children()
                    .find(|node| node.is_element() && node.tag_name().name() == "pPr")
            })
            .and_then(|properties| {
                properties
                    .children()
                    .find(|node| node.is_element() && node.tag_name().name() == "spacing")
            })
    }

    fn paragraph_text(paragraph: roxmltree::Node<'_, '_>) -> String {
        paragraph
            .descendants()
            .filter_map(|node| node.is_text().then_some(node.text()).flatten())
            .collect()
    }

    fn test_docx() -> Vec<u8> {
        let mut image_bytes = Vec::new();
        image::RgbaImage::from_pixel(2, 2, image::Rgba([32, 96, 220, 255]))
            .write_to(&mut Cursor::new(&mut image_bytes), image::ImageFormat::Png)
            .expect("encode test image");

        let content_types = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Default Extension="png" ContentType="image/png"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
  <Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>
  <Override PartName="/word/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/>
</Types>"#;
        let root_relationships = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#;
        let document_relationships = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rIdImage" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/image1.png"/>
  <Relationship Id="rIdStyles" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>
  <Relationship Id="rIdTheme" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="theme/theme1.xml"/>
</Relationships>"#;

        let cursor = Cursor::new(Vec::new());
        let mut writer = ZipWriter::new(cursor);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for (name, bytes) in [
            ("[Content_Types].xml", content_types.as_bytes()),
            ("_rels/.rels", root_relationships.as_bytes()),
            ("word/document.xml", DOCUMENT_XML.as_bytes()),
            (
                "word/_rels/document.xml.rels",
                document_relationships.as_bytes(),
            ),
            ("word/styles.xml", STYLES_XML.as_bytes()),
            ("word/theme/theme1.xml", THEME_XML.as_bytes()),
            ("word/media/image1.png", image_bytes.as_slice()),
        ] {
            writer.start_file(name, options).expect("start DOCX entry");
            writer.write_all(bytes).expect("write DOCX entry");
        }
        writer.finish().expect("finish DOCX").into_inner()
    }

    fn zip_entries(bytes: &[u8]) -> BTreeMap<String, Vec<u8>> {
        let mut archive = ZipArchive::new(Cursor::new(bytes)).expect("open ZIP package");
        let mut entries = BTreeMap::new();
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index).expect("open ZIP entry");
            let name = entry.name().expect("ZIP entry name").into_owned();
            let mut content = Vec::new();
            entry.read_to_end(&mut content).expect("read ZIP entry");
            entries.insert(name, content);
        }
        entries
    }
}
