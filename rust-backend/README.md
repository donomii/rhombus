# Rust-native Rhombus backend

An independent implementation in Rust, developed alongside the existing Racket
implementation. It compiles a tested initial language subset to native executables
through generated Rust. **It is not a complete Rhombus implementation.** The
compiler, frontend and runtime do not invoke Racket, Scheme, or an existing
Rhombus expander. The original implementation is used only in optional development
comparison tests.

## Build and try it

Requires Rust/Cargo 1.85 or later and the platform's normal native linker.
From this directory:

```sh
cargo build --workspace --locked
cargo run -p rhombus-rust-compiler -- check examples/core.rhm
cargo run -p rhombus-rust-compiler -- build examples/factorial.rhm -o factorial --offline
./factorial
# 815915283247897734345611269596115894272000000000
```

The first workspace build downloads the public `rust-num` dependencies. Once
cached, both the compiler and native-program build work offline. Generated native
executables require the platform's normal system libraries; they require neither
Rust/Cargo nor Racket at execution time. Native end-to-end tests execute with an
empty compiler/runtime search path.

Commands:

* `rhombusc check FILE.rhm`: parse and resolve the supported subset.
* `rhombusc emit-rust FILE.rhm [-o NEW_FILE.rs]`: inspect generated Rust source.
* `rhombusc emit-project FILE.rhm -o NEW_DIRECTORY`: export a self-contained
  Cargo project including runtime source, lockfile and dependency license notices.
  Run `cargo build --release --locked --offline` in that directory to build it.
* `rhombusc build FILE.rhm -o NEW_EXECUTABLE [--offline]`: build a native executable
  using Cargo/rustc. The compiler embeds the runtime's Rust source, so the installed
  compiler does not need to find the source checkout again.

Output paths must be fresh. Existing files/directories are preserved. All build
subprocesses use structured arguments, without a shell. Binary builds use a
temporary generated project and clean it afterward. `emit-project` retains the
generated project for inspection. Include the dependency license notices with
distributed executables; see [THIRD_PARTY.md](THIRD_PARTY.md).

## Current runtime coverage

* Arbitrary-precision exact integers and rational arithmetic through `rust-num`;
  floating-point numbers, arithmetic, integer division/remainder/modulo, numeric
  comparisons and exactness-aware equality. Mixed comparisons do not round the
  exact integer to a float before comparing.
* Strings and Unicode scalar indexing/length; immutable lists, indexing and
  `length`, `get`, `set`, `add`, `reverse`, `map` methods; `++` and `+&`.
* Lexical definitions, mutable bindings, closures, positional arguments, direct
  and mutual recursion; initialization checks and runtime arity checks.
* `if`, short-circuit `&&`/`||`, blocks, `print`, `println`, `to_string`, `List`,
  `error`, and `check actual ~is expected`. Module expression results are printed
  in expression mode, with void results suppressed.
* Source file/line/column diagnostics and nonzero exit status for errors.

The implementation lowers expressions and function bodies directly to Rust.
Compiled programs do not contain an AST interpreter. Values and environments
are dynamic Rust data structures; this is not yet a typed/optimized IR pipeline.

Important limits: environments live in a process-owned arena and are not yet
garbage-collected; calls are limited to depth 256 until tail-call support exists;
exact exponents are bounded to absolute value 1,000,000; exact fractional
exponentiation and complex numbers are not implemented. Number/string printing is
an initial printer rather than the complete Rhombus pretty printer. Most standard
libraries and the language extension system remain to be ported.

## Frontend

After the initial build, run all tests without network access:

```sh
cargo test --workspace --locked --offline
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
```

`rhombus-rust-frontend::check(source)` returns a source-located AST or a diagnostic.
The reader supports an explicit, bounded subset of Shrubbery layout. The parser
uses the built-in Rhombus operator precedences; the resolver checks definitions,
parameters, lexical scope, and mutable assignment. No third-party dependencies
are used in this frontend.

Currently parsed: optional `#lang rhombus`; decimal, hexadecimal, octal and binary
numbers, rational and signed numeric literals; strings; `#true`, `#false`, `#void`; lists; indexing and selected method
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
2. **Native compilation** (initial subset implemented): lower checked AST to Rust and compile native executables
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

## Optional public-reference comparison

The regular suite requires only Rust. For development, a separate ignored test
can compare all example programs against a Racket installation with the public
Rhombus packages installed:

```sh
RHOMBUS_REFERENCE_RACKET=/path/to/racket cargo test -p rhombus-rust-compiler \
  --test reference --locked --offline -- --ignored
```

This environment variable is used only by the optional test, never by the
compiler, generated project, native build or compiled executable.

## Public references and licensing

The specification sources are the public files in this repository, especially
[`shrubbery-lib/shrubbery/parse.rkt`](../shrubbery-lib/shrubbery/parse.rkt),
[`rhombus/rhombus/scribblings/guide/function.scrbl`](../rhombus/rhombus/scribblings/guide/function.scrbl),
[`rhombus/rhombus/tests/arithmetic.rhm`](../rhombus/rhombus/tests/arithmetic.rhm),
and the [public Rhombus reference](https://docs.racket-lang.org/rhombus-reference/).
The new Rust code is original code under the repository's MIT OR Apache-2.0
license. Private or unpublished third-party works are not technical inputs.
