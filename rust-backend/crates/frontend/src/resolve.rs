use crate::ast::*;
use crate::diagnostic::{Diagnostic, Span};
use std::collections::{HashMap, HashSet};

pub const BUILTINS: &[&str] = &["print", "println", "to_string", "List", "Box", "error"];
const VALUE_PROPERTIES: &[&str] = &["first", "last", "rest", "value"];
pub const LIST_PROPERTIES: &[&str] = &["first", "last", "rest"];
pub const METHODS: &[&str] = &[
    "copy",
    "snapshot",
    "utf8_string",
    "latin1_string",
    "utf8_length",
    "utf8_ref",
    "utf8_index",
    "length",
    "get",
    "set",
    "add",
    "reverse",
    "map",
    "filter",
    "find_index",
    "index",
    "remove",
    "for_each",
    "sort",
    "to_string",
    "insert",
    "delete",
    "append",
    "take",
    "take_last",
    "drop",
    "drop_last",
    "sublist",
    "slice",
    "substring",
    "replace",
    "split",
    "trim",
    "upcase",
    "downcase",
    "normalize_nfc",
    "normalize_nfd",
    "normalize_nfkc",
    "normalize_nfkd",
    "find",
    "contains",
    "starts_with",
    "ends_with",
    "utf8_length",
    "grapheme_count",
    "grapheme_span",
    "is_empty",
    "to_list",
    "to_sequence",
    "start",
    "end",
    "includes_start",
    "includes_end",
    "canonicalize",
    "encloses",
    "is_connected",
    "span",
    "intersect",
    "step_by",
    "to_int",
    "is_alphabetic",
    "is_lowercase",
    "is_uppercase",
    "is_numeric",
    "is_whitespace",
    "is_blank",
    "is_iso_control",
    "is_titlecase",
    "is_symbolic",
    "is_punctuation",
    "is_graphic",
    "general_category",
    "is_extended_pictographic",
    "grapheme_break_property",
    "foldcase",
    "titlecase",
];

pub fn resolve(program: &Program) -> Result<(), Diagnostic> {
    Resolver {
        scopes: vec![],
        depth: 0,
        member_check: None,
    }
    .block(&program.body, &[], true)
}

/// A graph-aware compiler can validate known imported paths while reusing the
/// frontend's lexical scopes, including parameter/default shadowing rules.
pub type MemberCheck<'a> = dyn Fn(&[&str], Span) -> Result<(), Diagnostic> + 'a;

pub fn resolve_with_member_check(
    program: &Program,
    member_check: &MemberCheck<'_>,
) -> Result<(), Diagnostic> {
    Resolver {
        scopes: vec![],
        depth: 0,
        member_check: Some(member_check),
    }
    .block(&program.body, &[], true)
}

#[derive(Clone, Copy)]
struct Binding {
    mutable: bool,
    module: bool,
}

struct Resolver<'a> {
    scopes: Vec<HashMap<String, Binding>>,
    depth: usize,
    member_check: Option<&'a MemberCheck<'a>>,
}

impl Resolver<'_> {
    fn block(
        &mut self,
        body: &Block,
        params: &[(String, bool, Span)],
        module_body: bool,
    ) -> Result<(), Diagnostic> {
        if self.depth >= 128 {
            return Err(Diagnostic::new(
                body.first().map_or(Span::default(), |s| s.span),
                "scope nesting exceeds the current limit (128)",
            ));
        }
        self.depth += 1;
        let previous_scopes = self.scopes.len();
        let mut defined = HashSet::new();
        let mut scope = HashMap::new();
        for (name, mutable, span) in params {
            if scope
                .insert(
                    name.clone(),
                    Binding {
                        mutable: *mutable,
                        module: false,
                    },
                )
                .is_some()
            {
                return Err(Diagnostic::new(
                    *span,
                    format!("duplicate parameter {name}"),
                ));
            }
        }
        for stmt in body {
            if let StmtKind::Define { pattern, .. } = &stmt.kind {
                for (name, mutable, span) in pattern.bindings() {
                    defined.insert(name);
                    if scope
                        .insert(
                            name.to_owned(),
                            Binding {
                                mutable,
                                module: false,
                            },
                        )
                        .is_some()
                    {
                        return Err(Diagnostic::new(
                            span,
                            format!("duplicate definition {name}"),
                        ));
                    }
                }
            }
            if let StmtKind::Import(imports) = &stmt.kind {
                if !module_body {
                    return Err(Diagnostic::new(
                        stmt.span,
                        "file imports are currently supported only in a module body",
                    ));
                }
                for import in imports {
                    if scope
                        .insert(
                            import.alias.clone(),
                            Binding {
                                mutable: false,
                                module: true,
                            },
                        )
                        .is_some()
                    {
                        return Err(Diagnostic::new(
                            import.span,
                            format!("duplicate definition {}", import.alias),
                        ));
                    }
                }
            }
        }
        self.scopes.push(scope);
        let mut exported = HashSet::new();
        for stmt in body {
            match &stmt.kind {
                StmtKind::Import(_) => {}
                StmtKind::Export(names) => {
                    if !module_body {
                        return Err(Diagnostic::new(
                            stmt.span,
                            "export is allowed only in a module body",
                        ));
                    }
                    for (name, span) in names {
                        self.lookup(name, *span)?;
                        if !exported.insert(name) {
                            return Err(Diagnostic::new(*span, format!("duplicate export {name}")));
                        }
                    }
                }
                StmtKind::Let {
                    pattern,
                    annotation,
                    value,
                } => {
                    self.pattern(pattern)?;
                    self.binding_annotation(pattern, annotation)?;
                    let mut scope = HashMap::new();
                    for (name, mutable, span) in pattern.bindings() {
                        if defined.contains(name) {
                            return Err(Diagnostic::new(
                                span,
                                format!(
                                    "cannot bind {name} with both def and let in the same body"
                                ),
                            ));
                        }
                        if scope
                            .insert(
                                name.to_owned(),
                                Binding {
                                    mutable,
                                    module: false,
                                },
                            )
                            .is_some()
                        {
                            return Err(Diagnostic::new(
                                span,
                                format!("duplicate binding {name} in let pattern"),
                            ));
                        }
                    }
                    self.expr(value)?;
                    // All names in a pattern become visible together, only
                    // after its initializer has used the old lexical prefix.
                    self.scopes.push(scope);
                }
                StmtKind::Define {
                    pattern,
                    annotation,
                    value,
                } => {
                    self.pattern(pattern)?;
                    self.binding_annotation(pattern, annotation)?;
                    self.expr(value)?;
                }
                StmtKind::Expr(value) => self.expr(value)?,
                StmtKind::Assign { name, value } => {
                    if !self.lookup(name, stmt.span)? {
                        return Err(Diagnostic::new(
                            stmt.span,
                            format!("cannot assign to immutable binding {name}"),
                        ));
                    }
                    self.expr(value)?;
                }
                StmtKind::AssignBox { receiver, value } => {
                    self.expr(receiver)?;
                    self.expr(value)?;
                }
                StmtKind::CheckType { actual, annotation } => {
                    self.expr(actual)?;
                    self.annotation(&annotation.name, annotation.span)?;
                }
                StmtKind::Check { actual, expected } => {
                    self.expr(actual)?;
                    self.expr(expected)?;
                }
            }
        }
        if !module_body
            && body
                .last()
                .is_some_and(|stmt| matches!(stmt.kind, StmtKind::Let { .. }))
        {
            return Err(Diagnostic::new(
                body.last().unwrap().span,
                "a local body cannot end with let; add a final expression",
            ));
        }
        self.scopes.truncate(previous_scopes);
        self.depth -= 1;
        Ok(())
    }
    fn function(
        &mut self,
        params: &[Parameter],
        rest: &Option<Pattern>,
        result: &Option<Box<PrimitiveAnnotation>>,
        body: &Block,
    ) -> Result<(), Diagnostic> {
        // Header annotations are outside the function's parameter/body scope.
        for param in params {
            if let Some(annotation) = &param.annotation {
                self.annotation(&annotation.name, annotation.span)?;
                if param
                    .pattern
                    .bindings()
                    .iter()
                    .any(|(_, mutable, _)| *mutable)
                {
                    return Err(Diagnostic::new(
                        annotation.span,
                        "checked mutable parameter patterns are not implemented",
                    ));
                }
            }
        }
        if let Some(annotation) = result {
            self.annotation(&annotation.name, annotation.span)?;
        }
        let mut seen = HashSet::new();
        let mut bindings = vec![];
        for pattern in params.iter().map(|p| &p.pattern).chain(rest.iter()) {
            for (name, mutable, span) in pattern.bindings() {
                if !seen.insert(name) {
                    return Err(Diagnostic::new(span, format!("duplicate parameter {name}")));
                }
                bindings.push((name.to_owned(), mutable, span));
            }
        }
        // Match each parameter before the next default, which sees the prior
        // parameters' names and mutability, never its own/later/body bindings.
        self.scopes.push(HashMap::new());
        for param in params {
            self.pattern(&param.pattern)?;
            if let Some(default) = &param.default {
                self.expr(default)?;
            }
            for (name, mutable, _) in param.pattern.bindings() {
                self.scopes.last_mut().unwrap().insert(
                    name.to_owned(),
                    Binding {
                        mutable,
                        module: false,
                    },
                );
            }
        }
        if let Some(rest) = rest {
            self.pattern(rest)?;
        }
        self.scopes.pop();
        self.block(body, &bindings, false)
    }
    fn lookup(&self, name: &str, span: Span) -> Result<bool, Diagnostic> {
        for scope in self.scopes.iter().rev() {
            if let Some(binding) = scope.get(name) {
                return Ok(binding.mutable);
            }
        }
        if BUILTINS.contains(&name) {
            return Ok(false);
        }
        Err(Diagnostic::new(span, format!("unbound identifier {name}")))
    }
    fn module_path<'a>(&self, expr: &'a Expr) -> Option<Vec<&'a str>> {
        match &expr.kind {
            ExprKind::Name(name) => self
                .scopes
                .iter()
                .rev()
                .find_map(|s| s.get(name))
                .filter(|b| b.module)
                .map(|_| vec![name.as_str()]),
            ExprKind::Member { receiver, name } => {
                let mut path = self.module_path(receiver)?;
                path.push(name);
                Some(path)
            }
            _ => None,
        }
    }
    // Native namespaces are qualified prefixes, not first-class values. Any
    // lexical binding (including an import) shadows the predefined prefix.
    fn native_member(&self, receiver: &Expr, member: &str, span: Span) -> Result<bool, Diagnostic> {
        let ExprKind::Name(prefix) = &receiver.kind else {
            return Ok(false);
        };
        if self
            .scopes
            .iter()
            .rev()
            .any(|scope| scope.contains_key(prefix))
        {
            return Ok(false);
        }
        // Grouping turns Box or List into the constructor value, not a namespace
        // prefix. Parenthesized names keep a wider span in the current AST.
        if matches!(prefix.as_str(), "Box" | "List")
            && receiver.span.end - receiver.span.start != prefix.len()
        {
            return Ok(false);
        }
        let supported = match prefix.as_str() {
            "List" => {
                LIST_PROPERTIES.contains(&member)
                    || matches!(
                        member,
                        "empty"
                            | "cons"
                            | "iota"
                            | "to_list"
                            | "map"
                            | "filter"
                            | "for_each"
                            | "find"
                            | "find_index"
                            | "contains"
                            | "index"
                            | "remove"
                            | "sort"
                            | "length"
                            | "get"
                            | "set"
                            | "add"
                            | "insert"
                            | "delete"
                            | "append"
                            | "reverse"
                            | "take"
                            | "take_last"
                            | "drop"
                            | "drop_last"
                            | "sublist"
                            | "slice"
                            | "to_sequence"
                    )
            }
            "math" => matches!(
                member,
                "sum"
                    | "product"
                    | "min"
                    | "max"
                    | "abs"
                    | "real_part"
                    | "imag_part"
                    | "magnitude"
                    | "angle"
                    | "sqrt"
                    | "exp"
                    | "log"
                    | "pi"
                    | "asin"
                    | "acos"
                    | "atan"
                    | "sin"
                    | "cos"
                    | "tan"
                    | "floor"
                    | "ceiling"
                    | "round"
                    | "truncate"
                    | "exact"
                    | "inexact"
                    | "numerator"
                    | "denominator"
                    | "gcd"
                    | "lcm"
                    | "expt"
                    | "equal"
                    | "less"
                    | "less_or_equal"
                    | "greater"
                    | "greater_or_equal"
            ),
            "Char" => matches!(
                member,
                "from_int"
                    | "to_int"
                    | "utf8_length"
                    | "is_alphabetic"
                    | "is_lowercase"
                    | "is_uppercase"
                    | "is_numeric"
                    | "is_whitespace"
                    | "is_blank"
                    | "is_iso_control"
                    | "is_titlecase"
                    | "is_symbolic"
                    | "is_punctuation"
                    | "is_graphic"
                    | "general_category"
                    | "is_extended_pictographic"
                    | "grapheme_break_property"
                    | "foldcase"
                    | "upcase"
                    | "downcase"
                    | "titlecase"
            ),
            "Symbol" => matches!(
                member,
                "from_string" | "uninterned_from_string" | "unreadable_from_string" | "gen"
            ),
            "Keyword" => matches!(member, "from_string" | "from_symbol"),
            "Bytes" => matches!(
                member,
                "make"
                    | "from_list"
                    | "copy"
                    | "set"
                    | "length"
                    | "get"
                    | "snapshot"
                    | "to_list"
                    | "to_sequence"
                    | "utf8_string"
                    | "latin1_string"
                    | "utf8_length"
                    | "utf8_ref"
                    | "utf8_index"
            ),
            "ReadableString" => member == "to_string",
            "String" => matches!(
                member,
                "make"
                    | "from_int"
                    | "from_number"
                    | "to_string"
                    | "snapshot"
                    | "from_list"
                    | "join"
                    | "replace"
                    | "split"
                    | "trim"
                    | "upcase"
                    | "downcase"
                    | "foldcase"
                    | "normalize_nfc"
                    | "normalize_nfd"
                    | "normalize_nfkc"
                    | "normalize_nfkd"
                    | "length"
                    | "get"
                    | "append"
                    | "substring"
                    | "slice"
                    | "find"
                    | "contains"
                    | "starts_with"
                    | "ends_with"
                    | "utf8_length"
                    | "grapheme_count"
                    | "grapheme_span"
                    | "to_list"
                    | "to_sequence"
            ),
            "Range" => matches!(
                member,
                "from"
                    | "from_to"
                    | "from_to_inclusive"
                    | "encloses"
                    | "is_connected"
                    | "span"
                    | "intersect"
            ),
            "Box" => matches!(member, "value" | "copy" | "snapshot"),
            "Function" => matches!(member, "map" | "for_each" | "pass" | "count" | "black_box"),
            "bits" => matches!(member, "length" | "field"),
            _ => return Ok(false),
        };
        if supported {
            Ok(true)
        } else {
            Err(Diagnostic::new(
                span,
                format!("native namespace function {prefix}.{member} is not implemented yet"),
            ))
        }
    }
    fn imported_member(&self, receiver: &Expr, name: &str, span: Span) -> Result<bool, Diagnostic> {
        // A property on an exported value is a dynamic value selection, not a
        // longer module-export path. Resolving its receiver still checks the
        // actual export (including missing/private exports in dead branches).
        if LIST_PROPERTIES.contains(&name) && matches!(receiver.kind, ExprKind::Member { .. }) {
            return Ok(false);
        }
        let Some(mut path) = self.module_path(receiver) else {
            return Ok(false);
        };
        if let Some(check) = self.member_check {
            path.push(name);
            check(&path, span)?;
        }
        Ok(true)
    }
    fn bitwise_operator(&self, op: &str, span: Span) -> Result<(), Diagnostic> {
        if op.starts_with("bits.") && self.scopes.iter().rev().any(|s| s.contains_key("bits")) {
            return Err(Diagnostic::new(span,
                "bits is shadowed by an expression binding; custom qualified bitwise operators are not implemented"));
        }
        Ok(())
    }
    fn pattern(&self, pattern: &Pattern) -> Result<(), Diagnostic> {
        let mut pending = vec![pattern];
        while let Some(pattern) = pending.pop() {
            match &pattern.kind {
                PatternKind::Annotated {
                    pattern: inner,
                    annotation,
                } => {
                    self.binding_annotation(inner, &Some(annotation.clone()))?;
                    pending.push(inner);
                }
                PatternKind::Box(inner) => {
                    if self
                        .scopes
                        .iter()
                        .rev()
                        .any(|scope| scope.contains_key("Box"))
                    {
                        return Err(Diagnostic::new(
                            pattern.span,
                            "Box patterns require the unshadowed built-in Box prefix",
                        ));
                    }
                    pending.push(inner);
                }
                PatternKind::Range {
                    qualified,
                    elements,
                    ..
                } => {
                    if *qualified
                        && self
                            .scopes
                            .iter()
                            .rev()
                            .any(|scope| scope.contains_key("Range"))
                    {
                        return Err(Diagnostic::new(
                            pattern.span,
                            "Range patterns require the unshadowed built-in Range prefix",
                        ));
                    }
                    pending.extend(elements.iter().rev());
                }
                PatternKind::QualifiedList(inner) => {
                    if self
                        .scopes
                        .iter()
                        .rev()
                        .any(|scope| scope.contains_key("List"))
                    {
                        return Err(Diagnostic::new(pattern.span, "List.cons/List.empty patterns require the unshadowed built-in List prefix"));
                    }
                    pending.push(inner);
                }
                PatternKind::List { elements, rest } => {
                    pending.extend(elements);
                    if let Some(rest) = rest {
                        pending.push(rest);
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
    fn binding_annotation(
        &self,
        pattern: &Pattern,
        annotation: &Option<PrimitiveAnnotation>,
    ) -> Result<(), Diagnostic> {
        if let Some(annotation) = annotation {
            self.annotation(&annotation.name, annotation.span)?;
            if pattern.bindings().iter().any(|(_, mutable, _)| *mutable) {
                return Err(Diagnostic::new(
                    annotation.span,
                    "checked mutable binding patterns are not implemented",
                ));
            }
        }
        Ok(())
    }
    fn annotation(&self, mut name: &str, span: Span) -> Result<(), Diagnostic> {
        loop {
            let unary = [("List", "of"), ("NonemptyList", "of"), ("Box", "now_of")]
                .into_iter()
                .find_map(|(root, member)| {
                    name.strip_prefix(&format!("{root}.{member}("))
                        .and_then(|inner| inner.strip_suffix(')'))
                        .map(|inner| (root, inner))
                });
            let Some((root, inner)) = unary else {
                break;
            };
            self.annotation(root, span)?;
            name = inner;
        }
        if let Some((left, right, _)) = annotation_binary_parts(name) {
            self.annotation(left, span)?;
            return self.annotation(right, span);
        }
        if let Some(inner) = name.strip_prefix("!(").and_then(|s| s.strip_suffix(')')) {
            return self.annotation(inner, span);
        }
        if let Some(fields) = name
            .strip_prefix("List.tuple_of[")
            .or_else(|| name.strip_prefix('['))
            .and_then(|s| s.strip_suffix(']'))
        {
            if name.starts_with("List.") {
                self.annotation("List", span)?;
            }
            let mut depth = 0;
            let mut start = 0;
            for (i, ch) in fields
                .char_indices()
                .chain(std::iter::once((fields.len(), ',')))
            {
                match ch {
                    '(' | '[' => depth += 1,
                    ')' | ']' => depth -= 1,
                    ',' if depth == 0 => {
                        let field = &fields[start..i];
                        if !field.is_empty() && field != "..." {
                            self.annotation(field, span)?;
                        }
                        start = i + 1;
                    }
                    _ => {}
                }
            }
            return Ok(());
        }
        let name = if name.starts_with("Real.in(") {
            "Real"
        } else if name.starts_with("Int.in(") {
            "Int"
        } else if name.starts_with("Function.of_arity(") {
            "Function"
        } else if ["at_least", "above", "below", "at_most"]
            .iter()
            .any(|method| name.starts_with(&format!("Real.{method}(")))
        {
            "Real"
        } else {
            name
        };
        if !PRIMITIVE_ANNOTATIONS.contains(&name) {
            return Err(Diagnostic::new(span, "unsupported primitive annotation"));
        }
        if self
            .scopes
            .iter()
            .rev()
            .any(|scope| scope.contains_key(name))
        {
            return Err(Diagnostic::new(span, format!("{name} is shadowed by an expression binding; user-defined annotations are not implemented")));
        }
        Ok(())
    }
    fn expr(&mut self, expr: &Expr) -> Result<(), Diagnostic> {
        if self.depth >= 128 {
            return Err(Diagnostic::new(
                expr.span,
                "AST nesting exceeds the current frontend limit (128)",
            ));
        }
        self.depth += 1;
        match &expr.kind {
            ExprKind::Member { receiver, name } => {
                if !self.native_member(receiver, name, expr.span)? {
                    if !self.imported_member(receiver, name, expr.span)?
                        && !VALUE_PROPERTIES.contains(&name.as_str())
                    {
                        return Err(Diagnostic::new(
                            expr.span,
                            "field access supports imported module prefixes, first/last/rest list properties, and the box value property",
                        ));
                    }
                    self.expr(receiver)?;
                }
            }
            ExprKind::Name(name) => {
                self.lookup(name, expr.span)?;
            }
            ExprKind::List(xs) => {
                for x in xs {
                    self.expr(&x.value)?;
                }
            }
            ExprKind::Unary { op, value } => {
                self.bitwise_operator(op, expr.span)?;
                self.expr(value)?;
            }
            ExprKind::RangeFrom { start } => self.expr(start)?,
            // Pattern names in a test neither refer to nor create lexical bindings.
            ExprKind::Matches { value, pattern, .. } => {
                self.expr(value)?;
                self.pattern(pattern)?;
            }
            ExprKind::Checked {
                value,
                annotation,
                annotation_span,
            }
            | ExprKind::TypeTest {
                value,
                annotation,
                annotation_span,
                ..
            } => {
                self.expr(value)?;
                self.annotation(annotation, *annotation_span)?;
            }
            ExprKind::Binary { op, left, right } => {
                self.bitwise_operator(op, expr.span)?;
                self.expr(left)?;
                self.expr(right)?;
            }
            ExprKind::Call { function, args } => {
                self.expr(function)?;
                for a in args {
                    self.expr(&a.value)?;
                }
            }
            ExprKind::Method {
                receiver,
                name,
                args,
            } => {
                if !self.native_member(receiver, name, expr.span)? {
                    if !self.imported_member(receiver, name, expr.span)?
                        && !METHODS.contains(&name.as_str())
                        && !VALUE_PROPERTIES.contains(&name.as_str())
                    {
                        return Err(Diagnostic::new(
                            expr.span,
                            format!("method {name} is not implemented by the Rust backend yet"),
                        ));
                    }
                    self.expr(receiver)?;
                }
                for a in args {
                    self.expr(&a.value)?;
                }
            }
            ExprKind::Index { receiver, index } => {
                self.expr(receiver)?;
                self.expr(index)?;
            }
            ExprKind::Function {
                params,
                rest,
                result,
                body,
            } => self.function(params, rest, result, body)?,
            ExprKind::Block(body) => self.block(body, &[], false)?,
            ExprKind::For {
                bindings,
                guards,
                body,
                reducer,
            } => {
                if matches!(reducer, ForReducer::Sum | ForReducer::Product)
                    && self
                        .scopes
                        .iter()
                        .rev()
                        .any(|scope| scope.contains_key("math"))
                {
                    return Err(Diagnostic::new(
                        expr.span,
                        "numeric reducers require the unshadowed built-in math prefix",
                    ));
                }
                if let ForReducer::Fold { initial, pattern } = reducer {
                    self.pattern(pattern)?;
                    self.expr(initial)?;
                }
                // Both the initializer and every sequence are outside the
                // iteration/accumulator scope.
                for binding in bindings {
                    self.pattern(&binding.pattern)?;
                    self.expr(&binding.sequence)?;
                }
                let mut scope = HashMap::new();
                let fold_names = match reducer {
                    ForReducer::Fold { pattern, .. } => pattern.bindings(),
                    _ => vec![],
                };
                for names in
                    std::iter::once(fold_names).chain(bindings.iter().map(|b| b.pattern.bindings()))
                {
                    for (name, mutable, span) in names {
                        if scope
                            .insert(
                                name.to_owned(),
                                Binding {
                                    mutable,
                                    module: false,
                                },
                            )
                            .is_some()
                        {
                            return Err(Diagnostic::new(
                                span,
                                format!("duplicate for binding {name}"),
                            ));
                        }
                    }
                }
                self.scopes.push(scope);
                for guard in guards {
                    self.expr(&guard.condition)?;
                }
                self.block(body, &[], false)?;
                self.scopes.pop();
            }
            ExprKind::Match {
                target,
                clauses,
                otherwise,
            } => {
                self.expr(target)?;
                for (pattern, body) in clauses {
                    self.pattern(pattern)?;
                    let mut scope = HashMap::new();
                    for (name, mutable, span) in pattern.bindings() {
                        if scope
                            .insert(
                                name.to_owned(),
                                Binding {
                                    mutable,
                                    module: false,
                                },
                            )
                            .is_some()
                        {
                            return Err(Diagnostic::new(
                                span,
                                format!("duplicate match binding {name}"),
                            ));
                        }
                    }
                    // Clause bindings surround the body, whose own definitions
                    // can shadow them. No names leak to another clause.
                    self.scopes.push(scope);
                    self.block(body, &[], false)?;
                    self.scopes.pop();
                }
                if let Some(body) = otherwise {
                    self.block(body, &[], false)?;
                }
            }
            ExprKind::Cond { clauses, otherwise } => {
                for (test, body) in clauses {
                    self.expr(test)?;
                    self.block(body, &[], false)?;
                }
                if let Some(body) = otherwise {
                    self.block(body, &[], false)?;
                }
            }
            ExprKind::If { condition, yes, no } => {
                self.expr(condition)?;
                self.block(yes, &[], false)?;
                self.block(no, &[], false)?;
            }
            _ => {}
        }
        self.depth -= 1;
        Ok(())
    }
}

// Compiler descriptors enclose every binary node, so only an operator at the
// outermost level separates its two already-canonical child descriptors.
fn annotation_binary_parts(annotation: &str) -> Option<(&str, &str, bool)> {
    let inner = annotation.strip_prefix('(')?.strip_suffix(')')?;
    let mut depth = 0_i32;
    for (i, ch) in inner.char_indices() {
        match ch {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            '&' | '|' if depth == 0 => {
                let and = ch == '&';
                if inner[i..].starts_with(if and { "&&" } else { "||" }) {
                    return Some((&inner[..i], &inner[i + 2..], and));
                }
            }
            _ => {}
        }
    }
    None
}
