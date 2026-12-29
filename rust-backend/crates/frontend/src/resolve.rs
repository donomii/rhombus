use crate::ast::*;
use crate::diagnostic::{Diagnostic, Span};
use std::collections::HashMap;

pub const BUILTINS: &[&str] = &["print", "println", "to_string", "List", "error"];
pub const METHODS: &[&str] = &["length", "get", "set", "add", "reverse", "map", "to_string"];

pub fn resolve(program: &Program) -> Result<(), Diagnostic> {
    Resolver {
        scopes: vec![],
        depth: 0,
    }
    .block(&program.body, &[])
}

struct Resolver {
    scopes: Vec<HashMap<String, bool>>,
    depth: usize,
}

impl Resolver {
    fn block(&mut self, body: &Block, params: &[(String, Span)]) -> Result<(), Diagnostic> {
        if self.depth >= 128 {
            return Err(Diagnostic::new(
                body.first().map_or(Span::default(), |s| s.span),
                "scope nesting exceeds the current limit (128)",
            ));
        }
        self.depth += 1;
        let mut scope = HashMap::new();
        for (name, span) in params {
            if scope.insert(name.clone(), false).is_some() {
                return Err(Diagnostic::new(
                    *span,
                    format!("duplicate parameter {name}"),
                ));
            }
        }
        for stmt in body {
            if let StmtKind::Define { name, mutable, .. } = &stmt.kind {
                if scope.insert(name.clone(), *mutable).is_some() {
                    return Err(Diagnostic::new(
                        stmt.span,
                        format!("duplicate definition {name}"),
                    ));
                }
            }
        }
        self.scopes.push(scope);
        for stmt in body {
            match &stmt.kind {
                StmtKind::Define { value, .. } | StmtKind::Expr(value) => self.expr(value)?,
                StmtKind::Assign { name, value } => {
                    if !self.lookup(name, stmt.span)? {
                        return Err(Diagnostic::new(
                            stmt.span,
                            format!("cannot assign to immutable binding {name}"),
                        ));
                    }
                    self.expr(value)?;
                }
                StmtKind::Check { actual, expected } => {
                    self.expr(actual)?;
                    self.expr(expected)?;
                }
            }
        }
        self.scopes.pop();
        self.depth -= 1;
        Ok(())
    }
    fn lookup(&self, name: &str, span: Span) -> Result<bool, Diagnostic> {
        for scope in self.scopes.iter().rev() {
            if let Some(mutable) = scope.get(name) {
                return Ok(*mutable);
            }
        }
        if BUILTINS.contains(&name) {
            return Ok(false);
        }
        Err(Diagnostic::new(span, format!("unbound identifier {name}")))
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
            ExprKind::Name(name) => {
                self.lookup(name, expr.span)?;
            }
            ExprKind::List(xs) => {
                for x in xs {
                    self.expr(x)?;
                }
            }
            ExprKind::Unary { value, .. } => self.expr(value)?,
            ExprKind::Binary { left, right, .. } => {
                self.expr(left)?;
                self.expr(right)?;
            }
            ExprKind::Call { function, args } => {
                self.expr(function)?;
                for a in args {
                    self.expr(a)?;
                }
            }
            ExprKind::Method {
                receiver,
                name,
                args,
            } => {
                if !METHODS.contains(&name.as_str()) {
                    return Err(Diagnostic::new(
                        expr.span,
                        format!("method {name} is not implemented by the Rust backend yet"),
                    ));
                }
                self.expr(receiver)?;
                for a in args {
                    self.expr(a)?;
                }
            }
            ExprKind::Index { receiver, index } => {
                self.expr(receiver)?;
                self.expr(index)?;
            }
            ExprKind::Function { params, body } => self.block(body, params)?,
            ExprKind::Block(body) => self.block(body, &[])?,
            ExprKind::If { condition, yes, no } => {
                self.expr(condition)?;
                self.block(yes, &[])?;
                self.block(no, &[])?;
            }
            _ => {}
        }
        self.depth -= 1;
        Ok(())
    }
}
