//! Load a closed graph of local Rhombus files at compile time.
use rhombus_rust_frontend::{
    ast::{Program, StmtKind},
    diagnostic::{Diagnostic, Span},
    resolve::resolve_with_member_check,
};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

pub struct Unit {
    pub file: PathBuf,
    pub program: Program,
    pub imports: HashMap<String, usize>,
    pub exports: HashMap<String, Export>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Export {
    /// An ordinary binding; its runtime value is not statically inferred.
    Value,
    /// A directly exported import prefix, including further prefix re-exports.
    Module(usize),
}

/// Units are in dependency order. Every canonical file occurs exactly once.
pub struct Graph {
    pub units: Vec<Unit>,
}

pub fn load(file: &Path) -> Result<Graph, String> {
    let file = fs::canonicalize(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let mut loader = Loader {
        units: vec![],
        done: HashMap::new(),
        active: vec![],
    };
    loader.visit(file)?;
    Ok(Graph {
        units: loader.units,
    })
}

struct Loader {
    units: Vec<Unit>,
    done: HashMap<PathBuf, usize>,
    active: Vec<PathBuf>,
}

impl Loader {
    fn visit(&mut self, file: PathBuf) -> Result<usize, String> {
        if let Some(id) = self.done.get(&file) {
            return Ok(*id);
        }
        if self.active.len() >= 64 || self.units.len() + self.active.len() >= 1024 {
            return Err(format!(
                "{}: module graph exceeds the current limit (64 levels, 1024 files)",
                file.display()
            ));
        }
        let source = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        let program = rhombus_rust_frontend::check(&source)
            .map_err(|e| e.render(&file.to_string_lossy(), &source))?;
        self.active.push(file.clone());
        let mut imports = HashMap::new();
        for stmt in &program.body {
            if let StmtKind::Import(clauses) = &stmt.kind {
                for clause in clauses {
                    let diagnostic = |message: String| {
                        Diagnostic::new(clause.span, message)
                            .render(&file.to_string_lossy(), &source)
                    };
                    let requested = Path::new(&clause.path);
                    if requested.extension().is_none_or(|s| s != "rhm") {
                        return Err(diagnostic("only local .rhm imports are supported; Scheme and package imports are not implemented".into()));
                    }
                    let path = fs::canonicalize(file.parent().unwrap().join(requested))
                        .map_err(|e| diagnostic(format!("cannot import {}: {e}", clause.path)))?;
                    if let Some(start) = self.active.iter().position(|p| p == &path) {
                        let chain = self.active[start..]
                            .iter()
                            .chain(std::iter::once(&path))
                            .map(|p| p.display().to_string())
                            .collect::<Vec<_>>()
                            .join(" -> ");
                        return Err(diagnostic(format!(
                            "cyclic file imports are not supported: {chain}"
                        )));
                    }
                    imports.insert(clause.alias.clone(), self.visit(path)?);
                }
            }
        }
        // Dependencies have already been loaded and linked. Reuse the lexical
        // resolver so local bindings can shadow import aliases correctly.
        resolve_with_member_check(&program, &|path, span| {
            check_member(&self.units, &imports, path, span)
        })
        .map_err(|e| e.render(&file.to_string_lossy(), &source))?;
        let mut exports = HashMap::new();
        let mut sequential = HashSet::new();
        for stmt in &program.body {
            match &stmt.kind {
                StmtKind::Let { pattern, .. } => {
                    for (name, _, _) in pattern.bindings() {
                        sequential.insert(name.to_owned());
                    }
                }
                StmtKind::Export(names) => {
                    for (name, _) in names {
                        let export = if sequential.contains(name) {
                            Export::Value
                        } else {
                            imports
                                .get(name)
                                .map_or(Export::Value, |id| Export::Module(*id))
                        };
                        exports.insert(name.clone(), export);
                    }
                }
                _ => {}
            }
        }
        self.active.pop();
        let id = self.units.len();
        self.done.insert(file.clone(), id);
        self.units.push(Unit {
            file,
            program,
            imports,
            exports,
        });
        Ok(id)
    }
}

/// Follow only statically known namespaces. Once a path reaches an ordinary
/// exported binding, further operations belong to the existing dynamic runtime.
fn check_member(
    units: &[Unit],
    imports: &HashMap<String, usize>,
    path: &[&str],
    span: Span,
) -> Result<(), Diagnostic> {
    let Some(mut id) = path.first().and_then(|root| imports.get(*root)).copied() else {
        return Err(Diagnostic::new(span, "unknown imported module prefix"));
    };
    for (position, name) in path.iter().enumerate().skip(1) {
        match units[id].exports.get(*name) {
            Some(Export::Module(next)) => id = *next,
            Some(Export::Value) => return Ok(()),
            None => {
                return Err(Diagnostic::new(
                    span,
                    format!(
                        "module does not export {name} (prefix {})",
                        path[..position].join(".")
                    ),
                ))
            }
        }
    }
    Ok(())
}
