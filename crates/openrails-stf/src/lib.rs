// SPDX-License-Identifier: GPL-3.0-or-later
//! STF tokenizer and token-stream preprocessing ported from the native
//! Open Rails STFReader implementation. Lexing is separate from semantics.

#![forbid(unsafe_code)]

use std::collections::HashSet;
use std::error::Error;
use std::fmt;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StfToken {
    pub contents: String,
    pub source_name: String,
    pub line_number: usize,
    pub is_eof: bool,
}

impl StfToken {
    fn new(contents: String, source_name: &str, line_number: usize) -> Self {
        Self {
            contents,
            source_name: source_name.to_owned(),
            line_number,
            is_eof: false,
        }
    }

    fn eof(source_name: &str, line_number: usize) -> Self {
        Self {
            contents: String::new(),
            source_name: source_name.to_owned(),
            line_number,
            is_eof: true,
        }
    }

    pub fn is_block_start(&self) -> bool {
        self.contents == "("
    }
    pub fn is_block_end(&self) -> bool {
        self.contents == ")"
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StfWarning {
    pub source_name: String,
    pub line_number: usize,
    pub message: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StfError {
    pub source_name: String,
    pub line_number: usize,
    pub message: String,
}

impl StfError {
    fn at(token: &StfToken, message: impl Into<String>) -> Self {
        Self {
            source_name: token.source_name.clone(),
            line_number: token.line_number,
            message: message.into(),
        }
    }
}

impl fmt::Display for StfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}:{}: {}",
            self.source_name, self.line_number, self.message
        )
    }
}
impl Error for StfError {}

#[derive(Clone, Debug)]
pub struct StfTokenizer {
    source_name: String,
    chars: Vec<char>,
    cursor: usize,
    line_number: usize,
    warnings: Vec<StfWarning>,
}

impl StfTokenizer {
    /// Create a tokenizer over STF body text. Use initial_line=2 when the
    /// caller has already consumed the SIMIS signature line.
    pub fn new(
        source_name: impl Into<String>,
        contents: impl Into<String>,
        initial_line: usize,
    ) -> Self {
        Self {
            source_name: source_name.into(),
            chars: contents.into().chars().collect(),
            cursor: 0,
            line_number: initial_line.max(1),
            warnings: Vec::new(),
        }
    }

    pub fn warnings(&self) -> &[StfWarning] {
        &self.warnings
    }

    fn peek_char(&self) -> Option<char> {
        self.chars.get(self.cursor).copied()
    }

    fn read_char(&mut self) -> Option<char> {
        let ch = self.peek_char()?;
        self.cursor += 1;
        if ch == '\n' {
            self.line_number += 1;
        }
        Some(ch)
    }

    fn skip_whitespace(&mut self) {
        while self.peek_char().is_some_and(|c| c <= ' ') {
            self.read_char();
        }
    }

    fn warning(&mut self, line_number: usize, message: impl Into<String>) {
        self.warnings.push(StfWarning {
            source_name: self.source_name.clone(),
            line_number,
            message: message.into(),
        });
    }

    /// Return the next token. EOF remains stable on subsequent calls.
    pub fn next_token(&mut self) -> StfToken {
        self.skip_whitespace();
        let token_line = self.line_number;
        let Some(first) = self.peek_char() else {
            return StfToken::eof(&self.source_name, token_line);
        };

        if first == '(' || first == ')' {
            self.read_char();
            return StfToken::new(first.to_string(), &self.source_name, token_line);
        }
        if first == '"' {
            return self.read_quoted_token(token_line);
        }

        let mut contents = String::new();
        loop {
            let Some(ch) = self.read_char() else {
                break;
            };
            if ch <= ' ' {
                break;
            }
            if ch == '"' {
                self.skip_whitespace();
                break;
            }
            if ch == '\\' {
                match self.read_char() {
                    Some('n') => contents.push('\n'),
                    Some('t') => contents.push('\t'),
                    Some(other) => contents.push(other),
                    None => {
                        self.warning(
                            token_line,
                            "Unexpected EOF after an escape character in an unquoted token.",
                        );
                        break;
                    }
                }
            } else {
                contents.push(ch);
            }
            if matches!(self.peek_char(), Some('(' | ')')) {
                break;
            }
        }
        StfToken::new(contents, &self.source_name, token_line)
    }

    fn read_quoted_token(&mut self, token_line: usize) -> StfToken {
        let mut contents = String::new();
        self.append_quoted_stream(token_line, &mut contents);
        loop {
            self.skip_whitespace();
            if self.peek_char() != Some('+') {
                break;
            }
            self.read_char();
            self.skip_whitespace();
            if self.peek_char() != Some('"') {
                self.warning(
                    self.line_number,
                    "A quoted string followed by '+' must be followed by another quoted string.",
                );
                break;
            }
            self.append_quoted_stream(self.line_number, &mut contents);
        }
        StfToken::new(contents, &self.source_name, token_line)
    }

    fn append_quoted_stream(&mut self, token_line: usize, output: &mut String) {
        self.read_char(); // opening quote
        loop {
            match self.read_char() {
                None => {
                    self.warning(
                        token_line,
                        "Unexpected EOF while reading a double-quoted STF item.",
                    );
                    break;
                }
                Some('"') => break,
                Some('\\') => match self.read_char() {
                    Some('n') => output.push('\n'),
                    Some('t') => output.push('\t'),
                    Some(other) => output.push(other),
                    None => {
                        self.warning(
                            token_line,
                            "Unexpected EOF after an escape character in a quoted STF item.",
                        );
                        break;
                    }
                },
                Some(ch) => output.push(ch),
            }
        }
    }
}

/// Resolve an STF include from the browser's virtual route filesystem.
pub trait IncludeResolver {
    fn resolve(
        &self,
        including_source: &str,
        include_path: &str,
    ) -> Result<ResolvedStfSource, StfError>;
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ResolvedStfSource {
    pub source_name: String,
    pub contents: String,
    pub simis_header_consumed: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct NoIncludes;

impl IncludeResolver for NoIncludes {
    fn resolve(
        &self,
        including_source: &str,
        include_path: &str,
    ) -> Result<ResolvedStfSource, StfError> {
        Err(StfError {
            source_name: including_source.to_owned(),
            line_number: 1,
            message: format!("No include resolver is configured for '{include_path}'."),
        })
    }
}

struct SourceFrame {
    tokenizer: StfTokenizer,
}

/// STF stream preprocessor implementing comments, skip blocks and includes.
pub struct StfReader<R: IncludeResolver> {
    resolver: R,
    frames: Vec<SourceFrame>,
    pending: Option<StfToken>,
    warnings: Vec<StfWarning>,
    include_chain: HashSet<String>,
    max_include_depth: usize,
}

impl<R: IncludeResolver> StfReader<R> {
    pub fn new(
        source_name: impl Into<String>,
        contents: impl Into<String>,
        initial_line: usize,
        resolver: R,
    ) -> Self {
        let source_name = source_name.into();
        let tokenizer = StfTokenizer::new(&source_name, contents, initial_line);
        let mut include_chain = HashSet::new();
        include_chain.insert(source_name);
        Self {
            resolver,
            frames: vec![SourceFrame { tokenizer }],
            pending: None,
            warnings: Vec::new(),
            include_chain,
            max_include_depth: 64,
        }
    }

    pub fn with_max_include_depth(mut self, depth: usize) -> Self {
        self.max_include_depth = depth.max(1);
        self
    }

    pub fn warnings(&self) -> &[StfWarning] {
        &self.warnings
    }

    fn add_warning(&mut self, token: &StfToken, message: impl Into<String>) {
        self.warnings.push(StfWarning {
            source_name: token.source_name.clone(),
            line_number: token.line_number,
            message: message.into(),
        });
    }

    fn next_raw_token(&mut self) -> StfToken {
        if let Some(token) = self.pending.take() {
            return token;
        }
        loop {
            let Some(frame) = self.frames.last_mut() else {
                return StfToken::eof("<empty>", 1);
            };
            let token = frame.tokenizer.next_token();
            if token.is_eof && self.frames.len() > 1 {
                let finished = self.frames.pop().expect("include frame exists");
                self.include_chain.remove(&finished.tokenizer.source_name);
                continue;
            }
            return token;
        }
    }

    fn peek_raw_token(&mut self) -> StfToken {
        if let Some(token) = &self.pending {
            return token.clone();
        }
        let token = self.next_raw_token();
        self.pending = Some(token.clone());
        token
    }

    fn skip_rest_of_block(&mut self, opening: &StfToken) -> Result<(), StfError> {
        let mut depth = 0usize;
        loop {
            let token = self.next_raw_token();
            if token.is_eof {
                self.add_warning(opening, "Unexpected EOF while skipping an STF block.");
                return Ok(());
            }
            if token.is_block_end() {
                if depth == 0 {
                    return Ok(());
                }
                depth -= 1;
            } else if token.is_block_start() {
                depth += 1;
            }
        }
    }

    fn skip_block(&mut self, directive: &StfToken) -> Result<(), StfError> {
        let next = self.peek_raw_token();
        if next.is_block_end() {
            self.add_warning(
                directive,
                "Found a close parenthesis rather than the expected block of data.",
            );
            return Ok(());
        }
        let opening = self.next_raw_token();
        if !opening.is_block_start() {
            return Err(StfError::at(
                &opening,
                format!(
                    "SkipBlock expected an open block but found '{}'.",
                    opening.contents
                ),
            ));
        }
        self.skip_rest_of_block(&opening)
    }

    fn process_include(&mut self, directive: &StfToken) -> Result<(), StfError> {
        let open = self.next_raw_token();
        if !open.is_block_start() {
            return Err(StfError::at(
                &open,
                format!("'(' not found after include; found '{}'.", open.contents),
            ));
        }
        let path_token = self.next_raw_token();
        if path_token.is_eof {
            return Err(StfError::at(
                directive,
                "Unexpected EOF during include statement.",
            ));
        }
        let close = self.next_raw_token();
        if close.contents != ")" {
            return Err(StfError::at(
                &close,
                format!(
                    "')' not found after include path; found '{}'.",
                    close.contents
                ),
            ));
        }
        if self.frames.len() >= self.max_include_depth {
            return Err(StfError::at(
                directive,
                format!(
                    "Maximum include depth ({}) exceeded.",
                    self.max_include_depth
                ),
            ));
        }
        let resolved = self
            .resolver
            .resolve(&directive.source_name, &path_token.contents)?;
        if self.include_chain.contains(&resolved.source_name) {
            return Err(StfError::at(
                &path_token,
                format!(
                    "Circular STF include detected for '{}'.",
                    resolved.source_name
                ),
            ));
        }
        self.include_chain.insert(resolved.source_name.clone());
        let initial_line = if resolved.simis_header_consumed { 2 } else { 1 };
        let tokenizer = StfTokenizer::new(resolved.source_name, resolved.contents, initial_line);
        self.frames.push(SourceFrame { tokenizer });
        Ok(())
    }

    /// Return the next preprocessed token. EOF remains stable and repeatable.
    pub fn next_token(&mut self) -> Result<StfToken, StfError> {
        loop {
            let token = self.next_raw_token();
            if token.is_eof {
                return Ok(token);
            }

            let lower = token.contents.to_ascii_lowercase();
            if lower == "skip" || lower == "comment" {
                self.skip_block(&token)?;
                continue;
            }

            if token.contents.starts_with('#') || token.contents.starts_with('_') {
                let following = self.peek_raw_token();
                if following.is_block_start() {
                    self.skip_block(&token)?;
                } else if following.is_eof {
                    self.add_warning(
                        &token,
                        "A comment marker was immediately followed by unexpected EOF.",
                    );
                } else {
                    self.next_raw_token();
                }
                continue;
            }

            if lower == "include" {
                self.process_include(&token)?;
                continue;
            }
            return Ok(token);
        }
    }

    /// Consume and compare the next token, case-insensitively, matching the
    /// native two-attempt warning/error behaviour of MustMatch.
    pub fn must_match(&mut self, expected: &str) -> Result<(), StfError> {
        for attempt in 0..2 {
            let token = self.next_token()?;
            if token.is_eof {
                self.add_warning(&token, format!("Unexpected EOF instead of '{expected}'."));
                return Ok(());
            }
            if token.contents.eq_ignore_ascii_case(expected) {
                return Ok(());
            }
            if attempt == 0 {
                self.add_warning(
                    &token,
                    format!(
                        "'{}' not found; instead found '{}'.",
                        expected, token.contents
                    ),
                );
            } else {
                return Err(StfError::at(
                    &token,
                    format!(
                        "'{}' not found; instead found '{}'.",
                        expected, token.contents
                    ),
                ));
            }
        }
        Ok(())
    }

    /// Skip the remainder of a block whose opening parenthesis was consumed.
    pub fn skip_current_block(&mut self) -> Result<(), StfError> {
        let opening = self.peek_raw_token();
        self.skip_rest_of_block(&opening)
    }
}

/// In-memory include resolver for deterministic tests and command-line tools.
#[derive(Clone, Debug, Default)]
pub struct MemoryIncludeResolver {
    files: std::collections::HashMap<String, String>,
}

impl MemoryIncludeResolver {
    pub fn insert(&mut self, path: impl Into<String>, contents: impl Into<String>) {
        self.files.insert(path.into(), contents.into());
    }
}

impl IncludeResolver for MemoryIncludeResolver {
    fn resolve(
        &self,
        including_source: &str,
        include_path: &str,
    ) -> Result<ResolvedStfSource, StfError> {
        let normalized = resolve_relative_path(including_source, include_path);
        let contents = self
            .files
            .get(&normalized)
            .cloned()
            .ok_or_else(|| StfError {
                source_name: including_source.to_owned(),
                line_number: 1,
                message: format!("Included STF file '{normalized}' was not found."),
            })?;
        Ok(ResolvedStfSource {
            source_name: normalized,
            contents,
            simis_header_consumed: false,
        })
    }
}

fn resolve_relative_path(including_source: &str, include_path: &str) -> String {
    let include_path = include_path.replace('\\', "/");
    if include_path.starts_with('/') || include_path.contains(':') {
        return normalize_path(&include_path);
    }
    let source = including_source.replace('\\', "/");
    let parent = source.rsplit_once('/').map_or("", |(parent, _)| parent);
    normalize_path(&format!("{parent}/{include_path}"))
}

fn normalize_path(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens(input: &str) -> Vec<String> {
        let mut tokenizer = StfTokenizer::new("route/test.stf", input, 1);
        let mut result = Vec::new();
        loop {
            let token = tokenizer.next_token();
            if token.is_eof {
                break;
            }
            result.push(token.contents);
        }
        result
    }

    #[test]
    fn tokenizes_words_and_parentheses() {
        assert_eq!(
            tokens("Route ( Name ( Demo ) )"),
            ["Route", "(", "Name", "(", "Demo", ")", ")"]
        );
    }

    #[test]
    fn preserves_quoted_whitespace_and_decodes_escapes() {
        assert_eq!(
            tokens(r#"Name("North\nLine\t\"A\"")"#),
            ["Name", "(", "North\nLine\t\"A\"", ")"]
        );
    }

    #[test]
    fn concatenates_quoted_strings() {
        assert_eq!(tokens(r#""North" + "Line""#), ["NorthLine"]);
    }

    #[test]
    fn tracks_source_line_numbers() {
        let mut tokenizer = StfTokenizer::new("tile.w", "first\nsecond", 1);
        assert_eq!(tokenizer.next_token().line_number, 1);
        assert_eq!(tokenizer.next_token().line_number, 2);
    }

    #[test]
    fn eof_is_repeatable() {
        let mut tokenizer = StfTokenizer::new("empty.stf", "", 1);
        assert!(tokenizer.next_token().is_eof);
        assert!(tokenizer.next_token().is_eof);
    }

    #[test]
    fn skips_comment_and_skip_blocks() {
        let mut reader = StfReader::new(
            "route/test.stf",
            "Before comment ( ignored ( nested ) ) skip ( hidden ) After",
            1,
            NoIncludes,
        );
        let mut result = Vec::new();
        loop {
            let token = reader.next_token().unwrap();
            if token.is_eof {
                break;
            }
            result.push(token.contents);
        }
        assert_eq!(result, ["Before", "After"]);
    }

    #[test]
    fn skips_hash_and_underscore_comment_forms() {
        let mut reader = StfReader::new(
            "route/test.stf",
            "Before # discarded _ ( discarded block ) After",
            1,
            NoIncludes,
        );
        let mut result = Vec::new();
        loop {
            let token = reader.next_token().unwrap();
            if token.is_eof {
                break;
            }
            result.push(token.contents);
        }
        assert_eq!(result, ["Before", "After"]);
    }

    #[test]
    fn resolves_nested_includes_relative_to_the_including_file() {
        let mut resolver = MemoryIncludeResolver::default();
        resolver.insert("route/includes/parts.stf", "Included ( Value )");
        let mut reader = StfReader::new(
            "route/main.stf",
            "Before include ( includes/parts.stf ) After",
            1,
            resolver,
        );
        let mut result = Vec::new();
        loop {
            let token = reader.next_token().unwrap();
            if token.is_eof {
                break;
            }
            result.push(token.contents);
        }
        assert_eq!(result, ["Before", "Included", "(", "Value", ")", "After"]);
    }

    #[test]
    fn detects_circular_includes() {
        let mut resolver = MemoryIncludeResolver::default();
        resolver.insert("route/loop.stf", "include ( loop.stf )");
        let mut reader = StfReader::new("route/main.stf", "include ( loop.stf )", 1, resolver);
        let error = loop {
            match reader.next_token() {
                Ok(token) if token.is_eof => panic!("expected circular include error"),
                Ok(_) => {}
                Err(error) => break error,
            }
        };
        assert!(error.message.contains("Circular STF include"));
    }

    #[test]
    fn must_match_is_case_insensitive() {
        let mut reader = StfReader::new("test.stf", "Tr_RouteFile", 1, NoIncludes);
        assert!(reader.must_match("tr_routefile").is_ok());
    }
}
