//! An independent, deliberately bounded Rhombus frontend.
//!
//! This is not yet a complete Shrubbery reader or Rhombus expander. Unsupported
//! forms fail explicitly instead of being forwarded to the Racket implementation.

pub mod ast;
pub mod diagnostic;
pub mod lexer;
pub mod parser;
pub mod resolve;

use ast::Program;
use diagnostic::Diagnostic;

/// Parse and resolve a program in the currently supported native subset.
pub fn check(source: &str) -> Result<Program, Diagnostic> {
    let program = parser::parse(lexer::lex(source)?)?;
    resolve::resolve(&program)?;
    Ok(program)
}
