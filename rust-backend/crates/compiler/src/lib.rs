//! Direct AST-to-Rust lowering. The generated program contains compiled
//! expressions and native functions, not an AST interpreter or Scheme bridge.
pub mod build;
pub mod codegen;

use rhombus_rust_frontend::diagnostic::Diagnostic;

pub fn emit_rust(source: &str, filename: &str) -> Result<String, Diagnostic> {
    let program = rhombus_rust_frontend::check(source)?;
    Ok(codegen::generate(&program, filename))
}
