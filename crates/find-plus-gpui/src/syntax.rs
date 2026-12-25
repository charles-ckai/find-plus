use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SyntaxMode {
    Plain,
    Rust,
    JavaScript,
    Python,
    Shell,
    CLike,
    Json,
    Toml,
    Markup,
    Markdown,
    Textile,
    Todo,
    Lisp,
    Asm,
    Solution,
    VisualStudioProject,
}

impl SyntaxMode {
    pub(crate) fn from_path(path: &Path) -> Self {
        let extension = path
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        match extension.as_str() {
            "rs" => Self::Rust,
            "js" | "jsx" | "mjs" | "cjs" | "ts" | "tsx" | "coffee" | "as" => Self::JavaScript,
            "py" => Self::Python,
            "sh" | "bash" | "zsh" | "fish" => Self::Shell,
            "c" | "h" | "cc" | "cpp" | "cxx" | "hpp" | "java" | "cs" | "go" | "kt" | "kts"
            | "swift" | "scala" => Self::CLike,
            "json" | "jsonc" => Self::Json,
            "toml" => Self::Toml,
            "html" | "htm" | "xml" | "xhtml" | "svg" | "xaml" | "axaml" => Self::Markup,
            "md" | "markdown" => Self::Markdown,
            "textile" => Self::Textile,
            "todo" => Self::Todo,
            "lisp" | "lsp" | "cl" | "el" | "scm" => Self::Lisp,
            "asm" | "s" | "nasm" => Self::Asm,
            "sln" => Self::Solution,
            "vbproj" | "csproj" | "fsproj" | "props" | "targets" => Self::VisualStudioProject,
            "css" | "scss" | "less" => Self::CLike,
            _ => Self::Plain,
        }
    }

    pub(crate) fn uses_monospace(self) -> bool {
        !matches!(
            self,
            Self::Plain | Self::Markdown | Self::Textile | Self::Todo
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SyntaxKind {
    Plain,
    Keyword,
    String,
    Number,
    Comment,
    TypeName,
    Function,
    Macro,
    Tag,
    Attribute,
    Heading,
    Link,
    Punctuation,
    Meta,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SyntaxSpan {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) kind: SyntaxKind,
}

pub(crate) fn highlight_lines(text: &str, mode: SyntaxMode) -> Vec<Vec<SyntaxSpan>> {
    text.lines()
        .map(|line| highlight_line(line, mode))
        .collect()
}

fn highlight_line(line: &str, mode: SyntaxMode) -> Vec<SyntaxSpan> {
    match mode {
        SyntaxMode::Plain => Vec::new(),
        SyntaxMode::Markdown => highlight_markdown(line),
        SyntaxMode::Textile => highlight_textile(line),
        SyntaxMode::Todo => highlight_todo(line),
        SyntaxMode::Json => highlight_json(line),
        SyntaxMode::Toml => highlight_toml(line),
        SyntaxMode::Markup | SyntaxMode::VisualStudioProject => highlight_markup(line),
        SyntaxMode::Solution => highlight_solution(line),
        mode => highlight_code(line, mode),
    }
}

fn highlight_code(line: &str, mode: SyntaxMode) -> Vec<SyntaxSpan> {
    let bytes = line.as_bytes();
    let mut spans = Vec::new();
    let mut index = 0;

    while index < bytes.len() {
        if line_comment_marker(mode, &bytes[index..]).is_some() {
            push_span(&mut spans, index, line.len(), SyntaxKind::Comment);
            break;
        }

        let byte = bytes[index];
        if matches!(byte, b'"' | b'\'' | b'`') {
            let end = scan_string(bytes, index, byte);
            push_span(&mut spans, index, end, SyntaxKind::String);
            index = end;
            continue;
        }

        if byte.is_ascii_digit() {
            let end = scan_while(bytes, index, |value| {
                value.is_ascii_alphanumeric() || matches!(value, b'.' | b'_' | b'x' | b'X')
            });
            push_span(&mut spans, index, end, SyntaxKind::Number);
            index = end;
            continue;
        }

        if is_identifier_start(byte) {
            let end = scan_while(bytes, index + 1, is_identifier_continue);
            let word = &line[index..end];
            let next = line[end..].chars().next();
            let kind = if is_keyword(mode, word) {
                SyntaxKind::Keyword
            } else if next == Some('!') {
                SyntaxKind::Macro
            } else if next == Some('(') {
                SyntaxKind::Function
            } else if word
                .chars()
                .next()
                .is_some_and(|character| character.is_ascii_uppercase())
            {
                SyntaxKind::TypeName
            } else {
                SyntaxKind::Plain
            };
            if kind != SyntaxKind::Plain {
                push_span(&mut spans, index, end, kind);
            }
            index = end;
            continue;
        }

        if is_punctuation(byte) {
            push_span(&mut spans, index, index + 1, SyntaxKind::Punctuation);
        }
        index += 1;
    }
    spans
}

fn highlight_markdown(line: &str) -> Vec<SyntaxSpan> {
    let trimmed = line.trim_start();
    let offset = line.len() - trimmed.len();
    if trimmed.starts_with('#') {
        return span(line, SyntaxKind::Heading);
    }
    if trimmed.starts_with('>') {
        return span(line, SyntaxKind::Meta);
    }
    if trimmed.starts_with("```") {
        return span(line, SyntaxKind::Comment);
    }
    if let Some(marker) = list_marker(trimmed) {
        let mut spans = Vec::new();
        push_span(&mut spans, offset, offset + marker.len(), SyntaxKind::Meta);
        spans.extend(highlight_inline_markdown(
            line,
            offset + marker.len(),
            false,
        ));
        return spans;
    }
    highlight_inline_markdown(line, 0, true)
}

fn highlight_inline_markdown(line: &str, start: usize, links: bool) -> Vec<SyntaxSpan> {
    let bytes = line.as_bytes();
    let mut spans = Vec::new();
    let mut index = start;
    while index < bytes.len() {
        if bytes[index] == b'`' {
            let end = line[index + 1..]
                .find('`')
                .map_or(line.len(), |offset| index + offset + 2);
            push_span(&mut spans, index, end, SyntaxKind::String);
            index = end;
            continue;
        }
        if links && matches!(bytes[index], b'[' | b']') {
            push_span(&mut spans, index, index + 1, SyntaxKind::Link);
        }
        index += 1;
    }
    spans
}

fn highlight_textile(line: &str) -> Vec<SyntaxSpan> {
    let trimmed = line.trim_start();
    if trimmed.starts_with("h1.")
        || trimmed.starts_with("h2.")
        || trimmed.starts_with("h3.")
        || trimmed.starts_with("h4.")
    {
        return span(line, SyntaxKind::Heading);
    }
    if list_marker(trimmed).is_some() {
        return vec![SyntaxSpan {
            start: line.len() - trimmed.len(),
            end: line.len() - trimmed.len() + 1,
            kind: SyntaxKind::Meta,
        }];
    }
    highlight_inline_markdown(line, 0, true)
}

fn highlight_todo(line: &str) -> Vec<SyntaxSpan> {
    let mut spans = Vec::new();
    if let Some(start) = line.find('[') {
        let end = line[start..]
            .find(']')
            .map_or(start + 1, |offset| start + offset + 1);
        push_span(
            &mut spans,
            start,
            end,
            if line[start..end].eq_ignore_ascii_case("[x]") {
                SyntaxKind::String
            } else {
                SyntaxKind::Meta
            },
        );
    }
    spans
}

fn highlight_json(line: &str) -> Vec<SyntaxSpan> {
    let bytes = line.as_bytes();
    let mut spans = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'"' => {
                let end = scan_string(bytes, index, b'"');
                let rest = line[end..].trim_start();
                let kind = if rest.starts_with(':') {
                    SyntaxKind::Attribute
                } else {
                    SyntaxKind::String
                };
                push_span(&mut spans, index, end, kind);
                index = end;
            }
            b't' | b'f' | b'n' => {
                let end = scan_while(bytes, index, is_identifier_continue);
                let word = &line[index..end];
                if matches!(word, "true" | "false" | "null") {
                    push_span(&mut spans, index, end, SyntaxKind::Keyword);
                }
                index = end;
            }
            byte if byte.is_ascii_digit() || byte == b'-' => {
                let end = scan_while(bytes, index + 1, |value| {
                    value.is_ascii_digit() || matches!(value, b'.' | b'e' | b'E' | b'+' | b'-')
                });
                push_span(&mut spans, index, end, SyntaxKind::Number);
                index = end;
            }
            byte if is_punctuation(byte) => {
                push_span(&mut spans, index, index + 1, SyntaxKind::Punctuation);
                index += 1;
            }
            _ => index += 1,
        }
    }
    spans
}

fn highlight_toml(line: &str) -> Vec<SyntaxSpan> {
    let trimmed = line.trim_start();
    if trimmed.starts_with('#') {
        return span(line, SyntaxKind::Comment);
    }
    if trimmed.starts_with('[') {
        return span(line, SyntaxKind::Heading);
    }
    let mut spans = Vec::new();
    if let Some(equal) = line.find('=') {
        let key_start = line[..equal].trim_end().len().saturating_sub(
            line[..equal]
                .trim_end()
                .chars()
                .rev()
                .take_while(|character| {
                    character.is_alphanumeric() || matches!(character, '_' | '-' | '.')
                })
                .count(),
        );
        push_span(&mut spans, key_start, equal, SyntaxKind::Attribute);
        let value_start = equal + 1;
        if let Some(string_start) = line[value_start..].find('"') {
            let string_start = value_start + string_start;
            let string_end = scan_string(line.as_bytes(), string_start, b'"');
            push_span(&mut spans, string_start, string_end, SyntaxKind::String);
        }
    }
    spans
}

fn highlight_markup(line: &str) -> Vec<SyntaxSpan> {
    let bytes = line.as_bytes();
    let mut spans = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if line[index..].starts_with("<!--") {
            push_span(&mut spans, index, line.len(), SyntaxKind::Comment);
            break;
        }
        if bytes[index] != b'<' {
            index += 1;
            continue;
        }
        let Some(tag_end) = line[index + 1..].find('>') else {
            break;
        };
        let tag_end = index + tag_end + 2;
        let mut cursor = index;
        push_span(&mut spans, cursor, cursor + 1, SyntaxKind::Punctuation);
        cursor += 1;
        if line[cursor..].starts_with('/') {
            push_span(&mut spans, cursor, cursor + 1, SyntaxKind::Punctuation);
            cursor += 1;
        }
        let name_end = scan_while(bytes, cursor, |value| {
            value.is_ascii_alphanumeric() || matches!(value, b':' | b'-' | b'_')
        });
        push_span(&mut spans, cursor, name_end, SyntaxKind::Tag);
        cursor = name_end;
        while cursor + 1 < tag_end {
            if bytes[cursor].is_ascii_alphabetic() {
                let attribute_end = scan_while(bytes, cursor + 1, |value| {
                    value.is_ascii_alphanumeric() || matches!(value, b':' | b'-' | b'_')
                });
                push_span(&mut spans, cursor, attribute_end, SyntaxKind::Attribute);
                cursor = attribute_end;
            } else if matches!(bytes[cursor], b'"' | b'\'') {
                let end = scan_string(bytes, cursor, bytes[cursor]).min(tag_end);
                push_span(&mut spans, cursor, end, SyntaxKind::String);
                cursor = end;
            } else {
                cursor += 1;
            }
        }
        if tag_end > 0 {
            push_span(&mut spans, tag_end - 1, tag_end, SyntaxKind::Punctuation);
        }
        index = tag_end;
    }
    spans
}

fn highlight_solution(line: &str) -> Vec<SyntaxSpan> {
    let mut spans = Vec::new();
    if line.trim_start().starts_with("Project(") {
        let offset = line.len() - line.trim_start().len();
        push_span(
            &mut spans,
            offset,
            offset + "Project".len(),
            SyntaxKind::Keyword,
        );
    }
    let bytes = line.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'"' {
            let end = scan_string(bytes, index, b'"');
            push_span(&mut spans, index, end, SyntaxKind::String);
            index = end;
        } else {
            index += 1;
        }
    }
    spans
}

fn scan_string(bytes: &[u8], start: usize, quote: u8) -> usize {
    let mut index = start + 1;
    while index < bytes.len() {
        if bytes[index] == b'\\' {
            index = (index + 2).min(bytes.len());
        } else if bytes[index] == quote {
            return index + 1;
        } else {
            index += 1;
        }
    }
    bytes.len()
}

fn scan_while(bytes: &[u8], start: usize, predicate: impl Fn(u8) -> bool) -> usize {
    let mut index = start;
    while index < bytes.len() && predicate(bytes[index]) {
        index += 1;
    }
    index
}

fn line_comment_marker(mode: SyntaxMode, rest: &[u8]) -> Option<&'static str> {
    match mode {
        SyntaxMode::Rust | SyntaxMode::JavaScript | SyntaxMode::CLike => {
            if rest.starts_with(b"//") {
                Some("//")
            } else if rest.starts_with(b"/*") {
                Some("/*")
            } else {
                None
            }
        }
        SyntaxMode::Python | SyntaxMode::Shell | SyntaxMode::Toml => {
            rest.starts_with(b"#").then_some("#")
        }
        SyntaxMode::Lisp | SyntaxMode::Asm => rest.starts_with(b";").then_some(";"),
        _ => None,
    }
}

fn is_keyword(mode: SyntaxMode, word: &str) -> bool {
    let keywords: &[&str] = match mode {
        SyntaxMode::Rust => &[
            "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum",
            "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod",
            "move", "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super",
            "trait", "true", "type", "unsafe", "use", "where", "while",
        ],
        SyntaxMode::JavaScript => &[
            "async",
            "await",
            "break",
            "case",
            "catch",
            "class",
            "const",
            "continue",
            "default",
            "delete",
            "do",
            "else",
            "export",
            "extends",
            "false",
            "finally",
            "for",
            "from",
            "function",
            "if",
            "import",
            "in",
            "instanceof",
            "let",
            "new",
            "null",
            "of",
            "return",
            "static",
            "super",
            "switch",
            "this",
            "throw",
            "true",
            "try",
            "typeof",
            "undefined",
            "var",
            "void",
            "while",
            "yield",
        ],
        SyntaxMode::Python => &[
            "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del",
            "elif", "else", "except", "False", "finally", "for", "from", "global", "if", "import",
            "in", "is", "lambda", "None", "nonlocal", "not", "or", "pass", "raise", "return",
            "True", "try", "while", "with", "yield",
        ],
        SyntaxMode::Shell => &[
            "case", "do", "done", "elif", "else", "esac", "fi", "for", "function", "if", "in",
            "select", "then", "until", "while",
        ],
        SyntaxMode::CLike => &[
            "break",
            "case",
            "catch",
            "class",
            "const",
            "continue",
            "default",
            "do",
            "else",
            "enum",
            "false",
            "final",
            "for",
            "if",
            "interface",
            "namespace",
            "new",
            "nullptr",
            "private",
            "protected",
            "public",
            "return",
            "static",
            "struct",
            "switch",
            "template",
            "this",
            "throw",
            "true",
            "try",
            "typedef",
            "typename",
            "using",
            "virtual",
            "void",
            "while",
        ],
        SyntaxMode::Lisp => &[
            "car",
            "cdr",
            "cond",
            "defmacro",
            "defparameter",
            "defun",
            "defvar",
            "do",
            "format",
            "if",
            "lambda",
            "let",
            "let*",
            "loop",
            "progn",
            "quote",
            "setf",
            "when",
            "unless",
        ],
        SyntaxMode::Asm => &[
            "byte", "call", "db", "dd", "dq", "dw", "global", "jmp", "mov", "ret", "section",
            "text", "word",
        ],
        _ => &[],
    };
    keywords.contains(&word)
}

fn list_marker(trimmed: &str) -> Option<&str> {
    for marker in ["- ", "* ", "+ "] {
        if trimmed.starts_with(marker) {
            return Some(&marker[..1]);
        }
    }
    if trimmed
        .chars()
        .next()
        .is_some_and(|character| character.is_ascii_digit())
    {
        let dot = trimmed.find(". ")?;
        return Some(&trimmed[..=dot]);
    }
    None
}

fn is_identifier_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_' || byte == b'$'
}

fn is_identifier_continue(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$' | b'-')
}

fn is_punctuation(byte: u8) -> bool {
    matches!(
        byte,
        b'{' | b'}'
            | b'('
            | b')'
            | b'['
            | b']'
            | b':'
            | b';'
            | b','
            | b'.'
            | b'='
            | b'+'
            | b'-'
            | b'*'
            | b'/'
            | b'&'
            | b'|'
            | b'!'
            | b'?'
            | b'<'
            | b'>'
    )
}

fn span(line: &str, kind: SyntaxKind) -> Vec<SyntaxSpan> {
    if line.is_empty() {
        Vec::new()
    } else {
        vec![SyntaxSpan {
            start: 0,
            end: line.len(),
            kind,
        }]
    }
}

fn push_span(spans: &mut Vec<SyntaxSpan>, start: usize, end: usize, kind: SyntaxKind) {
    if start < end {
        spans.push(SyntaxSpan { start, end, kind });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_is_selected_from_extension() {
        assert_eq!(
            SyntaxMode::from_path(Path::new("src/main.rs")),
            SyntaxMode::Rust
        );
        assert_eq!(
            SyntaxMode::from_path(Path::new("sample.coffee")),
            SyntaxMode::JavaScript
        );
        assert_eq!(
            SyntaxMode::from_path(Path::new("README.md")),
            SyntaxMode::Markdown
        );
        assert_eq!(
            SyntaxMode::from_path(Path::new("sample.vbproj")),
            SyntaxMode::VisualStudioProject
        );
    }

    #[test]
    fn rust_tokens_cover_keywords_strings_and_comments() {
        let spans = highlight_line(
            "let message = \"needle\"; // search keyword",
            SyntaxMode::Rust,
        );
        assert!(spans.iter().any(|span| {
            span.kind == SyntaxKind::Keyword
                && &"let message = \"needle\"; // search keyword"[span.start..span.end] == "let"
        }));
        assert!(spans.iter().any(|span| {
            span.kind == SyntaxKind::String
                && &"let message = \"needle\"; // search keyword"[span.start..span.end]
                    == "\"needle\""
        }));
        assert!(spans.iter().any(|span| {
            span.kind == SyntaxKind::Comment
                && &"let message = \"needle\"; // search keyword"[span.start..span.end]
                    == "// search keyword"
        }));
    }

    #[test]
    fn markup_identifies_tags_attributes_and_values() {
        let line = "<Project Sdk=\"Microsoft.NET.Sdk\">";
        let spans = highlight_line(line, SyntaxMode::VisualStudioProject);
        assert!(
            spans.iter().any(
                |span| span.kind == SyntaxKind::Tag && &line[span.start..span.end] == "Project"
            )
        );
        assert!(spans.iter().any(|span| {
            span.kind == SyntaxKind::Attribute && &line[span.start..span.end] == "Sdk"
        }));
    }

    #[test]
    fn markdown_headings_and_json_keys_have_semantic_styles() {
        let markdown = highlight_line("# Heading with needle", SyntaxMode::Markdown);
        assert_eq!(markdown[0].kind, SyntaxKind::Heading);
        let json = "{\"needle\": true}";
        let spans = highlight_line(json, SyntaxMode::Json);
        assert!(spans.iter().any(|span| {
            span.kind == SyntaxKind::Attribute && &json[span.start..span.end] == "\"needle\""
        }));
        assert!(spans.iter().any(|span| {
            span.kind == SyntaxKind::Keyword && &json[span.start..span.end] == "true"
        }));
    }

    #[test]
    fn generated_ranges_are_utf8_boundaries_and_non_overlapping() {
        let text = "变量 = \"中文\"\n# 注释\n";
        let highlighted = highlight_lines(text, SyntaxMode::Python);
        for (line, spans) in text.lines().zip(highlighted) {
            let mut cursor = 0;
            for span in spans {
                assert!(span.start < span.end);
                assert!(span.end <= line.len());
                assert!(line.is_char_boundary(span.start));
                assert!(line.is_char_boundary(span.end));
                assert!(span.start >= cursor);
                cursor = span.end;
            }
        }
    }

    #[test]
    fn plain_text_does_not_allocate_token_spans() {
        let text = "1,\"value\",3.14\n2,\"other\",6.28";
        assert!(
            highlight_lines(text, SyntaxMode::Plain)
                .into_iter()
                .all(|line| line.is_empty())
        );
    }
}
