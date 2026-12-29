//! Load a closed graph of local Rhombus files at compile time.
use rhombus_rust_frontend::{
    ast::{Program, StmtKind},
    diagnostic::Diagnostic,
};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

pub struct Unit {
    pub file: PathBuf,
    pub program: Program,
    pub imports: HashMap<String, usize>,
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
        self.active.pop();
        let id = self.units.len();
        self.done.insert(file.clone(), id);
        self.units.push(Unit {
            file,
            program,
            imports,
        });
        Ok(id)
    }
}
