//! Direct AST-to-Rust lowering. The generated program contains compiled
//! expressions and native functions, not an AST interpreter or Scheme bridge.
pub mod build;
pub mod codegen;
pub mod modules;

use rhombus_rust_frontend::diagnostic::Diagnostic;

pub fn emit_rust(source: &str, filename: &str) -> Result<String, Diagnostic> {
    let program = rhombus_rust_frontend::check(source)?;
    if let Some(stmt) = program
        .body
        .iter()
        .find(|s| matches!(s.kind, rhombus_rust_frontend::ast::StmtKind::Import(_)))
    {
        return Err(Diagnostic::new(stmt.span, "file imports require compile_file so paths can be resolved relative to the source file"));
    }
    Ok(codegen::generate(&program, filename))
}

pub fn compile_file(file: &std::path::Path) -> Result<String, String> {
    Ok(codegen::generate_graph(&modules::load(file)?))
}
