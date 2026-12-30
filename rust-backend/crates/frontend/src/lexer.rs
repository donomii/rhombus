use crate::diagnostic::{Diagnostic, Span};

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Ident(String),
    Keyword(String),
    Quote,
    Number(String),
    String(String),
    Bool(bool),
    Void,
    Op(String),
    Left(char),
    Right(char),
    Comma,
    Colon,
    Dot,
    Bar,
    Newline,
    Indent,
    Dedent,
    Eof,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub kind: Kind,
    pub span: Span,
}

pub fn lex(source: &str) -> Result<Vec<Token>, Diagnostic> {
    Lexer {
        source,
        pos: 0,
        line: 1,
        column: 1,
        start_line: true,
        indents: vec![0],
        delimiters: vec![],
        tokens: vec![],
    }
    .run()
}

struct Lexer<'a> {
    source: &'a str,
    pos: usize,
    line: usize,
    column: usize,
    start_line: bool,
    indents: Vec<usize>,
    delimiters: Vec<(char, Span)>,
    tokens: Vec<Token>,
}

impl Lexer<'_> {
    fn span(&self) -> Span {
        Span {
            start: self.pos,
            end: self.pos,
            line: self.line,
            column: self.column,
        }
    }

    fn peek(&self) -> Option<char> {
        self.source[self.pos..].chars().next()
    }
    fn starts(&self, s: &str) -> bool {
        self.source[self.pos..].starts_with(s)
    }
    fn advance(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += c.len_utf8();
        if c == '\n' {
            self.line += 1;
            self.column = 1;
            self.start_line = true;
        } else {
            self.column += 1;
        }
        Some(c)
    }
    fn emit(&mut self, kind: Kind, span: Span) {
        self.tokens.push(Token {
            kind,
            span: Span {
                end: self.pos,
                ..span
            },
        });
    }
    fn newline(&mut self, span: Span) {
        if self.delimiters.is_empty()
            && !self.tokens.is_empty()
            && !matches!(
                self.tokens.last().unwrap().kind,
                Kind::Newline | Kind::Indent | Kind::Dedent
            )
        {
            self.emit(Kind::Newline, span);
        }
    }
    fn comment(&mut self) -> Result<(), Diagnostic> {
        let start = self.span();
        self.advance();
        self.advance();
        let mut depth = 1;
        while depth > 0 {
            if self.starts("/*") {
                self.advance();
                self.advance();
                depth += 1;
            } else if self.starts("*/") {
                self.advance();
                self.advance();
                depth -= 1;
            } else if self.advance().is_none() {
                return Err(Diagnostic::new(start, "unterminated block comment"));
            }
        }
        Ok(())
    }
    fn layout(&mut self) -> Result<(), Diagnostic> {
        let start = self.span();
        let mut spaces = 0;
        while self.peek() == Some(' ') {
            self.advance();
            spaces += 1;
        }
        if self.peek() == Some('\t') {
            return Err(Diagnostic::new(
                self.span(),
                "tabs in indentation are not supported by the Rust frontend; use spaces",
            ));
        }
        if self.peek().is_none() || matches!(self.peek(), Some('\n' | '\r')) || self.starts("//") {
            return Ok(());
        }
        if self.starts("/*") {
            self.comment()?;
            // A block comment at the beginning of a line is whitespace. Preserve
            // its occupied columns if code follows it on the same line.
            return Ok(());
        }
        self.start_line = false;
        if !self.delimiters.is_empty() {
            return Ok(());
        }
        let previous = *self.indents.last().unwrap();
        match spaces.cmp(&previous) {
            std::cmp::Ordering::Greater => {
                self.indents.push(spaces);
                self.emit(Kind::Indent, start);
            }
            std::cmp::Ordering::Less => {
                while spaces < *self.indents.last().unwrap() {
                    self.indents.pop();
                    self.emit(Kind::Dedent, start);
                }
                if spaces != *self.indents.last().unwrap() {
                    return Err(Diagnostic::new(
                        start,
                        "indentation does not match an enclosing block",
                    ));
                }
            }
            std::cmp::Ordering::Equal => {}
        }
        Ok(())
    }
    fn run(mut self) -> Result<Vec<Token>, Diagnostic> {
        if self.starts("#lang ") {
            let span = self.span();
            let header = self.source.lines().next().unwrap_or("").trim_end();
            if header != "#lang rhombus" {
                return Err(Diagnostic::new(
                    span,
                    "the Rust frontend currently accepts only #lang rhombus",
                ));
            }
            while !matches!(self.peek(), None | Some('\n')) {
                self.advance();
            }
        }
        while let Some(c) = self.peek() {
            if self.start_line {
                self.layout()?;
                if self.peek().is_none() {
                    break;
                }
                // layout may have consumed whitespace or a block comment.
                if self.peek() != Some(c) {
                    continue;
                }
            }
            let span = self.span();
            match c {
                ' ' | '\t' => {
                    self.advance();
                }
                '\n' | '\r' => {
                    if c == '\r' {
                        self.advance();
                        if self.peek() != Some('\n') {
                            return Err(Diagnostic::new(span, "use LF or CRLF line endings"));
                        }
                    }
                    self.advance();
                    self.newline(span);
                }
                '/' if self.starts("//") => {
                    while !matches!(self.peek(), None | Some('\n' | '\r')) {
                        self.advance();
                    }
                }
                '/' if self.starts("/*") => {
                    self.comment()?;
                }
                ';' => {
                    self.advance();
                    if self.delimiters.is_empty() {
                        self.emit(Kind::Newline, span);
                    } else {
                        return Err(Diagnostic::new(
                            span,
                            "semicolon groups inside delimiters are not supported yet",
                        ));
                    }
                }
                '(' | '[' | '{' => {
                    self.advance();
                    self.delimiters.push((c, span));
                    self.emit(Kind::Left(c), span);
                }
                ')' | ']' | '}' => {
                    self.advance();
                    let expected = match c {
                        ')' => '(',
                        ']' => '[',
                        _ => '{',
                    };
                    if !matches!(self.delimiters.pop(), Some((open, _)) if open == expected) {
                        return Err(Diagnostic::new(span, "mismatched closing delimiter"));
                    }
                    self.emit(Kind::Right(c), span);
                }
                ',' => {
                    self.advance();
                    self.emit(Kind::Comma, span);
                }
                ':' if !self.starts(":=") && !self.starts("::") && !self.starts(":~") => {
                    self.advance();
                    self.emit(Kind::Colon, span);
                }
                '.' if self.starts("...") => {
                    return Err(Diagnostic::new(span, "unsupported character \".\" in the Rust frontend; repetitions are not implemented"));
                }
                '.' if !self.starts("..") => {
                    self.advance();
                    self.emit(Kind::Dot, span);
                }
                '|' if !self.starts("||") => {
                    self.advance();
                    self.emit(Kind::Bar, span);
                }
                '"' => {
                    let value = self.string()?;
                    self.emit(Kind::String(value), span);
                }
                c if c.is_ascii_digit()
                    || matches!(c, '+' | '-')
                        && self.source[self.pos + 1..]
                            .chars()
                            .next()
                            .is_some_and(|c| c.is_ascii_digit())
                        && self.source[..self.pos]
                            .chars()
                            .next_back()
                            .is_none_or(|c| c.is_whitespace() || "([{,;:".contains(c)) =>
                {
                    self.number()?;
                    let value = self.source[span.start..self.pos].to_owned();
                    self.emit(Kind::Number(value), span);
                }
                '#' if self.starts("#'") => {
                    self.advance();
                    self.advance();
                    self.emit(Kind::Quote, span);
                }
                '#' => {
                    let kind = if self.starts("#true") {
                        Some((5, Kind::Bool(true)))
                    } else if self.starts("#false") {
                        Some((6, Kind::Bool(false)))
                    } else if self.starts("#void") {
                        Some((5, Kind::Void))
                    } else if self.starts("#inf") {
                        Some((4, Kind::Number("#inf".into())))
                    } else if self.starts("#neginf") {
                        Some((7, Kind::Number("#neginf".into())))
                    } else if self.starts("#nan") {
                        Some((4, Kind::Number("#nan".into())))
                    } else {
                        None
                    };
                    let Some((n, kind)) = kind else {
                        return Err(Diagnostic::new(
                            span,
                            "unsupported # form in the Rust frontend",
                        ));
                    };
                    for _ in 0..n {
                        self.advance();
                    }
                    if self.peek().is_some_and(ident_continue) {
                        return Err(Diagnostic::new(span, "invalid literal suffix"));
                    }
                    self.emit(kind, span);
                }
                _ if ident_start(c) => {
                    self.advance();
                    while self.peek().is_some_and(ident_continue) {
                        self.advance();
                    }
                    self.emit(
                        Kind::Ident(self.source[span.start..self.pos].to_owned()),
                        span,
                    );
                }
                '~' => {
                    self.advance();
                    if !self.peek().is_some_and(ident_start) {
                        return Err(Diagnostic::new(span, "expected an identifier after ~"));
                    }
                    while self.peek().is_some_and(ident_continue) {
                        self.advance();
                    }
                    let name = self.source[span.start + 1..self.pos].to_owned();
                    let kind = if name == "is" {
                        Kind::Op("~is".into())
                    } else {
                        Kind::Keyword(name)
                    };
                    self.emit(kind, span);
                }
                _ => {
                    let Some(op) = [
                        "..=", "..", "++", "+&", ":=", "::", "==", "!=", "<=", ">=", "**", "&&",
                        "||", "+", "-", "*", "/", "!", "<", ">", "=", "&",
                    ]
                    .into_iter()
                    .find(|op| self.starts(op)) else {
                        return Err(Diagnostic::new(
                            span,
                            format!("unsupported character {c:?} in the Rust frontend"),
                        ));
                    };
                    for _ in op.chars() {
                        self.advance();
                    }
                    if self.peek().is_some_and(|c| "+-*/!<>=&|".contains(c)) {
                        return Err(Diagnostic::new(
                            span,
                            "unsupported adjacent operator sequence; use spaces or parentheses",
                        ));
                    }
                    self.emit(Kind::Op(op.to_owned()), span);
                }
            }
        }
        if let Some((_, span)) = self.delimiters.last() {
            return Err(Diagnostic::new(*span, "unclosed delimiter"));
        }
        let span = self.span();
        self.newline(span);
        while self.indents.len() > 1 {
            self.indents.pop();
            self.emit(Kind::Dedent, span);
        }
        self.emit(Kind::Eof, span);
        Ok(self.tokens)
    }

    fn number(&mut self) -> Result<(), Diagnostic> {
        let start = self.span();
        if matches!(self.peek(), Some('+' | '-')) {
            self.advance();
        }
        let radix = if self.starts("0x") {
            16
        } else if self.starts("0o") {
            8
        } else if self.starts("0b") {
            2
        } else {
            10
        };
        if radix != 10 {
            self.advance();
            self.advance();
        }
        self.digits(radix, start)?;
        if radix == 10 && self.peek() == Some('.') && !self.starts("..") {
            self.advance();
            self.digits(10, start)?;
        }
        if radix == 10 && matches!(self.peek(), Some('e' | 'E')) {
            self.advance();
            if matches!(self.peek(), Some('+' | '-')) {
                self.advance();
            }
            self.digits(10, start)?;
        }
        let literal = &self.source[start.start..self.pos];
        if radix == 10
            && !literal.contains(['.', 'e', 'E'])
            && self.starts("/")
            && self.source[self.pos + 1..]
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_digit())
        {
            self.advance();
            let denominator = self.pos;
            self.digits(10, start)?;
            if self.source[denominator..self.pos]
                .chars()
                .all(|c| c == '0' || c == '_')
            {
                return Err(Diagnostic::new(
                    start,
                    "zero denominator in rational literal",
                ));
            }
        }
        if self.peek().is_some_and(ident_continue) {
            return Err(Diagnostic::new(start, "invalid numeric literal"));
        }
        Ok(())
    }
    fn digits(&mut self, radix: u32, start: Span) -> Result<(), Diagnostic> {
        let mut previous_digit = false;
        while let Some(c) = self.peek() {
            if c.is_digit(radix) {
                previous_digit = true;
                self.advance();
            } else if c == '_' && previous_digit {
                previous_digit = false;
                self.advance();
            } else {
                break;
            }
        }
        if !previous_digit {
            return Err(Diagnostic::new(start, "expected digits in numeric literal"));
        }
        Ok(())
    }
    fn string(&mut self) -> Result<String, Diagnostic> {
        let start = self.span();
        self.advance();
        let mut value = String::new();
        loop {
            match self.advance() {
                Some('"') => return Ok(value),
                Some('\n' | '\r') | None => {
                    return Err(Diagnostic::new(start, "unterminated string literal"))
                }
                Some('\\') => match self.advance() {
                    Some('n') => value.push('\n'),
                    Some('r') => value.push('\r'),
                    Some('t') => value.push('\t'),
                    Some('"') => value.push('"'),
                    Some('\\') => value.push('\\'),
                    Some('0') => value.push('\0'),
                    Some(c @ ('u' | 'U')) => {
                        let mut codepoint = 0;
                        for _ in 0..if c == 'u' { 4 } else { 8 } {
                            let digit = self
                                .advance()
                                .and_then(|c| c.to_digit(16))
                                .ok_or_else(|| Diagnostic::new(start, "invalid Unicode escape"))?;
                            codepoint = codepoint * 16 + digit;
                        }
                        value.push(char::from_u32(codepoint).ok_or_else(|| {
                            Diagnostic::new(start, "invalid Unicode scalar value")
                        })?);
                    }
                    _ => return Err(Diagnostic::new(start, "unsupported string escape")),
                },
                Some(c) => value.push(c),
            }
        }
    }
}

fn ident_start(c: char) -> bool {
    c == '_' || c.is_alphabetic()
}
fn ident_continue(c: char) -> bool {
    c == '_' || c.is_alphanumeric()
}
