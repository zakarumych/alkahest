use core::fmt;

use alloc::{borrow::ToOwned, rc::Rc, vec};

use crate::{Span, parse::ParseStream};

#[derive(Clone, Copy, Debug)]
pub enum LexErrorKind {
    UnexpectedEndOfInput,
    UnexpectedCharacter(char),
    UnclosedDelimiter,
}

impl fmt::Display for LexErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LexErrorKind::UnexpectedEndOfInput => write!(f, "Unexpected end of input"),
            LexErrorKind::UnexpectedCharacter(c) => write!(f, "Unexpected character: '{}'", c),
            LexErrorKind::UnclosedDelimiter => write!(f, "Unclosed delimiter"),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct LexError {
    span: Span,
    kind: LexErrorKind,
}

impl fmt::Display for LexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} @ {}..{}", self.kind, self.span.start, self.span.end)
    }
}

impl LexError {
    pub fn span(&self) -> Span {
        self.span
    }

    pub fn kind(&self) -> LexErrorKind {
        self.kind
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spacing {
    /// Punctuation is joined with the next token (no space).
    Joint,
    /// Punctuation is separated from the next token by whitespace.
    Alone,
}

#[derive(Clone)]
pub struct Punct {
    ch: char,
    #[allow(unused)]
    spacing: Spacing,
    span: Span,
}

impl Punct {
    #[inline]
    pub fn new(ch: char, spacing: Spacing, span: Span) -> Self {
        Punct { ch, spacing, span }
    }

    #[inline]
    pub fn span(&self) -> Span {
        self.span
    }

    #[allow(unused)]
    #[inline]
    pub fn char(&self) -> char {
        self.ch
    }

    #[inline]
    pub(crate) fn eq_str(&self, s: &str) -> bool {
        let mut buf = [0; 4];
        self.ch.encode_utf8(&mut buf) == s
    }

    #[allow(unused)]
    #[inline]
    pub fn spacing(&self) -> Spacing {
        self.spacing
    }

    #[inline]
    pub fn is_punct(stream: &ParseStream) -> bool {
        match stream.peek_char() {
            Some(c) => Self::is_punct_ch(c),
            None => false,
        }
    }

    #[inline]
    fn is_punct_ch(ch: char) -> bool {
        matches!(
            ch,
            '!' | '#'
                | '$'
                | '%'
                | '&'
                | '\''
                | '*'
                | '+'
                | ','
                | '-'
                | '.'
                | '/'
                | ':'
                | ';'
                | '<'
                | '='
                | '>'
                | '?'
                | '@'
                | '\\'
                | '^'
                | '_'
                | '`'
                | '|'
                | '~'
        )
    }

    pub fn parse(stream: &mut ParseStream) -> Result<Self, LexError> {
        let start_pos = stream.pos();
        let ch = stream.peek_char().ok_or(LexError {
            span: Span::new(start_pos, start_pos),
            kind: LexErrorKind::UnexpectedEndOfInput,
        })?;

        if !Self::is_punct_ch(ch) {
            return Err(LexError {
                span: Span::new(start_pos, start_pos + ch.len_utf8()),
                kind: LexErrorKind::UnexpectedCharacter(ch),
            });
        }

        stream.consume(ch.len_utf8());

        let spacing = match stream.peek_char() {
            Some(ch) if Self::is_punct_ch(ch) => Spacing::Joint,
            _ => Spacing::Alone,
        };

        let end_pos = stream.pos();

        Ok(Punct::new(ch, spacing, Span::new(start_pos, end_pos)))
    }
}

pub struct Ident {
    string: Rc<str>,
    span: Span,
}

impl Ident {
    #[inline]
    pub fn new(string: Rc<str>, span: Span) -> Self {
        Ident { string, span }
    }

    #[inline]
    pub fn span(&self) -> Span {
        self.span
    }

    pub fn as_str(&self) -> &str {
        &self.string
    }

    pub(crate) fn clone_rc_str(&self) -> Rc<str> {
        self.string.clone()
    }

    #[inline]
    pub fn is_ident(stream: &ParseStream) -> bool {
        match stream.peek_char() {
            Some(c) => unicode_ident::is_xid_start(c),
            None => false,
        }
    }

    pub fn parse(stream: &mut ParseStream) -> Result<Self, LexError> {
        match stream.peek_char() {
            Some(c) => {
                if !unicode_ident::is_xid_start(c) {
                    return Err(LexError {
                        span: Span::new(stream.pos(), stream.pos() + c.len_utf8()),
                        kind: LexErrorKind::UnexpectedCharacter(c),
                    });
                }
            }
            None => {
                return Err(LexError {
                    span: Span::new(stream.pos(), stream.pos()),
                    kind: LexErrorKind::UnexpectedEndOfInput,
                });
            }
        };

        // It is already checked that first character is xid_start
        // xid_continue is superset of xid_start, so it will pass this predicate too.
        let ident_string = stream
            .str_until(|c| !unicode_ident::is_xid_continue(c))
            .to_owned();

        let start = stream.pos();
        stream.consume(ident_string.len());
        let end = stream.pos();

        Ok(Ident::new(Rc::from(ident_string), Span::new(start, end)))
    }
}

pub enum LiteralKind {
    Number,
    Char,
    String,
    #[allow(unused)]
    Bytes,
}

pub struct Literal {
    value: Rc<str>,
    #[allow(unused)]
    kind: LiteralKind,
    span: Span,
}

impl Literal {
    #[inline]
    pub fn new(value: Rc<str>, kind: LiteralKind, span: Span) -> Self {
        Literal { value, kind, span }
    }

    #[inline]
    pub fn span(&self) -> Span {
        self.span
    }

    pub fn as_str(&self) -> &str {
        &self.value
    }

    #[allow(unused)]
    pub(crate) fn clone_rc_str(&self) -> Rc<str> {
        self.value.clone()
    }

    #[inline]
    fn is_literal(stream: &ParseStream) -> bool {
        match stream.peek_char() {
            Some(c) => c.is_ascii_digit() || c == '"' || c == '\'' || c == 'b',
            None => false,
        }
    }

    fn parse(stream: &mut ParseStream) -> Result<Self, LexError> {
        let start_pos = stream.pos();

        match stream.peek_char() {
            Some(c) if c.is_ascii_digit() => {
                let mut len = usize::MAX;
                let mut has_point = false;
                let mut has_exponent = false;

                // Parse number literal
                for (pos, ch) in stream.char_indices() {
                    if ch.is_ascii_digit() || ch == '_' {
                        continue;
                    }

                    if !has_point && ch == '.' {
                        has_point = true;
                        continue;
                    }

                    if !has_exponent && (ch == 'e' || ch == 'E') {
                        has_exponent = true;
                        continue;
                    }

                    len = pos;
                    break;
                }

                let literal_str = stream.consume(len);
                let literal = Rc::from(literal_str);
                let end_pos = stream.pos();

                Ok(Literal::new(
                    literal,
                    LiteralKind::Number,
                    Span::new(start_pos, end_pos),
                ))
            }
            Some('"') => {
                // Parse string literal

                let mut chars = stream.char_indices();
                let _ = chars.next().unwrap(); // Skip opening quote

                while let Some((pos, ch)) = chars.next() {
                    if ch == '"' {
                        drop(chars);

                        let len = pos + 1;

                        let literal_str = stream.consume(len);
                        let literal = Rc::from(literal_str);

                        let end_pos = stream.pos();

                        return Ok(Literal::new(
                            literal,
                            LiteralKind::String,
                            Span::new(start_pos, end_pos),
                        ));
                    }
                    if ch == '\\' {
                        // Skip escaped character
                        if chars.next().is_none() {}
                    }
                }

                Err(LexError {
                    span: stream.span(),
                    kind: LexErrorKind::UnexpectedEndOfInput,
                })
            }

            Some('\'') => {
                // Parse char literal
                let mut end_pos = start_pos + 1; // Skip opening quote

                let mut chars = stream.chars();

                while let Some(ch) = chars.next() {
                    end_pos += ch.len_utf8();
                    if ch == '\'' {
                        break;
                    }
                    if ch == '\\' {
                        // Skip escaped character
                        if let Some(esc_ch) = chars.next() {
                            end_pos += esc_ch.len_utf8();
                        }
                    }
                }
                drop(chars);

                let literal_str = stream.consume(end_pos - start_pos);
                let literal = Rc::from(literal_str);

                Ok(Literal::new(
                    literal,
                    LiteralKind::Char,
                    Span::new(start_pos, end_pos),
                ))
            }
            Some(c) => Err(LexError {
                span: Span::new(start_pos, start_pos + c.len_utf8()),
                kind: LexErrorKind::UnexpectedCharacter(c),
            }),
            None => Err(LexError {
                span: Span::new(start_pos, start_pos),
                kind: LexErrorKind::UnexpectedEndOfInput,
            }),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delimiter {
    Parenthesis, // ()
    Brace,       // {}
    Bracket,     // []
}

pub struct Group {
    delimiter: Delimiter,
    stream: TokenStream,
    span: Span,
}

impl Group {
    #[inline]
    pub fn new(delimiter: Delimiter, stream: TokenStream, span: Span) -> Self {
        Group {
            delimiter,
            stream,
            span,
        }
    }

    #[inline]
    pub fn delimiter(&self) -> Delimiter {
        self.delimiter
    }

    #[inline]
    pub fn stream(&self) -> TokenStream {
        self.stream.fork()
    }

    /// Exact source inside the group's delimiters.
    pub fn source(&self) -> &str {
        self.stream
            .inner
            .source(Span::new(self.span.start + 1, self.span.end - 1))
            .expect("group source is bounded by its stream")
    }

    #[inline]
    pub fn span(&self) -> Span {
        self.span
    }

    #[inline]
    fn is_group(stream: &ParseStream) -> bool {
        matches!(stream.peek_char(), Some('(' | '{' | '['))
    }

    fn parse(stream: &mut ParseStream) -> Result<Self, LexError> {
        let start_pos = stream.pos();

        // Consume opening delimiter
        let open_delim = match stream.peek_char() {
            Some('(') => Delimiter::Parenthesis,
            Some('{') => Delimiter::Brace,
            Some('[') => Delimiter::Bracket,
            Some(c) => {
                return Err(LexError {
                    span: Span::new(start_pos, start_pos + c.len_utf8()),
                    kind: LexErrorKind::UnexpectedCharacter(c),
                });
            }
            None => {
                return Err(LexError {
                    span: Span::new(start_pos, start_pos),
                    kind: LexErrorKind::UnexpectedEndOfInput,
                });
            }
        };

        stream.consume(1);

        // Delimiters in comments and literals do not close a group.
        let mut stack = vec![];
        let mut close_delim_found_at = None;
        let source = stream.as_str();
        let bytes = source.as_bytes();
        let mut at = 0;
        while at < bytes.len() {
            if bytes[at..].starts_with(b"//") {
                at += source[at..].find('\n').unwrap_or(bytes.len() - at);
                continue;
            }
            if bytes[at..].starts_with(b"/*") {
                let mut depth = 1;
                at += 2;
                while at < bytes.len() && depth != 0 {
                    if bytes[at..].starts_with(b"/*") {
                        depth += 1;
                        at += 2;
                    } else if bytes[at..].starts_with(b"*/") {
                        depth -= 1;
                        at += 2;
                    } else {
                        at += 1;
                    }
                }
                if depth != 0 {
                    break;
                }
                continue;
            }
            if bytes[at] == b'r' {
                let mut quote = at + 1;
                while quote < bytes.len() && bytes[quote] == b'#' {
                    quote += 1;
                }
                if bytes.get(quote) == Some(&b'"') {
                    let hashes = quote - at - 1;
                    at = quote + 1;
                    while at < bytes.len() {
                        if bytes[at] == b'"'
                            && bytes
                                .get(at + 1..at + 1 + hashes)
                                .is_some_and(|tail| tail.iter().all(|byte| *byte == b'#'))
                        {
                            at += 1 + hashes;
                            break;
                        }
                        at += 1;
                    }
                    continue;
                }
            }
            let character_literal = if bytes[at] == b'\'' {
                source[at + 1..].chars().next().is_some_and(|character| {
                    character == '\\' || bytes.get(at + 1 + character.len_utf8()) == Some(&b'\'')
                })
            } else {
                false
            };
            if bytes[at] == b'"' || character_literal {
                let quote = bytes[at];
                at += 1;
                while at < bytes.len() {
                    if bytes[at] == b'\\' {
                        at = (at + 2).min(bytes.len());
                    } else if bytes[at] == quote {
                        at += 1;
                        break;
                    } else {
                        at += 1;
                    }
                }
                continue;
            }
            let d = bytes[at] as char;
            match d {
                '(' => stack.push(Delimiter::Parenthesis),
                '{' => stack.push(Delimiter::Brace),
                '[' => stack.push(Delimiter::Bracket),
                ')' | ']' | '}' => {
                    let close_delim = match d {
                        ')' => Delimiter::Parenthesis,
                        '}' => Delimiter::Brace,
                        ']' => Delimiter::Bracket,
                        _ => unreachable!(),
                    };

                    match stack.pop() {
                        None => {
                            if open_delim != close_delim {
                                return Err(LexError {
                                    span: Span::new(start_pos, start_pos + at + 2),
                                    kind: LexErrorKind::UnclosedDelimiter,
                                });
                            }

                            close_delim_found_at = Some(at);
                            break;
                        }
                        Some(inner_delim) => {
                            if inner_delim != close_delim {
                                return Err(LexError {
                                    span: Span::new(start_pos, start_pos + at + 2),
                                    kind: LexErrorKind::UnclosedDelimiter,
                                });
                            }
                        }
                    }
                }
                _ => {}
            }
            at += 1;
        }

        match close_delim_found_at {
            None => Err(LexError {
                span: stream.span(),
                kind: LexErrorKind::UnclosedDelimiter,
            }),
            Some(at) => {
                let mut group_stream = stream.fork();
                group_stream.cut_at(at);
                stream.consume(at + 1);

                Ok(Group::new(
                    open_delim,
                    TokenStream::new(group_stream),
                    Span::new(start_pos, stream.pos()),
                ))
            }
        }
    }
}

pub enum Token {
    Punct(Punct),
    Ident(Ident),
    Literal(Literal),
    Group(Group),
}

impl Token {
    #[inline]
    pub fn span(&self) -> Span {
        match self {
            Token::Punct(p) => p.span(),
            Token::Ident(i) => i.span(),
            Token::Literal(l) => l.span(),
            Token::Group(g) => g.span(),
        }
    }
}

pub struct TokenStream {
    inner: ParseStream,
}

impl TokenStream {
    #[inline]
    pub fn new(stream: ParseStream) -> Self {
        let mut stream = stream;
        stream.skip_comments_and_whitespace();
        TokenStream { inner: stream }
    }

    #[inline]
    pub fn fork(&self) -> TokenStream {
        TokenStream {
            inner: self.inner.fork(),
        }
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    #[inline]
    pub fn span(&self) -> Span {
        self.inner.span()
    }

    #[inline]
    pub fn next(&mut self) -> Result<Token, LexError> {
        if self.inner.is_empty() {
            return Err(LexError {
                span: Span::new(self.inner.pos(), self.inner.pos()),
                kind: LexErrorKind::UnexpectedEndOfInput,
            });
        }

        if Punct::is_punct(&self.inner) {
            let punct = Punct::parse(&mut self.inner)?;
            self.inner.skip_comments_and_whitespace();
            return Ok(Token::Punct(punct));
        }

        if Ident::is_ident(&self.inner) {
            let ident = Ident::parse(&mut self.inner)?;
            self.inner.skip_comments_and_whitespace();
            return Ok(Token::Ident(ident));
        }

        if Literal::is_literal(&self.inner) {
            let literal = Literal::parse(&mut self.inner)?;
            self.inner.skip_comments_and_whitespace();
            return Ok(Token::Literal(literal));
        }

        if Group::is_group(&self.inner) {
            let group = Group::parse(&mut self.inner)?;
            self.inner.skip_comments_and_whitespace();
            return Ok(Token::Group(group));
        }

        let pos = self.inner.pos();
        match self.inner.peek_char() {
            None => Err(LexError {
                span: Span::new(pos, pos),
                kind: LexErrorKind::UnexpectedEndOfInput,
            }),
            Some(ch) => Err(LexError {
                span: Span::new(pos, pos + ch.len_utf8()),
                kind: LexErrorKind::UnexpectedCharacter(ch),
            }),
        }
    }

    pub fn is_punct_next(&self) -> bool {
        Punct::is_punct(&self.inner)
    }

    pub fn is_ident_next(&self) -> bool {
        Ident::is_ident(&self.inner)
    }

    #[allow(unused)]
    pub fn is_literal_next(&self) -> bool {
        Literal::is_literal(&self.inner)
    }

    pub fn is_delim_next(&self, delim: Delimiter) -> bool {
        if !Group::is_group(&self.inner) {
            return false;
        }
        match self.inner.peek_char() {
            Some('(') if delim == Delimiter::Parenthesis => true,
            Some('{') if delim == Delimiter::Brace => true,
            Some('[') if delim == Delimiter::Bracket => true,
            _ => false,
        }
    }
}
