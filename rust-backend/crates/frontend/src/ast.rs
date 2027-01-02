use crate::diagnostic::Span;

/// Closed predicate-only annotation subset; annotation names are not values.
pub const PRIMITIVE_ANNOTATIONS: &[&str] = &[
    "Any",
    "Never",
    "Boolean",
    "True",
    "False",
    "Number",
    "Real",
    "PosReal",
    "NegReal",
    "NonnegReal",
    "Rational",
    "Exact",
    "Inexact",
    "Int",
    "PosInt",
    "NegInt",
    "NonnegInt",
    "Nat",
    "Integral",
    "Byte",
    "Bytes",
    "ImmutableBytes",
    "MutableBytes",
    "BytesNoNull",
    "Flonum",
    "Char",
    "String",
    "ReadableString",
    "StringNoNull",
    "Symbol",
    "Keyword",
    "List",
    "NonemptyList",
    "Sequence",
    "Box",
    "MutableBox",
    "ImmutableBox",
    "Function",
    "Range",
    "Void",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    pub body: Block,
}

pub type Block = Vec<Stmt>;

#[derive(Clone, Debug, PartialEq)]
pub struct Stmt {
    pub kind: StmtKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum StmtKind {
    Import(Vec<Import>),
    Export(Vec<(String, Span)>),
    Define {
        pattern: Pattern,
        annotation: Option<PrimitiveAnnotation>,
        value: Expr,
    },
    Let {
        pattern: Pattern,
        annotation: Option<PrimitiveAnnotation>,
        value: Expr,
    },
    Assign {
        name: String,
        value: Expr,
    },
    AssignBox {
        receiver: Expr,
        value: Expr,
    },
    CheckType {
        actual: Expr,
        annotation: PrimitiveAnnotation,
    },
    Check {
        actual: Expr,
        expected: Expr,
    },
    Expr(Expr),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pattern {
    pub kind: PatternKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PatternKind {
    Range {
        /// Qualified constructor syntax requires an unshadowed Range prefix.
        qualified: bool,
        kind: RangePatternKind,
        elements: Vec<Pattern>,
    },
    Annotated {
        pattern: Box<Pattern>,
        annotation: PrimitiveAnnotation,
    },
    Box(Box<Pattern>),
    /// Closed List.cons/List.empty syntax retains its prefix for scope validation.
    QualifiedList(Box<Pattern>),
    Name {
        name: String,
        mutable: bool,
    },
    Discard,
    Literal(Literal),
    List {
        elements: Vec<Pattern>,
        rest: Option<Box<Pattern>>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RangePatternKind {
    FromTo,
    FromToInclusive,
    From,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Literal {
    Number(String),
    String(String),
    Bytes(Vec<u8>),
    Char(char),
    Symbol(String),
    Keyword(String),
    Bool(bool),
    Void,
}

impl Pattern {
    /// Names in source order, excluding discards. Iterative for AST consumers.
    pub fn bindings(&self) -> Vec<(&str, bool, Span)> {
        let mut pending = vec![self];
        let mut bindings = vec![];
        while let Some(pattern) = pending.pop() {
            match &pattern.kind {
                PatternKind::Name { name, mutable } => {
                    bindings.push((name.as_str(), *mutable, pattern.span));
                }
                PatternKind::Box(pattern)
                | PatternKind::QualifiedList(pattern)
                | PatternKind::Annotated { pattern, .. } => pending.push(pattern),
                PatternKind::Discard | PatternKind::Literal(_) => {}
                PatternKind::Range { elements, .. } => {
                    pending.extend(elements.iter().rev());
                }
                PatternKind::List { elements, rest } => {
                    if let Some(rest) = rest {
                        pending.push(rest);
                    }
                    pending.extend(elements.iter().rev());
                }
            }
        }
        bindings
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Import {
    pub path: String,
    pub alias: String,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Parameter {
    pub pattern: Pattern,
    pub annotation: Option<PrimitiveAnnotation>,
    pub default: Option<Expr>,
}

/// A checked primitive annotation in a binding or function header.
#[derive(Clone, Debug, PartialEq)]
pub struct PrimitiveAnnotation {
    pub name: String,
    pub span: Span,
}

/// An ordered positional value, named call argument, or list splice.
#[derive(Clone, Debug, PartialEq)]
pub struct Argument {
    pub keyword: Option<String>,
    pub value: Expr,
    pub splice: bool,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct IterationBinding {
    pub pattern: Pattern,
    pub sequence: Expr,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ForGuard {
    pub kind: ForGuardKind,
    pub condition: Expr,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ForGuardKind {
    Keep,
    Skip,
    Break,
    Final,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ForReducer {
    Void,
    List,
    Any,
    All,
    Sum,
    Product,
    Fold {
        // Keep expression variants small enough for the bounded reader stack.
        pattern: Box<Pattern>,
        initial: Box<Expr>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ExprKind {
    Member {
        receiver: Box<Expr>,
        name: String,
    },
    Number(String),
    String(String),
    Bytes(Vec<u8>),
    Char(char),
    Symbol(String),
    Keyword(String),
    Bool(bool),
    Void,
    Name(String),
    List(Vec<Argument>),
    Unary {
        op: String,
        value: Box<Expr>,
    },
    RangeFrom {
        start: Box<Expr>,
    },
    Checked {
        value: Box<Expr>,
        annotation: String,
        annotation_span: Span,
    },
    TypeTest {
        value: Box<Expr>,
        annotation: String,
        annotation_span: Span,
        inverted: bool,
    },
    Matches {
        value: Box<Expr>,
        pattern: Box<Pattern>,
        inverted: bool,
    },
    Binary {
        op: String,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    Call {
        function: Box<Expr>,
        args: Vec<Argument>,
    },
    Method {
        receiver: Box<Expr>,
        name: String,
        args: Vec<Argument>,
    },
    Index {
        receiver: Box<Expr>,
        index: Box<Expr>,
    },
    Function {
        params: Vec<Parameter>,
        rest: Option<Pattern>,
        result: Option<Box<PrimitiveAnnotation>>,
        body: Block,
    },
    For {
        bindings: Vec<IterationBinding>,
        guards: Vec<ForGuard>,
        body: Block,
        reducer: ForReducer,
    },
    Match {
        target: Box<Expr>,
        clauses: Vec<(Pattern, Block)>,
        otherwise: Option<Block>,
    },
    Cond {
        clauses: Vec<(Expr, Block)>,
        otherwise: Option<Block>,
    },
    If {
        condition: Box<Expr>,
        yes: Block,
        no: Block,
    },
    Block(Block),
}
