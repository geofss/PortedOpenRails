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
pub enum StfElement {
    Atom(StfToken),
    Block {
        name: Option<StfToken>,
        opening: StfToken,
        children: Vec<StfElement>,
    },
}

impl StfElement {
    pub fn atom(&self) -> Option<&str> {
        match self {
            Self::Atom(token) => Some(&token.contents),
            Self::Block { .. } => None,
        }
    }

    pub fn name(&self) -> Option<&str> {
        match self {
            Self::Block {
                name: Some(token), ..
            } => Some(&token.contents),
            Self::Atom(_) | Self::Block { name: None, .. } => None,
        }
    }

    pub fn source(&self) -> &StfToken {
        match self {
            Self::Atom(token) => token,
            Self::Block {
                name: Some(token), ..
            } => token,
            Self::Block {
                name: None,
                opening,
                ..
            } => opening,
        }
    }

    pub fn children(&self) -> Option<&[StfElement]> {
        match self {
            Self::Block { children, .. } => Some(children),
            Self::Atom(_) => None,
        }
    }

    pub fn block_named(&self, name: &str) -> Option<&StfElement> {
        self.children()?.iter().find(|element| {
            element
                .name()
                .is_some_and(|value| value.eq_ignore_ascii_case(name))
        })
    }

    pub fn blocks_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a StfElement> + 'a {
        self.children()
            .into_iter()
            .flatten()
            .filter(move |element| {
                element
                    .name()
                    .is_some_and(|value| value.eq_ignore_ascii_case(name))
            })
    }

    /// Return the atom immediately following a named scalar property.
    pub fn scalar_after(&self, name: &str) -> Option<&str> {
        let children = self.children()?;
        children.windows(2).find_map(|pair| {
            pair[0]
                .atom()
                .filter(|value| value.eq_ignore_ascii_case(name))
                .and_then(|_| pair[1].atom())
        })
    }

    pub fn atom_values(&self) -> impl Iterator<Item = &str> {
        self.children()
            .into_iter()
            .flatten()
            .filter_map(StfElement::atom)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Default)]
pub struct StfDocument {
    pub elements: Vec<StfElement>,
}

impl StfDocument {
    pub fn block_named(&self, name: &str) -> Option<&StfElement> {
        self.elements.iter().find(|element| {
            element
                .name()
                .is_some_and(|value| value.eq_ignore_ascii_case(name))
        })
    }

    pub fn blocks_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a StfElement> + 'a {
        self.elements.iter().filter(move |element| {
            element
                .name()
                .is_some_and(|value| value.eq_ignore_ascii_case(name))
        })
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
        while let Some(ch) = self.read_char() {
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
        let normalized = resolve_relative_path(including_source, include_path)?;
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

fn resolve_relative_path(including_source: &str, include_path: &str) -> Result<String, StfError> {
    let error = |message: &str| StfError {
        source_name: including_source.to_owned(),
        line_number: 1,
        message: message.to_owned(),
    };
    let include_path = include_path.replace('\\', "/");
    let source = including_source.replace('\\', "/");
    if include_path.starts_with('/')
        || include_path.contains(':')
        || include_path.contains('\0')
        || source.starts_with('/')
        || source.contains(':')
        || source.contains('\0')
    {
        return Err(error(
            "Absolute or invalid STF include paths are not allowed.",
        ));
    }

    let parent = source.rsplit_once('/').map_or("", |(parent, _)| parent);
    let mut parts: Vec<&str> = parent
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    for component in include_path.split('/') {
        match component {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return Err(error("STF include path escapes the virtual route root."));
                }
            }
            other => parts.push(other),
        }
    }
    if parts.is_empty() {
        return Err(error(
            "STF include path resolves to the virtual route root.",
        ));
    }
    Ok(parts.join("/"))
}

/// Native Open Rails STF numeric unit families. Values are converted into the
/// internal units documented by the original STFReader implementation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StfUnits {
    None,
    MassKg,
    DistanceM,
    SpeedMps,
    SpeedMph,
    TimeSeconds,
    TimeMinutes,
    TimeHours,
    VolumeLitres,
    ForceNewtons,
    PowerWatts,
    VoltageVolts,
    CurrentAmps,
    FrequencyHz,
    AngleRadians,
    EnergyJoules,
    PressurePsi,
    PressureInHg,
    TemperatureCelsius,
    AreaSquareMetres,
    VolumeCubicFeet,
    MassRatePoundsPerHour,
    StiffnessNewtonsPerMetre,
    ResistanceNewtonsPerMetrePerSecond,
    PressureRatePsiPerSecond,
    PressureRateInHgPerSecond,
    EnergyDensityKjPerKg,
    TemperatureDifferenceCelsius,
    RotationalInertiaKgM2,
    ResistanceDavisC,
    ForceRateNewtonsPerSecond,
    PowerRateWattsPerSecond,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SimisDocument {
    pub signature: Option<String>,
    pub body: String,
    pub first_body_line: usize,
}

/// Split an STF file into its SIMIS signature and parseable body. Native
/// STFReader consumes the first line for file-backed input, but not for an
/// already-open stream. This helper models the file-backed case explicitly.
pub fn split_simis_document(source: &str) -> SimisDocument {
    let mut lines = source.split_inclusive('\n');
    let first = lines.next().unwrap_or_default();
    let signature = first.trim_end_matches(['\r', '\n']);
    let has_signature = signature.starts_with("SIMISA") || signature.starts_with("SIMIS");
    if has_signature {
        SimisDocument {
            signature: Some(signature.to_owned()),
            body: lines.collect(),
            first_body_line: 2,
        }
    } else {
        SimisDocument {
            signature: None,
            body: source.to_owned(),
            first_body_line: 1,
        }
    }
}

impl<R: IncludeResolver> StfReader<R> {
    /// Inspect the next preprocessed token without consuming it.
    pub fn peek_token(&mut self) -> Result<StfToken, StfError> {
        if let Some(token) = &self.pending {
            return Ok(token.clone());
        }
        let token = self.next_token()?;
        self.pending = Some(token.clone());
        Ok(token)
    }

    /// Read a string exactly as a native ReadString call does: comments are
    /// handled by the normal token stream unless a consumer uses raw mode.
    pub fn read_string(&mut self) -> Result<String, StfError> {
        Ok(self.next_token()?.contents)
    }

    pub fn read_int(&mut self, default: Option<i32>) -> Result<i32, StfError> {
        self.read_numeric("int", default, |s| s.parse::<i32>().ok())
    }

    pub fn read_uint(&mut self, default: Option<u32>) -> Result<u32, StfError> {
        self.read_numeric("uint", default, |s| s.parse::<u32>().ok())
    }

    pub fn read_hex(&mut self, default: Option<u32>) -> Result<u32, StfError> {
        self.read_numeric("hex", default, |s| {
            let value = s
                .strip_prefix("0x")
                .or_else(|| s.strip_prefix("0X"))
                .unwrap_or(s);
            u32::from_str_radix(value, 16).ok()
        })
    }

    pub fn read_double(&mut self, default: Option<f64>) -> Result<f64, StfError> {
        self.read_numeric("double", default, |s| s.parse::<f64>().ok())
    }

    pub fn read_float(&mut self, units: StfUnits, default: Option<f32>) -> Result<f32, StfError> {
        let token = self.peek_token()?;
        if (token.is_eof || token.is_block_end())
            && let Some(value) = default
        {
            self.add_warning(&token, format!("Expected a float; using default {value}."));
            return Ok(value);
        }
        let token = self.next_token()?;
        let raw = token.contents.trim_end_matches(',');
        match convert_stf_unit(raw, units) {
            Some(value) => Ok(value as f32),
            None => {
                self.add_warning(
                    &token,
                    format!("Cannot parse STF float '{}'.", token.contents),
                );
                Ok(default.unwrap_or(0.0))
            }
        }
    }

    pub fn read_bool(&mut self, default: Option<bool>) -> Result<bool, StfError> {
        let token = self.peek_token()?;
        if token.is_eof || token.is_block_end() {
            return Ok(default.unwrap_or(false));
        }
        let token = self.next_token()?;
        match token.contents.to_ascii_lowercase().as_str() {
            "true" => Ok(true),
            "false" => Ok(false),
            value => Ok(value
                .parse::<i32>()
                .map(|n| n != 0)
                .unwrap_or(default.unwrap_or(false))),
        }
    }

    pub fn read_float_block(
        &mut self,
        units: StfUnits,
        default: Option<f32>,
    ) -> Result<f32, StfError> {
        self.read_block_value(default, |reader, fallback| {
            reader.read_float(units, fallback)
        })
    }

    pub fn read_int_block(&mut self, default: Option<i32>) -> Result<i32, StfError> {
        self.read_block_value(default, |reader, fallback| reader.read_int(fallback))
    }

    pub fn read_uint_block(&mut self, default: Option<u32>) -> Result<u32, StfError> {
        self.read_block_value(default, |reader, fallback| reader.read_uint(fallback))
    }

    pub fn read_hex_block(&mut self, default: Option<u32>) -> Result<u32, StfError> {
        self.read_block_value(default, |reader, fallback| reader.read_hex(fallback))
    }

    /// Read an Open Rails/XNA packed color block, preserving the native
    /// red/blue byte swap used by STFReader.ReadColorBlock.
    pub fn read_color_block(&mut self, default: Option<u32>) -> Result<u32, StfError> {
        let packed_default = default.unwrap_or(0xFF00_0000);
        let parsed = self.read_hex_block(Some(swap_color_bytes(packed_default)))?;
        Ok(swap_color_bytes(parsed))
    }

    fn read_vector_block<const N: usize>(
        &mut self,
        units: StfUnits,
        default: [f32; N],
    ) -> Result<[f32; N], StfError> {
        let opening = self.next_token()?;
        if opening.is_eof || opening.is_block_end() {
            if opening.is_block_end() {
                self.pending = Some(opening);
            } else {
                self.add_warning(&opening, "Unexpected EOF while expecting a vector block.");
            }
            return Ok(default);
        }
        if !opening.is_block_start() {
            self.add_warning(
                &opening,
                format!("Block not found; instead found '{}'.", opening.contents),
            );
            return Ok(default);
        }
        let mut values = default;
        for value in &mut values {
            *value = self.read_float(units, Some(*value))?;
        }
        let mut depth = 0usize;
        loop {
            let token = self.next_token()?;
            if token.is_eof {
                self.add_warning(&opening, "Unexpected EOF while closing a vector block.");
                break;
            }
            if token.is_block_start() {
                depth += 1;
            } else if token.is_block_end() {
                if depth == 0 {
                    break;
                }
                depth -= 1;
            }
        }
        Ok(values)
    }

    pub fn read_vector2_block(
        &mut self,
        units: StfUnits,
        default: [f32; 2],
    ) -> Result<[f32; 2], StfError> {
        self.read_vector_block(units, default)
    }

    pub fn read_vector3_block(
        &mut self,
        units: StfUnits,
        default: [f32; 3],
    ) -> Result<[f32; 3], StfError> {
        self.read_vector_block(units, default)
    }

    pub fn read_vector4_block(
        &mut self,
        units: StfUnits,
        default: [f32; 4],
    ) -> Result<[f32; 4], StfError> {
        self.read_vector_block(units, default)
    }

    pub fn end_of_block(&mut self) -> Result<bool, StfError> {
        let token = self.peek_token()?;
        Ok(token.is_eof || token.is_block_end())
    }

    pub fn step_back_one_item(&mut self, token: StfToken) -> Result<(), StfError> {
        if self.pending.is_some() {
            return Err(StfError::at(
                &token,
                "Cannot step back while another token is pending.",
            ));
        }
        self.pending = Some(token);
        Ok(())
    }

    pub fn parse_file(
        &mut self,
        mut process: impl FnMut(&mut Self, StfToken) -> Result<(), StfError>,
    ) -> Result<(), StfError> {
        loop {
            let token = self.next_token()?;
            if token.is_eof {
                return Ok(());
            }
            if token.is_block_start() {
                self.skip_rest_of_block(&token)?;
                continue;
            }
            process(self, token)?;
        }
    }

    pub fn parse_block(
        &mut self,
        mut process: impl FnMut(&mut Self, StfToken) -> Result<(), StfError>,
    ) -> Result<(), StfError> {
        loop {
            let token = self.next_token()?;
            if token.is_eof {
                self.add_warning(&token, "Unexpected EOF while parsing an STF block.");
                return Ok(());
            }
            if token.is_block_end() {
                return Ok(());
            }
            if token.is_block_start() {
                self.skip_rest_of_block(&token)?;
                continue;
            }
            process(self, token)?;
        }
    }

    /// Parse the preprocessed token stream into a schema-neutral nested tree.
    /// Scalar tokens remain in order; a token followed by '(' becomes a named block.
    pub fn read_tree(&mut self) -> Result<StfDocument, StfError> {
        let mut elements = Vec::new();
        loop {
            let token = self.next_token()?;
            if token.is_eof {
                break;
            }
            if token.is_block_end() {
                return Err(StfError::at(
                    &token,
                    "Unexpected closing parenthesis at document root.",
                ));
            }
            if token.contents == "#¶" {
                continue;
            }
            if token.is_block_start() {
                elements.push(self.read_tree_block(None, token)?);
                continue;
            }
            if self.peek_token()?.is_block_start() {
                let opening = self.next_token()?;
                elements.push(self.read_tree_block(Some(token), opening)?);
            } else {
                elements.push(StfElement::Atom(token));
            }
        }
        Ok(StfDocument { elements })
    }

    fn read_tree_block(
        &mut self,
        name: Option<StfToken>,
        opening: StfToken,
    ) -> Result<StfElement, StfError> {
        let mut children = Vec::new();
        loop {
            let token = self.next_token()?;
            if token.is_eof {
                return Err(StfError::at(
                    &opening,
                    "Unexpected EOF inside an STF tree block.",
                ));
            }
            if token.is_block_end() {
                break;
            }
            if token.contents == "#¶" {
                continue;
            }
            if token.is_block_start() {
                children.push(self.read_tree_block(None, token)?);
                continue;
            }
            if self.peek_token()?.is_block_start() {
                let child_opening = self.next_token()?;
                children.push(self.read_tree_block(Some(token), child_opening)?);
            } else {
                children.push(StfElement::Atom(token));
            }
        }
        Ok(StfElement::Block {
            name,
            opening,
            children,
        })
    }

    fn read_block_value<T: Copy>(
        &mut self,
        default: Option<T>,
        read: impl FnOnce(&mut Self, Option<T>) -> Result<T, StfError>,
    ) -> Result<T, StfError> {
        let opening = self.next_token()?;
        if opening.is_eof {
            self.add_warning(&opening, "Unexpected EOF while expecting a value block.");
            return Err(StfError::at(
                &opening,
                "Missing value block and no default was supplied.",
            ));
        }
        if opening.is_block_end()
            && let Some(value) = default
        {
            self.pending = Some(opening);
            return Ok(value);
        }
        if !opening.is_block_start() {
            self.add_warning(
                &opening,
                format!("Block not found; found '{}'.", opening.contents),
            );
            return Err(StfError::at(
                &opening,
                "Expected an opening parenthesis for a value block.",
            ));
        }
        let value = read(self, default)?;
        let mut depth = 0usize;
        loop {
            let token = self.next_token()?;
            if token.is_eof {
                self.add_warning(&opening, "Unexpected EOF while closing a value block.");
                break;
            }
            if token.is_block_start() {
                depth += 1;
            } else if token.is_block_end() {
                if depth == 0 {
                    break;
                }
                depth -= 1;
            }
        }
        Ok(value)
    }

    fn read_numeric<T: Copy>(
        &mut self,
        description: &str,
        default: Option<T>,
        parse: impl FnOnce(&str) -> Option<T>,
    ) -> Result<T, StfError> {
        let token = self.peek_token()?;
        if (token.is_eof || token.is_block_end())
            && let Some(value) = default
        {
            self.add_warning(&token, format!("Expected {description}; using default."));
            return Ok(value);
        }
        let token = self.next_token()?;
        let value = token.contents.trim_end_matches(',');
        if let Some(parsed) = parse(value) {
            Ok(parsed)
        } else {
            self.add_warning(
                &token,
                format!("Cannot parse {description} constant '{}'.", token.contents),
            );
            default.ok_or_else(|| StfError::at(&token, format!("Invalid {description} constant.")))
        }
    }
}

/// Swap red and blue bytes exactly as Open Rails does for XNA Color.PackedValue.
fn swap_color_bytes(color: u32) -> u32 {
    (color & 0xFF00_FF00) | ((color & 0x0000_00FF) << 16) | ((color & 0x00FF_0000) >> 16)
}

/// Convert a numeric STF constant and its optional suffix to native OR units.
/// This covers the unit families needed by common route, track and rolling
/// stock data. Unknown suffixes are reported by the caller as parse warnings.
pub fn convert_stf_unit(input: &str, units: StfUnits) -> Option<f64> {
    let input = input.trim();
    let split = input
        .find(|c: char| !(c.is_ascii_digit() || matches!(c, '+' | '-' | '.' | ',' | 'e' | 'E')))
        .unwrap_or(input.len());
    let number = input[..split].trim_end_matches(',');
    let suffix = input[split..].trim().to_ascii_lowercase();
    let value = number.parse::<f64>().ok()?;
    if units == StfUnits::None {
        return suffix.is_empty().then_some(value);
    }
    let factor = match units {
        StfUnits::None => unreachable!("handled above"),
        StfUnits::MassKg => match suffix.as_str() {
            "" | "kg" => 1.0,
            "lb" => 0.45359237,
            "t" => 1000.0,
            "t-uk" => 1016.05,
            "t-us" => 907.18474,
            _ => return None,
        },
        StfUnits::DistanceM => match suffix.as_str() {
            "" | "m" => 1.0,
            "cm" => 0.01,
            "mm" => 0.001,
            "km" => 1000.0,
            "ft" => 0.3048,
            "in" => 0.0254,
            "in/2" => 0.0127,
            _ => return None,
        },
        StfUnits::SpeedMps | StfUnits::SpeedMph => match suffix.as_str() {
            "" if units == StfUnits::SpeedMph => 0.44704,
            "" | "m/s" => 1.0,
            "cm/s" => 0.01,
            "mm/s" => 0.001,
            "mph" => 0.44704,
            "ft/s" => 0.3048,
            "in/s" => 0.0254,
            "kph" | "km/h" | "kmph" | "kmh" => 0.27777778,
            _ => return None,
        },
        StfUnits::TimeSeconds | StfUnits::TimeMinutes | StfUnits::TimeHours => {
            match suffix.as_str() {
                "" if units == StfUnits::TimeMinutes => 60.0,
                "" if units == StfUnits::TimeHours => 3600.0,
                "" | "s" => 1.0,
                "m" => 60.0,
                "h" => 3600.0,
                _ => return None,
            }
        }
        StfUnits::AreaSquareMetres => match suffix.as_str() {
            "" | "*(ft^2)" | "ft^2" => 0.09290304,
            "*(m^2)" | "m^2" => 1.0,
            _ => return None,
        },
        StfUnits::VolumeLitres => match suffix.as_str() {
            "" | "l" => 1.0,
            "*(ft^3)" | "ft^3" => 28.3168,
            "*(in^3)" | "in^3" => 0.0163871,
            "*(m^3)" | "m^3" => 1000.0,
            "g-uk" => 4.54609,
            "g-us" | "gal" | "gals" => 3.78541,
            _ => return None,
        },
        StfUnits::VolumeCubicFeet => match suffix.as_str() {
            "" | "*(ft^3)" | "ft^3" => 1.0,
            "*(in^3)" | "in^3" => 0.000578703704,
            "*(m^3)" | "m^3" => 35.3146667,
            "l" => 0.0353146667,
            "g-uk" => 0.16054372,
            "g-us" | "gal" | "gals" => 0.133680556,
            _ => return None,
        },
        StfUnits::MassRatePoundsPerHour => match suffix.as_str() {
            "" | "lb/h" => 1.0,
            "kg/h" => 2.20462,
            "g/h" => 0.00220462,
            _ => return None,
        },
        StfUnits::ForceNewtons => match suffix.as_str() {
            "" | "n" => 1.0,
            "kn" => 1000.0,
            "lbf" | "lb" => 4.44822162,
            _ => return None,
        },
        StfUnits::StiffnessNewtonsPerMetre => match suffix.as_str() {
            "" | "n/m" => 1.0,
            _ => return None,
        },
        StfUnits::ResistanceNewtonsPerMetrePerSecond => match suffix.as_str() {
            "" | "n/m/s" | "ns/m" => 1.0,
            "lbf/mph" => 9.9503884,
            _ => return None,
        },
        StfUnits::PowerWatts => match suffix.as_str() {
            "" | "w" => 1.0,
            "kw" => 1000.0,
            "hp" => 745.699872,
            _ => return None,
        },
        StfUnits::VoltageVolts => match suffix.as_str() {
            "" | "v" => 1.0,
            "kv" => 1000.0,
            _ => return None,
        },
        StfUnits::CurrentAmps => match suffix.as_str() {
            "" | "a" | "amps" => 1.0,
            _ => return None,
        },
        StfUnits::FrequencyHz => match suffix.as_str() {
            "" | "hz" | "rps" => 1.0,
            "rpm" => 1.0 / 60.0,
            _ => return None,
        },
        StfUnits::AngleRadians => match suffix.as_str() {
            "" | "rad" => 1.0,
            "deg" => 0.0174533,
            _ => return None,
        },
        StfUnits::EnergyJoules => match suffix.as_str() {
            "" | "j" => 1.0,
            "kj" => 1000.0,
            "mj" => 1_000_000.0,
            "wh" => 3600.0,
            "kwh" => 3_600_000.0,
            _ => return None,
        },
        StfUnits::PressurePsi => match suffix.as_str() {
            "" | "psi" => 1.0,
            "bar" => 14.5037738,
            "inhg" => 0.4911542,
            "cmhg" => 0.1933672,
            "kpa" => 0.145037738,
            _ => return None,
        },
        StfUnits::PressureInHg => match suffix.as_str() {
            "" => 0.4911542,
            "psi" => 1.0,
            "bar" => 14.5037738,
            "inhg" => 0.4911542,
            "kpa" => 0.145037738,
            _ => return None,
        },
        StfUnits::PressureRatePsiPerSecond | StfUnits::PressureRateInHgPerSecond => {
            match suffix.as_str() {
                "" if units == StfUnits::PressureRateInHgPerSecond => 0.4911542,
                "" | "psi/s" => 1.0,
                "psi/min" => 1.0 / 60.0,
                "inhg/s" => 0.4911542,
                "cmhg/s" => 0.1933672,
                "bar/s" => 14.5037738,
                "bar/min" => 14.5037738 / 60.0,
                "kpa/s" => 0.145,
                _ => return None,
            }
        }
        StfUnits::EnergyDensityKjPerKg => match suffix.as_str() {
            "" | "kj/kg" | "j/g" => 1.0,
            "btu/lb" => 2.326,
            _ => return None,
        },
        StfUnits::TemperatureDifferenceCelsius => match suffix.as_str() {
            "" | "degc" => 1.0,
            "degf" => 100.0 / 180.0,
            _ => return None,
        },
        StfUnits::RotationalInertiaKgM2 => match suffix.as_str() {
            "" => 1.0,
            _ => return None,
        },
        StfUnits::ResistanceDavisC => match suffix.as_str() {
            "" | "nm/s^2" => 1.0,
            "lbf/mph^2" => 22.2583849,
            _ => return None,
        },
        StfUnits::ForceRateNewtonsPerSecond => match suffix.as_str() {
            "" | "n/s" => 1.0,
            "kn/s" => 1000.0,
            "lbf/s" | "lb/s" => 4.44822162,
            _ => return None,
        },
        StfUnits::PowerRateWattsPerSecond => match suffix.as_str() {
            "" | "w/s" => 1.0,
            "kw/s" => 1000.0,
            "hp/s" => 745.699872,
            _ => return None,
        },
        StfUnits::TemperatureCelsius => match suffix.as_str() {
            "" | "degc" => 1.0,
            "degf" => 1.0,
            _ => return None,
        },
    };
    let converted = if matches!(units, StfUnits::TemperatureCelsius) && suffix == "degf" {
        (value - 32.0) * (100.0 / 180.0)
    } else {
        value * factor
    };
    Some(converted)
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
    fn rejects_absolute_and_drive_prefixed_include_paths() {
        let resolver = MemoryIncludeResolver::default();
        let absolute = resolver
            .resolve("route/main.stf", "/outside.stf")
            .unwrap_err();
        assert!(absolute.message.contains("Absolute or invalid"));
        let drive = resolver
            .resolve("route/main.stf", "C:/outside.stf")
            .unwrap_err();
        assert!(drive.message.contains("Absolute or invalid"));
    }

    #[test]
    fn rejects_include_paths_that_escape_virtual_route_root() {
        let resolver = MemoryIncludeResolver::default();
        let error = resolver
            .resolve("route/main.stf", "../../outside.stf")
            .unwrap_err();
        assert!(error.message.contains("escapes the virtual route root"));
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

    #[test]
    fn reads_typed_values_and_preserves_closing_parenthesis() {
        let mut reader = StfReader::new("values.stf", "42 )", 1, NoIncludes);
        assert_eq!(reader.read_int(Some(7)).unwrap(), 42);
        assert!(reader.peek_token().unwrap().is_block_end());
        assert!(reader.next_token().unwrap().is_block_end());
    }

    #[test]
    fn reads_float_with_native_unit_suffixes() {
        let mut reader = StfReader::new("units.stf", "60mph 2.5km 120rpm", 1, NoIncludes);
        assert!((reader.read_float(StfUnits::SpeedMps, None).unwrap() - 26.8224).abs() < 0.0001);
        assert!((reader.read_float(StfUnits::DistanceM, None).unwrap() - 2500.0).abs() < 0.0001);
        assert!((reader.read_float(StfUnits::FrequencyHz, None).unwrap() - 2.0).abs() < 0.0001);
    }

    #[test]
    fn reads_boolean_forms() {
        let mut reader = StfReader::new("bool.stf", "true 0 7 false", 1, NoIncludes);
        assert!(reader.read_bool(None).unwrap());
        assert!(!reader.read_bool(None).unwrap());
        assert!(reader.read_bool(None).unwrap());
        assert!(!reader.read_bool(None).unwrap());
    }

    #[test]
    fn reads_first_value_from_a_block_and_consumes_the_rest() {
        let mut reader = StfReader::new("block.stf", "( 12 ( ignored ) 13 ) After", 1, NoIncludes);
        assert_eq!(reader.read_int_block(Some(0)).unwrap(), 12);
        assert_eq!(reader.next_token().unwrap().contents, "After");
    }

    #[test]
    fn builds_nested_stf_tree_and_preserves_scalar_order() {
        let mut reader = StfReader::new(
            "trackdb.tdb",
            "TrackDB ( TrackNodes ( 2 TrackNode ( TrEndNode 1 UiD ( 10 20 30 ) ) ) )",
            1,
            NoIncludes,
        );
        let document = reader.read_tree().unwrap();
        let track_db = document.block_named("trackdb").unwrap();
        let track_nodes = track_db.block_named("TRACKNODES").unwrap();
        assert_eq!(track_nodes.atom_values().collect::<Vec<_>>(), ["2"]);
        let node = track_nodes.block_named("tracknode").unwrap();
        assert_eq!(node.scalar_after("trendnode"), Some("1"));
        assert_eq!(
            node.block_named("uid")
                .unwrap()
                .atom_values()
                .collect::<Vec<_>>(),
            ["10", "20", "30"]
        );
    }

    #[test]
    fn preserves_unknown_blocks_and_multiple_siblings() {
        let mut reader = StfReader::new(
            "unknown.stf",
            "Root ( UnknownA ( 1 ) UnknownB ( 2 ) )",
            1,
            NoIncludes,
        );
        let document = reader.read_tree().unwrap();
        let root = document.block_named("root").unwrap();
        assert_eq!(root.blocks_named("unknowna").count(), 1);
        assert_eq!(root.blocks_named("unknownb").count(), 1);
    }

    #[test]
    fn rejects_unbalanced_tree_blocks() {
        let mut reader = StfReader::new("bad.stf", "Root ( Child ( 1 )", 1, NoIncludes);
        assert!(
            reader
                .read_tree()
                .unwrap_err()
                .message
                .contains("Unexpected EOF")
        );
    }

    #[test]
    fn reads_vector_blocks_with_native_defaults_and_nested_extras() {
        let mut reader = StfReader::new(
            "vectors.stf",
            "( 1m 2m 3m ( ignored ) 99 ) ( 4 5 )",
            1,
            NoIncludes,
        );
        assert_eq!(
            reader
                .read_vector3_block(StfUnits::DistanceM, [0.0; 3])
                .unwrap(),
            [1.0, 2.0, 3.0]
        );
        assert_eq!(
            reader
                .read_vector2_block(StfUnits::None, [8.0, 9.0])
                .unwrap(),
            [4.0, 5.0]
        );
    }

    #[test]
    fn vector_block_preserves_closing_parenthesis_when_defaulted() {
        let mut reader = StfReader::new("vectors.stf", ") After", 1, NoIncludes);
        assert_eq!(
            reader
                .read_vector3_block(StfUnits::None, [1.0, 2.0, 3.0])
                .unwrap(),
            [1.0, 2.0, 3.0]
        );
        assert!(reader.end_of_block().unwrap());
        assert_eq!(reader.next_token().unwrap().contents, ")");
    }

    #[test]
    fn parse_file_and_parse_block_dispatch_tokens() {
        let mut reader = StfReader::new(
            "dispatch.stf",
            "root ( unknown ( nested ) ) item ( child ( skipped ) ) tail",
            1,
            NoIncludes,
        );
        let mut seen = Vec::new();
        reader
            .parse_file(|reader, token| {
                seen.push(token.contents.clone());
                if token.contents == "item" {
                    reader.must_match("(")?;
                    reader.parse_block(|_, child| {
                        seen.push(child.contents);
                        Ok(())
                    })?;
                }
                Ok(())
            })
            .unwrap();
        assert_eq!(seen, ["root", "item", "child", "tail"]);
    }

    #[test]
    fn reads_color_blocks_with_native_red_blue_byte_swap() {
        let mut reader = StfReader::new("color.stf", "( 0xFFABCDEF )", 1, NoIncludes);
        assert_eq!(reader.read_color_block(None).unwrap(), 0xFFEFCDAB);
    }

    #[test]
    fn color_block_uses_default_and_preserves_closing_parenthesis() {
        let mut reader = StfReader::new("color.stf", ") After", 1, NoIncludes);
        assert_eq!(
            reader.read_color_block(Some(0xFF112233)).unwrap(),
            0xFF112233
        );
        assert_eq!(reader.next_token().unwrap().contents, ")");
    }

    #[test]
    fn read_hex_block_consumes_extra_values() {
        let mut reader = StfReader::new("color.stf", "( 0xFF00FF00 1 2 ) After", 1, NoIncludes);
        assert_eq!(reader.read_hex_block(Some(0)).unwrap(), 0xFF00FF00);
        assert_eq!(reader.next_token().unwrap().contents, "After");
    }

    #[test]
    fn reads_hexadecimal_values() {
        let mut reader = StfReader::new("hex.stf", "0xFF ff", 1, NoIncludes);
        assert_eq!(reader.read_hex(None).unwrap(), 255);
        assert_eq!(reader.read_hex(None).unwrap(), 255);
    }

    #[test]
    fn enforces_suffixes_for_unitless_numbers() {
        assert_eq!(convert_stf_unit("12", StfUnits::None), Some(12.0));
        assert_eq!(convert_stf_unit("12m", StfUnits::None), None);
    }

    #[test]
    fn converts_native_area_and_cubic_foot_units() {
        assert!(
            (convert_stf_unit("10", StfUnits::AreaSquareMetres).unwrap() - 0.9290304).abs() < 1e-7
        );
        assert!(
            (convert_stf_unit("2m^3", StfUnits::VolumeCubicFeet).unwrap() - 70.6293334).abs()
                < 1e-6
        );
    }

    #[test]
    fn converts_native_rates_and_temperature_difference() {
        assert!(
            (convert_stf_unit("60kg/h", StfUnits::MassRatePoundsPerHour).unwrap() - 132.2772).abs()
                < 1e-4
        );
        assert!(
            (convert_stf_unit("60degf", StfUnits::TemperatureDifferenceCelsius).unwrap()
                - 33.3333333)
                .abs()
                < 1e-6
        );
        assert!(
            (convert_stf_unit("60degf", StfUnits::TemperatureCelsius).unwrap() - 15.5555556).abs()
                < 1e-6
        );
    }

    #[test]
    fn converts_force_and_power_rates() {
        assert!(
            (convert_stf_unit("2kn/s", StfUnits::ForceRateNewtonsPerSecond).unwrap() - 2000.0)
                .abs()
                < 1e-9
        );
        assert!(
            (convert_stf_unit("2hp/s", StfUnits::PowerRateWattsPerSecond).unwrap() - 1491.399744)
                .abs()
                < 1e-6
        );
    }

    #[test]
    fn splits_simis_signature_without_losing_body_lines() {
        let document = split_simis_document("SIMISA@@@@@@@@@@JINX0t1t\nRoute ( Demo )\n");
        assert_eq!(
            document.signature.as_deref(),
            Some("SIMISA@@@@@@@@@@JINX0t1t")
        );
        assert_eq!(document.first_body_line, 2);
        assert_eq!(document.body, "Route ( Demo )\n");
    }

    #[test]
    fn accepts_files_without_a_simis_signature() {
        let document = split_simis_document("Route ( Demo )");
        assert_eq!(document.signature, None);
        assert_eq!(document.first_body_line, 1);
        assert_eq!(document.body, "Route ( Demo )");
    }
}
