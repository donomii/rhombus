# Rust-native Rhombus backend

An independent implementation in Rust, developed alongside the existing Racket
implementation. This is the first frontend increment, **not a complete Rhombus
implementation**. It does not invoke Racket, Scheme, or an existing Rhombus
expander. The original implementation stays available as a reference and for
existing users.

## Frontend

Requires Rust 1.85 or later. From this directory:

```sh
cargo test --workspace --offline
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --offline -- -D warnings
```

`rhombus-rust-frontend::check(source)` returns a source-located AST or a diagnostic.
The reader supports an explicit, bounded subset of Shrubbery layout. The parser
uses the built-in Rhombus operator precedences; the resolver checks definitions,
parameters, lexical scope, and mutable assignment. No third-party dependencies
are used in this frontend.

Currently parsed: optional `#lang rhombus`; decimal, hexadecimal, octal and binary
numbers; strings; `#true`, `#false`, `#void`; lists; indexing and selected method
calls; arithmetic and comparison operators; short-circuit operators; `def` and
`def mutable`; assignment; named/anonymous positional functions; inline and
indented blocks; inline and vertically aligned `if` alternatives; and single
`check actual ~is expected` statements. LF/CRLF, `//` comments, nested `/* */`
comments, and Unicode identifiers/string contents have dedicated tests.

This frontend deliberately rejects unsupported forms. It does not implement the
full Shrubbery grammar, identifier escapes, syntax objects, hygienic macros,
custom operators, annotations, binding patterns, repetitions, module imports,
classes/interfaces, keyword/optional arguments, exceptions, or the standard
library. Multiline blocks inside delimiters are also not implemented. A successful
parse establishes membership in the current subset, not full Rhombus compatibility.

## Architecture and next increments

1. **Frontend** (this increment): source spans, lexer/layout, AST, parser and
   lexical resolver.
2. **Native compilation**: lower checked AST to Rust and compile native executables
   with a Rust runtime; exact integers/rationals, values, functions and core I/O.
3. **Reader/expander**: a faithful Shrubbery tree, source preservation, binding
   spaces, syntax objects, hygienic expansion and extensible precedence.
4. **Core language**: binding/annotation protocols, repetitions, module graph,
   classes/interfaces and control forms.
5. **Runtime and libraries**: garbage collection, tail calls, threads/events,
   exceptions, ports, collections, Unicode operations and package interoperability.
6. **Compatibility**: port existing tests and use optional differential tests
   against the public reference implementation; the Rust compiler and compiled
   programs must run with no Racket installation.

The restricted AST is an initial native path, not a replacement for the future
expander. Keep unsupported syntax explicit rather than assigning it conflicting
semantics. Track coverage and remaining gaps in reviewable PRs.

## Public references and licensing

The specification sources are the public files in this repository, especially
[`shrubbery-lib/shrubbery/parse.rkt`](../shrubbery-lib/shrubbery/parse.rkt),
[`rhombus/rhombus/scribblings/guide/function.scrbl`](../rhombus/rhombus/scribblings/guide/function.scrbl),
[`rhombus/rhombus/tests/arithmetic.rhm`](../rhombus/rhombus/tests/arithmetic.rhm),
and the [public Rhombus reference](https://docs.racket-lang.org/rhombus-reference/).
The new Rust code is original code under the repository's MIT OR Apache-2.0
license. Private or unpublished third-party works are not technical inputs.
