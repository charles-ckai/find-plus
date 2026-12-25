use std::ops::Range;
use std::path::Path;
use std::sync::Arc;

use find_plus_core::{CompiledQuery, ExtractedDocument, HighlightSpan, RgbaColor, SearchQuery};
use gpui_kit::base::StyledExt as _;
use gpui_kit::base::text::CodeBlock;
use gpui_kit::{HighlightStyle, IntoElement, ParentElement, Styled, div};

use crate::syntax::{self, SyntaxKind, SyntaxMode, SyntaxSpan};
use crate::theme;

pub(crate) type TextHighlighter =
    Arc<dyn Fn(&CodeBlock) -> Vec<(Range<usize>, HighlightStyle)> + Send + Sync>;

// TextView virtualizes top-level Markdown blocks. Splitting long text keeps
// scrolling and selection repaints bounded instead of shaping one huge block.
const TEXT_VIEW_CHUNK_LINES: usize = 64;
// Carried in each fence's info string so the cached highlighter can map local
// lines back to the document; the block action below suppresses the label.
const TEXT_VIEW_CHUNK_LANG_PREFIX: &str = "find-plus-line-";

pub(crate) fn syntax_snapshot(
    path: &Path,
    document: &ExtractedDocument,
) -> (SyntaxMode, Arc<Vec<Vec<SyntaxSpan>>>) {
    let mode = SyntaxMode::from_path(path);
    let text = document
        .pages
        .first()
        .map(|page| page.text.as_str())
        .unwrap_or_default();
    let limited = text.lines().take(5000).collect::<Vec<_>>().join("\n");
    (mode, Arc::new(syntax::highlight_lines(&limited, mode)))
}

pub(crate) fn text_display_content(document: &ExtractedDocument) -> String {
    document
        .pages
        .first()
        .map(|page| page.text.lines().take(5000).collect::<Vec<_>>().join("\n"))
        .unwrap_or_default()
}

pub(crate) fn text_view_should_chunk(text: &str) -> bool {
    text.lines().count() > TEXT_VIEW_CHUNK_LINES
}

pub(crate) fn markdown_code_blocks(text: &str) -> String {
    let text = text.trim_end_matches('\n');
    let lines = text.split('\n').collect::<Vec<_>>();
    if lines.len() <= TEXT_VIEW_CHUNK_LINES {
        return markdown_code_block_with_info(text, None);
    }

    lines
        .chunks(TEXT_VIEW_CHUNK_LINES)
        .enumerate()
        .map(|(chunk_index, chunk)| {
            let start_line = chunk_index.saturating_mul(TEXT_VIEW_CHUNK_LINES);
            let lang = format!("{TEXT_VIEW_CHUNK_LANG_PREFIX}{start_line}");
            markdown_code_block_with_info(&chunk.join("\n"), Some(&lang))
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn markdown_code_block_with_info(text: &str, info: Option<&str>) -> String {
    let mut longest = 0_usize;
    let mut current = 0_usize;
    for character in text.chars() {
        if character == '`' {
            current += 1;
            longest = longest.max(current);
        } else {
            current = 0;
        }
    }
    let fence = "`".repeat((longest + 1).max(3));
    format!("{fence}{}\n{text}\n{fence}", info.unwrap_or_default())
}

pub(crate) fn search_spans_snapshot(
    query: Option<&SearchQuery>,
    text: &str,
) -> Arc<Vec<Vec<HighlightSpan>>> {
    let compiled = query.and_then(|query| CompiledQuery::compile(query.clone()).ok());
    Arc::new(
        text.split('\n')
            .map(|line| {
                compiled
                    .as_ref()
                    .map(|query| query.highlight_spans(line))
                    .unwrap_or_default()
            })
            .collect(),
    )
}

pub(crate) fn make_text_highlighter(
    syntax_spans: Arc<Vec<Vec<SyntaxSpan>>>,
    search_spans: Arc<Vec<Vec<HighlightSpan>>>,
    selected_line: Option<usize>,
) -> TextHighlighter {
    Arc::new(move |block: &CodeBlock| {
        let code = block.code();
        let code = code.as_ref();
        let block_start_line = block
            .lang()
            .and_then(|lang| {
                lang.strip_prefix(TEXT_VIEW_CHUNK_LANG_PREFIX)
                    .and_then(|line| line.parse::<usize>().ok())
            })
            .unwrap_or(0);
        let mut highlights = Vec::new();
        let mut offset = 0_usize;
        for (line_offset, raw_line) in code.split('\n').enumerate() {
            let line_index = block_start_line.saturating_add(line_offset);
            let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
            let start = offset;
            let active_line = selected_line == Some(line_index);
            let syntax = syntax_spans
                .get(line_index)
                .map(Vec::as_slice)
                .unwrap_or_default();
            let search = search_spans
                .get(line_index)
                .map(Vec::as_slice)
                .unwrap_or_default();
            if syntax.is_empty() && search.is_empty() {
                if active_line && !line.is_empty() {
                    highlights.push((
                        start..start + line.len(),
                        HighlightStyle {
                            background_color: Some(theme::current_match()),
                            ..Default::default()
                        },
                    ));
                }
                offset = offset.saturating_add(raw_line.len()).saturating_add(1);
                continue;
            }
            let mut boundaries = vec![0, line.len()];
            boundaries.extend(
                syntax
                    .iter()
                    .flat_map(|span| [span.start.min(line.len()), span.end.min(line.len())]),
            );
            boundaries.extend(
                search
                    .iter()
                    .flat_map(|span| [span.start.min(line.len()), span.end.min(line.len())]),
            );
            boundaries.sort_unstable();
            boundaries.dedup();
            for window in boundaries.windows(2) {
                let (segment_start, segment_end) = (window[0], window[1]);
                if segment_start >= segment_end
                    || !line.is_char_boundary(segment_start)
                    || !line.is_char_boundary(segment_end)
                {
                    continue;
                }
                let matched = search
                    .iter()
                    .any(|span| span.start < segment_end && span.end > segment_start);
                let syntax_kind = syntax
                    .iter()
                    .rev()
                    .find(|span| span.start <= segment_start && span.end >= segment_end)
                    .map_or(SyntaxKind::Plain, |span| span.kind);
                let style = if matched {
                    Some(HighlightStyle {
                        color: Some(theme::current_match_text()),
                        background_color: Some(theme::current_match()),
                        font_weight: Some(gpui_kit::FontWeight::BOLD),
                        ..Default::default()
                    })
                } else if active_line || syntax_kind != SyntaxKind::Plain {
                    Some(HighlightStyle {
                        color: (syntax_kind != SyntaxKind::Plain)
                            .then(|| syntax_color(syntax_kind)),
                        background_color: active_line.then(theme::current_match),
                        font_weight: matches!(syntax_kind, SyntaxKind::Heading)
                            .then_some(gpui_kit::FontWeight::BOLD),
                        ..Default::default()
                    })
                } else {
                    None
                };
                if let Some(style) = style {
                    highlights.push((start + segment_start..start + segment_end, style));
                }
            }
            offset = offset.saturating_add(raw_line.len()).saturating_add(1);
        }
        highlights
    })
}

pub(crate) fn line_byte_range(text: &str, zero_based_line: usize) -> Range<usize> {
    let mut offset = 0_usize;
    for (index, line) in text.split('\n').enumerate() {
        let end = offset.saturating_add(line.len());
        if index == zero_based_line {
            return offset..end.max(offset.saturating_add(1).min(text.len()));
        }
        offset = end.saturating_add(1);
    }
    text.len()..text.len()
}

pub(crate) fn hsla_to_rgba(color: gpui_kit::Hsla) -> RgbaColor {
    let rgba = color.to_rgb();
    RgbaColor::new(
        (rgba.r.clamp(0.0, 1.0) * 255.0).round() as u8,
        (rgba.g.clamp(0.0, 1.0) * 255.0).round() as u8,
        (rgba.b.clamp(0.0, 1.0) * 255.0).round() as u8,
        (rgba.a.clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}

pub(crate) fn render_syntax_line(
    line: &str,
    syntax_spans: &[SyntaxSpan],
    search_spans: &[HighlightSpan],
) -> Vec<gpui_kit::AnyElement> {
    if line.is_empty() {
        return vec![div().child(" ").into_any_element()];
    }

    let mut boundaries = Vec::with_capacity(syntax_spans.len() * 2 + search_spans.len() * 2 + 2);
    boundaries.push(0);
    boundaries.push(line.len());
    boundaries.extend(
        syntax_spans
            .iter()
            .flat_map(|span| [span.start.min(line.len()), span.end.min(line.len())]),
    );
    boundaries.extend(
        search_spans
            .iter()
            .flat_map(|span| [span.start.min(line.len()), span.end.min(line.len())]),
    );
    boundaries.sort_unstable();
    boundaries.dedup();

    boundaries
        .windows(2)
        .filter_map(|range| {
            let (start, end) = (range[0], range[1]);
            if start >= end || !line.is_char_boundary(start) || !line.is_char_boundary(end) {
                return None;
            }
            let syntax = syntax_spans
                .iter()
                .rev()
                .find(|span| span.start <= start && span.end >= end)
                .map_or(SyntaxKind::Plain, |span| span.kind);
            let matched = search_spans
                .iter()
                .any(|span| span.start < end && span.end > start);
            let mut fragment = div().flex_shrink_0().child(line[start..end].to_owned());
            if matched {
                fragment = fragment
                    .bg(theme::current_match_text())
                    .text_color(theme::editor())
                    .font_semibold();
            } else {
                fragment = fragment.text_color(syntax_color(syntax));
            }
            if matches!(syntax, SyntaxKind::Heading) {
                fragment = fragment.font_semibold();
            } else if matches!(
                syntax,
                SyntaxKind::Keyword | SyntaxKind::TypeName | SyntaxKind::Function
            ) {
                fragment = fragment.font_medium();
            }
            Some(fragment.into_any_element())
        })
        .collect()
}

pub(crate) fn syntax_color(kind: SyntaxKind) -> gpui_kit::Hsla {
    match kind {
        SyntaxKind::Plain => theme::foreground(),
        SyntaxKind::Keyword => theme::syntax_keyword(),
        SyntaxKind::String => theme::syntax_string(),
        SyntaxKind::Number => theme::syntax_number(),
        SyntaxKind::Comment => theme::syntax_comment(),
        SyntaxKind::TypeName => theme::syntax_type(),
        SyntaxKind::Function => theme::syntax_function(),
        SyntaxKind::Macro => theme::syntax_meta(),
        SyntaxKind::Tag => theme::syntax_tag(),
        SyntaxKind::Attribute => theme::syntax_attribute(),
        SyntaxKind::Heading => theme::syntax_heading(),
        SyntaxKind::Link => theme::syntax_link(),
        SyntaxKind::Punctuation => theme::syntax_punctuation(),
        SyntaxKind::Meta => theme::syntax_meta(),
    }
}

pub(crate) fn render_inline_highlight_text(
    text: &str,
    spans: &[HighlightSpan],
) -> gpui_kit::AnyElement {
    let text = gpui_kit::SharedString::from(text.to_owned());
    if spans.is_empty() {
        return gpui_kit::StyledText::new(text).into_any_element();
    }
    let highlights = spans
        .iter()
        .filter(|span| {
            span.start < span.end
                && span.end <= text.len()
                && text.is_char_boundary(span.start)
                && text.is_char_boundary(span.end)
        })
        .map(|span| {
            (
                span.start..span.end,
                gpui_kit::HighlightStyle {
                    color: Some(theme::current_match_text()),
                    background_color: Some(theme::current_match()),
                    ..Default::default()
                },
            )
        })
        .collect::<Vec<_>>();
    gpui_kit::StyledText::new(text)
        .with_highlights(highlights)
        .into_any_element()
}

pub(crate) fn render_line_matches(
    line: &str,
    spans: &[HighlightSpan],
) -> Vec<gpui_kit::AnyElement> {
    if spans.is_empty() {
        return vec![div().child(line.to_owned()).into_any_element()];
    }
    let mut elements = Vec::new();
    let mut cursor = 0;
    for span in spans {
        if span.start < cursor || span.end > line.len() {
            continue;
        }
        if span.start > cursor {
            elements.push(
                div()
                    .child(line[cursor..span.start].to_owned())
                    .into_any_element(),
            );
        }
        elements.push(
            div()
                .bg(theme::current_match())
                .text_color(theme::current_match_text())
                .child(line[span.start..span.end].to_owned())
                .into_any_element(),
        );
        cursor = span.end;
    }
    if cursor < line.len() {
        elements.push(div().child(line[cursor..].to_owned()).into_any_element());
    }
    elements
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn json_highlighter_paints_every_keyword_match() {
        let query = SearchQuery::new(PathBuf::new(), "needle");
        let document = r#"{"first":"needle","second":"needle"}"#;
        let spans = search_spans_snapshot(Some(&query), document);
        let syntax_spans = Arc::new(syntax::highlight_lines(document, SyntaxMode::Json));
        let highlighter = make_text_highlighter(syntax_spans, spans, Some(0));
        let block = CodeBlock::from_code(document, Some("json"));
        let styles = highlighter(&block);
        let matches = styles
            .iter()
            .filter(|(range, style)| {
                &document[range.clone()] == "needle" && style.background_color.is_some()
            })
            .count();

        assert_eq!(matches, 2);
    }

    #[test]
    fn long_text_is_split_into_virtualizable_code_blocks() {
        let text = (0..(TEXT_VIEW_CHUNK_LINES * 2 + 3))
            .map(|index| format!("{index},value"))
            .collect::<Vec<_>>()
            .join("\n");
        let source = markdown_code_blocks(&text);

        assert!(text_view_should_chunk(&text));
        assert_eq!(source.matches("```find-plus-line-").count(), 3, "{source}");
        assert!(source.contains("```find-plus-line-0\n"));
        assert!(source.contains("```find-plus-line-64\n"));
        assert!(source.contains("```find-plus-line-128\n"));
    }

    #[test]
    fn chunked_highlighter_uses_global_line_offsets() {
        let query = SearchQuery::new(PathBuf::new(), "needle");
        let text = (0..(TEXT_VIEW_CHUNK_LINES + 2))
            .map(|index| {
                if index == TEXT_VIEW_CHUNK_LINES {
                    "needle".to_owned()
                } else {
                    format!("value {index}")
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        let syntax = Arc::new(syntax::highlight_lines(&text, SyntaxMode::Plain));
        let search = search_spans_snapshot(Some(&query), &text);
        let highlighter = make_text_highlighter(syntax, search, Some(TEXT_VIEW_CHUNK_LINES));
        let block = CodeBlock::from_code("needle\nvalue 65", Some("find-plus-line-64"));
        let styles = highlighter(&block);

        assert_eq!(styles.len(), 1);
        assert_eq!(styles[0].0, 0..6);
        assert_eq!(
            styles[0].1.background_color,
            Some(crate::theme::current_match())
        );
    }
}
