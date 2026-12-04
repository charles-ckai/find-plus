use std::path::Path;
use std::sync::OnceLock;

use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use regex::{Regex, RegexBuilder};

use crate::event::SearchError;
use crate::model::{HighlightSpan, Match, MatchMode, SearchKind, SearchQuery, ViewerKind};

pub struct CompiledQuery {
    pub(crate) query: SearchQuery,
    pub(crate) matcher: Regex,
    pub(crate) include: Option<GlobSet>,
    pub(crate) exclude: Option<GlobSet>,
}

impl CompiledQuery {
    pub fn compile(query: SearchQuery) -> Result<Self, SearchError> {
        let pattern = query.pattern().trim();
        if pattern.is_empty() {
            return Err(SearchError::EmptyPattern);
        }

        let source = match query.mode() {
            MatchMode::Literal => regex::escape(pattern),
            MatchMode::Regex => pattern.to_owned(),
        };

        let matcher = RegexBuilder::new(&source)
            .case_insensitive(!query.match_case())
            .build()
            .map_err(SearchError::InvalidRegex)?;

        Ok(Self {
            include: compile_glob(query.include())?,
            exclude: compile_glob(query.exclude())?,
            matcher,
            query,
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

fn compile_glob(pattern: Option<&str>) -> Result<Option<GlobSet>, SearchError> {
    let Some(pattern) = pattern.map(str::trim).filter(|pattern| !pattern.is_empty()) else {
        return Ok(None);
    };

    let mut builder = GlobSetBuilder::new();
    let mut added = false;
    for rule in pattern
        .split(',')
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
    let preview = format!(
        "{prefix}{}{suffix}",
        &line[preview_start_byte..preview_end_byte]
    );
    let leading_bytes = prefix.len();

    (
        preview,
        vec![HighlightSpan {
            start: leading_bytes + match_start - preview_start_byte,
            end: leading_bytes + match_end - preview_start_byte,
        }],
    )
}

fn byte_index_at_char(value: &str, char_index: usize) -> usize {
    value
        .char_indices()
        .nth(char_index)
        .map(|(index, _)| index)
        .unwrap_or(value.len())
}
