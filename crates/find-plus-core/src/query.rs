use std::collections::BTreeSet;
use std::path::Path;
use std::sync::OnceLock;

use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use icu_segmenter::{WordSegmenter, options::WordBreakInvariantOptions};
use regex::{Regex, RegexBuilder};

use crate::event::SearchError;
use crate::model::{HighlightSpan, Match, MatchMode, SearchKind, SearchQuery, ViewerKind};

pub struct CompiledQuery {
    pub(crate) query: SearchQuery,
    matcher: QueryMatcher,
    path_filters: PathFilters,
}

enum QueryMatcher {
    Pattern(Regex),
    Tokens(Vec<QueryToken>),
}

struct QueryToken {
    matcher: Regex,
    recall: String,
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

        let matcher = match query.mode() {
            MatchMode::Literal => {
                QueryMatcher::Pattern(compile_literal(pattern, query.match_case())?)
            }
            MatchMode::Regex => QueryMatcher::Pattern(
                RegexBuilder::new(pattern)
                    .case_insensitive(!query.match_case())
                    .build()
                    .map_err(SearchError::InvalidRegex)?,
            ),
            MatchMode::Tokenized => {
                let mut tokens = Vec::new();
                let mut seen = BTreeSet::new();
                for term in segment_query_terms(pattern) {
                    let source = accent_insensitive_literal(&term, query.match_case());
                    if !seen.insert(source.clone()) {
                        continue;
                    }
                    let matcher = RegexBuilder::new(&source)
                        .case_insensitive(!query.match_case())
                        .build()
                        .map_err(SearchError::InvalidRegex)?;
                    tokens.push(QueryToken {
                        matcher,
                        recall: term,
                    });
                }
                if tokens.is_empty() {
                    return Err(SearchError::EmptyPattern);
                }
                QueryMatcher::Tokens(tokens)
            }
        };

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

    pub(crate) fn requires_all_terms(&self) -> bool {
        matches!(&self.matcher, QueryMatcher::Tokens(_))
    }

    pub(crate) fn contains_all_terms(&self, texts: &[&str]) -> bool {
        let QueryMatcher::Tokens(tokens) = &self.matcher else {
            return true;
        };

        tokens.iter().all(|token| {
            texts.iter().any(|text| {
                token
                    .matcher
                    .find_iter(text)
                    .any(|matched| self.is_whole_word_match(text, matched.start(), matched.end()))
            })
        })
    }

    pub(crate) fn recall_expression(&self) -> Option<String> {
        match (&self.matcher, self.query.mode()) {
            (_, MatchMode::Regex) => None,
            (QueryMatcher::Pattern(_), MatchMode::Literal) => {
                if self.query.pattern().chars().count() < 2 {
                    None
                } else {
                    Some(literal_recall_expression(self.query.pattern()))
                }
            }
            (QueryMatcher::Tokens(tokens), MatchMode::Tokenized) => {
                let terms = tokens
                    .iter()
                    .filter(|token| token.recall.chars().count() >= 2)
                    .map(|token| quote_query_term(&token.recall))
                    .collect::<Vec<_>>();
                (!terms.is_empty()).then(|| terms.join(" AND "))
            }
            _ => None,
        }
    }

    pub(crate) fn matches_in_line(
        &self,
        line: &str,
        first_line_number: u64,
        line_byte_offset: u64,
    ) -> Vec<Match> {
        match &self.matcher {
            QueryMatcher::Pattern(matcher) => {
                self.matches_for_regex(matcher, line, first_line_number, line_byte_offset)
            }
            QueryMatcher::Tokens(tokens) => {
                let mut matches = tokens
                    .iter()
                    .flat_map(|token| {
                        self.matches_for_regex(
                            &token.matcher,
                            line,
                            first_line_number,
                            line_byte_offset,
                        )
                    })
                    .collect::<Vec<_>>();
                matches.sort_by_key(|matched| (matched.byte_start, matched.byte_end));
                matches.dedup_by(|left, right| {
                    left.byte_start == right.byte_start && left.byte_end == right.byte_end
                });
                matches
            }
        }
    }

    /// Returns UTF-8 byte spans for all matches on one line.
    pub fn highlight_spans(&self, line: &str) -> Vec<HighlightSpan> {
        let mut spans = match &self.matcher {
            QueryMatcher::Pattern(matcher) => self.spans_for_regex(matcher, line),
            QueryMatcher::Tokens(tokens) => tokens
                .iter()
                .flat_map(|token| self.spans_for_regex(&token.matcher, line))
                .collect(),
        };
        spans.sort_by_key(|span| (span.start, span.end));
        spans.dedup_by(|left, right| left.start == right.start && left.end == right.end);
        spans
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

    fn matches_for_regex(
        &self,
        matcher: &Regex,
        line: &str,
        first_line_number: u64,
        line_byte_offset: u64,
    ) -> Vec<Match> {
        matcher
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

    fn spans_for_regex(&self, matcher: &Regex, line: &str) -> Vec<HighlightSpan> {
        matcher
            .find_iter(line)
            .filter(|matched| self.is_whole_word_match(line, matched.start(), matched.end()))
            .map(|matched| HighlightSpan {
                start: matched.start(),
                end: matched.end(),
            })
            .collect()
    }
}

fn compile_literal(pattern: &str, match_case: bool) -> Result<Regex, SearchError> {
    RegexBuilder::new(&accent_insensitive_literal(pattern, match_case))
        .case_insensitive(!match_case)
        .build()
        .map_err(SearchError::InvalidRegex)
}

fn segment_query_terms(pattern: &str) -> Vec<String> {
    let segmenter = WordSegmenter::new_dictionary(WordBreakInvariantOptions::default());
    let boundaries = segmenter.segment_str(pattern).collect::<Vec<_>>();
    boundaries
        .windows(2)
        .filter_map(|pair| {
            let segment = pattern.get(pair[0]..pair[1])?.trim();
            segment
                .chars()
                .any(char::is_alphanumeric)
                .then(|| segment.to_owned())
        })
        .collect()
}

fn accent_insensitive_literal(pattern: &str, match_case: bool) -> String {
    let mut source = String::with_capacity(pattern.len() * 2);
    for character in pattern.chars() {
        let lookup = character.to_lowercase().next().unwrap_or(character);
        if let Some(variants) = latin_accents(lookup) {
            let variants = if match_case && character.is_uppercase() {
                variants
                    .chars()
                    .filter_map(|variant| variant.to_uppercase().next())
                    .collect::<String>()
            } else {
                variants.to_owned()
            };
            source.push('[');
            source.push_str(&variants);
            source.push(']');
        } else {
            source.push_str(&regex::escape(&character.to_string()));
        }
    }
    source
}

fn latin_accents(character: char) -> Option<&'static str> {
    match character {
        'a' | 'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => Some("aàáâãäåāăą"),
        'c' | 'ç' | 'ć' | 'č' => Some("cçćč"),
        'e' | 'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ė' | 'ę' => Some("eèéêëēėę"),
        'g' | 'ğ' => Some("gğ"),
        'i' | 'ì' | 'í' | 'î' | 'ï' | 'ī' | 'į' => Some("iìíîïīį"),
        'l' | 'ł' => Some("lł"),
        'n' | 'ñ' | 'ń' => Some("nñń"),
        'o' | 'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' => Some("oòóôõöøō"),
        'r' | 'ř' => Some("rř"),
        's' | 'ś' | 'š' => Some("sśš"),
        't' | 'ť' => Some("tť"),
        'u' | 'ù' | 'ú' | 'û' | 'ü' | 'ū' => Some("uùúûüū"),
        'y' | 'ý' | 'ÿ' => Some("yýÿ"),
        'z' | 'ź' | 'ž' => Some("zźž"),
        _ => None,
    }
}

fn literal_recall_expression(pattern: &str) -> String {
    let terms = pattern
        .split(|character: char| !character.is_alphanumeric() && character != '_')
        .filter(|term| !term.is_empty())
        .map(quote_query_term)
        .collect::<Vec<_>>();
    terms.join(" AND ")
}

fn quote_query_term(term: &str) -> String {
    format!("\"{}\"", term.replace('\\', "\\\\").replace('"', "\\\""))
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

        let accented =
            CompiledQuery::compile(SearchQuery::new(std::path::PathBuf::from("."), "española"))
                .expect("compile accented query");
        assert_eq!(
            accented.matches_in_line("La busqueda espanola", 1, 0).len(),
            1
        );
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

    #[test]
    fn tokenized_search_matches_segmented_words_in_all_supported_languages() {
        let cases = [
            ("这里讨论中文，并且提供分词搜索能力", "中文分词"),
            ("繁體中文，也提供搜尋與功能", "繁體搜尋"),
            ("日本語の検索機能", "日本語検索"),
            ("local full text search", "full search"),
            ("la búsqueda rápida y española", "busqueda rapida"),
        ];

        for (text, pattern) in cases {
            let query = SearchQuery::new(std::path::PathBuf::from("."), pattern)
                .with_mode(MatchMode::Tokenized);
            let compiled = CompiledQuery::compile(query).expect("compile tokenized query");

            assert!(
                compiled.contains_all_terms(&[text]),
                "{pattern} should match all segmented terms in {text}"
            );
            let matches = compiled.matches_in_text(text, 1);
            assert!(
                matches.len() >= 2,
                "{pattern} should highlight each segmented term in {text}"
            );
            assert!(compiled.recall_expression().is_some());
        }
    }

    #[test]
    fn tokenized_search_requires_every_word_and_highlights_original_occurrences() {
        let query = SearchQuery::new(std::path::PathBuf::from("."), "alpha beta")
            .with_mode(MatchMode::Tokenized);
        let compiled = CompiledQuery::compile(query).expect("compile tokenized query");
        let line = "beta in the middle, then alpha";

        assert!(compiled.contains_all_terms(&[line]));
        assert!(!compiled.contains_all_terms(&["only alpha is present"]));

        let matches = compiled.matches_in_line(line, 1, 0);
        assert_eq!(matches.len(), 2);
        let highlighted = matches
            .iter()
            .map(|matched| &line[matched.byte_start as usize..matched.byte_end as usize])
            .collect::<Vec<_>>();
        assert_eq!(highlighted, ["beta", "alpha"]);
    }

    #[test]
    fn tokenized_recall_skips_single_character_terms_but_keeps_longer_terms() {
        let query = SearchQuery::new(std::path::PathBuf::from("."), "繁體中文關鍵詞")
            .with_mode(MatchMode::Tokenized);
        let compiled = CompiledQuery::compile(query).expect("compile tokenized query");

        let recall = compiled.recall_expression().expect("recall expression");
        assert!(recall.contains("\"繁體\""));
        assert!(recall.contains("\"中文\""));
        assert!(recall.contains("\"關鍵\""));
        assert!(!recall.contains("\"詞\""));
    }

    #[test]
    fn case_sensitive_literal_search_preserves_query_case_and_accents() {
        let query =
            SearchQuery::new(std::path::PathBuf::from("."), "ESPAÑOLA").with_match_case(true);
        let compiled = CompiledQuery::compile(query).expect("compile case-sensitive query");

        assert_eq!(compiled.matches_in_line("ESPAÑOLA", 1, 0).len(), 1);
        assert!(compiled.matches_in_line("española", 1, 0).is_empty());
    }

    #[test]
    fn tokenized_search_rejects_queries_without_words() {
        let query =
            SearchQuery::new(std::path::PathBuf::from("."), "，。").with_mode(MatchMode::Tokenized);

        assert!(matches!(
            CompiledQuery::compile(query),
            Err(SearchError::EmptyPattern)
        ));
    }
}
