use crate::ast::*;
use crate::diagnostic::{Diagnostic, Span};
use crate::lexer::{Kind, Token};

pub fn parse(tokens: Vec<Token>) -> Result<Program, Diagnostic> {
    Parser {
        tokens,
        pos: 0,
        depth: 0,
    }
    .program()
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    depth: usize,
}

impl Parser {
    fn token(&self) -> &Token {
        &self.tokens[self.pos]
    }
    fn at(&self, kind: &Kind) -> bool {
        &self.token().kind == kind
    }
    fn word(&self, word: &str) -> bool {
        self.at(&Kind::Ident(word.into()))
    }
    fn op(&self, op: &str) -> bool {
        self.at(&Kind::Op(op.into()))
    }
    fn bump(&mut self) -> Token {
        let t = self.tokens[self.pos].clone();
        if !matches!(t.kind, Kind::Eof) {
            self.pos += 1;
        }
        t
    }
    fn error(&self, msg: impl Into<String>) -> Diagnostic {
        Diagnostic::new(self.token().span, msg)
    }
    fn expect(&mut self, kind: Kind, message: &str) -> Result<Token, Diagnostic> {
        if !self.at(&kind) {
            return Err(self.error(message));
        }
        Ok(self.bump())
    }
    fn ident(&mut self) -> Result<(String, Span), Diagnostic> {
        let token = self.bump();
        match token.kind {
            Kind::Ident(name) if !reserved(&name) => Ok((name, token.span)),
            _ => Err(Diagnostic::new(token.span, "expected an identifier")),
        }
    }
    fn newlines(&mut self) {
        while self.at(&Kind::Newline) {
            self.bump();
        }
    }
    fn program(mut self) -> Result<Program, Diagnostic> {
        let body = self.statements(false)?;
        self.expect(Kind::Eof, "expected end of file")?;
        Ok(Program { body })
    }
    fn statements(&mut self, nested: bool) -> Result<Block, Diagnostic> {
        let mut body = vec![];
        self.newlines();
        while !(self.at(&Kind::Eof) || nested && self.at(&Kind::Dedent)) {
            body.push(self.statement()?);
            if self.at(&Kind::Newline) {
                self.newlines();
            } else if self.at(&Kind::Eof)
                || (nested && self.at(&Kind::Dedent))
                || self.pos > 0 && matches!(self.tokens[self.pos - 1].kind, Kind::Dedent)
            {
            } else {
                return Err(self.error("expected a new statement; this syntax is not yet supported by the Rust frontend"));
            }
        }
        Ok(body)
    }
    fn statement(&mut self) -> Result<Stmt, Diagnostic> {
        let start = self.token().span;
        let kind = if self.word("import") || self.word("export") {
            let importing = self.word("import");
            self.bump();
            let mut imports = vec![];
            let mut exports = vec![];
            let colon = self.at(&Kind::Colon);
            if colon {
                self.bump();
            }
            let blocked = colon && self.at(&Kind::Newline);
            if blocked {
                self.bump();
                self.newlines();
                self.expect(Kind::Indent, "expected indented import/export clauses")?;
            }
            loop {
                if importing {
                    imports.push(self.import_clause()?);
                } else {
                    exports.push(self.ident()?);
                    while matches!(&self.token().kind, Kind::Ident(name) if !reserved(name)) {
                        exports.push(self.ident()?);
                    }
                }
                if !blocked {
                    break;
                }
                if !self.at(&Kind::Dedent) {
                    self.expect(Kind::Newline, "expected one import/export clause per line")?;
                }
                self.newlines();
                if self.at(&Kind::Dedent) {
                    self.bump();
                    break;
                }
            }
            if importing {
                StmtKind::Import(imports)
            } else {
                StmtKind::Export(exports)
            }
        } else if self.word("def") || self.word("let") {
            let sequential = self.word("let");
            self.bump();
            let pattern = self.pattern()?;
            let annotation = if self.op("::") {
                self.bump();
                let (name, span) = self.annotation()?;
                Some(PrimitiveAnnotation { name, span })
            } else {
                None
            };
            let value = if self.op("=") {
                self.bump();
                self.expr(0)?
            } else if self.at(&Kind::Colon) {
                let body = self.suite()?;
                Expr {
                    kind: ExprKind::Block(body),
                    span: start.through(self.previous_span()),
                }
            } else {
                return Err(self.error(
                    "expected = or : after a binding pattern and optional primitive annotation",
                ));
            };
            if sequential {
                StmtKind::Let {
                    pattern,
                    annotation,
                    value,
                }
            } else {
                StmtKind::Define {
                    pattern,
                    annotation,
                    value,
                }
            }
        } else if self.word("fun")
            && self
                .tokens
                .get(self.pos + 1)
                .is_some_and(|t| matches!(t.kind, Kind::Ident(_)))
        {
            self.bump();
            let (name, span) = self.ident()?;
            let value = self.function(start)?;
            StmtKind::Define {
                pattern: Pattern {
                    kind: PatternKind::Name {
                        name,
                        mutable: false,
                    },
                    span,
                },
                annotation: None,
                value,
            }
        } else if self.word("check") {
            self.bump();
            if self.at(&Kind::Colon) {
                return Err(self.error(
                    "check blocks are not supported yet; use check expression ~is expression",
                ));
            }
            let actual = self.expr(0)?;
            if self.at(&Kind::Keyword("is_a".into())) {
                self.bump();
                let (name, span) = self.annotation()?;
                StmtKind::CheckType {
                    actual,
                    annotation: PrimitiveAnnotation { name, span },
                }
            } else {
                self.expect(Kind::Op("~is".into()), "expected ~is or ~is_a in a check")?;
                let expected = self.expr(0)?;
                StmtKind::Check { actual, expected }
            }
        } else if matches!(&self.token().kind, Kind::Ident(_))
            && self
                .tokens
                .get(self.pos + 1)
                .is_some_and(|t| t.kind == Kind::Op(":=".into()))
        {
            let (name, _) = self.ident()?;
            self.bump();
            StmtKind::Assign {
                name,
                value: self.expr(0)?,
            }
        } else {
            let expr = self.expr(0)?;
            if self.op(":=") {
                self.bump();
                let ExprKind::Member { receiver, name } = expr.kind else {
                    return Err(Diagnostic::new(
                        expr.span,
                        "assignment requires a mutable binding or box .value property",
                    ));
                };
                if name != "value" {
                    return Err(Diagnostic::new(
                        expr.span,
                        "only box .value property assignment is implemented",
                    ));
                }
                StmtKind::AssignBox {
                    receiver: *receiver,
                    value: self.expr(0)?,
                }
            } else {
                StmtKind::Expr(expr)
            }
        };
        Ok(Stmt {
            kind,
            span: start.through(self.previous_span()),
        })
    }
    fn previous_span(&self) -> Span {
        self.tokens[self.pos.saturating_sub(1)].span
    }
    fn import_clause(&mut self) -> Result<Import, Diagnostic> {
        let token = self.bump();
        let Kind::String(path) = token.kind else {
            return Err(Diagnostic::new(token.span, "expected a quoted local .rhm file path; package and Scheme imports are not supported"));
        };
        if path.is_empty() || path.contains('\0') {
            return Err(Diagnostic::new(
                token.span,
                "import path must be nonempty and contain no null characters",
            ));
        }
        let alias = if self.word("as") {
            self.bump();
            self.ident()?.0
        } else {
            let stem = std::path::Path::new(&path)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("");
            if !stem
                .chars()
                .next()
                .is_some_and(|c| c == '_' || c.is_alphabetic())
                || !stem.chars().all(|c| c == '_' || c.is_alphanumeric())
                || reserved(stem)
            {
                return Err(Diagnostic::new(
                    token.span,
                    "cannot derive an import prefix from this filename; use as identifier",
                ));
            }
            stem.to_owned()
        };
        Ok(Import {
            path,
            alias,
            span: token.span,
        })
    }
    fn suite(&mut self) -> Result<Block, Diagnostic> {
        self.expect(Kind::Colon, "expected : before a block")?;
        if self.at(&Kind::Newline) {
            self.newlines();
            self.expect(Kind::Indent, "expected an indented block")?;
            let body = self.statements(true)?;
            self.expect(Kind::Dedent, "expected end of indented block")?;
            if body.is_empty() {
                return Err(self.error("expected a nonempty block"));
            }
            Ok(body)
        } else {
            Ok(vec![self.statement()?])
        }
    }
    fn pattern(&mut self) -> Result<Pattern, Diagnostic> {
        if self.depth >= 128 {
            return Err(
                self.error("binding pattern nesting exceeds the current frontend limit (128)")
            );
        }
        self.depth += 1;
        let result = self.pattern_inner();
        let result = result.and_then(|left| self.range_pattern_tail(left));
        self.depth -= 1;
        result
    }
    // `matches` binds more tightly than range operators. A range pattern on
    // its right must be grouped, whose nested pattern uses the full parser.
    fn probe_pattern(&mut self) -> Result<Pattern, Diagnostic> {
        if self.depth >= 128 {
            return Err(
                self.error("binding pattern nesting exceeds the current frontend limit (128)")
            );
        }
        self.depth += 1;
        let result = self.pattern_inner();
        self.depth -= 1;
        result
    }
    fn range_pattern_tail(&mut self, left: Pattern) -> Result<Pattern, Diagnostic> {
        if !self.op("..") && !self.op("..=") {
            return Ok(left);
        }
        let inclusive = self.op("..=");
        let operator = self.bump().span;
        // Delimiters, annotations and loop-header `in` terminate a start-only
        // pattern. A missing bound must not consume the surrounding syntax.
        let has_end = !matches!(
            self.token().kind,
            Kind::Right(_)
                | Kind::Comma
                | Kind::Newline
                | Kind::Dedent
                | Kind::Eof
                | Kind::Colon
                | Kind::Bar
                | Kind::Keyword(_)
        ) && !self.op("=")
            && !self.op("::")
            && !self.op("~is")
            && !self.word("in");
        let span = left.span;
        let mut elements = vec![left];
        let kind = if has_end {
            elements.push(self.pattern_inner()?);
            if inclusive {
                RangePatternKind::FromToInclusive
            } else {
                RangePatternKind::FromTo
            }
        } else if inclusive {
            return Err(Diagnostic::new(
                operator,
                "inclusive range binding pattern requires an ending pattern",
            ));
        } else {
            RangePatternKind::From
        };
        if self.op("..") || self.op("..=") {
            return Err(self.error("range binding operators are non-associative; use parentheses"));
        }
        Ok(Pattern {
            kind: PatternKind::Range {
                qualified: false,
                kind,
                elements,
            },
            span: span.through(self.previous_span()),
        })
    }
    // Only delimited subpatterns consume :: here. Top-level definitions and
    // parameters retain their existing whole-value annotation representation.
    fn nested_pattern(&mut self) -> Result<Pattern, Diagnostic> {
        let pattern = self.pattern()?;
        if !self.op("::") {
            return Ok(pattern);
        }
        self.bump();
        let (name, span) = self.annotation()?;
        Ok(Pattern {
            span: pattern.span.through(span),
            kind: PatternKind::Annotated {
                pattern: Box::new(pattern),
                annotation: PrimitiveAnnotation { name, span },
            },
        })
    }
    // Keep recursive container parsing in separate functions so the leaf
    // parser's temporary storage is not retained at every nesting level.
    fn pattern_inner(&mut self) -> Result<Pattern, Diagnostic> {
        let start = self.token().span;
        if self.at(&Kind::Left('(')) {
            return self.grouped_pattern(start);
        }
        if self.word("Box")
            && self
                .tokens
                .get(self.pos + 1)
                .is_some_and(|t| t.kind == Kind::Left('('))
        {
            return self.box_pattern(start);
        }
        if self.word("Range")
            && self
                .tokens
                .get(self.pos + 1)
                .is_some_and(|t| t.kind == Kind::Dot)
        {
            return self.qualified_range_pattern(start);
        }
        if self.word("List")
            && self
                .tokens
                .get(self.pos + 1)
                .is_some_and(|t| t.kind == Kind::Dot)
        {
            return self.qualified_list_pattern(start);
        }
        if self.at(&Kind::Left('[')) {
            return self.list_pattern(start);
        }
        if self.at(&Kind::Quote) {
            self.bump();
            let (literal, span) = self.quoted_literal(start)?;
            return Ok(Pattern {
                kind: PatternKind::Literal(literal),
                span,
            });
        }
        if self.word("Byte") {
            self.bump();
            let (value, end) = self.byte_literal()?;
            return Ok(Pattern {
                kind: PatternKind::Literal(Literal::Number(value.to_string())),
                span: start.through(end),
            });
        }
        if self.word("Char") {
            self.bump();
            let (value, end) = self.character_literal()?;
            return Ok(Pattern {
                kind: PatternKind::Literal(Literal::Char(value)),
                span: start.through(end),
            });
        }
        let literal = match &self.token().kind {
            Kind::Number(value) => Some(Literal::Number(value.clone())),
            Kind::String(value) => Some(Literal::String(value.clone())),
            Kind::ByteString(value) => Some(Literal::Bytes(value.clone())),
            Kind::Bool(value) => Some(Literal::Bool(*value)),
            Kind::Void => Some(Literal::Void),
            _ => None,
        };
        let kind = if let Some(literal) = literal {
            self.bump();
            PatternKind::Literal(literal)
        } else if self.word("mutable") {
            self.bump();
            let (name, _) = self.ident()?;
            PatternKind::Name {
                name,
                mutable: true,
            }
        } else if self.word("_") {
            self.bump();
            PatternKind::Discard
        } else {
            let (name, _) = self.ident()?;
            PatternKind::Name {
                name,
                mutable: false,
            }
        };
        Ok(Pattern {
            kind,
            span: start.through(self.previous_span()),
        })
    }
    fn grouped_pattern(&mut self, start: Span) -> Result<Pattern, Diagnostic> {
        self.bump();
        let mut pattern = self.nested_pattern()?;
        let end = self.expect(Kind::Right(')'), "expected ) after binding pattern")?;
        pattern.span = start.through(end.span);
        Ok(pattern)
    }
    fn box_pattern(&mut self, start: Span) -> Result<Pattern, Diagnostic> {
        self.bump();
        self.bump();
        let inner = self.nested_pattern()?;
        if self.at(&Kind::Comma) {
            self.bump();
        }
        let end = self.expect(
            Kind::Right(')'),
            "expected ) after the single Box binding pattern",
        )?;
        Ok(Pattern {
            kind: PatternKind::Box(Box::new(inner)),
            span: start.through(end.span),
        })
    }
    fn qualified_range_pattern(&mut self, start: Span) -> Result<Pattern, Diagnostic> {
        self.bump();
        self.bump();
        let (member, span) = self.ident()?;
        let (kind, count) = match member.as_str() {
                "from_to" => (RangePatternKind::FromTo, 2),
                "from_to_inclusive" => (RangePatternKind::FromToInclusive, 2),
                "from" => (RangePatternKind::From, 1),
                _ => return Err(Diagnostic::new(span, "only Range.from_to, Range.from_to_inclusive and Range.from binding patterns are implemented")),
            };
        self.expect(Kind::Left('('), "expected ( after Range binding prefix")?;
        let mut elements = Vec::with_capacity(count);
        for index in 0..count {
            if index != 0 {
                self.expect(Kind::Comma, "expected comma between Range bound patterns")?;
            }
            elements.push(self.nested_pattern()?);
        }
        if self.at(&Kind::Comma) {
            self.bump();
        }
        let end = self.expect(Kind::Right(')'), "expected ) after Range bound patterns")?;
        Ok(Pattern {
            kind: PatternKind::Range {
                qualified: true,
                kind,
                elements,
            },
            span: start.through(end.span),
        })
    }
    fn qualified_list_pattern(&mut self, start: Span) -> Result<Pattern, Diagnostic> {
        self.bump();
        self.bump();
        let (member, span) = self.ident()?;
        let kind = match member.as_str() {
            "empty" => PatternKind::List {
                elements: vec![],
                rest: None,
            },
            "cons" => {
                self.expect(Kind::Left('('), "expected ( after List.cons binding prefix")?;
                let head = self.nested_pattern()?;
                self.expect(
                    Kind::Comma,
                    "List.cons binding pattern requires head and tail patterns",
                )?;
                let tail = self.nested_pattern()?;
                if self.at(&Kind::Comma) {
                    self.bump();
                }
                self.expect(
                    Kind::Right(')'),
                    "expected ) after List.cons head and tail patterns",
                )?;
                PatternKind::List {
                    elements: vec![head],
                    rest: Some(Box::new(tail)),
                }
            }
            _ => {
                return Err(Diagnostic::new(
                    span,
                    "only List.cons and List.empty qualified binding patterns are implemented",
                ))
            }
        };
        let span = start.through(self.previous_span());
        Ok(Pattern {
            kind: PatternKind::QualifiedList(Box::new(Pattern { kind, span })),
            span,
        })
    }
    fn list_pattern(&mut self, start: Span) -> Result<Pattern, Diagnostic> {
        self.bump();
        let mut elements = vec![];
        let mut rest = None;
        if !self.at(&Kind::Right(']')) {
            loop {
                if self.op("&") {
                    self.bump();
                    rest = Some(Box::new(self.nested_pattern()?));
                    if self.at(&Kind::Comma) {
                        self.bump();
                    }
                    if !self.at(&Kind::Right(']')) {
                        return Err(
                            self.error("a single final & rest pattern is currently supported")
                        );
                    }
                    break;
                }
                elements.push(self.nested_pattern()?);
                if !self.at(&Kind::Comma) {
                    break;
                }
                self.bump();
                if self.at(&Kind::Right(']')) {
                    break;
                }
            }
        }
        self.expect(
            Kind::Right(']'),
            "expected comma or ] after binding pattern",
        )?;
        Ok(Pattern {
            kind: PatternKind::List { elements, rest },
            span: start.through(self.previous_span()),
        })
    }
    fn byte_literal(&mut self) -> Result<(u8, Span), Diagnostic> {
        let Kind::ByteString(bytes) = &self.token().kind else {
            return Err(
                self.error("Byte requires a literal byte string containing exactly one byte")
            );
        };
        let [value] = bytes.as_slice() else {
            return Err(self.error("Byte literal must contain exactly one byte"));
        };
        let value = *value;
        Ok((value, self.bump().span))
    }
    fn character_literal(&mut self) -> Result<(char, Span), Diagnostic> {
        let token = self.token();
        let Kind::String(text) = &token.kind else {
            return Err(self.error("Char requires a literal string containing one Unicode scalar"));
        };
        let mut scalars = text.chars();
        let value = scalars
            .next()
            .filter(|_| scalars.next().is_none())
            .ok_or_else(|| self.error("Char literal must contain exactly one Unicode scalar"))?;
        let span = self.bump().span;
        Ok((value, span))
    }
    fn function(&mut self, start: Span) -> Result<Expr, Diagnostic> {
        self.expect(Kind::Left('('), "expected function parameter list")?;
        let mut params = vec![];
        let mut rest = None;
        let mut optional = false;
        if !self.at(&Kind::Right(')')) {
            loop {
                if self.op("&") {
                    self.bump();
                    rest = Some(self.pattern()?);
                    if self.at(&Kind::Comma) {
                        self.bump();
                    }
                    if !self.at(&Kind::Right(')')) {
                        return Err(self.error("a single & rest parameter must be last"));
                    }
                    break;
                }
                let pattern = self.pattern()?;
                let annotation = if self.op("::") {
                    self.bump();
                    let (name, span) = self.annotation()?;
                    Some(PrimitiveAnnotation { name, span })
                } else {
                    None
                };
                let default = if self.op("=") {
                    self.bump();
                    optional = true;
                    Some(self.expr(0)?)
                } else {
                    if optional {
                        return Err(Diagnostic::new(
                            pattern.span,
                            "required positional parameters must precede optional parameters",
                        ));
                    }
                    None
                };
                params.push(Parameter {
                    pattern,
                    annotation,
                    default,
                });
                if !self.at(&Kind::Comma) {
                    break;
                }
                self.bump();
                if self.at(&Kind::Right(')')) {
                    break;
                }
            }
        }
        self.expect(
            Kind::Right(')'),
            "expected ); supported parameters are binding patterns with optional = defaults and a final & rest pattern",
        )?;
        let result = if self.op("::") {
            self.bump();
            let (name, span) = self.annotation()?;
            if !self.at(&Kind::Colon) {
                return Err(self.error("expected : after a supported result annotation; multiple values are not implemented"));
            }
            Some(Box::new(PrimitiveAnnotation { name, span }))
        } else {
            None
        };
        let body = self.suite()?;
        Ok(Expr {
            kind: ExprKind::Function {
                params,
                rest,
                result,
                body,
            },
            span: start.through(self.previous_span()),
        })
    }
    fn expr(&mut self, min: u8) -> Result<Expr, Diagnostic> {
        if self.depth >= 128 {
            return Err(self.error("expression nesting exceeds the current frontend limit (128)"));
        }
        self.depth += 1;
        let result = self.expr_inner(min);
        self.depth -= 1;
        result
    }
    fn quoted_literal(&mut self, start: Span) -> Result<(Literal, Span), Diagnostic> {
        let token = self.bump();
        let literal = match token.kind {
            Kind::Ident(name) => Literal::Symbol(name),
            Kind::Keyword(name) => Literal::Keyword(name),
            // The bounded lexer treats ~is as an operator outside quotation.
            Kind::Op(name) if name == "~is" => Literal::Keyword("is".into()),
            _ => {
                return Err(Diagnostic::new(
                    start,
                    "#' expected an identifier or keyword",
                ))
            }
        };
        Ok((literal, start.through(token.span)))
    }
    fn primary(&mut self) -> Result<Expr, Diagnostic> {
        if self.bitwise_name() == Some(("bits.not", 3)) {
            let start = self.bump().span;
            self.bump();
            self.bump();
            let value = Box::new(self.expr(9)?);
            self.bitwise_precedence("bits.not", &[&value])?;
            return Ok(Expr {
                span: start.through(value.span),
                kind: ExprKind::Unary {
                    op: "bits.not".into(),
                    value,
                },
            });
        }
        let token = self.bump();
        let start = token.span;
        Ok(match token.kind {
            Kind::Quote => {
                let (literal, span) = self.quoted_literal(start)?;
                let kind = match literal {
                    Literal::Symbol(name) => ExprKind::Symbol(name),
                    Literal::Keyword(name) => ExprKind::Keyword(name),
                    _ => unreachable!(),
                };
                Expr { kind, span }
            }
            Kind::Number(n) => Expr {
                kind: ExprKind::Number(n),
                span: start,
            },
            Kind::String(s) => Expr {
                kind: ExprKind::String(s),
                span: start,
            },
            Kind::Bool(b) => Expr {
                kind: ExprKind::Bool(b),
                span: start,
            },
            Kind::Void => Expr {
                kind: ExprKind::Void,
                span: start,
            },
            Kind::Op(op) if matches!(op.as_str(), "-" | "+" | "!") => {
                let value = Box::new(self.expr(if op == "!" { 35 } else { 51 })?);
                self.bitwise_precedence(&op, &[&value])?;
                Expr {
                    span: start.through(value.span),
                    kind: ExprKind::Unary { op, value },
                }
            }
            Kind::ByteString(bytes) => Expr {
                kind: ExprKind::Bytes(bytes),
                span: start,
            },
            Kind::Ident(ref name) if name == "Byte" && !self.at(&Kind::Dot) => {
                let (value, end) = self.byte_literal()?;
                Expr {
                    kind: ExprKind::Number(value.to_string()),
                    span: start.through(end),
                }
            }
            Kind::Ident(ref name) if name == "Char" && !self.at(&Kind::Dot) => {
                let (value, end) = self.character_literal()?;
                Expr {
                    kind: ExprKind::Char(value),
                    span: start.through(end),
                }
            }
            Kind::Ident(ref name) if name == "fun" => self.function(start)?,
            Kind::Ident(ref name) if name == "block" => {
                let body = self.suite()?;
                Expr {
                    kind: ExprKind::Block(body),
                    span: start.through(self.previous_span()),
                }
            }
            Kind::Ident(ref name) if name == "if" => self.conditional(start)?,
            Kind::Ident(ref name) if name == "cond" => self.cond(start)?,
            Kind::Ident(ref name) if name == "match" => self.match_expression(start)?,
            Kind::Ident(ref name) if name == "for" || name == "while" => {
                self.loop_expression(start, name == "while")?
            }
            Kind::Ident(ref name) if name == "when" || name == "unless" => {
                self.guarded(start, name == "unless")?
            }
            Kind::Ident(name) if !reserved(&name) => Expr {
                kind: ExprKind::Name(name),
                span: start,
            },
            Kind::Ident(name) => {
                return Err(Diagnostic::new(
                    start,
                    format!("{name} is not implemented by the Rust frontend yet"),
                ))
            }
            Kind::Left('(') => {
                let e = self.expr(0)?;
                self.expect(Kind::Right(')'), "expected )")?;
                Expr {
                    span: start.through(self.previous_span()),
                    ..e
                }
            }
            Kind::Left('[') => {
                let values = self.arguments(']')?;
                Expr {
                    kind: ExprKind::List(values),
                    span: start.through(self.previous_span()),
                }
            }
            Kind::Op(op) if op == "..." => {
                return Err(Diagnostic::new(start, "unsupported character repetition: repetitions are not implemented outside List.tuple_of annotations"));
            }
            _ => {
                return Err(Diagnostic::new(
                    start,
                    "expected an expression supported by the Rust frontend",
                ))
            }
        })
    }
    fn expr_inner(&mut self, min: u8) -> Result<Expr, Diagnostic> {
        let left = self.primary()?;
        self.expr_tail(left, min)
    }
    fn annotation(&mut self) -> Result<(String, Span), Diagnostic> {
        self.annotation_binary(1)
    }
    fn annotation_binary(&mut self, min: u8) -> Result<(String, Span), Diagnostic> {
        let (mut name, mut span) = self.primitive_annotation()?;
        loop {
            let (op, precedence) = if self.op("&&") {
                ("&&", 2)
            } else if self.op("||") {
                ("||", 1)
            } else {
                break;
            };
            if precedence < min {
                break;
            }
            self.bump();
            if self.depth >= 128 {
                return Err(
                    self.error("annotation nesting exceeds the current frontend limit (128)")
                );
            }
            self.depth += 1;
            // Predicate-only chains associate to the right to keep parsing depth
            // bounded. Evaluation still visits operands left to right.
            let right = self.annotation_binary(precedence);
            self.depth -= 1;
            let (right, right_span) = right?;
            name = format!("({name}{op}{right})");
            let mut nesting = 0;
            for ch in name.chars() {
                match ch {
                    '(' | '[' => {
                        nesting += 1;
                        if self.depth + nesting > 128 {
                            return Err(self.error(
                                "annotation nesting exceeds the current frontend limit (128)",
                            ));
                        }
                    }
                    ')' | ']' => nesting -= 1,
                    _ => {}
                }
            }
            span = span.through(right_span);
        }
        Ok((name, span))
    }
    fn primitive_annotation(&mut self) -> Result<(String, Span), Diagnostic> {
        if self.depth >= 128 {
            return Err(self.error("annotation nesting exceeds the current frontend limit (128)"));
        }
        self.depth += 1;
        let result = self.primitive_annotation_inner();
        self.depth -= 1;
        result
    }
    // Both explicit List.tuple_of and implicit brackets have the same shape.
    // Preserve the spelling so implicit brackets do not resolve a List binding.
    fn tuple_annotation(
        &mut self,
        start: Span,
        qualified: bool,
    ) -> Result<(String, Span), Diagnostic> {
        let mut fields = Vec::new();
        if !self.at(&Kind::Right(']')) {
            loop {
                fields.push(self.annotation()?.0);
                if !self.at(&Kind::Comma) {
                    break;
                }
                self.bump();
                if self.op("...") {
                    self.bump();
                    fields.push("...".into());
                    if self.at(&Kind::Comma) {
                        self.bump();
                    }
                    break;
                }
                if self.at(&Kind::Right(']')) {
                    break;
                }
            }
        }
        self.expect(
            Kind::Right(']'),
            "expected ] after tuple annotations; repetition must be final",
        )?;
        let prefix = if qualified { "List.tuple_of" } else { "" };
        Ok((
            format!("{prefix}[{}]", fields.join(",")),
            start.through(self.previous_span()),
        ))
    }
    // Keep numeric parsing out of the recursive annotation atom's stack frame.
    fn numeric_annotation(
        &mut self,
        name: String,
        start: Span,
    ) -> Result<(String, Span), Diagnostic> {
        self.bump(); // dot
        let member = self.bump();
        let Kind::Ident(method) = member.kind else {
            return Err(Diagnostic::new(
                member.span,
                "expected a supported numeric annotation",
            ));
        };
        self.expect(Kind::Left('('), "expected ( after numeric annotation")?;
        if method == "in" {
            let range_offset = usize::from(matches!(self.token().kind, Kind::Number(_)));
            if name == "Int" && self.tokens.get(self.pos + range_offset).is_some_and(|token|
                matches!(&token.kind, Kind::Op(op) if matches!(op.as_str(), ".." | "..=" | "<.." | "<..="))) {
                return self.integer_range_annotation(start);
            }
            let lower = self.interval_annotation_bound()?;
            self.expect(Kind::Comma, "numeric .in requires two literal bounds separated by a comma; range expressions are not implemented")?;
            let upper = self.interval_annotation_bound()?;
            if self.at(&Kind::Comma) {
                self.bump();
            }
            self.expect(
                Kind::Right(')'),
                "numeric .in requires exactly two literal bounds",
            )?;
            return Ok((
                format!("{name}.in({lower},{upper})"),
                start.through(self.previous_span()),
            ));
        }
        if name != "Real" || !matches!(method.as_str(), "at_least" | "above" | "below" | "at_most")
        {
            return Err(Diagnostic::new(member.span, "supported numeric annotations are Int.in, Real.in and Real.at_least/above/below/at_most with literal bounds"));
        }
        let bound = self.bump();
        let Kind::Number(number) = bound.kind else {
            return Err(Diagnostic::new(bound.span, "Real bound annotations currently require one numeric literal; computed bounds are not implemented"));
        };
        if self.at(&Kind::Comma) {
            self.bump();
        }
        self.expect(Kind::Right(')'), "Real bound annotations require exactly one numeric literal; computed bounds are not implemented")?;
        Ok((
            format!("Real.{method}({number})"),
            start.through(self.previous_span()),
        ))
    }
    fn integer_range_annotation(&mut self, start: Span) -> Result<(String, Span), Diagnostic> {
        let lower = if let Kind::Number(number) = self.token().kind.clone() {
            self.bump();
            number
        } else {
            String::new()
        };
        let operator = self.bump();
        let Kind::Op(operator) = operator.kind else {
            unreachable!()
        };
        let upper = if let Kind::Number(number) = self.token().kind.clone() {
            self.bump();
            number
        } else {
            String::new()
        };
        if lower.is_empty() && operator.starts_with('<')
            || upper.is_empty() && operator.ends_with('=')
        {
            return Err(self.error("exclusive lower and inclusive upper range operators require the corresponding literal bound"));
        }
        if self.at(&Kind::Comma) {
            self.bump();
        }
        self.expect(Kind::Right(')'), "Int.in range annotations require literal endpoints; computed ranges, chained ranges and endpoint keywords are not implemented")?;
        Ok((
            format!("Int.in({lower}{operator}{upper})"),
            start.through(self.previous_span()),
        ))
    }
    fn interval_annotation_bound(&mut self) -> Result<String, Diagnostic> {
        let bound = self.bump();
        let Kind::Number(number) = bound.kind else {
            return Err(Diagnostic::new(bound.span, "interval annotations currently require two numeric literal bounds; computed bounds and range expressions are not implemented"));
        };
        let mut inclusive = true;
        if let Kind::Keyword(flag) = &self.token().kind {
            inclusive = match flag.as_str() {
                "inclusive" => true,
                "exclusive" => false,
                _ => {
                    return Err(
                        self.error("expected ~inclusive or ~exclusive after an interval bound")
                    )
                }
            };
            self.bump();
        }
        Ok(format!(
            "{number}~{}",
            if inclusive { "inclusive" } else { "exclusive" }
        ))
    }
    fn primitive_annotation_inner(&mut self) -> Result<(String, Span), Diagnostic> {
        let token = self.bump();
        match token.kind {
            Kind::Op(op) if op == "!" => {
                let (inner, _) = self.primitive_annotation()?;
                Ok((
                    format!("!({inner})"),
                    token.span.through(self.previous_span()),
                ))
            }
            Kind::Ident(name) if PRIMITIVE_ANNOTATIONS.contains(&name.as_str()) => {
                if matches!(name.as_str(), "Real" | "Int") && self.at(&Kind::Dot) {
                    return self.numeric_annotation(name, token.span);
                }
                if name == "Box" && self.at(&Kind::Dot) {
                    self.bump();
                    let member = self.bump();
                    if member.kind != Kind::Ident("now_of".into()) {
                        return Err(Diagnostic::new(
                            member.span,
                            "only Box.now_of is supported as a qualified box annotation",
                        ));
                    }
                    self.expect(Kind::Left('('), "expected ( after Box.now_of")?;
                    let (element, _) = self.annotation()?;
                    if self.at(&Kind::Comma) {
                        self.bump();
                    }
                    self.expect(
                        Kind::Right(')'),
                        "Box.now_of requires exactly one supported predicate annotation",
                    )?;
                    return Ok((
                        format!("Box.now_of({element})"),
                        token.span.through(self.previous_span()),
                    ));
                }
                if matches!(name.as_str(), "List" | "NonemptyList") && self.at(&Kind::Dot) {
                    self.bump();
                    let member = self.bump();
                    if name == "List" && member.kind == Kind::Ident("tuple_of".into()) {
                        self.expect(Kind::Left('['), "expected [ after List.tuple_of")?;
                        return self.tuple_annotation(token.span, true);
                    }
                    if member.kind != Kind::Ident("of".into()) {
                        return Err(Diagnostic::new(
                            member.span,
                            "only List.tuple_of[...] and list .of(...) are supported as qualified list annotations",
                        ));
                    }
                    self.expect(Kind::Left('('), "expected ( after list .of annotation")?;
                    let (element, _) = self.annotation()?;
                    if self.at(&Kind::Comma) {
                        self.bump();
                    }
                    self.expect(
                        Kind::Right(')'),
                        "list .of annotation requires exactly one supported annotation",
                    )?;
                    return Ok((
                        format!("{name}.of({element})"),
                        token.span.through(self.previous_span()),
                    ));
                }
                if name == "Function" && self.at(&Kind::Dot) {
                    self.bump();
                    let member = self.bump();
                    if member.kind != Kind::Ident("of_arity".into()) {
                        return Err(Diagnostic::new(member.span, "only Function.of_arity is supported as a qualified function annotation"));
                    }
                    self.expect(Kind::Left('('), "expected ( after Function.of_arity")?;
                    let mut arguments = Vec::new();
                    let mut keywords = std::collections::HashSet::new();
                    if self.at(&Kind::Right(')')) {
                        return Err(self.error(
                            "Function.of_arity requires at least one literal count or keyword",
                        ));
                    }
                    loop {
                        let argument = self.bump();
                        let value = match argument.kind {
                            Kind::Number(text) if text.chars().all(|c| c.is_ascii_digit() || c == '_') => {
                                let digits = text.replace('_', "");
                                if digits.is_empty() {
                                    return Err(Diagnostic::new(argument.span, "expected an unsigned decimal integer literal"));
                                }
                                digits
                            }
                            Kind::Keyword(name) => {
                                if !keywords.insert(name.clone()) {
                                    return Err(Diagnostic::new(argument.span, format!("duplicate Function.of_arity keyword ~{name}")));
                                }
                                format!("~{name}")
                            }
                            Kind::Op(op) if op == "~is" => {
                                if !keywords.insert("is".to_owned()) {
                                    return Err(Diagnostic::new(argument.span, "duplicate Function.of_arity keyword ~is"));
                                }
                                "~is".to_owned()
                            }
                            _ => return Err(Diagnostic::new(argument.span, "Function.of_arity currently supports unsigned decimal integer literals and keyword names")),
                        };
                        arguments.push(value);
                        if !self.at(&Kind::Comma) {
                            break;
                        }
                        self.bump();
                        if self.at(&Kind::Right(')')) {
                            break;
                        }
                    }
                    self.expect(Kind::Right(')'), "expected ) after Function.of_arity arguments; computed counts are not implemented")?;
                    return Ok((
                        format!("Function.of_arity({})", arguments.join(",")),
                        token.span.through(self.previous_span()),
                    ));
                }
                if matches!(self.token().kind, Kind::Dot | Kind::Left('(' | '[')) {
                    return Err(self.error("parameterized and qualified annotations are not implemented; use a primitive annotation name"));
                }
                Ok((name, token.span))
            }
            Kind::Left('[') => self.tuple_annotation(token.span, false),
            Kind::Left('(') => {
                let (name, _) = self.annotation()?;
                self.expect(Kind::Right(')'), "expected ) after a supported annotation")?;
                Ok((name, token.span.through(self.previous_span())))
            }
            _ => Err(Diagnostic::new(
                token.span,
                "expected a supported primitive annotation name",
            )),
        }
    }
    // Qualified word operators occupy three tokens; symbolic operators use
    // bits.(op), including both grouping delimiters, for five tokens.
    fn bitwise_name(&self) -> Option<(&'static str, usize)> {
        let tokens = self.tokens.get(self.pos..self.pos.checked_add(3)?)?;
        let (Kind::Ident(prefix), Kind::Dot) = (&tokens[0].kind, &tokens[1].kind) else {
            return None;
        };
        if prefix != "bits" {
            return None;
        }
        match &tokens[2].kind {
            Kind::Ident(name) => {
                let op = match name.as_str() {
                    "and" => "bits.and",
                    "or" => "bits.or",
                    "xor" => "bits.xor",
                    "not" => "bits.not",
                    _ => return None,
                };
                Some((op, 3))
            }
            Kind::Left('(') => {
                let rest = self.tokens.get(self.pos + 3..self.pos + 5)?;
                let (Kind::Op(op), Kind::Right(')')) = (&rest[0].kind, &rest[1].kind) else {
                    return None;
                };
                Some((
                    match op.as_str() {
                        "<<" => "bits.<<",
                        ">>" => "bits.>>",
                        "?" => "bits.?",
                        _ => return None,
                    },
                    5,
                ))
            }
            _ => None,
        }
    }
    // Negated membership and type tests combine ! with the following name,
    // preserving in's existing role in for headers.
    fn infix(&self) -> Option<(String, usize)> {
        if let Some((op, width)) = self.bitwise_name().filter(|(op, _)| *op != "bits.not") {
            return Some((op.into(), width));
        }
        if self.op("!") {
            if let Some(Token {
                kind: Kind::Ident(name),
                ..
            }) = self.tokens.get(self.pos + 1)
            {
                if matches!(name.as_str(), "in" | "is_a" | "matches") {
                    return Some((format!("!{name}"), 2));
                }
            }
        }
        match &self.token().kind {
            Kind::Op(op) | Kind::Ident(op) => Some((op.clone(), 1)),
            _ => None,
        }
    }
    fn expr_tail(&mut self, mut left: Expr, min: u8) -> Result<Expr, Diagnostic> {
        let start = left.span;
        loop {
            if min <= 90 {
                let end = match self.token().kind {
                    Kind::Left('(') => {
                        self.bump();
                        let args = self.arguments(')')?;
                        Some(ExprKind::Call {
                            function: Box::new(left.clone()),
                            args,
                        })
                    }
                    Kind::Left('[') => {
                        self.bump();
                        let index = Box::new(self.expr(0)?);
                        self.expect(Kind::Right(']'), "expected ] after index")?;
                        Some(ExprKind::Index {
                            receiver: Box::new(left.clone()),
                            index,
                        })
                    }
                    Kind::Dot => {
                        self.bump();
                        let (name, _) = self.ident()?;
                        if self.at(&Kind::Left('(')) {
                            self.bump();
                            let args = self.arguments(')')?;
                            Some(ExprKind::Method {
                                receiver: Box::new(left.clone()),
                                name,
                                args,
                            })
                        } else {
                            Some(ExprKind::Member {
                                receiver: Box::new(left.clone()),
                                name,
                            })
                        }
                    }
                    _ => None,
                };
                if let Some(kind) = end {
                    left = Expr {
                        kind,
                        span: start.through(self.previous_span()),
                    };
                    continue;
                }
            }
            let Some((op, width)) = self.infix() else {
                break;
            };
            let Some((precedence, right_assoc, non_assoc)) = binding_power(&op) else {
                break;
            };
            if precedence < min {
                break;
            }
            for _ in 0..width {
                self.bump();
            }
            self.bitwise_precedence(&op, &[&left])?;
            let type_test = matches!(op.as_str(), "is_a" | "!is_a");
            let pattern_test = matches!(op.as_str(), "matches" | "!matches");
            if op == "::" {
                let (annotation, annotation_span) = self.annotation()?;
                if self.op("&&") || self.op("||") || self.at(&Kind::Dot) {
                    return Err(self.error("unsupported annotation suffix; parenthesize the checked expression before applying an expression operator"));
                }
                left = Expr {
                    span: start.through(annotation_span),
                    kind: ExprKind::Checked {
                        value: Box::new(left),
                        annotation,
                        annotation_span,
                    },
                };
            } else if pattern_test {
                let pattern = self.probe_pattern()?;
                if matches!(self.token().kind, Kind::Left('(' | '[') | Kind::Dot) {
                    return Err(self.error("binding applications and qualified binding patterns are not implemented; parenthesize the matches expression before applying expression postfix operators"));
                }
                left = Expr {
                    span: start.through(pattern.span),
                    kind: ExprKind::Matches {
                        value: Box::new(left),
                        pattern: Box::new(pattern),
                        inverted: op == "!matches",
                    },
                };
            } else if type_test {
                let (annotation, annotation_span) = self.primitive_annotation()?;
                left = Expr {
                    span: start.through(annotation_span),
                    kind: ExprKind::TypeTest {
                        value: Box::new(left),
                        annotation,
                        annotation_span,
                        inverted: op == "!is_a",
                    },
                };
            } else if op == ".."
                && (matches!(
                    self.token().kind,
                    Kind::Right(_)
                        | Kind::Comma
                        | Kind::Newline
                        | Kind::Dedent
                        | Kind::Eof
                        | Kind::Colon
                        | Kind::Bar
                        | Kind::Keyword(_)
                ) || matches!(&self.token().kind, Kind::Op(op) if op == "~is")
                    || self
                        .infix()
                        .and_then(|(op, _)| binding_power(&op))
                        .is_some_and(|(next, _, _)| next < precedence))
            {
                left = Expr {
                    span: start.through(self.previous_span()),
                    kind: ExprKind::RangeFrom {
                        start: Box::new(left),
                    },
                };
            } else {
                let right = self.expr(if right_assoc {
                    precedence
                } else {
                    precedence + 1
                })?;
                left = self.binary_expression(op, left, right, start)?;
            }
            // The public is_a/matches macros expose their resulting boolean to
            // following operators, including equivalence.
            // A preceding ordinary comparison still requires grouping.
            if non_assoc && !type_test && !pattern_test {
                let next = self.infix().and_then(|(op, _)| binding_power(&op));
                if next.is_some_and(|(p, _, n)| n && p == precedence) {
                    return Err(self
                        .error("range and comparison operators are non-associative in the current subset; use parentheses or &&"));
                }
            }
        }
        Ok(left)
    }
    fn binary_expression(
        &self,
        op: String,
        left: Expr,
        right: Expr,
        start: Span,
    ) -> Result<Expr, Diagnostic> {
        if op == "compose" {
            self.compose_precedence(&left, &right)?;
        }
        self.bitwise_precedence(&op, &[&left, &right])?;
        self.range_order_precedence(&op, &left, &right)?;
        Ok(Expr {
            span: start.through(right.span),
            kind: ExprKind::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            },
        })
    }
    fn bitwise_precedence(&self, op: &str, operands: &[&Expr]) -> Result<(), Diagnostic> {
        // The public order is partial, not a single Pratt ladder. This initial
        // subset models the bitwise family internally and requires explicit
        // grouping at its boundary with every other operator family.
        for operand in operands {
            let family = match &operand.kind {
                ExprKind::Binary { op, .. } => Some(op.starts_with("bits.")),
                ExprKind::Unary { op, value } => {
                    if matches!(op.as_str(), "+" | "-") && matches!(value.kind, ExprKind::Number(_))
                    {
                        None // A signed numeric literal is an atomic operand.
                    } else {
                        Some(op.starts_with("bits."))
                    }
                }
                ExprKind::RangeFrom { .. }
                | ExprKind::Checked { .. }
                | ExprKind::TypeTest { .. }
                | ExprKind::Matches { .. } => Some(false),
                _ => None,
            };
            if family.is_some_and(|bitwise| bitwise != op.starts_with("bits."))
                && !self.parenthesized(operand.span)
            {
                return Err(Diagnostic::new(operand.span,
                    "bitwise operators mixed with another operator family require explicit parentheses"));
            }
        }
        Ok(())
    }
    fn range_order_precedence(
        &self,
        op: &str,
        left: &Expr,
        right: &Expr,
    ) -> Result<(), Diagnostic> {
        // Enumeration binds before equivalence, but has no precedence relation
        // with ordering comparisons. A numeric Pratt level alone cannot express
        // that distinction, so retain the public explicit-grouping requirement.
        if matches!(
            op,
            "<" | "<=" | ">" | ">=" | ".=" | ".!=" | ".<" | ".<=" | ".>" | ".>="
        ) {
            for operand in [left, right] {
                let range = match &operand.kind {
                    ExprKind::Binary { op, .. } => matches!(op.as_str(), ".." | "..="),
                    ExprKind::RangeFrom { .. } => true,
                    _ => false,
                };
                if range && !self.parenthesized(operand.span) {
                    return Err(Diagnostic::new(
                        operand.span,
                        "ranges and order comparisons require explicit parentheses",
                    ));
                }
            }
        }
        Ok(())
    }
    fn compose_precedence(&self, left: &Expr, right: &Expr) -> Result<(), Diagnostic> {
        for (position, operand) in [left, right].into_iter().enumerate() {
            let other_operator = match &operand.kind {
                ExprKind::Binary { op, .. } => op != "compose",
                ExprKind::Unary { .. } => position == 0,
                ExprKind::RangeFrom { .. } => true,
                _ => false,
            };
            if other_operator && !self.parenthesized(operand.span) {
                return Err(Diagnostic::new(
                    operand.span,
                    "compose mixed with another operator requires explicit parentheses",
                ));
            }
        }
        if matches!(right.kind, ExprKind::Unary { .. })
            && !self.parenthesized(right.span)
            && self.word("compose")
        {
            return Err(Diagnostic::new(
                right.span,
                "compose after a unary expression requires explicit parentheses",
            ));
        }
        Ok(())
    }
    fn parenthesized(&self, span: Span) -> bool {
        let Some(start) = self
            .tokens
            .iter()
            .position(|token| token.span.start == span.start && token.kind == Kind::Left('('))
        else {
            return false;
        };
        if self.tokens[start].kind != Kind::Left('(') {
            return false;
        }
        let mut depth = 0;
        for token in &self.tokens[start..] {
            match token.kind {
                Kind::Left(_) => depth += 1,
                Kind::Right(_) => {
                    depth -= 1;
                    if depth == 0 {
                        return token.span.end == span.end;
                    }
                }
                _ => {}
            }
        }
        false
    }
    fn arguments(&mut self, closer: char) -> Result<Vec<Argument>, Diagnostic> {
        let mut args = vec![];
        if !self.at(&Kind::Right(closer)) {
            loop {
                let start = self.token().span;
                let label = match &self.token().kind {
                    Kind::Keyword(name) => Some(name.clone()),
                    Kind::Op(op) if op == "~is" => Some("is".to_owned()),
                    _ => None,
                };
                let keyword = if let Some(name) = label {
                    if closer != ')' {
                        return Err(self.error("keyword arguments are only allowed in calls"));
                    }
                    if args
                        .iter()
                        .any(|arg: &Argument| arg.keyword.as_ref() == Some(&name))
                    {
                        return Err(self.error(format!("duplicate keyword argument ~{name}")));
                    }
                    self.bump();
                    self.expect(Kind::Colon, "expected : after keyword argument")?;
                    Some(name)
                } else {
                    None
                };
                let splice = keyword.is_none() && self.op("&");
                if splice {
                    self.bump();
                }
                let value = self.expr(0)?;
                args.push(Argument {
                    span: start.through(value.span),
                    value,
                    splice,
                    keyword,
                });
                if !self.at(&Kind::Comma) {
                    break;
                }
                self.bump();
                if self.at(&Kind::Right(closer)) {
                    break;
                }
            }
        }
        self.expect(
            Kind::Right(closer),
            if closer == ')' {
                "expected comma or ) after call argument"
            } else {
                "expected comma or ] after list element"
            },
        )?;
        Ok(args)
    }
    fn bar(&mut self) -> Result<(), Diagnostic> {
        self.newlines();
        self.expect(Kind::Bar, "expected | in conditional expression")?;
        Ok(())
    }
    fn branch(&mut self) -> Result<Block, Diagnostic> {
        let first = self.statement()?;
        let column = first.span.column;
        let mut body = vec![first];
        let mut next = self.pos;
        while self.tokens[next].kind == Kind::Newline {
            next += 1;
        }
        if self.tokens[next].kind == Kind::Indent {
            if self.tokens[next + 1].span.column != column {
                return Err(Diagnostic::new(
                    self.tokens[next + 1].span,
                    "align alternative body statements with the first statement",
                ));
            }
            self.pos = next + 1;
            body.extend(self.statements(true)?);
            self.expect(Kind::Dedent, "expected end of alternative body")?;
        }
        Ok(body)
    }
    fn guarded(&mut self, start: Span, unless: bool) -> Result<Expr, Diagnostic> {
        let condition = Box::new(self.expr(0)?);
        self.bar()?;
        let body = self.branch()?;
        let span = start.through(self.previous_span());
        let skipped = vec![Stmt {
            kind: StmtKind::Expr(Expr {
                kind: ExprKind::Void,
                span: start,
            }),
            span: start,
        }];
        let (yes, no) = if unless {
            (skipped, body)
        } else {
            (body, skipped)
        };
        Ok(Expr {
            kind: ExprKind::If { condition, yes, no },
            span,
        })
    }
    /// Look ahead without consuming the following statement's newline.
    fn cond_bar(&mut self, first: Span) -> bool {
        let mut next = self.pos;
        while self.tokens[next].kind == Kind::Newline {
            next += 1;
        }
        let token = &self.tokens[next];
        if token.kind == Kind::Bar
            && (token.span.line == first.line || token.span.column == first.column)
        {
            self.pos = next;
            true
        } else {
            false
        }
    }
    fn cond(&mut self, start: Span) -> Result<Expr, Diagnostic> {
        self.newlines();
        let first = self.token().span;
        self.expect(Kind::Bar, "expected at least one | clause after cond")?;
        let mut clauses = vec![];
        let mut otherwise = None;
        loop {
            if self.at(&Kind::Keyword("else".into())) {
                self.bump();
                otherwise = Some(if self.at(&Kind::Colon) {
                    self.suite()?
                } else {
                    let expr = self.expr(0)?;
                    let span = expr.span;
                    vec![Stmt {
                        kind: StmtKind::Expr(expr),
                        span,
                    }]
                });
            } else {
                if clauses.len() >= 64 {
                    return Err(self.error("cond exceeds the current limit (64 test clauses)"));
                }
                let test = self.expr(0)?;
                let body = self.suite()?;
                clauses.push((test, body));
            }
            if !self.cond_bar(first) {
                break;
            }
            if otherwise.is_some() {
                return Err(self.error("~else must be the last cond clause"));
            }
            self.bump();
        }
        Ok(Expr {
            kind: ExprKind::Cond { clauses, otherwise },
            span: start.through(self.previous_span()),
        })
    }
    fn loop_suite(&mut self, form: &str) -> Result<(Vec<ForGuard>, Block), Diagnostic> {
        self.expect(
            Kind::Colon,
            if form == "while" {
                "expected : before a while body"
            } else {
                "expected : before a for body"
            },
        )?;
        let blocked = self.at(&Kind::Newline);
        if blocked {
            self.newlines();
            self.expect(
                Kind::Indent,
                if form == "while" {
                    "expected an indented while body"
                } else {
                    "expected an indented for body"
                },
            )?;
        }
        let mut guards = vec![];
        let mut body = vec![];
        while !(self.at(&Kind::Eof) || blocked && self.at(&Kind::Dedent)) {
            let start = self.token().span;
            let kind =
                match &self.token().kind {
                    Kind::Ident(name) => match name.as_str() {
                        "keep_when" => Some(ForGuardKind::Keep),
                        "skip_when" => Some(ForGuardKind::Skip),
                        "break_when" => Some(ForGuardKind::Break),
                        "final_when" => Some(ForGuardKind::Final),
                        "each" | "keep_let" => return Err(self.error(
                            "each and keep_let clauses are not implemented by the Rust frontend",
                        )),
                        _ => None,
                    },
                    _ => None,
                };
            if let Some(kind) = kind {
                if !body.is_empty() {
                    return Err(self.error(if form == "while" {
                        "while guard clauses must precede body statements in the current subset"
                    } else {
                        "for guard clauses must precede body statements in the current subset"
                    }));
                }
                if guards.len() >= 64 {
                    return Err(self.error(if form == "while" {
                        "while exceeds the current limit (64 guard clauses)"
                    } else {
                        "for exceeds the current limit (64 guard clauses)"
                    }));
                }
                self.bump();
                let condition = if self.at(&Kind::Colon) {
                    Expr {
                        kind: ExprKind::Block(self.suite()?),
                        span: start.through(self.previous_span()),
                    }
                } else {
                    self.expr(0)?
                };
                guards.push(ForGuard {
                    kind,
                    condition,
                    span: start.through(self.previous_span()),
                });
            } else {
                body.push(self.statement()?);
            }
            if !blocked {
                break;
            }
            if self.at(&Kind::Newline) {
                self.newlines();
            } else if !(self.at(&Kind::Dedent)
                || self.at(&Kind::Eof)
                || matches!(self.tokens[self.pos.saturating_sub(1)].kind, Kind::Dedent))
            {
                return Err(self.error(if form == "while" {
                    "expected a new while guard clause or body statement"
                } else {
                    "expected a new for guard clause or body statement"
                }));
            }
        }
        if blocked {
            self.expect(
                Kind::Dedent,
                if form == "while" {
                    "expected end of indented while body"
                } else {
                    "expected end of indented for body"
                },
            )?;
        }
        if guards.is_empty() && body.is_empty() {
            return Err(self.error(if form == "while" {
                "expected a nonempty while body"
            } else {
                "expected a nonempty for body"
            }));
        }
        Ok((guards, body))
    }
    fn while_expression_inner(&mut self, start: Span) -> Result<Expr, Diagnostic> {
        let condition = self.expr(0)?;
        let span = condition.span;
        let (mut guards, body) = self.loop_suite("while")?;
        guards.insert(
            0,
            ForGuard {
                kind: ForGuardKind::Break,
                condition: Expr {
                    kind: ExprKind::Unary {
                        op: "!".into(),
                        value: Box::new(condition),
                    },
                    span,
                },
                span,
            },
        );
        // A zero-binding native loop is an endless stream of zero values,
        // matching the public while expansion. Its initial guard retests the
        // condition each iteration before any user guard or body effect.
        Ok(Expr {
            kind: ExprKind::For {
                bindings: vec![],
                guards,
                body,
                reducer: ForReducer::Void,
            },
            span: start.through(self.previous_span()),
        })
    }
    fn loop_expression(&mut self, start: Span, while_form: bool) -> Result<Expr, Diagnostic> {
        // Header, guard suite and body parsing retain several reader frames.
        // Charge their additional recursion against the shared nesting budget.
        if self.depth + 3 >= 128 {
            return Err(self.error(if while_form {
                "while nesting exceeds the current reader budget (128)"
            } else {
                "for nesting exceeds the current reader budget (128)"
            }));
        }
        self.depth += 3;
        let result = if while_form {
            self.while_expression_inner(start)
        } else {
            self.for_expression_inner(start)
        };
        self.depth -= 3;
        result
    }
    fn for_expression_inner(&mut self, start: Span) -> Result<Expr, Diagnostic> {
        let reducer = if self.word("List") {
            self.bump();
            ForReducer::List
        } else if self.word("any") || self.word("all") {
            if self.bump().kind == Kind::Ident("any".into()) {
                ForReducer::Any
            } else {
                ForReducer::All
            }
        } else if self.word("math") {
            self.bump();
            self.expect(
                Kind::Dot,
                "expected .sum or .product after math in a reducer",
            )?;
            if self.word("sum") {
                self.bump();
                ForReducer::Sum
            } else if self.word("product") {
                self.bump();
                ForReducer::Product
            } else {
                return Err(self.error("supported numeric reducers are math.sum and math.product"));
            }
        } else if self.word("fold") || self.word("values") {
            self.bump();
            self.expect(
                Kind::Left('('),
                "expected (pattern = initial) after fold or values",
            )?;
            let pattern = self.pattern()?;
            self.expect(Kind::Op("=".into()), "expected = before a fold initial expression; block initializers are not implemented")?;
            let initial = Box::new(self.expr(0)?);
            if self.at(&Kind::Comma) {
                self.bump();
                if !self.at(&Kind::Right(')')) {
                    return Err(
                        self.error("only a single accumulated value is currently supported")
                    );
                }
            }
            self.expect(
                Kind::Right(')'),
                "expected ) after a single fold initial expression",
            )?;
            ForReducer::Fold {
                pattern: Box::new(pattern),
                initial,
            }
        } else {
            ForReducer::Void
        };
        self.expect(Kind::Left('('), "expected parenthesized for bindings after a supported reducer (List, any, all, math.sum, math.product, fold or values)")?;
        let mut bindings = vec![];
        loop {
            if bindings.len() >= 64 {
                return Err(self.error("for exceeds the current limit (64 parallel bindings)"));
            }
            let pattern = self.pattern()?;
            if !self.word("in") {
                return Err(self.error("expected in after a for binding pattern"));
            }
            self.bump();
            let sequence = self.expr(0)?;
            bindings.push(IterationBinding { pattern, sequence });
            if !self.at(&Kind::Comma) {
                break;
            }
            self.bump();
            if self.at(&Kind::Right(')')) {
                break;
            }
        }
        self.expect(Kind::Right(')'), "expected ) after parallel for bindings")?;
        let (guards, body) = self.loop_suite("for")?;
        if reducer != ForReducer::Void
            && body.last().is_none_or(|stmt| {
                matches!(
                    stmt.kind,
                    StmtKind::Define { .. }
                        | StmtKind::Let { .. }
                        | StmtKind::Import(_)
                        | StmtKind::Export(_)
                )
            })
        {
            return Err(Diagnostic::new(
                body.last().map_or(start, |stmt| stmt.span),
                "for reducer body must end in an expression",
            ));
        }
        Ok(Expr {
            kind: ExprKind::For {
                bindings,
                guards,
                body,
                reducer,
            },
            span: start.through(self.previous_span()),
        })
    }
    fn match_expression(&mut self, start: Span) -> Result<Expr, Diagnostic> {
        let target = Box::new(self.expr(0)?);
        if self.at(&Kind::Colon) {
            return Err(self.error("match colon headers and arity declarations are not implemented; follow the target with | clauses"));
        }
        self.newlines();
        let first = self.token().span;
        self.expect(
            Kind::Bar,
            "expected at least one | clause after match target",
        )?;
        let mut clauses = vec![];
        let mut otherwise = None;
        loop {
            if self.at(&Kind::Keyword("else".into())) {
                self.bump();
                otherwise = Some(if self.at(&Kind::Colon) {
                    self.suite()?
                } else {
                    let expr = self.expr(0)?;
                    let span = expr.span;
                    vec![Stmt {
                        kind: StmtKind::Expr(expr),
                        span,
                    }]
                });
            } else {
                if clauses.len() >= 64 {
                    return Err(self.error("match exceeds the current limit (64 pattern clauses)"));
                }
                let pattern = self.pattern()?;
                let body = self.suite()?;
                clauses.push((pattern, body));
            }
            if !self.cond_bar(first) {
                break;
            }
            if otherwise.is_some() {
                return Err(self.error("~else must be the last match clause"));
            }
            self.bump();
        }
        Ok(Expr {
            kind: ExprKind::Match {
                target,
                clauses,
                otherwise,
            },
            span: start.through(self.previous_span()),
        })
    }
    fn conditional(&mut self, start: Span) -> Result<Expr, Diagnostic> {
        let condition = Box::new(self.expr(0)?);
        self.bar()?;
        let yes = self.branch()?;
        self.bar()?;
        let no = self.branch()?;
        Ok(Expr {
            kind: ExprKind::If { condition, yes, no },
            span: start.through(self.previous_span()),
        })
    }
}

fn reserved(name: &str) -> bool {
    matches!(
        name,
        "def"
            | "mutable"
            | "fun"
            | "if"
            | "block"
            | "check"
            | "let"
            | "import"
            | "export"
            | "class"
            | "macro"
            | "expr"
            | "annot"
            | "syntax_class"
            | "match"
            | "cond"
            | "for"
            | "while"
            | "recur"
            | "values"
            | "use_static"
            | "use_dynamic"
            | "module"
            | "namespace"
            | "try"
            | "when"
            | "unless"
    )
}

fn binding_power(op: &str) -> Option<(u8, bool, bool)> {
    Some(match op {
        "::" => (0, false, false),
        "compose" => (1, false, false),
        "||" => (10, false, false),
        "&&" => (20, false, false),
        "bits.?" => (5, false, false),
        "bits.<<" | "bits.>>" => (8, false, false),
        "bits.or" | "bits.xor" => (6, false, false),
        "bits.and" => (7, false, false),
        "==" | "!=" | "<" | "<=" | ">" | ">=" | "in" | "!in" | "is_a" | "!is_a" | "matches"
        | "!matches" | ".=" | ".!=" | ".<" | ".<=" | ".>" | ".>=" => (30, false, true),
        ".." | "..=" => (35, false, true),
        "++" | "+&" => (25, false, false),
        "+" | "-" => (40, false, false),
        "div" | "mod" | "rem" => (45, false, false),
        "*" | "/" => (50, false, false),
        "**" => (60, true, false),
        _ => return None,
    })
}
