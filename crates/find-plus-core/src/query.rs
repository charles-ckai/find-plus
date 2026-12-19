use std::path::Path;
use std::sync::OnceLock;

use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use regex::{Regex, RegexBuilder};

use crate::event::SearchError;
use crate::model::{HighlightSpan, Match, MatchMode, SearchKind, SearchQuery, ViewerKind};

pub struct CompiledQuery {
    pub(crate) query: SearchQuery,
    pub(crate) matcher: Regex,
    path_filters: PathFilters,
}

#[derive(Debug)]
pub(crate) struct PathFilters {
    include: Option<GlobSet>,
    exclude: Option<GlobSet>,
}

impl PathFilters {
    pub(crate) fn compile(
        include: Option<&str>,
        exclude: Option<&str>,
    ) -> Result<Self, SearchError> {
        Ok(Self {
            include: compile_glob(include)?,
            exclude: compile_glob(exclude)?,
        })
    }

    pub(crate) fn allows_path(&self, relative_path: &Path) -> bool {
        if self
            .exclude
            .as_ref()
            .is_some_and(|glob| glob.is_match(relative_path))
        {
            return false;
        }

        self.include
            .as_ref()
            .is_none_or(|glob| glob.is_match(relative_path))
    }
}

impl CompiledQuery {
    pub fn compile(query: SearchQuery) -> Result<Self, SearchError> {
        let pattern = query.pattern().trim();
        if pattern.is_empty() {
            return Err(SearchError::EmptyPattern);
        }

        let source = match query.mode() {
            MatchMode::Literal => accent_insensitive_literal(pattern),
            MatchMode::Regex => pattern.to_owned(),
        };

        let matcher = RegexBuilder::new(&source)
            .case_insensitive(!query.match_case())
            .build()
            .map_err(SearchError::InvalidRegex)?;

        Ok(Self {
            matcher,
            path_filters: PathFilters::compile(query.include(), query.exclude())?,
            query,
        })
    }

    pub(crate) fn allows_path(&self, relative_path: &Path) -> bool {
        self.path_filters.allows_path(relative_path)
    }

    pub(crate) fn allows_viewer(&self, viewer: ViewerKind) -> bool {
        match self.query.kind() {
            SearchKind::Text | SearchKind::Hybrid => true,
            SearchKind::ImageDescription | SearchKind::SimilarImage => {
                matches!(
                    viewer,
                    ViewerKind::Image | ViewerKind::Pdf | ViewerKind::Office
                )
            }
            SearchKind::AudioDescription | SearchKind::SimilarAudio => {
                matches!(viewer, ViewerKind::Audio | ViewerKind::Video)
            }
            SearchKind::VideoDescription => viewer == ViewerKind::Video,
        }
    }

    pub(crate) fn is_whole_word_match(&self, line: &str, start: usize, end: usize) -> bool {
        if !self.query.whole_word() {
            return true;
        }

        let matched = &line[start..end];
        let first_is_word = matched.chars().next().is_some_and(is_word_character);
        let last_is_word = matched.chars().next_back().is_some_and(is_word_character);
        let before_is_word = line[..start]
            .chars()
            .next_back()
            .is_some_and(is_word_character);
        let after_is_word = line[end..].chars().next().is_some_and(is_word_character);

        (!first_is_word || !before_is_word) && (!last_is_word || !after_is_word)
    }

    pub(crate) fn matches_in_line(
        &self,
        line: &str,
        first_line_number: u64,
        line_byte_offset: u64,
    ) -> Vec<Match> {
        self.matcher
            .find_iter(line)
            .filter(|matched| self.is_whole_word_match(line, matched.start(), matched.end()))
            .map(|matched| {
                let (preview, spans) = preview_for_match(line, matched.start(), matched.end());
                Match::text_line(
                    first_line_number,
                    line[..matched.start()].chars().count() as u32 + 1,
                    line_byte_offset + matched.start() as u64,
                    line_byte_offset + matched.end() as u64,
                    preview,
                    spans,
                )
            })
            .collect()
    }

    /// Returns UTF-8 byte spans for all matches on one line.
    pub fn highlight_spans(&self, line: &str) -> Vec<HighlightSpan> {
        self.matcher
            .find_iter(line)
            .filter(|matched| self.is_whole_word_match(line, matched.start(), matched.end()))
            .map(|matched| HighlightSpan {
                start: matched.start(),
                end: matched.end(),
            })
            .collect()
    }

    pub(crate) fn matches_in_text(&self, text: &str, first_line_number: u64) -> Vec<Match> {
        let mut matches = Vec::new();
        let mut byte_offset = 0_u64;
        for (line_index, raw_line) in text.split_inclusive('\n').enumerate() {
            let line = raw_line.trim_end_matches(['\r', '\n']);
            matches.extend(self.matches_in_line(
                line,
                first_line_number + line_index as u64,
                byte_offset,
            ));
            byte_offset += raw_line.len() as u64;
        }
        matches
    }
}

fn accent_insensitive_literal(pattern: &str) -> String {
    let mut source = String::with_capacity(pattern.len() * 2);
    for character in pattern.chars() {
        let lowercase = character.to_lowercase().next().unwrap_or(character);
        if let Some(variants) = latin_accents(lowercase) {
            source.push('[');
            source.push_str(variants);
            source.push(']');
        } else {
            source.push_str(&regex::escape(&character.to_string()));
        }
    }
    source
}

fn latin_accents(character: char) -> Option<&'static str> {
    match character {
        'a' => Some("aàáâãäåāăą"),
        'c' => Some("cçćč"),
        'e' => Some("eèéêëēėę"),
        'g' => Some("gğ"),
        'i' => Some("iìíîïīį"),
        'l' => Some("lł"),
        'n' => Some("nñń"),
        'o' => Some("oòóôõöøō"),
        'r' => Some("rř"),
        's' => Some("sśš"),
        't' => Some("tť"),
        'u' => Some("uùúûüū"),
        'y' => Some("yýÿ"),
        'z' => Some("zźž"),
        _ => None,
    }
}

fn compile_glob(pattern: Option<&str>) -> Result<Option<GlobSet>, SearchError> {
    let Some(pattern) = pattern.map(str::trim).filter(|pattern| !pattern.is_empty()) else {
        return Ok(None);
    };

    let mut builder = GlobSetBuilder::new();
    let mut added = false;
    for rule in split_glob_rules(pattern)
        .into_iter()
        .map(str::trim)
        .filter(|rule| !rule.is_empty())
    {
        let glob = GlobBuilder::new(rule)
            .case_insensitive(true)
            .literal_separator(false)
            .build()
            .map_err(SearchError::InvalidGlob)?;
        builder.add(glob);
        added = true;
    }
    if !added {
        return Ok(None);
    }

    builder.build().map(Some).map_err(SearchError::InvalidGlob)
}

/// Escapes a relative path so a selected file or folder is matched literally.
pub fn escape_glob_literal(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '*' | '?' | '[' | ']' | '{' | '}' | ',' => {
                escaped.push('[');
                escaped.push(character);
                escaped.push(']');
            }
            _ => escaped.push(character),
        }
    }
    escaped
}

fn split_glob_rules(pattern: &str) -> Vec<&str> {
    let mut rules = Vec::new();
    let mut start = 0;
    let mut in_class = false;
    let mut brace_depth = 0_usize;
    for (index, character) in pattern.char_indices() {
        match character {
            '[' if !in_class => in_class = true,
            ']' if in_class => in_class = false,
            '{' if !in_class => brace_depth += 1,
            '}' if !in_class => brace_depth = brace_depth.saturating_sub(1),
            ',' if !in_class && brace_depth == 0 => {
                rules.push(&pattern[start..index]);
                start = index + character.len_utf8();
            }
            _ => {}
        }
    }
    rules.push(&pattern[start..]);
    rules
}

fn is_word_character(character: char) -> bool {
    static WORD_CHAR: OnceLock<Regex> = OnceLock::new();
    WORD_CHAR
        .get_or_init(|| Regex::new(r"^\w$").expect("word-character regex is valid"))
        .is_match(character.encode_utf8(&mut [0; 4]))
}

fn preview_for_match(
    line: &str,
    match_start: usize,
    match_end: usize,
) -> (String, Vec<HighlightSpan>) {
    const PREVIEW_CONTEXT_CHARS: usize = 80;

    let match_start_char = line[..match_start].chars().count();
    let match_end_char = match_start_char + line[match_start..match_end].chars().count();
    let total_chars = line.chars().count();

    let context_start = match_start_char.saturating_sub(PREVIEW_CONTEXT_CHARS);
    let context_end = match_end_char
        .saturating_add(PREVIEW_CONTEXT_CHARS)
        .min(total_chars);

    let preview_start_byte = byte_index_at_char(line, context_start);
    let preview_end_byte = byte_index_at_char(line, context_end);
    let prefix = if context_start > 0 { "…" } else { "" };
    let suffix = if context_end < total_chars { "…" } else { "" };
    let raw_preview = &line[preview_start_byte..preview_end_byte];
    let local_match_start = match_start.saturating_sub(preview_start_byte);
    let local_match_end = match_end.saturating_sub(preview_start_byte);
    let mut preview = String::with_capacity(prefix.len() + raw_preview.len() + suffix.len());
    preview.push_str(prefix);
    let mut highlight_start = None;
    let mut highlight_end = None;
    for (byte_index, character) in raw_preview.char_indices() {
        if byte_index == local_match_start {
            highlight_start = Some(preview.len());
        }
        if byte_index >= local_match_end && highlight_end.is_none() {
            highlight_end = Some(preview.len());
        }
        match character {
            '\t' => preview.push_str("  "),
            '\r' | '\n' => preview.push(' '),
            _ => preview.push(character),
        }
    }
    if local_match_start >= raw_preview.len() {
        highlight_start = Some(preview.len());
    }
    if local_match_end >= raw_preview.len() {
        highlight_end = Some(preview.len());
    }
    preview.push_str(suffix);
    let start = highlight_start.unwrap_or(prefix.len());
    let end = highlight_end.unwrap_or(preview.len().saturating_sub(suffix.len()));

    (preview, vec![HighlightSpan { start, end }])
}

fn byte_index_at_char(value: &str, char_index: usize) -> usize {
    value
        .char_indices()
        .nth(char_index)
        .map(|(index, _)| index)
        .unwrap_or(value.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literal_search_is_accent_insensitive_and_highlights_original_text() {
        let query = SearchQuery::new(std::path::PathBuf::from("."), "espanola");
        let compiled = CompiledQuery::compile(query).expect("compile query");
        let line = "La búsqueda española";

        let matches = compiled.matches_in_line(line, 1, 0);

        assert_eq!(matches.len(), 1);
        let highlighted = &line[matches[0].spans[0].start..matches[0].spans[0].end];
        assert_eq!(highlighted, "española");
    }

    #[test]
    fn escaped_paths_match_literally_when_they_contain_glob_characters_and_commas() {
        let folder = escape_glob_literal("docs, draft/[v1]");
        let file = escape_glob_literal("notes, final?.txt");
        let braced = escape_glob_literal("notes/{draft}, final?.txt");
        let compiled = CompiledQuery::compile(
            SearchQuery::new(std::path::PathBuf::from("."), "needle")
                .with_include(Some(format!("{folder}/**, {file}, {braced}"))),
        )
        .expect("compile escaped paths");

        assert_eq!(folder, "docs[,] draft/[[]v1[]]");
        assert_eq!(file, "notes[,] final[?].txt");
        assert_eq!(braced, "notes/[{]draft[}][,] final[?].txt");
        assert!(compiled.allows_path(std::path::Path::new("docs, draft/[v1]/page.md")));
        assert!(compiled.allows_path(std::path::Path::new("notes, final?.txt")));
        assert!(compiled.allows_path(std::path::Path::new("notes/{draft}, final?.txt")));
        assert!(!compiled.allows_path(std::path::Path::new("docs/draft/page.md")));
    }

    #[test]
    fn preview_normalizes_tabs_without_moving_highlight_boundaries() {
        let query = SearchQuery::new(std::path::PathBuf::from("."), "needle");
        let compiled = CompiledQuery::compile(query).expect("compile query");
        let line = "SKU-001\tMonitor\tneedle\tready";

        let matches = compiled.matches_in_line(line, 1, 0);

        assert_eq!(matches.len(), 1);
        let preview = &matches[0].preview;
        assert_eq!(preview, "SKU-001  Monitor  needle  ready");
        let span = &matches[0].spans[0];
        assert_eq!(&preview[span.start..span.end], "needle");
    }
}
