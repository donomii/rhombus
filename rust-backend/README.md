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
cargo run -p rhombus-rust-compiler -- run examples/core.rhm --offline
# native core checks passed
cargo run -p rhombus-rust-compiler -- build examples/factorial.rhm -o factorial --offline
./factorial
# 815915283247897734345611269596115894272000000000
```

The first workspace build downloads the public `rust-num` and
`unicode-normalization`, `unicode-segmentation`, `unicode-general-category` and
`unicode-case-mapping`
dependencies, including `tinyvec`. Once cached, both the
compiler and native-program build work offline. Generated native
executables require the platform's normal system libraries; they require neither
Rust/Cargo nor Racket at execution time. Native end-to-end tests execute with an
empty compiler/runtime search path.

Commands:

* `rhombusc check FILE.rhm`: load local dependencies and check syntax and lexical
  bindings throughout the graph. Qualified members of known imported/re-exported
  prefixes are checked against the graph's exports before code generation.
* `rhombusc emit-rust FILE.rhm [-o NEW_FILE.rs]`: inspect generated Rust source.
* `rhombusc emit-project FILE.rhm -o NEW_DIRECTORY`: export a self-contained
  Cargo project including runtime source, lockfile and dependency license notices.
  Run `cargo build --release --locked --offline` in that directory to build it.
* `rhombusc build FILE.rhm -o NEW_EXECUTABLE [--offline]`: build a native executable
  using Cargo/rustc. The compiler embeds the runtime's Rust source, so the installed
  compiler does not need to find the source checkout again.
* `rhombusc run FILE.rhm [--offline]`: check the module graph, build a temporary
  native executable, then execute it. This rebuilds on every invocation and
  requires Cargo/rustc and the native linker, just like `build`. It does not
  interpret the source or invoke Scheme/Racket.

`run` inherits the caller's standard streams, environment and working directory,
using Rust's public [Command::status API](https://doc.rust-lang.org/std/process/struct.Command.html#method.status).
Normal child exit codes are propagated; language errors keep their original
diagnostics and prior output without an extra launcher error. A child terminated
without an exit code, such as by a signal on Unix, is reported as a failure with
launcher exit code 1. The launcher does not install signal-forwarding handlers.
No `-o` path, extra program arguments, or `--` argument forwarding are accepted.
Temporary projects and executables are removed on normal completion and reported
errors, including native failures. Cleanup is best-effort; abrupt termination of
the launcher can leave temporary files behind.

Output paths must be fresh. Existing files/directories are preserved. All build
subprocesses use structured arguments, without a shell. Binary builds use a
temporary generated project and clean it afterward. `emit-project` retains the
generated project for inspection. Include the dependency license notices with
distributed executables; see [THIRD_PARTY.md](THIRD_PARTY.md).

## Current runtime coverage

* Arbitrary-precision exact integers and rational arithmetic through `rust-num`;
  floating-point numbers (including `#inf`, `#neginf`, and `#nan` literals), arithmetic, integer division/remainder/modulo, numeric
  comparisons and exactness-aware equality. Mixed comparisons do not round the
  exact integer to a float before comparing. Native `math.min`/`math.max` and `math.sum`/`math.product`
  functions, real `math.log` with an optional base, real `math.exp` and the numeric `math.pi` constant, real square roots through `math.sqrt`, real trigonometry through
  `math.sin`/`math.cos`/`math.tan` and real inverse trigonometry through
  `math.asin`/`math.acos`/`math.atan`, rational `math.gcd`/`math.lcm`
  and `math.numerator`/`math.denominator`,
  exact-integer `bits.length`/`bits.field`, and `Char.from_int` are available as
  qualified calls and function values.
* Primitive `is_a`/`!is_a` type tests, including exact/inexact numeric classes,
  truthiness and the supported collection/function/value types. Expression-level
  `value :: Annotation` checks, immutable `def`/`let` binding checks, positional
  parameter checks, and single-value function result annotations preserve the
  original value or report a source-located error.
* Unicode character classifications, scalar-to-integer conversion and UTF-8
  lengths, with receiver methods and first-class `Char` namespace functions.
* Distinct symbol and keyword values (`#'name`, `#'~name`), native conversions,
  literal patterns, name equality and Unicode ordering within each value kind.
* Function-style `map`/`for_each` over one or more equal-length lists, with
  qualified `Function.map`/`Function.for_each` functions and receiver-style calls.
  First-class `Function.pass`, `Function.count`, and `Function.black_box` utilities
  support positional calls and splices.
* Strings with Unicode scalar ordering, indexing/length, `substring`, signed `slice`,
  `find`, `contains`, `starts_with`, `ends_with`, `split`, `trim`, variadic `append`, and
  `utf8_length`, `grapheme_count` and `grapheme_span` methods.
* Immutable lists with ordered construction splices (`[1, & xs, 4, & ys]`),
  indexing and
  `length`, `get`, `set`, `add`, `reverse`, `map`, `find`, `find_index`, `for_each`, `to_sequence`,
  `insert`, `delete`, `append`,
  `take`, `take_last`, `drop`, `drop_last`, `sublist`, `slice` methods; `++` and `+&`.
* Lexical definitions and sequential `let` bindings with identifier, discard,
  character literals, scalar literal and nested list patterns (including mutable leaves and a final rest pattern); closures,
  required and trailing optional positional parameter patterns (`= default`),
  list-rest parameter patterns (`& pattern`), ordered
  positional call splicing (`f(& xs, middle, & ys)`), direct and mutual recursion;
  initialization checks and runtime arity checks. Tail calls
  in function bodies, blocks, `if` branches and short-circuit right operands run
  without growing the Rust call stack, including higher-order and module calls.
* Ascending exact-integer ranges (`start..end`, `start..=end`, `start ..`),
  `contains`, `is_empty`, `to_list`, `to_sequence` and `step_by`, plus
  list/call range splices and range-based `substring`/`sublist`; lazy parenthesized `for` loops over lists, strings and ranges,
  parallel iteration, `for List` comprehensions, `any`/`all` short-circuit reducers, `math.sum`/`math.product` numeric reducers,
  single-value `fold`/`values` accumulation, and prefix `keep_when`, `skip_when`,
  `break_when`, `final_when` clauses.
* Ordered `match` with scoped pattern bindings and optional `~else`; `if`,
  `cond`, `when`, `unless`, short-circuit `&&`/`||`, blocks, `print`,
  `println`, `to_string`, `List`,
  `error`, `check actual ~is expected`, and primitive `check actual ~is_a Annotation`.
  Module expression results are printed
  in expression mode, with void results suppressed.
* Local file imports with default prefixes or `as`, plain-name exports, qualified
  member access/calls, and re-exported module prefixes. Shared dependencies are
  instantiated once, and exported mutable bindings remain live.
* Source file/line/column diagnostics and nonzero exit status for errors.

The implementation lowers expressions and function bodies directly to Rust.
Compiled programs do not contain an AST interpreter. Values and environments
are dynamic Rust data structures; this is not yet a typed/optimized IR pipeline.

Important limits: environments live in a process-owned arena and are not yet
garbage-collected; non-tail calls are limited to depth 256;
general exact exponents are bounded to absolute value 1,000,000; constant
zero/one identities are handled directly. General exact fractional
exponentiation and complex numbers are not implemented. Number/string printing is
an initial printer rather than the complete Rhombus pretty printer. Most standard
libraries and the language extension system remain to be ported.

## Sequential bindings

```rhombus
let value = 1
fun original(): value
let value = value + 1
check original() ~is 1
check value ~is 2
```

`let name = expression` and `let mutable name = expression` introduce a binding
only after evaluating the initializer. A colon followed by an indented block can
supply the value instead. Later statements can repeat a `let` name; earlier
closures and initializer closures retain the lexical bindings visible where they
were created. Local bindings do not escape their body. Parameters and outer
bindings can be shadowed, and assignment requires the selected binding to be
mutable. A local body cannot end with `let`; a final expression supplies its
result. Module bodies may end with a binding.

`def` names remain mutually visible throughout their body, with runtime checks
for access before initialization. Definitions with different names can appear
between sequential bindings, and each initializer captures its source position's
`let` scope. Binding the same name with both `def` and `let` in one body is
rejected. Each export retains the binding visible at that export statement,
even when a later `let` repeats its name; exported mutable bindings remain live.

Sequential bindings accept the pattern subset described below. An initializer
produces one value; outer primitive checks on immutable patterns are supported
as described under checked immutable bindings. Multiple values remain unsupported.
The implementation uses the existing native value-binding model, not Rhombus's full
binding-space protocol. Each sequential pattern that binds names allocates one
arena environment; reclamation remains a runtime gap. See `examples/let.rhm` for
closures, defaults, mutation, exports and 10,000 tail transfers.

## Definition binding patterns

```rhombus
def [first, [mutable second, _], & tail] = [1, [2, 99], 3, 4]
second := second + 1
check [first, second, tail] ~is [1, 3, [3, 4]]
let [left, right] = [1, 2]
let [left, right] = [right, left]
check [left, right] ~is [2, 1]
```

`def` and `let` accept identifier bindings, `mutable identifier`, `_` discards,
number/string/character/boolean/void literal patterns, and nested bracket list patterns. A list pattern without a rest requires exactly
as many elements as its fixed subpatterns. One final `& pattern` matches the
remaining suffix as a list, including an empty suffix. The rest pattern can
itself be a list pattern, name, mutable name or discard. `[]` matches only an
empty list. Optional trailing commas are accepted.

The initializer is evaluated once. Native code checks every nested list shape
before initializing any of the pattern's names. Type and length mismatches report
language errors at the failing pattern's opening bracket; initializer failures
retain their own expression locations. Discards create no bindings and still
evaluate their initializer and check enclosing list shapes. Duplicate names
within a pattern are rejected, while repeated discards are allowed. Source lists
remain unchanged, and rest extraction currently copies the suffix.

All `def` pattern names are visible throughout their body, with access before
initialization checked at runtime. All `let` pattern names become visible
together after the initializer, so a swap can refer to the preceding bindings.
Mutable names retain their selected lexical binding across closures and exports.
Nested list checks lower directly to Rust calls; there is no pattern AST
interpreter in a compiled executable. `examples/binding-patterns.rhm` exercises
these rules, live module exports and native tail recursion through destructuring.

The same pattern subset is available for positional function parameters, as
described below. Immutable `def`/`let` patterns and ordinary parameters additionally
accept an outer primitive annotation, as described in their checked-binding
sections. Nested annotations, checked mutable patterns, named `List[...]` patterns,
multiple or non-final rest patterns, repetition bindings, multiple values and
extensible binding operators remain unsupported. Pattern nesting is limited to 128 levels.
The full Rhombus binding-space and static-information protocols remain gaps.

## Ordered matching and literal patterns

```rhombus
fun unwrap(result):
  match result
  | ["ok", value]: value
  | ["error", message, & _]: message
  | ~else: #false
check unwrap(["ok", 9]) ~is 9
check unwrap(["error", "bad", 1, 2]) ~is "bad"
```

`match target` evaluates the target once, tries clauses in source order and runs
only the first matching body. A final `~else: body` or `~else expression` provides
a default. Without a match or default, execution reports a source-located
language error at `match`, independently of any shadowing of the `error` builtin.
Failed list shapes or literal comparisons continue to the next clause; they do
not initialize bindings or execute a body. Once selected, a body's errors
propagate instead of falling through to another clause.

The current patterns are names, mutable names, `_`, scalar literals and nested
bracket lists with one final rest subpattern. Supported literals are numbers,
strings, `Char"…"` characters, booleans and `#void`. They use ordinary `==` equality: exact and inexact
numbers remain distinct, as do positive and negative floating-point zero. String
matching compares the original contents without Unicode normalization. Literal
patterns bind no names and also work in `def`, `let` and positional parameters;
a mismatch in those required-binding contexts reports an error at the literal.

Clause bindings surround the selected body's own scope. Names can repeat in
different clauses but not within one pattern. A body `def` can shadow a pattern
name, with normal forward visibility and initialization checks; a body `let` can
refer to the pattern binding before introducing its shadow. Mutable pattern
bindings and escaping closures retain their lexical environments. Names never
leak into another clause or outside the expression. All bodies are checked for
bindings and known imported exports, including unreachable bodies.

Selected bodies inherit tail position, including calls through nested matches
and imported functions. Native code lowers patterns to Rust shape checks and
literal comparisons; it contains no pattern AST interpreter. Failed attempts
allocate no lexical environments, though probing list shapes currently copies
vectors/suffixes. Selected environments still live in the process arena.
`examples/match.rhm` covers ordering, scope, equality, literal bindings, defaults,
exported functions and 20,000 tail transfers.

The bounded reader accepts inline or vertically aligned `| pattern: body`
clauses, up to 64 patterns plus an optional final `~else`. As with `cond`, use
parentheses or explicit blocks to disambiguate nested alternatives. Colon headers
and `~arity` declarations, multiple target values, binding guards (`when`/`unless`),
annotations, syntax-object patterns and extensible binding operators remain
unsupported. This is an initial matching subset, without exhaustiveness analysis.

## List and range iteration and comprehensions

```rhombus
for (word in ["hello", "world"]):
  println(word)
def pairs = for List (n in [1, 2, 3], word in ["one", "two"]):
  [n, word]
check pairs ~is [[1, "one"], [2, "two"]]
```

`for (pattern in sequence, ...)` evaluates and validates its sequences
once, from left to right, before iteration. All sequences see the surrounding
scope, without any of the new pattern bindings. Parallel iteration stops at the
shortest sequence; an empty sequence skips all bodies, but does not skip evaluating or
validating the other sequences. An invalid earlier sequence stops before later
sequence expressions. The retained immutable lists share their original storage;
reassigning an outer source variable during the body does not change iteration.

Each iteration requires every element to match its pattern, using the same
identifier, mutable, discard, scalar literal and nested list/rest patterns as
`def`. Mismatches report an error at the failing pattern instead of filtering
out that element. Duplicate names within or across parallel patterns are errors.
Bindings are fresh per iteration, so escaping closures retain separate values
and mutable cells. They surround the body's own definition/`let` scope and do
not escape the loop. Known imported exports and lexical references are checked
in all sequence expressions and bodies, including bodies skipped by empty sequences.

Plain `for` discards all body results and returns `#void`; its body may end in
a definition. `for List` requires a final expression and collects one value per
iteration, including void values, in a new list. Explicitly nested loops provide
nested iteration and comprehensions.
Calls in a loop body are not tail calls because the iteration must resume;
function bodies defined inside a loop and calls after a loop retain the usual
tail-call behavior.

Generated code uses Rust loops, shared list/string storage and lazy string/range cursors, without a sequence AST
interpreter. Iteration bindings and body environments still use the process
arena and are not reclaimed; iteration therefore does not provide bounded
memory use. `examples/for.rhm` covers effects, parallel stopping, scope, captures,
modules, 32,768 iterations and 10,000 subsequent tail transfers.

This initial subset requires one to 64 parenthesized parallel bindings, with an
optional trailing comma. Immutable lists, strings, bounded/unbounded ascending integer ranges,
string/range `to_sequence()` values and range `step_by(step)` values are accepted
as sequences. Arrays, maps, sets, generic sequence protocols, colon binding headers,
body-level `each` clauses, guards interleaved with body statements, `keep_let`, `~into`,
multiple-valued elements and reducers other than `List`, `any`, `all`, `math.sum`, `math.product`, and the
single-value `fold`/`values` subset described below remain unsupported.
Ordinary nested loops are available, but the full extensible `for` clause and
reducer protocols remain gaps.

## Prefix loop guard clauses

```rhombus
def selected = for List (n in 0..10):
  keep_when n > 1
  skip_when n == 3
  break_when n == 5
  n
check selected ~is [2, 4]
```

The current `for` body accepts guard clauses before its ordinary body statements:

* `keep_when test` skips the rest of the iteration when the result is `#false`.
* `skip_when test` skips the rest when the result is any other value.
* `break_when test` immediately ends this loop when the result is true.
* `final_when test` marks the current iteration as the last when the result is true.

Tests run once, in source order, and accept an expression or a `:` block with
local definitions/expressions. The usual truth rule applies: only `#false` is
false. Zero, empty lists and void are true values. A skipped
iteration evaluates no later guards or body statements and contributes no result
to the reducer. A break excludes the current iteration. A final iteration still
runs later guards and the body, and then stops. If a later filter skips that
final iteration, the loop stops without collecting/updating a result. Once marked
final, later false `final_when` tests do not unset the mark.

Iteration and fold-pattern bindings are available to guards, including mutable
bindings. Element and accumulator patterns are checked before guards. A skipped
fold leaves its accumulated value unchanged; an entirely filtered loop preserves
the reducer's empty result. All sequence expressions are still evaluated and
validated before guards. Guard blocks keep their definitions local. Ordinary
body definitions have their own scope and are not visible to preceding guards;
those guards can still see an outer name that the body later shadows. All tests
and bodies are checked for bindings/imported exports, even after an always-false
filter. Errors propagate at their original source locations.

Control belongs to the current `for`; a separate nested loop has independent
filters and termination. The native code uses Rust conditionals, loop control
and a per-iteration final flag, without a clause interpreter or new dependencies.
Existing arena environments are not reclaimed, including those created for
skipped iterations. `examples/for-guards.rhm` covers ordering, blocks, scopes,
captures, nested control, all reducers, 10,000 iterations and native tail transfers.

This initial subset permits up to 64 prefix guards with a parenthesized iteration
header. A plain void loop may end with a guard; reducers still require a final
body expression. Guards after ordinary statements, body-level `each`, `keep_let`
and custom clause expansion remain unsupported. Nested `for` parsing consumes
additional units of the shared reader nesting budget so excessive nesting is
rejected with a diagnostic instead of exhausting the native reader stack.

## List callback operations

```rhombus
check [1, 2, 3].find(fun (x): x > 1) ~is 2
check [1, 2, 3].find_index(fun (x): x > 1) ~is 1
[1, 2, 3].for_each(println)
```

`find` returns the first original element whose predicate returns a true value,
and `find_index` returns its exact zero-based index. Both return `#false` when
no element matches, including for empty lists. A successful `find` can itself
return `#false` when that was the selected element; `find_index` distinguishes
this case. Only `#false` is false: `0`, `#void`, and empty lists are true predicate
results. Searches stop without visiting later elements once a match is found.
String `find` continues to take a string pattern and return a Unicode scalar index.

`for_each` visits elements from left to right, discards callback results and
returns `#void`. These methods and `map` validate that the callback accepts one
positional argument even for empty lists. Required, optional and rest parameters,
closures, imported functions and supported builtins can be callbacks. Receiver
and argument expressions evaluate before method validation; callback failures
stop iteration and retain their inner source location. The list is immutable,
and selected elements retain their identity. Qualified List callback functions
and `filter` with keyword predicates are described below. General sequence
callback protocols remain gaps.
Existing non-tail depth and environment arena limits still apply.

The behavior follows the public
[Rhombus list reference](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/list.scrbl).
`examples/list-callbacks.rhm` exercises search truthiness and stopping, live module
state, callback evaluation order, defaults/rest parameters, identity, string
compatibility and 10,000 native tail transfers. The optional reference comparison
runs the same example with the public implementation.

## Native while loops

```rhombus
def mutable n = 0
while n < 3:
  println(n)
  n := n + 1
```

`while condition: body` checks its condition before every iteration, including
the first, and returns `#void`. Only `#false` ends the loop; zero, empty lists and
void are true values. Inline and indented bodies and parenthesized block
conditions are supported. Body results are discarded, so the final body's value
does not become the loop's result. Conditions may contain effects and see live
outer/imported state. A normal exit includes the final false condition test.

The reader lowers `while` to the existing native zero-binding `for` loop with
an initial `break_when !condition` guard, following the public
[while reference](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/for.scrbl).
No stream, Scheme compiler or new runtime dependency is involved. Conditions
and guards use the outer lexical scope; each body iteration has fresh bindings,
so saved closures retain the values from their own iteration. Nested loops and
native tail transfers inside called functions are supported. Loop body calls
must return so that the next condition can be checked.

Up to 64 explicit `keep_when`, `skip_when`, `break_when` and `final_when` prefix
guards are supported, in addition to the implicit condition guard. They follow
the existing `for` rules: a break stops before later guards/body, skip/keep can
skip the body and retest the condition, and a final flag stops after that
iteration even when a later guard skips it. Guard tests may use blocks. Guard
and body failures stop immediately, retain their own source sites and preserve
prior output. Imported member checks also visit conditions and skipped paths.

Interleaved guards after body statements, `each`/`keep_let`, custom for clauses,
and local bodies ending in `let` remain unsupported. The shared reader nesting
budget, non-tail call-depth limit and environment arena limitations still apply;
long loops allocate environments for their iterations and do not promise bounded
memory use. `examples/while.rhm` covers condition order, guards, imported state,
closure capture, nesting, truthiness, void results and 10,000 native iterations
and tail transfers, with optional public-reference comparison.

## Immutable list sorting

```rhombus
check [3, 1, 2].sort() ~is [1, 2, 3]
check [1, 3, 2].sort(fun (a, b): a > b) ~is [3, 2, 1]
```

`list.sort()` returns a sorted immutable list, preserving the original input and
its element identities. Default ordering supports numbers with exact/inexact
comparison, Unicode characters, and Unicode strings. Mixed incomparable types
are errors when compared. Empty and singleton lists need no comparisons.

`list.sort(comparator)` accepts a function with two positional arguments,
including required/default/rest parameters, closures, imported functions and
supported native builtins. It validates comparator arity even for empty and
singleton inputs. Only `#false` is false in comparison results. A comparator
should implement a strict ordering; elements equivalent under that ordering
retain their original order. Comparator invocation count and order are not
specified and can differ from the public implementation.

The native bottom-up stable merge sort uses O(N log N) comparisons and O(N)
scratch space. Inconsistent comparators still terminate without a Rust sorting
panic, but their result order is unspecified. A comparator error stops sorting
immediately, preserves prior effects and retains its inner source location.
Comparator calls use the existing native trampoline and obey its non-tail depth
and environment arena limits. Receiver and argument expressions follow the
existing method-call evaluation rules.

Saved sort method values, mutable lists,
custom Comparable implementations and other value orderings remain unsupported.
The behavior follows the public [list reference](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/list.scrbl).
`examples/list-sort.rhm` checks stability, exactness, Unicode, callbacks and
native tail transfers, and is included in optional public-reference comparison.

## Native string ordering

Strings support `<`, `<=`, `>`, and `>=` in Unicode scalar lexicographic order,
including empty strings and prefixes. Comparison is case sensitive and does not
normalize Unicode or apply locale collation. A string and a character, number,
or other value cannot be ordered together. Failures retain the operator source
location. Default list sorting uses the same comparison implementation; custom
comparators can use the string operators directly.

`examples/string-ordering.rhm` covers Unicode, prefixes, equality boundaries,
operand effects, callbacks, and tail transfers, and runs in the optional oracle
suite. Semantics follow the public [string reference](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/string.scrbl).
Custom Comparable implementations, case-insensitive operators, and locale-aware
comparison remain unsupported.

## Special real literals

`#inf`, `#neginf`, and `#nan` are inexact numeric literals for IEEE positive
infinity, negative infinity, and NaN. They work in expressions and literal
binding, parameter, and match patterns. Unary negation changes an infinity's
sign. NaN is equal to NaN under Rhombus equality, so literal NaN patterns match;
all four ordering comparisons involving NaN return false. Existing arithmetic,
exact-zero multiplication, numeric functions, and integer-only contracts apply
unchanged. Printing uses the same spellings, which the Rust number parser can
now read back. Identifier suffixes such as `#infimum` or `#nan0` are errors at
the literal's source location.

`examples/special-reals.rhm` checks these literals through imports/exports,
patterns, arithmetic, callbacks, and native tail calls, and is included in the
optional public-reference comparison. Semantics follow the public
[number reference](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/number.scrbl)
and [Shrubbery lexer](https://github.com/donomii/rhombus/blob/master/shrubbery-lib/shrubbery/lex.rkt).
Complex literals and other unsupported `#` reader forms remain explicit gaps.

## Native numeric extrema

`math.min` and `math.max` accept one or more real numbers, both as qualified
calls and saved/exported first-class functions. All-exact arguments retain exact
integer or rational results. Selection folds left to right. At the first inexact
argument, the current selection and subsequent comparisons use floating point,
including rounding, overflow, and underflow; the result is inexact. Equal floating
values select the later argument, preserving its zero sign. Thus argument order
can affect a zero sign when an exact value underflows during the fold. NaN
propagates, but every argument must still be numeric. Zero arguments are an
arity error. Argument expressions retain ordinary/spliced call evaluation order
and failures keep their source locations.

The functions support positional splices, defaults/rest forwarding, callbacks,
composition, and native tail transfers. `examples/numeric-extrema.rhm` checks
these behaviors against the optional public reference implementation. Semantics
follow the public [number reference](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/number.scrbl)
and [math implementation](https://github.com/donomii/rhombus/blob/master/rhombus-lib/rhombus/private/amalgam/math.rkt).
Complex numbers, static Flonum specialization, and other unlisted math functions
remain unsupported.

## Native function composition

```rhombus
def magnitude_text = to_string compose math.abs
check magnitude_text(-7/2) ~is "7/2"
```

`post compose pre` evaluates its operands once, left to right, and returns a new
function. Calling it runs `pre` with the supplied positional arguments, then
passes the single result to `post`. Construction validates both function values
before requiring `post` to accept one argument. The result inherits `pre`'s
required/default/rest arity, including native builtin arities, so callback
contracts and direct calls validate correctly even for empty inputs.

Composed functions can be saved/exported, captured, returned, used as list
callbacks or sort comparators, and called through ordinary/spliced calls and
function iteration. They capture the operand function values; those functions
retain their ordinary live lexical captures. Reusing a composed value preserves
its identity, while constructing another composition creates a distinct value.
Inner failures preserve their source locations and prior output; no post call
runs after a pre failure. Calls to the post function use native tail transfers.

Composition chains associate to the left. Mixed arithmetic/logical infix
operators require explicit parentheses, following the public operator's lack of
a declared precedence against those operators. An unparenthesized left unary
operand, or a unary expression followed by another `compose`, also requires
explicit grouping. Supported right-hand prefix expressions parse normally.
Parenthesized grouping, calls, indexing and member access are
supported, including named keyword arguments forwarded to `pre` only; Unicode
`∘`, `compose_values`, multiple results
and static-mode information propagation remain unsupported.

The runtime owns composition operands in an arena; value handles carry identity
and arity without recursively owning a chain. Long post-function chains execute
through the trampoline and can be dropped without recursive chain destruction.
Pre-functions must return before their post call, so nested pre-function chains
still obey the existing non-tail call-depth limit (256). Composition operands
are retained for the process lifetime, alongside the existing environment arena;
this is not bounded-memory proper tail recursion or a tracing garbage collector.

The behavior follows the public [function reference](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/function.scrbl)
and [composition implementation](https://github.com/donomii/rhombus/blob/master/rhombus-lib/rhombus/private/amalgam/compose.rhm).
`examples/compose.rhm` covers operand/call effects, general splices, arities,
imports, captures, callbacks, identity and native tail transfers, including
optional public-reference comparison. The parser separates primary parsing from
postfix/infix parsing to preserve its existing nesting budget as these checks
are added.

## Function iteration over parallel lists

```rhombus
fun add(a, b): a + b
check add.map([1, 2], [10, 20]) ~is [11, 22]
check Function.map(math.sum, [1, 2], [3, 4]) ~is [4, 6]
```

A function's `map` and `for_each` methods accept one or more immutable lists.
They call the function with one element from each list per position, in order.
All lists must have the same length; unequal lengths are errors before any
callback runs, unlike `for`'s shortest-sequence stopping rule. All list argument
types are checked first, then lengths, then callback arity, including when every
list is empty. `map` collects each result in a new immutable list. `for_each`
discards results and returns `#void`. A callback error stops immediately and
retains its inner source location and prior effects.

`Function.map(f, lists...)` and `Function.for_each(f, lists...)` provide the
same behavior and can be saved/exported as function values. Required, optional
and rest callback arities are supported, as are closures, parameter patterns,
imported functions and supported native builtins. Source-order evaluation and
the existing general-splice callee-order rules still apply. Callback tail calls
use the native trampoline; nesting callbacks still obeys the existing non-tail
call-depth and environment arena limits.

List receivers keep their distinct `list.map(callback)` and
`list.for_each(callback)` behavior. The qualified `List.map(list, callback)` and
`List.for_each(list, callback)` forms are described below. Use `Function.map(List, ...lists)`
to use the list constructor as a function callback, or save the constructor
in an ordinary function binding first. Generic sequences, keyword parameters for
these `Function` operations and
other `Function` namespace members remain unsupported.

The public [function reference](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/function.scrbl)
defines these operations. `examples/function-iteration.rhm` covers multiple lists,
empty inputs, imported/saved operations, defaults/rest/pattern callbacks,
constructor/native callbacks, effects, splices, identity and 10,000 native tail
transfers, with optional public-reference comparison.

## Numeric loop reducers

```rhombus
check (for math.sum (n in 1..=100): n) ~is 5050
check (for math.product (n in 1..=5): n) ~is 120
```

`for math.sum` and `for math.product` accumulate body results in iteration order,
starting with exact `0` and `1`, respectively. Empty or entirely filtered loops
return those identities. Both accept all supported sequence types, parallel
bindings, patterns and prefix guards. Multiplication does not short-circuit at
zero: later bodies still execute and nonnumeric results still fail, with the
body result's source location. Accumulation uses native arbitrary-precision
integer/rational arithmetic or inexact numbers as appropriate. Exact zero is
an additive identity (preserving inexact negative zero) and a multiplicative
absorber, including when the other operand is infinite or NaN.

These are fixed reducer forms, following the public
[Rhombus number reference](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/number.scrbl).
Standalone `math.sum(...)`/`math.product(...)` calls and saving those function
values are supported as described below. These fixed reducer forms require the
unshadowed built-in `math` prefix; custom reducer bindings and namespace aliases
remain unsupported. Existing environment arena limits still apply.
`examples/numeric-reducers.rhm` covers empty, exact, inexact and ordered reductions,
guards, Unicode string and stepped range sequences, nested loops, effects and
10,000 native tail transfers; it also runs in the optional public-reference test.

## Boolean and single-value fold reducers

```rhombus
check (for any (n in 0..10): n == 3 && n) ~is 3
check (for all (n in [1, 2, 3]): n) ~is 3
check (for fold(sum = 0) (n in 1..=4): sum + n) ~is 10
check (for values([sum, product] = [0, 1]) (n in 1..=4):
         [sum + n, product * n]) ~is [10, 24]
```

`any` stops at the first body result other than `#false` and returns that actual
value; an empty loop or an entirely false sequence returns `#false`. `all` stops
at `#false`, otherwise returns the last result, or `#true` when empty. Values are
not coerced to booleans: zero, empty lists and `#void` are true values. Later
bodies and their effects/errors are skipped after a short-circuit result. All
sequence expressions are still evaluated and validated before iteration begins.
These are reducer-position forms; the separate `any(...)` and `all(...)`
expression/repetition protocols are not implemented.

`fold(pattern = initial)` and its `values` alias currently accumulate exactly
one value. The initializer runs once in the surrounding scope before sequence
expressions. None of the new accumulator or iteration bindings are visible in
the initializer or sequence expressions. Each iteration matches its elements,
then matches the current accumulator against the fold pattern, and creates fresh
lexical bindings for the body. The body's result is the next accumulator. The
final accumulator is checked against the pattern before return, including the
initial value when the loop is empty. Pattern errors keep the pattern's source
location; the final check creates no further lexical environment.

The supported fold patterns are the same names, mutable names, `_`, scalar
literals and nested list/rest patterns used by definitions. A single accumulated
list can hold several fields, as in the example above; this does not implement
multiple result values. Duplicate names within the fold pattern or shared with
parallel iteration patterns are errors. Body definitions and sequential `let`
bindings have their own scope and can shadow accumulator names. Escaping closures
retain distinct accumulator bindings for each iteration, including mutable cells.
The whole fold returns the body result, not the binding names or mutated cells
independently of that result.

Reducers require a final body expression, and body calls must return before the
reducer can continue or decide whether to stop. Reducer results compose with
ordinary blocks, functions, defaults, modules and later native tail transfers.
The implementation lowers these forms directly to Rust state and loop control;
no reducer AST interpreter or new runtime dependency is introduced. The existing
environment arena lifetime still applies. `examples/reducers.rhm` covers empty
results, short-circuit effects, initializer order, patterns, scope, captures,
modules, 10,000 fold iterations and 10,000 tail transfers.

Multiple accumulated values, block-form initializers, converting annotations,
`~into`, custom reducers and the full reducer/binding protocols remain gaps.
Use the parenthesized iteration header supported by the current reader; body-level
`each` and interleaved guards are still not implemented. Prefix guard clauses
described above are available.

## Finite integer ranges

```rhombus
check (for List (n in 1..4): n) ~is [1, 2, 3]
check (for List (n in 1..=4): n) ~is [1, 2, 3, 4]
check (for List (n in -3 .. -1): n) ~is [-3, -2]
check (1..3).contains(2) ~is #true
check (7..7).is_empty() ~is #true
```

`start..end` includes the starting point and excludes the ending point;
`start..=end` includes both. Bounds must be exact integers, with the start less
than or equal to the end. Reversed bounds are errors, not descending ranges.
Equal bounds produce an empty exclusive range or a singleton inclusive range.
Bounds evaluate once, left to right, before construction validates them. Integer
values and iteration use arbitrary precision, without conversion to a machine
index. Rational literals that represent integers are accepted; inexact numbers,
non-integral rationals and other values are errors.

Ranges are reusable immutable values: they can be stored, exported, returned or
captured. Each loop obtains a fresh independent cursor. No intermediate list or
range-length allocation is needed. In particular, iterating `0..huge` in parallel
with a three-element list produces only three results even when `huge` exceeds
machine integer limits. This laziness does not reclaim the existing per-iteration
environments or bound the size of a collected result list.

`r.contains(n)` requires an exact integer and tests the endpoint rules;
`r.is_empty()` tests whether the range contains no integers. Equality preserves
the original bounds and endpoint inclusion, so `(1..2)` differs from `(1..=1)`
even though they enumerate the same integers. Text conversion prints the bounds
with spaces, such as `1 .. 3` or `1 ..= 3`. String `contains` retains its existing
behavior. `examples/ranges.rhm` covers these rules, mixed parallel sequences,
large bounds, evaluation order, captures, modules and native tail transfers.

The reader binds arithmetic inside range bounds, and ranges before equality
and membership operators. Forms such as `1 .. 3 == 1 .. 3` and
`2 in 1 .. 3` work without extra parentheses. Chained ranges are rejected;
ranges mixed with order comparisons (`<`, `<=`, `>`, `>=`) still require explicit
parentheses because those operator orders are unrelated. Use parentheses around
a range receiver before calling methods, and spaces before a negative upper bound:
`-3 .. -1`. Omitted lower bounds, exclusive lower bounds,
descending ranges,
constructors other than `Range.from`, `Range.from_to` and
`Range.from_to_inclusive`, and range set operations other than the
covered span/intersection forms are not implemented. The
general public `Listable` protocol remains a gap. Finite range overloads for
`substring` and `sublist` are supported as described below; ordinary string/list
bracket indexing still requires a single nonnegative exact integer.

`r.to_list()` eagerly converts a finite range into a new immutable list, preserving
exact integers and endpoint inclusion. Ranges also work in bracket list splices
(`[0, & 1..4]`) and positional call splices (`f(& 1..4, 9, & 4..6)`).
Each expansion starts afresh; it never consumes or modifies the range. Bounds
and other operands evaluate once in textual order, and a failed splice stops
later elements and entry into the callee. A range as an ordinary element remains
a range, rather than expanding implicitly.

Eager range expansion is limited to **1,000,000 elements per conversion or
splice** in this implementation. This is an implementation resource budget,
not a Rhombus language rule. The exact length is checked before allocation or
iteration, so enormous ranges fail promptly at the method or `&` site. Huge
endpoints with small differences still work. The limit does not apply to lazy
`for` cursors or to existing list operands, and it does not bound the total size
of a list assembled from multiple splices. Other allocation paths retain the
runtime's existing memory limitations. `examples/range-lists.rhm` covers range
conversion, reusable splices, defaults, ordered effects and native tail calls.


### Lazy range sequence values

```rhombus
def odds = (1..10).step_by(2)
check (for List (n in odds): n) ~is [1, 3, 5, 7, 9]
check (for List (n in odds): n) ~is [1, 3, 5, 7, 9]
check (for List (n in (1..4).to_sequence()): n) ~is [1, 2, 3]
```

`r.to_sequence()` returns a reusable lazy sequence over the supported bounded
or unbounded ascending integer range. `r.step_by(step)` returns a sequence starting at the
same lower bound and advancing by a positive exact integer. Endpoint inclusion
still comes from the original range. A step larger than the interval yields
only its first integer, unless the range is empty. Zero, negative, inexact and
non-integer steps fail at the method site, even when the range is empty.

Construction evaluates bounds and the step once, without enumerating integers
or allocating an intermediate list. Endpoints, cursor positions and steps use
arbitrary-size exact integers. Each loop binding gets its own cursor, so aliases,
parallel bindings and nested loops never consume one another's positions.
Sequences can be stored, returned, exported and passed through functions.
They work with all supported reducers and prefix guards. Like the public
reference sequence values, they compare by identity and print as
`Sequence.make(...)`.

These sequence values are not ranges or listables: range methods and list/call
splices do not apply to them. The eager range conversion budget does not limit
lazy cursors. Collected results and per-iteration environments still have the
memory limitations described above. This implements only the two range methods,
not general `Sequence` construction, protocols, methods or other sequence types.
`examples/range-sequences.rhm` covers these rules, modules, shortest parallel
stopping, enormous steps, scoped captures and 10,000 native tail transfers.


## Inspecting and canonicalizing ranges

`r.start()` and `r.end()` return the original exact integer bounds. A range
without an upper bound returns the inexact value `#inf` from `end()`.
`r.includes_start()` and `r.includes_end()` report endpoint inclusion. All
currently supported ranges include their starting point; an unbounded ending
point is never included. An empty range such as `3 .. 3` still reports its
original bounds and inclusion flags.

`r.canonicalize()` returns an equivalent range in exclusive-end form:
`(2 ..= 4).canonicalize()` is `2 .. 5`. It increments inclusive endpoints using
arbitrary-precision integer arithmetic, without enumerating the range, and
leaves the original value unchanged. Already-canonical bounded and unbounded
ranges retain their shared immutable storage. Canonicalization preserves integer
membership, sequence contents, and slicing behavior. Structural equality still
compares the original bounds and inclusion, so a noncanonical range can differ
from its canonical equivalent under `==`.

All five methods take zero arguments. Chained calls, functions returning ranges,
module exports, exact bounds beyond machine integer limits, and empty ranges are
supported. `examples/range-inspection.rhm` exercises those cases, fresh cursors,
list/call splices, Unicode slices, evaluation order, and native tail transfers.
Namespace forms such as `Range.start(r)`, method values, exclusive lower bounds,
other range set operations remain unsupported.

## Ranges without an upper bound

`start ..` and `Range.from(start)` construct an ascending range with an exact
integer starting point and no ending point. The starting expression evaluates
once; negative and arbitrary-size integers are supported. `Range.from` is also
a saved/exportable unary function and works with callbacks, composition and
positional splices. Lexical bindings/imports shadow the `Range` namespace prefix;
the `..` operator itself does not depend on that prefix.

Unbounded ranges support `.contains`, `.is_empty`, `.to_sequence`, and positive
exact `.step_by` values. Every loop obtains a fresh lazy cursor. Stop an unbounded
loop with a finite parallel sequence, a prefix break/final guard, or a
short-circuit reducer. There is no implicit iteration limit: unguarded iteration
can run forever, and collected results/environments retain the existing heap
limits. Equality compares range bounds; printing produces `start ..`.

An unbounded range is not listable: `.to_list()` and list/call splices fail
promptly without enumeration. In `substring`/`sublist`, the missing upper bound
means the collection's end; the starting point must still be nonnegative and
within the collection. String bounds count Unicode scalars. Explicit bounded
syntax such as `1 .. #inf` still requires an exact integer ending point and is
an error; use `1 ..` instead.

The reader recognizes an omitted ending point at a delimiter, clause or
statement boundary, before `~is`, or before a weaker operator. For example,
`2 in 1 ..`, `1 .. == 1 ..`, and `1 .. +& "suffix"` are supported. Range method
receivers and mixtures with unrelated operator orders still need parentheses.
Omitted lower bounds, fully unbounded ranges,
exclusive lower bounds and descending ranges remain
unsupported. `examples/unbounded-ranges.rhm` covers guards, reducers, independent
cursors, huge steps, slices, captures, exports, effects and native tail calls.
Semantics follow the public [range reference](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/range.scrbl).

## Characters

```rhombus
check Char"😀" ~is "a😀文"[1]
check Char"文".to_int() ~is 25991
check Char"a" < Char"文" ~is #true
check (match Char"😀" | Char"a": 1 | Char"😀": 2 | ~else: 3) ~is 2
```

`Char"…"` (or `Char "…"`) produces a character from a literal string containing
exactly one Unicode scalar. Supported string escapes also work here, including
newline, NUL, quote, backslash, numeric escapes and paired Unicode surrogates. Empty
strings, multiple scalars (including a base plus combining mark), nonliteral
arguments and invalid Unicode scalars are rejected before native compilation.
The source span covers both `Char` and its string operand.

The same form is a literal pattern in definitions, sequential bindings,
parameters, ordered matches, loop bindings and single-value folds. It binds no
names and uses character equality; the string `"a"` differs from `Char"a"`.
Failed match clauses continue normally, while a failed required literal binding
reports an error at the pattern. Characters can be captured, stored in lists,
exported and passed through native functions and tail transfers.

Characters compare by Unicode scalar value with `<`, `<=`, `>` and `>=`.
Comparisons with other value kinds are errors. `ch.to_int()` returns the exact
nonnegative scalar value, including NUL and the maximum scalar `0x10FFFF`.
`to_string(ch)` continues to return the single-character string.

This implements the fixed character literal form, patterns, ordering and
receiver-style `to_int` operation, plus `Char.from_int` as described below.
Additional Char namespace operations, primitive annotations, classifications and
simple case folding are described below. Repetitions remain unsupported; scalar
case conversions and character grapheme properties are described in their later
sections. See `examples/characters.rhm` for native
and optional public-reference checks, including 10,000 tail transfers.

## Qualified native functions

```rhombus
check math.sum(1/3, 1/6) ~is 1/2
check math.product(& 1..=5) ~is 120
def convert = Char.from_int
check [65, 955, 128512].map(convert) ~is [Char"A", Char"λ", Char"😀"]
```

`math.sum` and `math.product` accept any number of positional numeric arguments,
starting with exact `0` and `1`. Accumulation follows argument order and shares
the numeric rules of the corresponding loop reducers. Argument expressions and
call splices finish before native value validation. Every supplied value must be
a number, including arguments following an exact zero product.

`math.abs`, `math.floor`, `math.ceiling`, `math.round`, and `math.truncate`
accept one numeric argument. Exact inputs produce exact results: absolute value
preserves rational fractions, and rounding produces arbitrary-precision exact
integers without a floating-point conversion. `floor` rounds toward negative
infinity, `ceiling` toward positive infinity, and `truncate` toward zero. `round`
chooses the nearest integer, resolving exact halfway cases toward the even
integer, including for negative values.

Inexact inputs remain inexact. Rounding preserves negative zero when appropriate;
`abs(-0.0)` produces positive `0.0`. Infinity and NaN remain inexact infinity/NaN,
with absolute value removing a negative infinity's sign. These functions can be
saved/exported, used as unary callbacks, called through list splices, or used as
native tail-call targets. Arity is checked before numeric value validation;
argument expressions finish before either check. Callback arity is checked even
for empty inputs, including rejection as a two-argument sorting comparator.
Complex numbers, static Flonum specialization, other math functions and the full
numeric annotation protocol remain outside the current subset.

`examples/numeric-rounding.rhm` covers rational ties, values beyond float
precision, signed zero, non-finite values, imported prefix shadowing, saved
exports/defaults, callbacks and 10,000 native tail transfers. It also runs in the
optional comparison against the public number implementation.

`math.exact` and `math.inexact` accept one numeric argument and ensure the
corresponding exactness. `exact` preserves existing exact integers/rationals and
converts a finite float to its exact binary rational, so `math.exact(0.1)` is
`3602879701896397/36028797018963968`, rather than `1/10`. Either floating zero
becomes exact `0`; infinity and NaN cannot be converted to an exact real and
raise a source-located language error.

`inexact` rounds exact rationals to the nearest binary64 value (ties to even),
including overflow to infinity and signed underflow to zero. Large numerator and
denominator values are converted as a ratio without first rounding each integer
to a float. Existing inexact values preserve their representation, including
negative zero, infinity and NaN. Both functions support saved exports, unary
callbacks, defaults, composition, splices and native tail calls, with the same
arity and argument-evaluation rules as the other unary math functions.
`examples/numeric-conversions.rhm` exercises these behaviors against the public
reference; runtime tests also cover the normal/subnormal boundary and maximum
finite float. Complex numbers and the full numeric annotation protocol remain
outside the current subset.

`Char.from_int` accepts one exact integer Unicode scalar: `0..=0x10FFFF`, excluding
`0xD800..=0xDFFF`. Inexact integers, fractions, negatives, surrogates and values
above the Unicode limit are errors. NUL and supplementary characters are
supported; conversion uses Rust's scalar validation without narrowing or wrapping
arbitrary-precision inputs.

These qualified names can be saved, exported, passed as callbacks/defaults,
and used in native tail calls. Only the function members are expression values;
bare `math`/`Char`/`Function`/`Range`/`String`/`ReadableString` namespaces and namespace-value aliases are unsupported. Lexical
bindings and imports shadow the built-in prefixes. Imported aliases named `math`
or `Char` (and `Function` for iteration functions) use their own exports, with the ordinary static checks and runtime
export guards; they never silently fall back to native members. General fields
on ordinary shadowing values and the full separate binding-space protocol remain
gaps. Other native namespace members are rejected explicitly.

The implementation uses immutable native export slots alongside the existing
live user export bindings. It adds no dependencies or Racket runtime path. Public
references are the [number reference](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/number.scrbl)
and [character reference](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/char.scrbl).
`examples/native-functions.rhm` covers exact/inexact results, saved exports,
import shadowing, callbacks, scalar boundaries, splices, defaults, closures and
10,000 native tail transfers, including an optional public-reference comparison.

## Unicode string operations

```rhombus
def text = "a😀文"
check text.length() ~is 3
check text.substring(1, 2) ~is "😀"
check text.slice(-1) ~is "文"
check text.find("文") ~is 2
check text.contains("😀") ~is #true
check text.utf8_length() ~is 8
check text.utf8_length(1, 2) ~is 4
check "a".append("😀", "文") ~is text
```

String indices and returned search positions count Unicode scalar values, not
UTF-8 bytes or grapheme clusters. Combining marks and zero-width joiners each
occupy a position. `substring(start, end)` selects an inclusive start and exclusive
end with nonnegative exact integer indices; `slice(start, end = length)` also
accepts negative indices relative to the scalar length. Both require normalized
`0 <= start <= end <= length`. Bounds are validated before UTF-8 slicing, so
invalid, reversed or huge indices report language errors rather than splitting a
code point, wrapping or being silently clamped. Empty slices at the end are valid.

`find(substring)` returns its first scalar position, or `#false` when absent.
`contains`, `starts_with` and `ends_with` return booleans. Matching is literal and
case-sensitive, without Unicode normalization. An empty search string is found
at position zero; empty substring/prefix/suffix tests succeed. `append(string, ...)`
concatenates strings in order and preserves every original string; non-string
arguments are rejected. Call splices can supply append arguments.

`utf8_length(start = 0, end = length)` reports the encoded byte count for the
selected scalar interval without creating a byte string. Unlike `slice`, its
bounds must be nonnegative exact integers. Search and bound translation scan
UTF-8 text with Rust's standard library, without new dependencies. Substrings and
concatenations currently allocate copied strings rather than shared string views.

These operations work on immutable strings through receiver calls and the
first-class `String` functions described below. Range `substring` overloads are
supported as described below, along with explicit Unicode normalization. Mutable
strings, grapheme operations, regex matching and the rest of the string API remain
unimplemented.
See `examples/strings.rhm` for Unicode boundaries, empty patterns, encoded byte
counts, source-order effects and imported values/functions.


### String iteration and conversion

```rhombus
check (for List (c in "a😀"): c) ~is [Char"a", Char"😀"]
check "é".to_list() ~is [Char"e", Char"́"]
def letters = "文😀".to_sequence()
check (for List (c in letters): c) ~is [Char"文", Char"😀"]
check (for List (c in letters): c) ~is [Char"文", Char"😀"]
```

Immutable strings can be supplied directly to `for`. Their elements are
characters in Unicode scalar order, including combining marks, zero-width
joiners and NUL. A cursor retains shared immutable UTF-8 storage and advances by
one complete scalar at a time, without copying the text or allocating an
intermediate list. Each parallel or nested binding gets an independent cursor;
iteration stops at the shortest sequence as usual. Empty strings yield nothing.

`text.to_sequence()` produces a reusable lazy sequence value over the same
shared storage. It can be stored, returned, exported and passed through native
functions. Sequence values compare by identity and display as
`Sequence.make(...)`. All supported reducers, loop patterns and prefix guards
work with direct strings and these sequence values. Per-iteration environments
and collected results still have the memory limitations described above.

`text.to_list()` explicitly copies its characters into an immutable list. Strings
are not listables, so list/call splices still reject a raw string or a string
sequence; use `& text.to_list()` when conversion is intended. Both methods take
zero arguments. String-to-list allocation has the existing list memory
limitations; the separate range expansion budget does not apply to it.
`String.from_list` reconstructs strings as described below. Namespace method
forms and general sequence protocols remain unsupported. See `examples/string-sequences.rhm` for native and optional
public-reference checks, including 10,000 tail transfers.

### Constructing immutable strings

```rhombus
check String.make(3, Char"😀") ~is "😀😀😀"
check String.from_list([Char"a", Char"文"]) ~is "a文"
check String.from_list("é👩‍💻".to_list()) ~is "é👩‍💻"
check Function.map(String.make, [1, 2], [Char"a", Char"😀"]) ~is ["a", "😀😀"]
```

`String.make(length, character)` repeats one character a nonnegative exact
integer number of times. Both arguments are required; a zero length still
requires a character argument. Inexact integers, fractions, negatives, and
counts that cannot fit a machine index are rejected before allocation.
`String.from_list(characters)` accepts one immutable list containing only
characters. Empty input produces an empty string; strings, ranges, and sequence
values are not implicitly converted to character lists.

Both functions preserve Unicode scalar values, including NUL, combining marks,
zero-width joiners, and supplementary characters, without normalization. They
produce immutable strings and preserve the original list and its aliases. Saved
function values, module exports, imported prefix shadowing, positional splices,
defaults, composed functions, callbacks, and native tail transfers are supported.
`from_list` has unary callback arity and `make` has binary callback arity.

The current native constructors, `join`, and `replace` have a **16 MiB UTF-8
result-byte limit**. Byte lengths are checked for overflow before allocation or repetition; all accepted list
elements are validated before output allocation. Storage uses fallible
reservation and allocation failures report a language error. The limit counts
encoded bytes, so four-byte characters reach it at 4,194,304 characters. It is a
native resource limit, not a public Rhombus language restriction; other existing string operations retain their allocation behavior.

`String.make`, `String.from_list`, `String.join`, and `String.replace` are
available under this native prefix, alongside the supported segmentation and
string-operation functions described elsewhere in this document. Bare namespace
values, mutable strings and the full String API remain unsupported. `examples/string-constructors.rhm` covers round trips, scalar boundaries, exports, callbacks, splices, evaluation
order, and 10,000 native tail transfers, with an optional public-reference check.

### Joining and replacing strings

```rhombus
check String.join(["Hello", "World"]) ~is "Hello World"
check String.join(["a", "b", "c"], "-") ~is "a-b-c"
check "aaaa".replace("aa", "x") ~is "xaa"
check String.replace("λ😀λ", "λ", "x") ~is "x😀λ"
check String.join(["a", "b", "c"], ", ", ~before_last: " and ") ~is "a, b and c"
check "aaaaa".replace("aa", "x", ~all: #true) ~is "xxa"
```

`String.join(parts, separator = " ")` accepts an immutable list of strings and
an optional string separator. It preserves empty fields and places a separator
between adjacent elements. Empty input produces an empty string; singleton
input produces the sole string's content. All elements must be strings, and an
explicit separator must be a string even for empty or singleton input.

By default, `text.replace(from, to)` and `String.replace(text, from, to)` replace
the first literal, non-overlapping match. Both pattern and replacement must be
strings, even if the pattern is absent. Replacement text is inserted verbatim;
backslashes and `$` have no special meaning. An empty pattern inserts the
replacement at the start, including in an empty string. No match preserves the
content. Inputs remain immutable, and Unicode scalars, combining marks and NUL
are preserved without normalization.

Both operations share the 16 MiB result-byte limit described above, checked
before output allocation. `join` is a first-class native function accepting one
or two positional arguments; `replace` accepts three. Saved exports, callbacks,
defaults, composition, positional splices and tail transfers use the normal
native function paths. Receiver `.replace` follows the existing method evaluation
order, including delayed receiver evaluation for non-final call splices.

`String.join(parts, separator, ~before_last: last_separator)` uses the named
separator only between the next-to-last and last elements. Its default is the
ordinary separator. The contract is checked even for empty/singleton lists, but
unused separators do not contribute to the result-byte budget.

`replace` accepts `~all: value` in both namespace and receiver calls. Only `#false`
selects the default first match; every other value replaces all non-overlapping
literal matches. Matching uses the original input, so inserted text is not
searched again. An empty pattern matches every Unicode scalar boundary, including
both ends. Replacement text is always literal; regexp patterns remain unsupported.
Both modes count the final UTF-8 byte length before allocating/copying output;
inputs larger than the budget may shrink to an allowed result. A fourth positional
argument remains an arity error.

`examples/string-composition.rhm` and `examples/string-keyword-options.rhm` cover
these forms, saved/native and receiver calls, module-prefix shadowing, callback
arities, argument evaluation order and 10,000 checked keyword tail transfers.
Both are registered in the optional public-reference comparison. The public
[String reference](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/string.scrbl)
defines these contracts; no upstream implementation code is copied.

## Quoted string and character escapes

The native reader supports these escapes in ordinary quoted strings, including
`Char"…"` operands, literal patterns, default expressions and quoted import paths:

| Syntax | Meaning |
| --- | --- |
| `\a`, `\b`, `\e`, `\f`, `\v` | Bell, backspace, escape, form feed, vertical tab |
| `\n`, `\r`, `\t` | Newline, carriage return, tab |
| `\"`, `\'`, `\\` | Double quote, apostrophe, backslash |
| `\0` through `\377` | One to three octal digits, value at most 255 |
| `\xH` or `\xHH` | One or two hexadecimal digits |
| `\uH` through four hex digits | A Unicode scalar or the first half of a UTF-16 pair |
| `\UH` through eight hex digits | A Unicode scalar |

Numeric escapes consume as many valid digits as their width permits, then leave
following characters for the rest of the literal. For example, `"\1234"` is
`"S4"`, `"\x41f"` is `"Af"`, and `"\u41f"` is the single scalar U+041F. Octal
and two-digit hex escapes denote Unicode scalars in the Latin-1 range, not raw
UTF-8 bytes: `"\xCE\xBB"` contains two scalars and does not encode lambda.

A lowercase `\u` high surrogate (D800–DBFF) must be followed immediately by
another lowercase `\u` escape giving a low surrogate (DC00–DFFF). The pair
produces one scalar; `Char"\uD83D\uDE00"` is the same as `Char"😀"`. Unpaired
surrogates, uppercase-U surrogate escapes, values above U+10FFFF, octal values
above 255, empty numeric escapes and unknown escape names are rejected before
native compilation. Source spans and error locations count the original
spelling, so an escaped newline does not advance the source line number.

These additions follow the public [Shrubbery lexer](https://github.com/donomii/rhombus/blob/master/shrubbery-lib/shrubbery/lex.rkt)
and [Racket string reader specification](https://github.com/racket/racket/blob/master/pkgs/racket-doc/scribblings/reference/reader.scrbl).
The decoder is Rust-only. Byte-string literals, raw multiline quoted strings,
backslash line continuation, and `@` text notation remain outside this subset.
`examples/string-escapes.rhm` covers controls, numeric widths, Unicode boundaries,
surrogate pairs, escaped imports and patterns, defaults, callbacks and 10,000 tail
transfers, and is registered for optional public-reference comparison.

## Rational numerator and denominator

```rhombus
check math.numerator(256/6) ~is 128
check math.denominator(256/6) ~is 3
check math.numerator(-0.0) ~is -0.0
check math.denominator(0.125) ~is 8.0
check [1/2, -2/3].map(math.numerator) ~is [1, -2]
```

`math.numerator(value)` and `math.denominator(value)` accept one finite rational
number. Exact inputs return arbitrary-precision exact integers from the reduced
fraction, with a positive denominator; integers have denominator one, including
zero. They never convert exact inputs through a machine float. Inexact inputs are
interpreted as their exact binary fraction, then the selected component is
converted back to an inexact number. Thus `0.1` uses its binary floating-point
fraction, rather than decimal `1/10`. A numerator preserves the sign of an
inexact zero, while its denominator is `1.0`.

A valid finite float can have a denominator too large for an inexact result:
`math.denominator(5e-324)` returns `#inf`, matching the public implementation.
Non-finite **inputs** (`#inf`, `#neginf`, `#nan`) are rejected with source-located
errors. These operations cover the native exact-real and floating-point subset;
complex numbers and the full numeric protocol remain unsupported.

Both functions are first-class unary native values, including callback arity
checks on empty collections. They support exports, optional user-function
defaults, composition, positional splices and tail calls. Imported/lexical `math`
bindings retain precedence over the built-in namespace, and argument evaluation
retains the existing call/splice order. No new dependencies are introduced.

`examples/rational-components.rhm` covers huge fractions, exactness, signed zero,
subnormals, imports, callbacks, composition, splices, effects and 10,000 tail
transfers. It is registered for the optional public-reference comparison;
regression tests also cover non-finite inputs, contracts and arities. Reference:
the public [number documentation](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/number.scrbl).

## String splitting and trimming

```rhombus
check "  Hello  World  ".split() ~is ["Hello", "World"]
check "  Hello  World  ".split(" ") ~is ["", "Hello", "", "World", ""]
check "aaXaa".split("a", ~trim: #false) ~is ["", "", "X", "", ""]
check "aaXaa".split("a", ~repeat: #true) ~is ["X"]
check "aaXaa".trim("a") ~is "aXa"
check "aaXaa".trim("a", ~repeat: #true) ~is "X"
check "aaXaa".trim("a", ~repeat: #true, ~end: #false) ~is "Xaa"
check "ababa".trim("aba") ~is ""
check String.split("λ😀", "") ~is ["", "λ", "😀", ""]
check [" a ", " b "].map(String.trim) ~is ["a", "b"]
```

`String.split(text, separator)` and `text.split(separator)` accept an optional
literal string separator and return an immutable list of strings. By default,
one matching instance of a literal separator is removed from each end **on the
original input**, then non-overlapping matches delimit the fields. Repeated edge and
interior separators can therefore produce empty fields; those fields are
preserved. Only a singleton empty result is normalized to an empty list. An empty
separator splits at Unicode scalar boundaries, including empty boundary fields:
`"".split("")` is `["", ""]`. Separators are literal, including regexp punctuation,
backslashes and NUL; no regular-expression interpretation or Unicode
normalization takes place.

Both split forms accept `~trim` (default true) and `~repeat` (default false).
Only `#false` disables a flag. `~trim: #false` preserves boundary fields instead
of first removing edge separators. `~repeat: #true` groups consecutive literal
separators into one delimiter and, when trimming is enabled, removes entire edge
runs. With non-repeating literals, leftover repeated edges may still produce
empty fields, matching the public implementation. A repeated empty literal is a
source-located error, even with empty input or `~trim: #false`. Non-repeating
empty literals continue to split at scalar boundaries, with both boundary fields
retained regardless of `~trim`. Empty input with a nonempty/default delimiter
produces an empty list.

`String.trim(text, separator)` and `text.trim(separator)` return a string with at
most one literal match removed per end by default. Both end matches are found on
the original input; overlapping matches produce an empty string. Empty or absent
literal matches leave the text content unchanged in the default mode.

Both trim forms accept `~start`, `~end` (defaulting to true) and `~repeat`
(defaulting to false). Only `#false` disables an option. Disabling an end preserves
that edge; enabling repetition removes consecutive literal separators at each
enabled end. End matches still use the original input, so overlapping removals
collapse to an empty result. Repeating an empty literal separator is a
source-located error, including when both ends are disabled, matching the public
implementation. A non-repeating empty separator leaves text unchanged. Separator
contracts are checked even for empty text or disabled ends. The default whitespace
pattern already matches runs, so `~repeat` does not change its behavior.

Without an explicit separator, both methods remove runs of their respective
public default whitespace sets. Splitting recognizes space, tab, newline,
carriage return and form feed; trimming also recognizes vertical tab. Unicode
whitespace such as nonbreaking space is retained. These sets deliberately follow
the public implementation rather than Rust's broader Unicode whitespace helpers.
The default splitting pattern groups whitespace runs regardless of `~repeat`;
`~trim: #false` retains empty boundary fields while interior runs remain grouped.

The namespace functions are first-class values with arity one or two. They work
through exports, callbacks, defaults, composition and tail calls; an imported or
lexical `String` binding takes precedence over the native namespace. Arguments,
including invalid separators for empty input, are validated with source-located
errors. The existing native call/splice evaluation order is preserved.

Split results are bounded to 1,000,000 fields, including empty fields. Both methods
share the 16,777,216 UTF-8 result-byte construction budget; split counts the sum
of its field byte lengths. Counts are checked before copying result strings and
vector/string reservations are fallible. Literal/default split fields are scanned
with a cloneable borrowed iterator, so field counts and aggregate bytes are checked
before allocating the output vector or result strings. Inputs larger than the
result budget may still split to an allowed result. These checks bound
construction; they do not make every process allocation recoverable.

`examples/string-segmentation.rhm` covers empty/overlapping/literal separators,
Unicode boundaries, default whitespace, imports, callbacks, defaults, composition,
splices, effects and 10,000 tail transfers. `examples/string-trim-options.rhm`
adds directional/repeated trimming, all flag combinations, Unicode/overlap cases,
keyword evaluation order, namespace shadows and 10,000 checked keyword tail
transfers. `examples/string-split-options.rhm` adds boundary/repetition flags,
Unicode fields, exports, evaluation order and checked keyword tail calls.
All three fixtures are registered for optional public-reference comparison.
Regular-expression separators, mutable strings and the full string protocol remain
gaps.
Reference: the public
[string documentation](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/string.scrbl)
and its public implementation.

## Primitive annotation predicates

```rhombus
check 1 is_a Int ~is #true
check 1.0 is_a Int ~is #false
check 1.0 is_a Integral ~is #true
check "hello" !is_a Number ~is #true
check [#'a, #'~a].map(fun (v): v is_a Keyword) ~is [#false, #true]
```

`value is_a Annotation` evaluates `value` once and returns a boolean;
`!is_a` (also spelled `! is_a`) negates the test. The operand retains its
ordinary evaluation and error behavior, even for `Any` and `Never`. The
annotation is syntax, rather than a first-class value or a runtime function.
The native primitive annotation subset accepts these names, optionally
inside parentheses:

`Any`, `Never`, `Boolean`, `True`, `False`, `Number`, `Real`, `PosReal`,
`NegReal`, `NonnegReal`, `Rational`, `Exact`, `Inexact`, `Int`, `PosInt`,
`NegInt`, `NonnegInt`, `Nat`, `Integral`, `Flonum`, `Byte`, `Bytes`, `ImmutableBytes`, `MutableBytes`, `BytesNoNull`, `Char`, `String`, `ReadableString`, `StringNoNull`,
`Symbol`, `Keyword`, `List`, `NonemptyList`, `Sequence`, `Box`, `MutableBox`, `ImmutableBox`, `Function`, `Range`, and `Void`.

`True` matches every value except `#false`; `Boolean` matches only the two
boolean values. `Int` requires an exact integer, while `Nat` additionally
requires nonnegativity, with no machine-size restriction. `Integral` also
matches finite inexact integers, including negative floating zero. `Rational`
matches exact rationals and finite floats. Infinity and NaN satisfy `Number`,
`Real`, `Inexact`, and `Flonum` in the current real-number subset, but not
`Rational` or `Integral`. Complex numbers remain unsupported. `Function` includes
closures, composed functions and native function values; namespace and sequence
objects are not functions. A range's sequence cursor is not a `Range` value.

Arithmetic binds before a type test. Tests work with short-circuit operators,
loop guards, imported values and ordinary user callbacks. The public `is_a`
macro consumes its annotation and allows subsequent operators on the boolean
result: `1 is_a Int == #true` is accepted. A preceding comparison needs grouping,
as in `(1 == 2) is_a Boolean`. Annotation names shadowed by lexical expression
bindings are diagnosed; they do not silently fall back to predefined annotations.
Predicate operands are not tail calls, while a surrounding function can still
transfer in tail position through its other branches.

`examples/type-predicates.rhm` covers all supported annotations, numeric boundaries,
annotation grouping, effects, imports, callbacks, guards and 10,000 tail transfers,
and is registered in the optional public-reference comparison. Unknown,
qualified, parameterized and combined annotations are rejected except for the
literal `Function.of_arity` and list element subsets described below. Checked mutable
binding patterns, unchecked static annotations (`:~`), converters,
user-defined annotations, static-information propagation, annotation exports,
and repetition predicates remain unsupported.

## Checked primitive expressions

```rhombus
check (1 + 2 :: Int) ~is 3
check (1 == 2 :: Boolean) ~is #false
check (1 :: Int + 2) ~is 3
check (1 :: Int :: Real) ~is 1
check [1, 2].map(fun (v): v :: Int) ~is [1, 2]
```

`value :: Annotation` evaluates its operand once, checks the same primitive
predicate names listed above, and returns the original value on success. It
performs no conversion or reconstruction: exactness, signed zero, NaN bits,
shared strings/lists and callable values are preserved. A failed check stops
execution with a source-located error naming the expected annotation and the
value received. Errors raised by the operand retain their own source location.
As in the public language, the operand is **not** in tail position, even for
`Any`; other tail calls in a surrounding function remain tail calls.

The expression check binds more weakly than arithmetic, comparisons,
short-circuit operators and composition. After the primitive annotation has
been consumed, another expression operator or another `::` may follow. To use
`&&` or `||` on the result, group the entire check, for example `(1 :: Int) && 2`:
those operators immediately following an annotation belong to the annotation
grammar, whose combinations are not implemented. Bare annotation names and
parenthesized primitive names are supported; lexical expression bindings that
shadow those names are diagnosed. Other qualified/parameterized annotations and calls
immediately following the annotation are rejected by this bounded parser; group
a checked function before calling it, as in `(f :: Function)(arg)`.

Expression checks, immutable `def`/`let` checks, ordinary positional parameter
checks, and single-value result checks implement runtime predicates only. Nested
or checked mutable patterns, converters, static-information propagation, unchecked
`:~`, user-defined annotations and repetition
checks remain gaps. Code requiring those facilities is outside this subset. The public
[annotation reference](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/annotation.scrbl)
and public implementation define the reference semantics; no Racket compiler or
runtime is involved in the native execution path.

`examples/checked-expressions.rhm` covers the supported primitive value classes,
operator precedence, chained checks, imports, callbacks, loop guards, effects,
call splices and 10,000 surrounding tail transfers. It is registered for the
optional public-reference comparison; failure tests also cover the non-tail
recursion limit and stopping before subsequent effects.

## Symbols and keyword values

```rhombus
check Symbol.from_string("ready") ~is #'ready
check Keyword.from_string("ready") ~is #'~ready
check Keyword.from_symbol(#'ready) ~is #'~ready
check #'ready == #'~ready ~is #false
fun unpack(#'tag, [#'~key, value]): value
check unpack(#'tag, [#'~key, 42]) ~is 42
```

`#'identifier` produces an interned-symbol value and `#'~keyword` produces a
keyword value. The quoted name is literal, so it does not resolve a binding;
reserved words such as `#'if` are supported. These forms also work in literal
patterns in definitions, `let`, parameters, loops and `match`, including nested
list patterns. Keywords remain distinct from both symbols and strings. A bare
`~keyword` is not an expression; `~keyword: value` is supported in calls as
described under integer formatting below.

`Symbol.from_string` and `Keyword.from_string` accept one string with arbitrary
Unicode content, including spaces, an empty name and NUL. `Keyword.from_symbol`
accepts one symbol, preserving its character content without a leading `~`.
For ordinary symbols and keywords, equality compares names without normalization;
equal names represent the same interned symbol/keyword for the supported
operations. Symbols and keywords are unequal even with the same name.
`<`, `<=`, `>` and `>=` compare names lexically within one kind; mixed-kind
comparisons are language errors. Membership, list operations and sorting use
these same equality/comparison rules.

`to_string`, printing and `+&` produce the name's content, including for a
keyword (without `~`). List/diagnostic output quotes ordinary names as
`#'name` or `#'~name`. Other names use an escaped `#{|...|}` datum spelling;
that spelling can differ from the public printer's choice of escapes. The
bounded Rust reader does not yet accept these escaped datum forms. For public
`check` compatibility, parenthesize the literal `#'~is` when it is a checked
expression, as in `check (#'~is) ~is Keyword.from_string("is")`.

The three conversion functions are saved/exportable unary native functions,
including callback arity checking on empty inputs, defaults, composition,
splices and tail calls. `examples/symbols-keywords.rhm` covers these forms,
module-prefix shadowing, Unicode names, patterns and 10,000 tail transfers,
and runs in the optional public-reference comparison. Uninterned/unreadable
symbols and generated symbols are supported as described below. Identity operators,
escaped Shrubbery identifiers, general annotation protocols, syntax objects and
user-defined keyword parameter/binding protocols remain gaps.

## Immutable list operations

```rhombus
def xs = [1, 2, 3]
check xs.insert(1, 9).delete(2) ~is [1, 9, 3]
check xs.append([], [4], [5, 6]) ~is [1, 2, 3, 4, 5, 6]
check xs.take(2) ~is [1, 2]
check xs.drop_last(2) ~is [1]
check xs.sublist(1, 3) ~is [2, 3]
check xs.slice(-2, -1) ~is [2]
check xs ~is [1, 2, 3]
```

Receiver-style list methods perform functional updates: `insert(index, value)`,
`delete(index)` and variadic `append(list, ...)` return a list and leave the
receiver and its aliases unchanged. Insertion allows the index equal to the list
length; deletion requires an existing element. `append()` with no arguments
preserves the receiver's contents, and call splices can supply lists of
lists to append.

`take(count)` and `take_last(count)` select a prefix or suffix; `drop(count)` and
`drop_last(count)` remove one. Counts must be nonnegative exact integers no larger
than the list length. `sublist(start, end)` uses nonnegative exact indices with an
inclusive start and exclusive end. `slice(start, end = length)` additionally
accepts negative exact indices, interpreted relative to the list's end. Both
forms require `0 <= start <= end <= length` after normalization. Invalid bounds
are errors, never silently clamped; large integers are checked without narrowing
or wrapping. Empty results, including a start/end at the list length, are valid.
Method failures retain their source location and preceding output.

These operations currently copy Rust vectors, with linear time/storage in the
copied elements. They do not yet provide the public implementation's persistent
tree-list performance guarantees. This increment supports receiver-style methods
and both the two-index and range `sublist` overloads. The qualified structural
list functions are described below; mutable collections and the remaining list
API are still gaps.
See `examples/lists.rhm` for native and optional public-reference checks.


### Membership operators

```rhombus
check 2 in [1, 2, 3] ~is #true
check 4 !in [1, 2, 3] ~is #true
check 2 in (1 ..= 3) ~is #true
check (10 ** 100) in (5 ..) ~is #true
```

`value in collection` tests membership in an immutable list or supported range.
`value !in collection` negates the boolean result. The left operand evaluates
once before the right operand; both finish before membership validation.
An error in the left operand prevents evaluation of the right operand, and inner
errors keep their source location. Boolean `&&` and `||` retain their existing
short-circuit behavior around membership expressions.

List membership uses structural equality, including nested lists, exact/inexact
number distinctions, range endpoint inclusion, and function identity. It matches
`list.contains(value)` with the default comparator. Range membership requires an
exact integer and checks bounds directly without enumerating or narrowing them;
unbounded ranges work without conversion to a list or sequence. `!in` negates a
successful test and does not suppress type errors. Neither operator changes its
operands.

Arithmetic binds inside range bounds; ranges bind before membership, and
membership binds before `&&` and `||`. Both `n in 0 .. 3` and `n in 0 ..` are
supported. The bounded reader still requires parentheses around mixed or chained
comparison/membership expressions, such as `(n in xs) == #true`.
`examples/range-precedence.rhm` exercises finite/unbounded range membership and
equality, defaults, loop guards, operand order, and native tail transfers.
`!in` is parsed as the `!` and `in` token combination, so
spacing between them is accepted. The `in` separator in `for` headers retains
its existing meaning, and membership expressions work in loop bodies/guards,
conditions, closures, module functions, defaults, and tail-return expressions.

Strings do not support membership operators: their `contains` method searches
for a substring under a separate contract. Sequence descriptors and other values
are rejected. Maps, sets, arrays, mutable/pair lists, custom MembershipTestable
classes, repetition forms, and the full public operator-order protocol remain
unsupported. `examples/membership-operators.rhm` covers native and optional
public-reference checks, including left-to-right effects and 10,000 tail transfers.

### List membership and first-match removal

```rhombus
check [1, 2, 3, 2].contains(2) ~is #true
check [1, 2, 3, 2].index(2) ~is 1
check [1, 2, 3, 2].remove(2) ~is [1, 3, 2]
check [1, 2].contains(1.0) ~is #false
check [1, 2, 3].index(2, fun (target, element): target < element) ~is 2
```

`list.contains(value, equals?)` returns a boolean and
`list.index(value, equals?)` returns the first matching nonnegative exact index,
or `#false` when absent. Both search left to right and stop at the first match.
The default is the runtime's structural equality, including exact/inexact number
distinctions, nested lists, range bounds, and function identity.

An optional comparator is called as `equals(value, element)`; only `#false`
means no match. Its contract must accept two positional arguments, even for an
empty receiver. Saved/imported functions, optional/rest parameters, native
functions, and composed functions use the existing callback arity checks.
Callbacks run once per visited element, can have effects, and preserve inner
error locations. An error stops the search immediately.

`list.remove(value)` returns a list with only the first structurally equal
element deleted. It takes one argument and does not accept a comparator. A
missing value returns the original shared list storage. All searches and removal
preserve the source list and its aliases. Search is linear in visited elements
and equality/comparator costs; successful removal copies the vector and retains
the original element values. String substring `contains` and exact integer range
`contains` retain their existing, distinct contracts.

`examples/list-membership.rhm` covers callback order, early stopping, truthiness,
identity, modules, splices, source-order effects, and native tail transfers.
Receiver-style methods and qualified `List.contains`, `List.index`, and
`List.remove` functions are supported. Custom-comparator removal remains a gap.

### Range-based substring and sublist selection

```rhombus
check "a😀文b".substring(1..3) ~is "😀文"
check "a😀文b".substring(1..=2) ~is "😀文"
check [0, 1, 2, 3].sublist(1..=2) ~is [1, 2]
check [0, 1, 2, 3].sublist(4..4) ~is []
```

`substring(range)` and `sublist(range)` accept the supported ascending
exact-integer ranges. They canonicalize an inclusive upper endpoint by adding
one, or use the collection length for an omitted upper endpoint, then require
`0 <= start <= end <= length`. String lengths and slice bounds
count Unicode scalar values, including combining marks. The range is not
converted to a list or iterated, so the eager range expansion budget does not
apply. Huge or negative bounds fail with a source-located language error before
any unchecked conversion to a machine index. Bounds are not clamped.

Receivers and bounds evaluate once in textual order. Slices return immutable
copied strings or lists, preserving aliases and captured closures. Empty
exclusive ranges at the collection length are valid; an inclusive endpoint at
the length is out of bounds. With one argument, these methods require an actual
range, not a number or lazy range sequence. Existing two-index overloads and
signed `slice` methods retain their behavior. Bracket indexing continues to
select one element with a nonnegative integer, as in the public implementation.
Omitted-lower-bound and exclusive-lower-bound ranges remain outside the current
reader subset. See `examples/range-slices.rhm` and `examples/unbounded-ranges.rhm`
for native and public-reference checks.

## List construction splices

```rhombus
def xs = [2, 3]
check [1, & xs, 4, & [5, 6]] ~is [1, 2, 3, 4, 5, 6]
check [& [], & xs, & []] ~is xs
fun prepend(x, & tail): [x, & tail]
check prepend(1, 2, 3) ~is [1, 2, 3]
```

Bracket list constructions accept `& list_or_range_expression` at any element position,
including multiple splices and an optional trailing comma. Ordinary elements
contribute one value; each splice contributes its list or range elements in order.
Expressions are evaluated once, from left to right. A splice is checked before
later elements are evaluated, so an invalid operand stops subsequent effects and
reports a language error at its `&` source location. The result is a new immutable
list; source lists and their aliases remain unchanged. Nested lists remain
single elements unless explicitly spliced, and closures retain their captures.

These constructions work in defaults, local bindings and function bodies, with
imported values and with the call-splice forwarding path. Native
code shares the ordered value-assembly path with calls. See
`examples/list-splices.rhm` for source-order effects, empty and nested splices,
closures, exports and 10,000 native tail transfers.

Bracket constructions support immutable list and finite integer range operands.
The eager range budget above applies to each range splice. Other public `Listable` types, repetition splices (`...`), named `List[...]`
syntax, and multiple/non-final binding rest splices remain unsupported. Lists
still use copied Rust vectors rather than persistent tree lists. Calls and bracket
constructions both accept multiple splices at any position.

## Conditional forms

```rhombus
fun classify(n):
  cond
  | n < 0: "negative"
  | n == 0: "zero"
  | ~else: "positive"
check classify(0) ~is "zero"

when #true
| def message = "ready"
  println(message)
```

`cond` tests clauses in order and evaluates only the first body whose test is
not `#false`. A final `~else: body` or `~else expression` supplies a default.
Without a matching clause or default, execution reports a source-located language
error. `when` evaluates its body when the test is not `#false`; `unless` evaluates
its body only when the test is `#false`. Both return the selected body's result,
or `#void` when skipped. Each `when`/`unless` test is evaluated once. `cond`
skips all tests after its first match, and each form skips unselected bodies.

Clause bodies have local lexical scopes, and their final expressions inherit
tail position. This includes calls through `cond`, `when` and `unless` in native
functions. `if`, `when` and `unless` bar bodies accept a first inline statement
followed by aligned indented statements, including definitions. `cond` test
clauses use `test: body`, with inline bodies or indented blocks after the colon.

The bounded reader supports inline alternatives or vertically aligned bars, with
up to 64 test clauses plus an optional final `~else` per `cond`. General nested
Shrubbery layout and repetition/binding uses of these forms remain unsupported;
use explicit `block:` expressions or parentheses to group nested alternatives.
See `examples/conditionals.rhm` for ordering, truthiness, scope, effect-skipping
and 20,000-call tail-recursion checks.

## Optional positional arguments

```rhombus
fun sequence(x, y = x + 1, z = y + 1): [x, y, z]
check sequence(5) ~is [5, 6, 7]
check sequence(5, 10) ~is [5, 10, 11]
check sequence(5, 10, 20) ~is [5, 10, 20]
```

Named and anonymous functions accept trailing optional positional patterns with
`= expression` defaults. Omitted defaults are evaluated at call time, left to
right, after the function's arity is checked. Supplied arguments, including
`#false` and `#void`, skip their defaults. Earlier parameters are visible to a
default; its own parameter, later parameters and function-body definitions are
not. Outer bindings with those names remain visible, including to closures
created by defaults. Defaults are evaluated on each call, including tail calls,
and can read current mutable captured bindings.

Native code keeps a separate lexical prefix for each optional function's
parameters so default closures cannot accidentally see later/body bindings.
`examples/defaults.rhm` exercises timing, side effects, closure scope, exported
functions, higher-order calls and 10,000 tail transfers with omitted arguments.
Invalid argument counts report the accepted positional range before evaluating
any defaults; errors within a default retain that expression's source location.

This subset supports `= expression` defaults only. Block-form defaults, keyword
arguments and binding operators beyond the pattern subset remain unsupported.
Optional positional parameters must follow every required positional parameter.

## Function parameter patterns

```rhombus
fun total([x, y] = [1, 2]): x + y
check total() ~is 3
check total([4, 5]) ~is 9
fun split(first, & [second, & tail]): [first, second, tail]
check split(1, 2, 3, 4) ~is [1, 2, [3, 4]]
fun ignore(_, _, & _): 9
check ignore(1, 2, 3) ~is 9
```

Required, optional and rest parameters in named and anonymous functions accept
identifiers, mutable names, `_` discards, scalar literals and nested list patterns, using
the same shape checks as `def`/`let`. Each ordinary parameter consumes exactly
one positional argument, regardless of how many names its pattern binds. A
wildcard also consumes one position. The final `& pattern` receives the list of
remaining positional arguments; `& []` requires no extras, and `& [x, y]` requires
exactly two. Each nested list pattern can have one final rest subpattern.

The runtime checks positional arity before matching any parameters or evaluating
omitted defaults. Then it matches and binds each parameter from left to right,
evaluating an omitted default immediately before matching that parameter. A
mismatch stops later defaults, the rest match and the body. All supplied argument
expressions have already been evaluated by the caller, including later supplied
arguments. Rest shape checks happen after preceding matches/defaults and can
reject a suffix even when the function's minimum positional arity was satisfied.

Later defaults can read and assign to earlier mutable pattern names. Each
pattern's names become visible together after its match; closures created by its
default retain the lexical prefix before its own, later, rest and body bindings.
Mutable parameter assignments affect the call's bindings, leaving source lists
unchanged. Escaping closures preserve subsequent mutations. Duplicate names
within/across parameter patterns, the rest pattern and body definitions are
rejected; repeated discards are allowed, and local `let` can shadow parameters.

Matching lowers to the existing native Rust shape/extraction calls. Tail-call
transfers re-enter the same parameter matching path, with no growing Rust stack.
Mismatch diagnostics retain the parameter pattern's definition location; ordinary
arity errors retain the call location. `examples/parameter-patterns.rhm` covers
these rules, exported functions, higher-order captures, rest forwarding and
10,000 tail transfers through both required and optional destructuring.

This remains the documented pattern subset: annotation patterns,
keywords, block-form defaults, repetition bindings, multiple function cases and
extensible binding operators are not implemented. Function rest parameters are
still restricted to one final `& pattern`; call splices can appear at any argument
position and are not subject to that binding restriction.

## Rest parameters and call splicing

```rhombus
fun collect(& args): args
fun forward(f, & args): f(& args)
fun with_default(x, y = x + 1, & rest): [x, y, rest]
check forward(collect, 1, 2, 3) ~is [1, 2, 3]
check with_default(5) ~is [5, 6, []]
check with_default(& [5, 9, 10]) ~is [5, 9, [10]]
```

Named and anonymous functions accept one final `& pattern` parameter. Its
pattern receives an immutable list of positional arguments left after the
required and optional parameters, or an empty list when none remain. The runtime
checks the minimum positional arity before entering the body or evaluating defaults, with
no upper arity bound for rest functions. Defaults cannot see the rest binding;
an outer binding with the same name remains visible, including in default
closures. Rest pattern names are immutable unless marked `mutable`, and cannot
duplicate other parameter names or body definitions.

A call can mix ordinary arguments and multiple `& list_or_range_expression`
splices at any position, with an optional trailing comma. For example:

```rhombus
check collect(& [1, 2], 3, & [4], 5) ~is [1, 2, 3, 4, 5]
check collect(& [], & 1..3, 9) ~is [1, 2, 9]
```

Splice elements become separate positional arguments; empty operands supply
none. Arguments evaluate once in textual order, and each splice is validated
before later argument expressions. A bad splice fails at its `&` source location.
Arity checks, parameter matching and defaults occur after flattening. The same
path supports builtins, imported functions and supported methods. Input lists
remain immutable, and selected functions retain their captures and identity.

Evaluation order matches the current public implementation: ordinary calls and
calls with a single final splice evaluate the callee/receiver before arguments.
If any splice is non-final (including multiple splices), arguments evaluate and
splices validate **before** the computed callee/receiver and module-member lookup.
A splice failure therefore prevents that delayed callee from executing; a mutable
callee changed by a general splice operand is read afterward. This distinction
also applies to tail calls. The behavior follows the public
[function-call grammar](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/function-call.scrbl)
and its general-splice expansion, and is covered by reference comparisons.

Forwarded calls preserve native tail position. `examples/rest.rhm` covers final
splices and rest forwarding; `examples/call-splices.rhm` adds general argument
positions, evaluation and mutation order, empty/range splices, defaults/patterns,
module/method calls and 20,000 tail transfers without a growing Rust stack.

Splice operands currently support immutable lists and finite integer ranges
(with the eager range budget above); other public `Listable` types,
repetition call splices and keyword rest arguments remain unsupported.
Bracket list-construction splices are described above. Function rest parameters
still require a single final `& pattern`.

## Tail calls

```rhombus
fun sum(n, acc):
  if n == 0
  | acc
  | sum(n - 1, acc + n)
check sum(20000, 0) ~is 200010000
```

A compiled function returns either its value or a tail-call transfer containing
the already-evaluated callee, arguments and source location. The Rust runtime
executes transfers in a loop. Self calls, mutual recursion, closures, module
functions and calls through function parameters use the same path. Evaluation
order and arity/error diagnostics are preserved. The final expression of a body,
selected conditional branch, nested block, or evaluated right operand of `&&`/`||`
inherits tail position. Conditions, arguments, definition values and expressions
with work remaining after a call use ordinary calls.

`examples/tailcalls.rhm` exercises calls well beyond the old depth limit. The
runtime suite also executes 50,000 transfers on a Rust thread with a 64 KiB stack.
Non-tail recursion retains the 256-call guard and reports a language error.

This is **stack-safe tail calling, not yet bounded-space proper tail recursion**:
environments still accumulate in the arena, including dead environments from
tail calls. Long-running loops can exhaust heap memory. Garbage collection or
safe environment reclamation is still needed. Environments retained by escaping
closures are preserved; the implementation does not reuse their storage.

## Local modules

```rhombus
// math.rhm
#lang rhombus
export: square pi
fun square(x): x * x
def pi = 3.14
```

```rhombus
// main.rhm
#lang rhombus
import "math.rhm" as math
check math.square(4) ~is 16
println(math.pi)
```

Imports and exports support a single-line form or a colon followed by indented
clauses. Quoted `.rhm` paths resolve relative to the importing file, independently
of the compiler's working directory. Dependencies are canonicalized, loaded and
compiled into the executable; no Rhombus source files are read at runtime. A
module's definitions are private unless exported. Qualified function values can
be passed to other functions, and exported prefixes can be re-exported.

Try `build examples/modules/main.rhm -o modules-demo --offline` with `rhombusc`.
The example exercises a diamond dependency, initialization once, shared mutable
state, prefix re-exports, and function lookup before argument evaluation.

This is the initial file-module subset, not the full Rhombus module system.
Imports are restricted to module bodies and `.rhm` files. Package/Scheme imports,
submodules, compile-time phases, `open`, `expose`, renaming exports, `all_from`,
and `export def`/`export fun` are not implemented. Cycles are rejected with an
import-chain diagnostic; graphs are limited to 64 levels and 1,024 files.
Default prefixes must be supported identifiers; otherwise use `as`. Namespace
declarations and the full static namespace protocol are not implemented; prefixes
are currently represented by internal runtime values. Missing files, syntax
errors, duplicate aliases/exports, unbound exports and missing/private members of
known imported prefixes are diagnosed before native code generation.

The graph loader records each module's exported bindings and directly re-exported
import prefixes. A lexical resolver pass checks qualified accesses and calls
against that metadata, following aliases and chains such as `facade.state.count`.
Every loaded dependency is checked, including accesses in uncalled functions,
unselected branches and default expressions. Diagnostics identify the source
file, location, first missing component and its prefix. All compiler commands
that load a file graph perform this check before emitting output or invoking
Cargo. Runtime export guards are retained as well.

Checking stops at an ordinary exported value, so methods such as
`facade.state.items.length()` continue to work. Value types, method availability,
callability, arity and initialization remain dynamic checks. The linker does not
infer namespace values through definitions, parameters or returned values; only
direct import-prefix re-exports are statically followed. It reuses the native
frontend's existing lexical scopes, including default/parameter/block shadowing,
without implementing Rhombus's separate binding spaces or complete namespace
protocol. In particular, import-prefix/parameter name collisions in defaults can
still differ from the public implementation's binding-space rules. See
`examples/linking.rhm` for supported prefix chains, value methods and shadowing.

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
parameters, lexical scope, mutable assignment, and import/export declarations.
No third-party dependencies are used in this frontend.

Currently parsed: optional `#lang rhombus`; decimal, hexadecimal, octal and binary
numbers, rational and signed numeric literals, `#inf`, `#neginf`, and `#nan`; strings and `Char"…"` characters; quoted symbol/keyword literals (`#'name`, `#'~name`); `#true`, `#false`, `#void`;
lists with `&` construction splices; indexing and selected method calls;
arithmetic and comparison operators; qualified `bits.and`/`bits.or`/`bits.xor`
prefix `bits.not`, and symbolic `bits.(<<)`/`bits.(>>)`/`bits.(?)` operators
with explicit grouping at other operator-family
boundaries; `matches`/`!matches` binding tests, primitive `is_a`/`!is_a` predicates and `::` expression checks; short-circuit and `compose` operators; `def` and
`def mutable`; sequential `let` and `let mutable`; binding patterns as described
above; assignment; named/anonymous positional functions with trailing
`= expression` defaults, parameter patterns and a final `& pattern` rest; ordered
list/range splices in calls; inline and indented blocks; inline and vertically aligned `if`/`cond` alternatives;
`when`/`unless` bodies and native `while` loops; ordered `match` clauses and scalar literal patterns;
finite `..`/`..=` ranges and unbounded-from `start ..` ranges; parenthesized list/string/range `for` loops and `for List`
comprehensions; prefix loop guard clauses; `any`/`all` and single-value
`fold`/`values` and `math.sum`/`math.product` reducers; and single
`check actual ~is expected` statements; file imports and plain-name exports.
LF/CRLF, `//` comments, nested `/* */` comments, and Unicode identifiers/string contents have dedicated tests.

This frontend deliberately rejects unsupported forms. It does not implement the
full Shrubbery grammar, identifier escapes, syntax objects, hygienic macros,
custom operators, the full annotation protocol, general binding patterns, repetitions, the full module system,
classes/interfaces, keyword parameter declarations, repetition rest patterns, keyword and repetition call
splicing, repetition list splicing, block-form defaults, exceptions, or the standard
library. Multiline blocks inside delimiters are also not implemented. A successful
parse establishes membership in the current subset, not full Rhombus compatibility.

## Architecture and next increments

1. **Frontend** (initial subset implemented): source spans, lexer/layout, AST,
   parser and lexical resolver.
2. **Native compilation** (initial subset implemented): lower checked AST to Rust
   and compile native executables with a Rust runtime; exact integers/rationals,
   values, functions and core I/O.
3. **Local modules** (initial subset implemented): compile a dependency graph of
   file imports, exports and qualified references; extend the full module protocol.
4. **Reader/expander**: a faithful Shrubbery tree, source preservation, binding
   spaces, syntax objects, hygienic expansion and extensible precedence.
5. **Core language**: binding/annotation protocols, repetitions,
   classes/interfaces and control forms.
6. **Runtime and libraries**: garbage collection, environment reclamation, threads/events,
   exceptions, ports, collections, Unicode operations and package interoperability.
   Tail transfers are stack-safe; bounded-space tail recursion awaits environment
   reclamation.
7. **Compatibility**: port existing tests and use optional differential tests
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
[`guide/module-import.scrbl`](../rhombus/rhombus/scribblings/guide/module-import.scrbl),
[`guide/module-export.scrbl`](../rhombus/rhombus/scribblings/guide/module-export.scrbl),
[`guide/for.scrbl`](../rhombus/rhombus/scribblings/guide/for.scrbl),
[`reference/for.scrbl`](../rhombus/rhombus/scribblings/reference/for.scrbl),
[`reference/values.scrbl`](../rhombus/rhombus/scribblings/reference/values.scrbl),
[`reference/range.scrbl`](../rhombus/rhombus/scribblings/reference/range.scrbl),
[`reference/def.scrbl`](../rhombus/rhombus/scribblings/reference/def.scrbl),
[`reference/mutable.scrbl`](../rhombus/rhombus/scribblings/reference/mutable.scrbl),
[`reference/match.scrbl`](../rhombus/rhombus/scribblings/reference/match.scrbl),
[`reference/implicit.scrbl`](../rhombus/rhombus/scribblings/reference/implicit.scrbl),
[`reference/function.scrbl`](../rhombus/rhombus/scribblings/reference/function.scrbl),
[`reference/string.scrbl`](../rhombus/rhombus/scribblings/reference/string.scrbl),
[`reference/char.scrbl`](../rhombus/rhombus/scribblings/reference/char.scrbl),
[`reference/list.scrbl`](../rhombus/rhombus/scribblings/reference/list.scrbl),
[`reference/function-call.scrbl`](../rhombus/rhombus/scribblings/reference/function-call.scrbl),
[`reference/listable.scrbl`](../rhombus/rhombus/scribblings/reference/listable.scrbl),
[`reference/form.scrbl`](../rhombus/rhombus/scribblings/reference/form.scrbl),
[`reference/block.scrbl`](../rhombus/rhombus/scribblings/reference/block.scrbl),
[`reference/boolean.scrbl`](../rhombus/rhombus/scribblings/reference/boolean.scrbl),
[`guide/conditional.scrbl`](../rhombus/rhombus/scribblings/guide/conditional.scrbl),
[`reference/cond.scrbl`](../rhombus/rhombus/scribblings/reference/cond.scrbl),
and the [public Rhombus reference](https://docs.racket-lang.org/rhombus-reference/).
The new Rust code is original code under the repository's MIT OR Apache-2.0
license. Private or unpublished third-party works are not technical inputs.


## Rational common divisors and multiples

```rhombus
check math.gcd() ~is 0
check math.lcm() ~is 1
check math.gcd(-18, 24, 30) ~is 6
check math.lcm(1/2, 1/3, 1/4) ~is 1
check math.gcd(6.0, 9) ~is 3.0
check [6, -9, 0].map(math.gcd) ~is [6, 9, 0]
```

`math.gcd` and `math.lcm` accept any number of finite rational numbers. They
are first-class native functions, usable through imports, defaults, callbacks,
composition and positional splices. Exact fractions use arbitrary precision;
the rational gcd combines the gcd of numerators with the lcm of denominators,
and the rational lcm combines the lcm of numerators with the gcd of denominators.
Results are nonnegative. All arguments are validated, including those after a
zero that determines the result. Infinity, NaN and nonnumeric inputs fail at
the call site.

Float inputs contribute their exact binary fractions, and the final result is
rounded once to a float if any input is inexact. For `math.lcm`, an exact zero
instead produces exact zero unless an inexact zero is also present. Zero float
results are positive zero. This matches the public implementation's observed
zero behavior, including `math.lcm(0, -0.0)` returning `0.0`.

Float compatibility is incomplete: native reduction retains exact intermediate
fractions, while the public implementation can round or overflow intermediate
floating numerators and denominators. For example, native
`math.gcd(5e-324, 1.0)` returns `5e-324` and `math.lcm(5e-324, 1.0)` returns
`1.0`; the public reference currently rejects both after an intermediate
infinity. Other mixed/inexact cases can differ through intermediate rounding.
Final conversion can overflow to infinity or underflow to zero. No new numeric
dependencies are required.

`examples/rational-divisors.rhm` covers compatible exact and inexact cases,
large fractions, signed zero, saved module exports, namespace shadowing,
callbacks, splices, effect ordering and 10,000 tail calls. Runtime tests also
cover the documented native-only extreme-float behavior. The public reference
is used only as an optional development oracle, never by the native build or
runtime. Public API reference:
[Rhombus numeric functions](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/number.scrbl).


## Checked function result annotations

```rhombus
fun size(xs) :: Int: xs.length()
fun identity(value) :: Any: value
fun make(offset = 2) :: Function:
  fun(value) :: Int: offset + value
check size([1, 2, 3]) ~is 3
check make()(3) ~is 5
```

Named functions and anonymous `fun` expressions accept one checked primitive
result annotation between their parameter list and body: `fun (...) :: Int: ...`.
The supported names are the same closed primitive set as `is_a` and expression
`::` checks. A parenthesized single annotation, such as `:: (Int)`, is also
accepted. Defaults, required/rest parameter patterns, imports, saved function
values, callbacks and composition retain their existing behavior.

The body runs once, and its final value is checked without conversion or
reconstruction. Exactness, signed zero, NaN bits and shared collection storage
are preserved. A mismatch reports `function result annotation failed` at the
result annotation's source position, after body effects and before the caller's
later effects. Errors raised inside the body retain their original source sites.

Primitive result contracts preserve structural tail transfers through the
native trampoline. Deferred predicates are checked from the innermost return
outward before the final value reaches the caller. `:: Any` remains elided.
Ordinary non-tail calls still count toward the depth limit of 256; the checked
result tail-transfer section below describes storage and remaining limits.

Result annotations resolve outside their own parameter and body bindings, so
`fun f(Int) :: Int: Int` is accepted. Surrounding expression bindings that shadow
an annotation name are rejected. Declaration-header scope remains conservative:
this native resolver also rejects a name bound by the annotated definition itself
or by a later definition in the same surrounding body. The public expander can
resolve the primitive annotation in those cases. User-defined annotations,
converters, checked mutable binding annotations, `:~`,
multiple result values, multi-case declarations and the full static-information
protocol remain unsupported.

`examples/result-annotations.rhm` covers the successful primitive predicates,
exact and floating values, exports, defaults, rest/destructuring patterns,
annotation-name shadowing by parameters and body locals, callbacks, composition,
body effects and 10,000 native tail transfers. Separate tests cover mismatches,
inner errors and genuinely non-tail checked recursion. The optional public-reference suite
includes this example; native compilation and execution do not invoke Racket.
Public specification:
[Rhombus function declarations and expressions](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/function.scrbl).


## Character properties and encoding lengths

```rhombus
check Char"λ".is_alphabetic() ~is #true
check Char"λ".is_lowercase() ~is #true
check Char"Ⅷ".is_numeric() ~is #true
check Char"\n".is_blank() ~is #false
check Char"\u00a0".is_blank() ~is #true
check Char"😀".utf8_length() ~is 4
check [Char"λ", Char"a"].map(Char.to_int) ~is [955, 97]
```

The following operations accept one character through `Char.operation(ch)`,
or no extra arguments through `ch.operation()`. Namespace operations are
first-class native functions, usable through imports, defaults, callbacks,
composition and positional splices.

| Operation | Result |
| --- | --- |
| `is_alphabetic` | Unicode 16 Alphabetic property |
| `is_lowercase` | Unicode 16 Lowercase property, including non-letter lowercase characters |
| `is_uppercase` | Unicode 16 Uppercase property, including non-letter uppercase characters |
| `is_numeric` | Unicode 16 Numeric_Type=Decimal, Digit or Numeric |
| `is_whitespace` | Unicode whitespace property |
| `is_blank` | Tab or a space separator (general category Zs) |
| `to_int` | Exact Unicode scalar value |
| `utf8_length` | Exact byte count of the scalar's UTF-8 encoding, from one to four |

Whitespace and blank are distinct: line separators, newline, vertical tab, form
feed and NEL are whitespace but are not blanks. Nonbreaking space is both.
Zero-width space and the Mongolian vowel separator are neither. Numeric
classification includes superscript digits and Roman numerals; a CJK character
such as `四` is both alphabetic and numeric under the documented Numeric_Type
classification (see the compatibility note in the later numeric section).
Character and string `utf8_length` methods coexist; the latter still counts the
whole string's UTF-8 bytes.

Alphabetic and lower/uppercase classifications use pinned Unicode 16 derived
properties, as detailed in the later letter property section. Whitespace still
uses the Rust standard library's Unicode tables, whose version follows the
compiling Rust toolchain. Results can differ from public Rhombus implementations
using other Unicode versions. Blank uses the current Zs separator set plus Tab.
No new dependencies or locale settings are involved.

Char upcase/downcase/titlecase and simple folding are supported as described in
the later character case sections. The extended-pictographic predicate and
character grapheme properties are supported as described in the later grapheme
property section. General categories and titlecase/symbolic/punctuation/graphic
predicates are supported as described in the later Unicode character category
section. ISO controls are supported as described in the character ISO-control section.
`examples/character-properties.rhm` covers Unicode classifications, encoding
boundaries, saved exports, namespace shadowing by imports, callbacks, splices,
effect order and 10,000 tail calls. It is included in the optional public-reference
suite; native compilation and execution never invoke Racket.

Public references: [Rhombus characters](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/char.scrbl),
[public character operations](https://github.com/donomii/rhombus/blob/master/rhombus-lib/rhombus/private/amalgam/char.rkt),
and [Rust character properties and Unicode version](https://doc.rust-lang.org/std/primitive.char.html).

## Boolean binding tests

```rhombus
check [1, [2, 3]] matches [1, [_, _]] ~is #true
check [1, 2, 3] matches [1, & [2, 3]] ~is #true
check [1] !matches [_, _] ~is #true
check [1, 2] matches [x, x] ~is #true
```

`value matches pattern` evaluates its operand once and returns whether the
pattern fits. `!matches` (also spelled `! matches`) negates the result. The
closed pattern subset includes names, `mutable` names, `_`, scalar literals,
nested lists, a single final `&` rest pattern, and the qualified built-in
List forms described below. Parentheses group patterns,
including within lists and existing binding contexts. Pattern names do not
refer to existing variables, introduce variables, or enforce equality between
repeated names. A list shape or literal mismatch returns a boolean; operand
errors still propagate with their original source locations.

The operators have equivalence precedence. Following expression operators
consume the boolean result: `1 matches x && #false` is false, and
`1 matches x :: Boolean` checks the result. A preceding ordinary comparison
requires grouping, as in `(1 == 2) matches #false`. Use explicit grouping before
postfix expression operators. Beyond the closed `List.cons`/`List.empty` forms
described below, binding applications and qualified patterns are rejected. Binding annotations such as `(x :: Int)`, pattern combinations,
repetitions, custom binding macros, and general binding protocols remain
unsupported.

The compiler emits native Rust shape/literal probes without allocating lexical
bindings. It currently reuses list destructuring, including temporary element
clones and rest-list copies; it does not claim allocation-free matching. An
operand call must return before testing, so it is not a tail call, even for `_`.
Surrounding tail recursion retains the existing trampoline behavior.

`examples/matches.rhm` covers nesting, rest patterns, all supported literal
categories, duplicate names, scope isolation, imports, callbacks, guards,
short-circuiting, evaluation count, precedence and 10,000 tail transfers. The
optional differential suite includes this example. Semantics were checked
against the public Rhombus implementation and its
[match and binding-test reference](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/match.scrbl).

## First-class string operations

```rhombus
check ["a", "λ", "😀"].map(String.utf8_length) ~is [1, 2, 4]
check String.substring("aλ😀z", 1..=2) ~is "λ😀"
check String.slice("aλ😀z", -2) ~is "😀z"
check Function.map(String.get, ["aλ", "😀x"], [1, 0]) ~is [Char"λ", Char"😀"]
check (String.length compose String.append)("a", "λ", "😀") ~is 3
```

The following namespace functions share the existing immutable string receiver
implementations. All indices and search positions count Unicode scalar values,
and UTF-8 lengths count encoded bytes. Search remains literal and case-sensitive.

| Function | Positional arguments |
| --- | --- |
| `String.length` | `text` |
| `String.get` | `text, index` |
| `String.append` | zero or more strings |
| `String.substring` | `text, range` or `text, start, end` |
| `String.slice` | `text, start, end = text.length()` |
| `String.find` | `text, substring` |
| `String.contains` | `text, substring` |
| `String.starts_with` | `text, prefix` |
| `String.ends_with` | `text, suffix` |
| `String.utf8_length` | `text, start = 0, end = text.length()` |
| `String.to_list` | `text` |
| `String.to_sequence` | `text` |

Function values can be saved, exported, composed, passed to callbacks and called
through positional splices. Their required/optional/variadic arities apply even
when a callback visits no elements. Lexical bindings and imported prefixes named
`String` keep their usual precedence over the native namespace.

`append` with no arguments returns the empty string. `get` returns a character,
`to_list` produces a list of characters, and `to_sequence` produces a reusable
lazy scalar sequence. Namespaced functions require actual immutable string
values; they do not implicitly convert lists, characters or other values. List
receiver methods and character UTF-8 lengths retain their separate behavior.

Append and slices copy their results; append has no additional result-size budget
in this implementation. This increment adds no mutable strings, generalized
`ReadableString` protocol, grapheme operations, regex matching, or bound receiver
method values. Explicit normalization functions are described below. Other String members remain explicit gaps.

`examples/string-functions.rhm` covers Unicode, optional bounds, rest/spliced
arguments, imports, prefix shadowing, callbacks, composition, evaluation order and
10,000 surrounding tail transfers. It is included in the optional differential
suite and was checked against the public Rhombus implementation and
[string reference](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/string.scrbl).

### Exponentiation as a function

```rhombus
check math.expt(2, 100) ~is 1267650600228229401496703205376
check math.expt(2/3, -3) ~is 27/8
check Function.map(math.expt, [2, 3], [3, 2]) ~is [8, 9]
check (to_string compose math.expt)(2, 10) ~is "1024"
```

`math.expt(base, power)` is a first-class function accepting exactly two
positional numbers. It shares the native `**` arithmetic implementation,
including exact rational results for exact integer powers, inexact powers,
source-located errors, and the absolute exact exponent limit of 1,000,000
for general exact powers (constant zero/one identities are evaluated directly).
Aliases, exported function values, call splices, function iteration, and tail
calls work without a Scheme runtime. See `examples/expt.rhm`.

This exposes the existing exponentiation subset; it does not complete the
public numeric API. General exact fractional powers (even perfect roots) and
complex results remain unsupported. Outside the exact constant identities below,
mixed exact/inexact inputs use Rust `f64::powf` after float conversion, so large
exact operands can overflow or underflow before exponentiation. Float results
otherwise follow the host's floating-point exponentiation implementation.
The API reference is the public
[Rhombus number documentation source](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/number.scrbl).

### Unicode string case conversion

```rhombus
check "Straße ﬃ".upcase() ~is "STRASSE FFI"
check "ΟΣ".downcase() ~is "ος"
check ["Straße", "世界"].map(String.upcase) ~is ["STRASSE", "世界"]
```

`String.upcase(text)` and `String.downcase(text)` accept one immutable string
and return a new immutable string. Receiver forms take no arguments. These
are first-class functions, so aliases, exported values, callbacks, composition,
splices, and tail calls work as for other native String functions.

Conversions use Rust's locale-independent Unicode string mappings, including
multi-scalar expansions and contextual Greek final sigma. They preserve
combining marks and do not normalize text. Unicode data follows the compiling
Rust toolchain, so mappings of newly assigned characters may differ between
Rust versions and the public Racket implementation. The regression fixtures
exercise established mappings on both supported Rust toolchains.

Converted results are limited to 16 MiB of UTF-8. Scalar mappings preflight the
result byte budget (contextual sigma variants have equal byte lengths), and the
actual result length is checked again. Rust's standard-library conversion and
the final reference-counted string allocation retain their normal allocation
failure behavior; these are not fallible-allocation guarantees.

Full string case folding is described in its later section. Title casing,
locale-sensitive conversion, mutable strings and the general ReadableString
protocol remain unsupported. Unicode
normalization is a separate operation described below. See `examples/string-case.rhm` and the public
[Rhombus String documentation source](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/string.scrbl)
and [Rust Unicode string conversion documentation](https://doc.rust-lang.org/std/primitive.str.html#method.to_lowercase).

### Range enclosure and connection

```rhombus
check Range.encloses(1..5, 2..4, 2..3) ~is #true
check (1..3).is_connected(3..5) ~is #true
check (1..=2).is_connected(3..5) ~is #false
```

`Range.encloses(...)` tests successive ranges in enclosing order. Zero or one
range returns true. `range.encloses(...)` starts the chain with the receiver.
Every argument must be a range, including arguments after an earlier pair
fails the enclosure test. `Range.is_connected(left, right)` and
`left.is_connected(right)` test whether the represented bounds touch or overlap.
Both functions are first-class values supporting imports, callbacks, composition,
splices, and tail calls.

These operations compare exact bounds directly, without enumeration, floating
conversion, or machine-integer narrowing. They accept all currently supported
bounded and unbounded-from ranges. Empty ranges retain their represented
position: `(1..3).encloses(3..3)` is true, but enclosing `10..10` is false.
Connection uses the represented endpoints, not canonicalized integer sets:
`1..3` connects with `3..5`, while `1..=2` does not connect with `3..5`.
Inclusive and exclusive ending bounds are also distinguished in enclosure.

Excluded starting bounds, unbounded-to/full ranges, overlap/intersection
operations, and general range protocols remain unsupported. This increment does
not change range equality, canonicalization, slicing, or iteration. See
`examples/range-relations.rhm` and the public
[Rhombus Range documentation source](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/range.scrbl).


### Exact exponentiation identities

The shared `**` and `math.expt` arithmetic preserves exact constant results:

```rhombus
check (0 ** 2.0) ~is 0
check math.expt(1, #nan) ~is 1
check (#inf ** 0) ~is 1
check math.expt(0, 1 / (10 ** 400)) ~is 0
```

An exact zero exponent returns exact one for every supported numeric base.
Exact one raised to any supported numeric exponent returns exact one. Exact
zero raised to a positive real exponent returns exact zero; a negative exponent
reports division by zero, including an inexact negative exponent. Sign tests on
exact exponents use the exact rational value, so tiny fractions do not underflow
before the test. These constant results bypass the general exact exponent
resource guard, without constructing an enormous power.

Inexact zero exponents retain inexact results unless the base is exact one.
For example, `0 ** -0.0` returns `1.0`; `0 ** #nan` remains NaN. Inexact zero
bases keep their ordinary float behavior, including `-0.0 ** 3` and
`math.expt(0.0, -1)`. Both operands are still evaluated and validated as numbers
before applying an identity. Other fractional exact powers and complex results
remain unsupported. See `examples/expt-identities.rhm`.


### Spanning ranges

```rhombus
check (1..3).span(5..=8) ~is (1..=8)
check Range.span(5.., 1..3, -2..=8) ~is (-2..)
check Function.map(Range.span, [1..3], [5..7]) ~is [1..7]
```

`Range.span(first, ...)` requires at least one range and returns the smallest
range enclosing all inputs. `first.span(...)` allows zero additional ranges.
These are first-class native function and receiver forms, with the usual
imports, callbacks, composition, splices, and tail calls.

Spanning compares exact bounds directly without enumeration or float conversion.
It chooses the smallest starting bound and greatest ending bound; equal ending
bounds include the endpoint if either input includes it. An unbounded ending
bound wins over finite bounds, but all later arguments are still validated.
Empty ranges keep their represented position: spanning `3..3` and `10..10`
produces `3..10`. This operates on represented bounds, as do the existing
range relation functions, rather than first canonicalizing integer sets.

Inputs remain immutable. A single input retains its shared range storage;
combining inputs uses copy-on-write range storage. Results remain ordinary
ranges usable with enclosure, connection, iteration, canonicalization, and
supported collection slicing. The previously documented range-form and general
range-protocol gaps remain; intersection is covered below and gap construction
remains unsupported.
See `examples/range-span.rhm` and the public
[Rhombus Range documentation source](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/range.scrbl).

### Variadic numeric comparison functions

```rhombus
check math.equal(1, 1.0, 1) ~is #true
check math.less(#neginf, -1, 0, #inf) ~is #true
check [3, 1, 2].sort(math.less) ~is [1, 2, 3]
```

`math.equal`, `math.less`, `math.less_or_equal`, `math.greater`, and
`math.greater_or_equal` accept any number of numeric arguments. They test
successive pairs in the requested relation. Zero or one numeric argument
returns true, including a single NaN. A pair involving NaN is unordered and
therefore makes the result false. All arguments are validated as numbers,
even when an earlier pair fails or is unordered.

`math.equal` compares numeric values rather than the exactness-aware structural
equality used by `==`: exact `1` and inexact `1.0` compare numerically equal,
and signed zeros compare numerically equal. Mixed comparisons preserve exact
precision, so `math.equal(1/10, 0.1)` is false and a large exact integer is not
rounded to a float before comparison. These functions share the native numeric
ordering implementation; existing equality and ordering operators are unchanged.

The functions support aliases, exported values, callbacks, composition, splices,
and tail calls. They accept the current real-number subset, not strings,
characters, or other comparable values. Complex numbers remain unsupported. See
`examples/numeric-comparisons.rhm` and the public
[Rhombus number documentation source](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/number.scrbl).


### Numeric comparison operators

```rhombus
check (1 .= 1.0) ~is #true
check (#nan .!= #nan) ~is #true
check (9007199254740993 .> 9007199254740992.0) ~is #true
```

The numeric-only operators `.=`, `.!=`, `.<`, `.<=`, `.>`, and `.>=` use the
same exact mixed-number ordering as the numeric comparison functions. Equality
ignores exactness and zero signs; NaN is numerically unequal to every value,
including itself. Ordering involving NaN returns false. Both operands must be
numbers; strings, characters, booleans, lists, and ranges are rejected. Existing
structural equality and generic ordering operators retain their behavior.

The lexer distinguishes these operators from decimal points, range operators,
and member-access dots, including adjacent forms such as `1.0.=1`. Arithmetic
binds more tightly and logical conjunction/disjunction less tightly. This follows
the current frontend's non-associative comparison subset: parenthesize comparisons
when mixing or chaining them, and parenthesize range operands explicitly. The
complete public operator-order lattice is still not implemented. There are no
Flonum-specific code-generation optimizations in this dynamic Rust backend.

Both operands are evaluated in source order before runtime numeric validation.
See `examples/numeric-operators.rhm` and the public
[Rhombus equality documentation source](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/equal.scrbl)
and [number documentation source](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/number.scrbl).

### Immutable list properties

```rhombus
check [1, 2, 3].first ~is 1
check [1, 2, 3].last ~is 3
check [1, 2, 3].rest ~is [2, 3]
```

Nonempty immutable lists expose `.first`, `.last`, and `.rest` as values,
without parentheses. The first two return the selected element with its original
value kind, including false, void, and functions. `.rest` returns a new immutable
list containing all but the first element; a singleton's rest is empty. Empty
lists and non-list receivers report source-located errors.

Properties compose with exported values and other property selections, such as
`saved.items.rest.first`. Module export checks remain in place, including in
unreachable branches, and properties re-read live exported bindings. An export
itself named `first`, `last`, or `rest` remains an ordinary module export.

A function-valued property can be called directly, as in
`[math.abs].first(-3)`. The receiver/property is selected before ordinary
arguments; a non-final positional splice retains the existing argument-first
call order. Lookup failures and non-callable elements retain those evaluation
rules. Function-valued property calls also support native tail transfers.

The native vector-backed representation makes first/last access constant-time
and rest construction linear in list length. Inputs are unchanged; rest clones
element handles and retains ordinary list-allocation behavior. No new list-length
budget or fallible-allocation guarantee is introduced.
This does not add mutable lists, the general property protocol, bound method
values, or saved receiver method values. The qualified accessor functions are
supported as described below. See `examples/list-properties.rhm` and the
public [Rhombus List documentation source](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/list.scrbl).


## Nonempty immutable list annotation

`NonemptyList` is supported wherever the native predicate annotation subset is
accepted: `is_a`/`!is_a`, checked expressions (`::`), immutable `def`/`let` patterns,
ordinary positional parameter checks, and single function result annotations. It
accepts an immutable list with at least one element, including
`[#false]`, `[#void]`, and `[[]]`; it rejects the empty list and all other value
kinds. This is a constant-time length check and does not traverse, copy, convert,
or constrain the elements. Successful checks preserve the original shared list
storage, including callable elements.

```rhombus
check [#false] is_a NonemptyList ~is #true
check [] !is_a NonemptyList ~is #true
fun singleton(value) :: NonemptyList: [value]
check (singleton(7) :: NonemptyList).first ~is 7
```

The existing annotation scope, evaluation order, source errors, and recursion
limits also apply. Result checks run after the body returns; structural tail
calls defer checked `NonemptyList` results through the runtime trampoline, while
non-tail calls retain the native call-depth limit. No static method information
is attached. `NonemptyList.of(...)` and nested immutable patterns are supported;
checked mutable binding patterns, unchecked `:~` annotations and user-defined
annotations remain unsupported. See the public
[Rhombus List documentation source](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/list.scrbl).
`examples/nonempty-list.rhm` exercises imports, callbacks, list properties,
filters, effects, and tail transfers, and is included in the optional reference
comparison.


## Native function utilities

`Function.pass`, `Function.count`, and `Function.black_box` are first-class
native functions. They support aliases, exports, positional list/range splices,
callbacks, composition, and tail transfers through the same call path as other
native functions.

* `Function.pass(...)` accepts any number of positional arguments and returns
  `#void`. Every argument is evaluated normally, in order, and argument errors
  propagate before the function runs.
* `Function.count(...)` accepts any number of positional arguments and returns
  their count as an exact nonnegative integer. A list supplied as one argument
  counts once; a spliced list contributes its number of elements.
* `Function.black_box(value)` requires exactly one argument and returns that
  original value, preserving shared storage and floating-point bits. Its native
  implementation moves the value through Rust's `std::hint::black_box`
  optimization barrier. As documented by Rust, suppression of optimizations is
  best effort and depends on the compiler/platform; only identity behavior is a
  semantic guarantee of this native implementation.

```rhombus
check Function.pass(1, #false) ~is #void
check Function.count([1, 2], & [3, 4]) ~is 3
check Function.black_box([#false]).first ~is #false
check Function.map(Function.count, [1, 2], [3, 4]) ~is [2, 2]
```

Calls currently construct ordinary argument vectors, including `pass` and
`count`; repetition-specific call elimination is not implemented. Keyword
arguments for these operations, keyword splices, repetition arguments, and
static-information propagation remain outside the native subset. In particular, `pass` currently
supports positional arguments only. These are namespace functions, not bound
methods on arbitrary values. See the public
[Rhombus Function documentation source](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/function.scrbl)
and [Rust black_box documentation](https://doc.rust-lang.org/std/hint/fn.black_box.html).
`examples/function-utilities.rhm` is included in the optional reference comparison
and covers imports, namespace shadowing, splices, callbacks, effects, and native
tail transfers.


## Exact integer bit inspection

`bits.length(integer)` counts the remaining bits after identical leading sign
bits are removed from the semi-infinite two's-complement representation. It
returns an exact nonnegative integer, including zero for both `0` and `-1`.
`bits.field(integer, start, end)` extracts bits from the inclusive `start`
position to the exclusive `end` position, counting from the least significant
bit, and returns an exact nonnegative integer.

```rhombus
check bits.length(-2) ~is 1
check bits.length(2 ** 4096) ~is 4097
check bits.field(255, 1, 4) ~is 7
check bits.field(-1, 8, 16) ~is 255
check Function.map(bits.field, [255, -1], [1, 4], [4, 8]) ~is [7, 15]
```

Both functions require exact integers. Inexact integers, fractions, infinities,
NaN, and other value kinds are rejected. Positions must be exact nonnegative
integers with `start <= end`; an empty field returns zero after validating all
arguments. Arbitrary-precision positions are compared before narrowing. Shifts
beyond the stored magnitude use sign extension directly, so a tiny field at a
huge position does not allocate or enumerate the skipped bits. No conversion
through floating point occurs.

Masks constructed for field extraction are limited to 1,000,000 bits. Exceeding
that bound reports a source-located language error before constructing a mask.
An empty selection, or a selection covering all remaining bits of a nonnegative
integer, needs no mask and bypasses that limit, even for an enormous end
position. This mask budget is a native implementation limit, not a public
Rhombus language limit or a general fallible-allocation guarantee.

These are first-class namespace functions supporting aliases, imports,
composition, callbacks, positional splices, and native tail transfers. They are
not methods on arbitrary receiver values. Lexical bindings, including import
aliases, shadow the `bits` prefix. Bitwise logical operators, shifts, and bit tests are described below. See the public
[Rhombus Number documentation source](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/number.scrbl).
`examples/bit-inspection.rhm` covers signed and large exact integers,
imports, effects, callbacks, and tail transfers, and is registered in the optional
reference comparison. `examples/bit-inspection-native.rhm` separately checks
arbitrary-precision positions beyond machine size. Those extreme cases are
excluded from the reference suite because the local public reference did not
complete them within a bounded development check. Native runtime tests also
cover mask-budget boundaries.


## Qualified bitwise logical operators

The parser and native runtime support infix `bits.and`, `bits.or`, `bits.xor`,
and prefix `bits.not` over exact integers. They operate on a semi-infinite
two's-complement representation, including negative and arbitrary-precision
integers, without floating-point conversion. Inexact integers, fractional
rationals, and nonnumeric values are rejected with source-located errors.

```rhombus
check 5 bits.and 3 ~is 1
check -1 bits.xor 255 ~is -256
check bits.not 3 ~is -4
check bits.not 3 bits.and 7 ~is 4
check 1 bits.or 2 bits.and 4 ~is 1
check (5 bits.and 3) == 1 ~is #true
```

Within this family, negation binds before conjunction, which binds before
both disjunction and exclusive-or. Infix operators associate to the left.
Signed numeric literals are accepted as operands. Qualified names may contain
ordinary whitespace or comments between their tokens. Calls, indexing, and list
properties remain available as operands; both binary operands are evaluated
left to right before integer validation.

This initial subset requires explicit parentheses when mixing bitwise and other
operator families, including comparisons and annotations. The public operator
order is a partial order with some additional valid unparenthesized combinations;
those combinations are deliberately diagnosed here rather than assigned a
conflicting total precedence. Use `(a bits.and b) == c`, `(a + b) bits.or c`,
`bits.not (a + b)`, or `(a bits.or b) :: Int`.

These names are operators, not first-class namespace functions. Wrap them in a
function for callbacks or exports, as in `fun mask(n): n bits.and 255`.
Custom operator namespaces and aliases are not supported. If any lexical
expression binding shadows the `bits` prefix, including a forward binding or
import alias, native operator use is conservatively rejected. Ordinary
`bits.length`/`bits.field` function calls retain their existing namespace-shadowing
behavior. Custom operators and the full operator-order lattice remain gaps. No static annotation information is attached to operator results.

`examples/bitwise-operators.rhm` covers signed and large integers, internal
precedence, grouping, imports, callbacks, effects, and tail transfers through
wrapper functions; it is registered in the optional reference suite. Shifts and
bit tests extend this family as described below. References:
the public [Number documentation](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/number.scrbl)
and [operator-order documentation](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/meta/operator-order.scrbl).


## Qualified shifts and bit tests

The bitwise operator family also supports `integer bits.(<<) count`,
`integer bits.(>>) count`, and `integer bits.(?) position`. Values must be exact
integers; counts and positions must be exact nonnegative integers. Arithmetic
right shift preserves the sign, and bit testing returns a boolean, using the
same semi-infinite two's-complement interpretation as the logical operators.

```rhombus
check -5 bits.(>>) 2 ~is -2
check 1 bits.(<<) 4096 ~is (2 ** 4096)
check -256 bits.(?) 8 ~is #true
check (8 bits.(?) 3) && #true ~is #true
```

Within this family, negation binds before shifts, then conjunction,
then disjunction/xor, then bit tests. Infix operators are left-associative,
including mixed left/right shifts. For example, `1 bits.(<<) 2 bits.or 1`
evaluates the shift first and returns 5. Use `1 bits.(<<) (2 bits.or 1)` to
shift by the disjunction instead. This follows the public
[operator-order implementation](https://github.com/donomii/rhombus/blob/master/rhombus-lib/rhombus/private/amalgam/order-primitive.rkt)
and differential checks; the prose operator-order declaration lists a different
shift ordering.
The existing requirement for explicit grouping with other operator families
continues to apply. Symbolic operators require the qualified `bits.(...)`
spelling; unqualified shift/test symbols and custom aliases are unsupported.
Whitespace and comments may separate the qualified tokens.

Positions remain arbitrary precision until exact bounds comparisons show they
can be narrowed. Right shifts and tests above the stored magnitude produce the
sign extension directly; they do not allocate or enumerate skipped bits. Field
extraction reuses the same checked right-shift helper. Bit tests read the
existing integer representation without constructing a shifted integer.

A nonzero left-shift operand may grow by at most 1,000,000 bit positions per
operation. Larger counts report a source-located language error before shifting.
An exact zero shifted by any valid natural count stays zero and bypasses the
growth budget. Invalid counts are still rejected for zero. This budget is a
native implementation limit, not a public language limit, a limit on total
integer size, or a general fallible-allocation guarantee.

The native examples exercise module wrappers, callbacks, positional splices,
precedence, effects, 4096-bit results, and 10,000 tail transfers. The shared
`examples/bitwise-shifts.rhm` is in the optional public-reference suite;
`examples/bitwise-shifts-native.rhm` separately checks positions beyond machine
size, without claiming differential verification of those extreme cases.
Runtime regression tests cover signed machine-integer behavior and both sides
of the growth budget. Public references remain the Number and operator-order
documentation linked above.

## Checked positional parameter annotations

```rhombus
fun add(x :: Int, increment :: Nat = 2) :: Int: x + increment
fun sum_pair([a, b] :: List): a + b
check add(3) ~is 5
check sum_pair([2, 3]) ~is 5
```

Named and anonymous functions accept one outer primitive `:: Annotation` on each
ordinary positional parameter pattern, before its optional default. The closed
primitive set is shared with expression and result checks; a parenthesized
primitive name is accepted. The check constrains the whole incoming value, not
each element of a destructured pattern. It also applies to `_` and literal
patterns. Required, optional and unannotated final rest parameters retain their
existing arity and binding behavior.

At invocation, explicit arguments have already been evaluated using the ordinary
call/splice rules. Parameters are then processed left to right: select the
argument or evaluate its default once, check it without conversion, and bind its
pattern before continuing to the next parameter. Earlier bindings are visible
to later defaults and their closures. A mismatch reports `function parameter
annotation failed` at the annotation's source position, before that pattern,
later defaults, or the body run. Argument/default errors retain their original
source sites. A successful check preserves exactness, float bits, callable
values and shared collection storage.

Parameter checks do not add a return-time obligation, so they preserve native
tail transfers, including mutual recursion and defaulted arguments. Every
function entry checks the supplied values again. Result annotations retain their
separate rules: checked results other than `Any` require ordinary returns.

All header annotations resolve outside the function's own parameter and body
bindings. As with result checks, surrounding expression bindings conservatively
shadow primitive names, including forward and self bindings. No static method
information is attached. Checked mutable parameter patterns are rejected until
assignment checks are implemented. Annotated rest parameters, annotations nested
inside patterns, checked `match`/loop bindings, converters,
compound/user-defined annotations, unchecked `:~`, keyword parameters and
multiple-value contracts remain unsupported.

`examples/parameter-annotations.rhm` covers primitive classes, imports, callbacks,
composition, defaults and their effects/closures, destructuring, splices, and
10,000 tail transfers. The optional public-reference suite includes it; native
builds and execution do not invoke Racket. Failure regressions cover explicit and
defaulted mismatches, pattern ordering, preserved errors and checks on later tail
entries. Public specification:
[Rhombus function declarations and expressions](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/function.scrbl).

## Checked immutable bindings

```rhombus
def size :: Int = 3
let [x, y] :: List = [size, size + 1]
check [x, y] ~is [3, 4]
def answer :: (Int):
  let value :: Int = 5
  value
```

An immutable `def` or `let` pattern accepts one outer primitive `:: Annotation`
before `=` or the initializer's block colon. The supported primitive set is the
same as expression and function-header checks. The annotation constrains the
whole incoming value; it does not constrain individual destructured elements.
Names, list patterns (including nested lists and final rest), literals and
discards are supported. An annotated discard still checks its value.

The initializer runs once. Its result is checked without conversion before the
pattern is matched and before any of its names are initialized. A failed check
reports `annotation check failed` at the annotation's source position and stops
later statements; initializer errors keep their original sites. Successful
checks preserve exactness, signed zero, NaN bits, callable values and shared
collection storage. All pattern checks finish before any bound name is
initialized.

Definitions retain their recursive lexical scope and use-before-initialization
checks. A sequential `let` initializer and annotation use the preceding lexical
prefix; shadowing an earlier `let` does not change captured closures. Exports
retain the same runtime values and scope rules. Initializer calls retain the
existing ordinary-call behavior, while later body calls can still transfer in
tail position. Annotation checks within a tail-recursive body run at every
iteration without accumulating native call frames; the existing arena memory
reclamation gap remains.

Annotations resolve before initializer-local bindings and before a `let` exposes
its own names. Surrounding expression bindings conservatively shadow primitive
names. A `def` also rejects a primitive name bound by itself or by a later `def`
in that body, following the existing declaration-header policy. No static method
information is attached. Checked mutable bindings are rejected until assignment
checks exist. Nested annotations, checked `match`/loop patterns, annotated rest
parameters, converters, custom/compound annotations, unchecked `:~` and multiple
values remain unsupported. Parenthesized annotation names are accepted;
annotations inside a parenthesized binding pattern remain outside this subset.

`examples/binding-annotations.rhm` covers primitive classes, expression/block
initializers, destructuring, effects, sequential shadowing and closures, exports,
callbacks, composition, splices and 10,000 tail transfers. It is registered for
the optional public-reference comparison. Native failure tests cover discarded
checks, annotation-before-pattern ordering, original initializer errors and
use-before-initialization. No Racket compiler or runtime is used by native builds
or execution. Public references:
[Rhombus checked annotations](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/annotation.scrbl)
and [definitions and sequential bindings](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/def.scrbl).

## Unicode string normalization

```rhombus
check "e\u0301".normalize_nfc() ~is "é"
check String.normalize_nfd("é") ~is "e\u0301"
check "①ﬃＡ".normalize_nfkc() ~is "1ffiA"
check "각".normalize_nfkd() ~is "\u1100\u1161\u11a8"
```

`String.normalize_nfc(text)`, `normalize_nfd`, `normalize_nfkc` and
`normalize_nfkd` are first-class unary native functions. Each is also available
as a zero-argument receiver method, such as `text.normalize_nfc()`. They require
an immutable string and return a normalized immutable string. They work through
imports, saved values, callbacks, defaults, composition, positional splices and
native tail transfers. Lexical/imported `String` bindings retain precedence over
the native namespace, and the existing call evaluation order and source errors
are preserved.

NFC and NFD apply canonical composition/decomposition and combining-class
ordering. NFKC and NFKD additionally apply compatibility mappings, which can
change distinctions such as fullwidth forms and ligatures. Normalization does
not case-fold, apply locale rules, segment graphemes, or alter string equality
and searching implicitly. No stream-safe joiners are inserted into long runs of
non-starters. Supplementary scalars, NUL, joiners and variation selectors are
handled as Unicode scalar values.

The runtime uses the public `unicode-normalization` 0.1.25 iterator APIs with
Unicode 17.0.0 data, plus its `tinyvec` buffering dependency. This pins the data
independently of the compiling Rust toolchain. A public Rhombus installation
using another Unicode version can differ on newer characters; the optional
comparison example covers established mappings rather than claiming equivalence
across all Unicode versions. The frontend/compiler driver remain standard-library
implementations. Both lockfiles pin registry versions/checksums, and exported
projects include the new dependency and copyright notices; see
[THIRD_PARTY.md](THIRD_PARTY.md).

All four forms share the existing 16,777,216 UTF-8 result-byte construction limit.
The first normalization pass counts actual output bytes with checked arithmetic
and stops on an oversized result, then output storage is reserved fallibly and a
second pass fills it. The limit applies to output rather than input bytes or
scalar count. The crate's iterator buffers and the final reference-counted
allocation retain normal allocation behavior; this is not a bound on all process
memory or a general recoverable-allocation guarantee.

`examples/string-normalization.rhm` covers all four forms, canonical ordering,
composition exclusions, Hangul, supplementary characters, long combining runs,
NUL/joiners, imports/shadowing, callbacks, effects and 10,000 tail transfers.
Runtime regressions cover idempotence, contracts, unary callback arity, the exact
byte boundary and expanding results. Native regressions also check source errors,
argument ordering, exported dependency notices and the result limit. Native
builds and execution do not use Racket. Public references:
[Rhombus String documentation](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/string.scrbl)
and [unicode-normalization APIs](https://docs.rs/unicode-normalization/0.1.25/unicode_normalization/).

## Real square roots

```rhombus
check math.sqrt(9/16) ~is 3/4
check math.sqrt(4.0) ~is 2.0
check math.sqrt(2) ~is 1.4142135623730951
check math.sqrt((10 ** 400) + 1) ~is 1e200
check math.sqrt(1 / ((10 ** 400) + 1)) ~is 1e-200
```

`math.sqrt(value)` is a first-class unary native function over the supported
nonnegative real-number subset. It works through imports, aliases, defaults,
callbacks, composition, positional splices and native tail transfers. Lexical or
imported `math` bindings retain precedence over the native namespace. Argument
expressions and splices finish in the existing call order; arity is checked
before numeric validation. Negative inputs, including negative infinity, report
a source-located error because complex-number results are not implemented.

For exact rational inputs, the runtime uses the existing public `num-bigint`
integer-square-root API on the reduced numerator and denominator. When both are
perfect squares, it returns their exact rational root, even outside the machine
float range. Exact zero stays exact. Other positive exact inputs produce the
nearest binary64 result without converting the original value to a float first.
This avoids a premature infinity or zero when the input is outside the float
range but its root is representable.

The rounding path searches nonnegative finite float bit patterns using exact
rational comparisons of candidate squares, then compares against the exact
squared midpoint between neighbors. The search takes at most 63 iterations;
subnormal and overflow boundaries are handled explicitly. Rational roots that
are exactly halfway between floats remain exact under the perfect-square rule.
An irrational result can still round to positive zero or infinity when the root
itself is outside the representable range. Arbitrary-precision arithmetic and
allocations retain their normal resource behavior.

Inexact inputs stay inexact and use Rust's `f64::sqrt`, including positive
infinity and NaN. Negative floating zero retains its sign. Host floating-point
behavior applies to this path; no cross-platform NaN-payload guarantee is made.
This function does not add complex numbers, numeric static specialization,
receiver-style numeric methods, or general exact fractional powers to `**` or
`math.expt`. No new dependency is required, and native builds/executables do not
invoke Scheme or Racket.

`examples/square-root.rhm` covers exactness, huge/tiny values, signed zero,
infinity/NaN, imports/shadowing, callbacks, composition, splices, effects and
10,000 tail transfers. It is included in the optional public-reference suite.
Separate runtime regressions probe both sides of exact rounding boundaries near
zero, the subnormal/normal transition, binades and overflow; the rational
boundary itself retains an exact root. Native failures check argument order,
source errors, arity and the unsupported complex-result cases. Public references:
[Rhombus numeric functions](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/number.scrbl)
and the existing [public Rust numeric dependencies](THIRD_PARTY.md).


## Real trigonometry

```rhombus
check math.sin(0) ~is 0
check math.cos(0) ~is 1
check math.tan(-0.0) ~is -0.0
def sine = math.sin
check [0, 0.0].map(sine) ~is [0, 0.0]
```

`math.sin`, `math.cos`, and `math.tan` are first-class unary native functions
for real arguments measured in radians. Exact zero produces exact zero for sine
and tangent, and exact one for cosine. All other inputs produce inexact results:
exact rationals first convert through the runtime's binary64 conversion, then
Rust's standard `f64::sin`, `f64::cos`, or `f64::tan` computes the result. No new
dependency is required. Inexact signed zero is preserved by sine and tangent;
cosine of either signed zero is inexact one. Infinite and NaN inputs produce NaN.

The conversion is intentional: a huge exact argument can overflow to infinity
and yield NaN, while a tiny nonzero exact argument can underflow to signed zero.
This is not arbitrary-precision trigonometry or exact rational argument
reduction. Rust documents platform-dependent precision for these functions;
last bits and NaN payloads are not guaranteed across toolchains or platforms.
Near tangent's poles, input rounding and host math behavior apply. Tests of
nontrivial reference values use a tolerance rather than requiring identical
last bits across implementations.

These functions follow the existing call evaluation order and source-located
numeric/arity errors. Aliases, imports, defaults, callbacks, composition,
positional splices and native tail transfers work; lexical and imported `math`
bindings take precedence. Their unary metadata is checked even on empty callback
collections. Real inverse functions are covered below. Complex-number inputs,
receiver-style numeric methods and numeric static specialization remain gaps.

`examples/trigonometry.rhm` is shared with the optional public-reference suite.
It exercises exactness, rational inputs, signed zero, huge/tiny values,
infinity/NaN, namespace shadowing, callbacks, effects and 10,000 tail transfers.
Runtime tests also cover subnormal and maximal floats and unary contracts;
native tests execute with no compilers or runtimes on PATH and check argument
errors and effect order. Public references:
[Rhombus numeric functions](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/number.scrbl)
and [Rust floating-point functions](https://doc.rust-lang.org/std/primitive.f64.html#method.sin).


## Range intersection

```rhombus
check (1..=5).intersect(3..8) ~is (3..=5)
check (1..3).intersect(3..5) ~is (3..3)
check (1..3).intersect(4..5) ~is #false
check Range.intersect(1.., 5.., 0..=8) ~is (5..=8)
```

`Range.intersect(first, ...)` accepts one or more ranges, and
`range.intersect(...)` accepts zero or more additional ranges. Both return the
largest represented range enclosed by all arguments, or `#false` when no such
range exists. Exact arbitrary-precision bounds are compared directly; the
operation neither enumerates members nor converts endpoints to floats or
machine indices. Starting bounds take the maximum; ending bounds take the
minimum, with an equal end included only when all tied ending bounds include it.
Start-only ranges can participate, and the result remains start-only only when
all inputs have unbounded ends.

Intersection preserves represented bound positions rather than canonicalizing
integer member sets. In particular, touching exclusive ranges can produce an
empty range at their shared endpoint. Empty ranges at different, disconnected
positions have no intersection. Results can be inspected, iterated, canonicalized
or used for slicing through the existing APIs. Check a potentially false result
before using it as a range.

Inputs remain immutable. A singleton argument or receiver-only call retains its
shared range storage; combining inputs uses copy-on-write storage. Every argument
is type-checked even after a disjoint pair has made the eventual result false.
Aliases, imports, namespace shadowing, defaults, callbacks, composition,
positional splices and native tail transfers use the existing call behavior;
callback metadata requires at least one argument, without a fixed maximum.
Errors retain their source locations and argument effects retain call order.

The public zero-argument `Range.intersect()` returns a fully unbounded range,
which this runtime cannot yet represent: this subset reports an arity error.
Omitted/exclusive lower bounds, descending ranges, gap/overlap operations and
range static specialization remain unsupported. No dependency is added.

`examples/range-intersection.rhm` covers endpoint inclusion, touching/disconnected
and empty ranges, start-only and huge endpoints, immutability, slicing, imports,
callbacks, effects and 10,000 tail transfers. It matches the public reference and
is registered in the optional reference suite. Runtime regressions also validate
bad arguments after disjoint pairs, shared identity and callback contracts;
native binaries run without compilers or runtimes on PATH. Public reference:
[Rhombus range intersection](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/range.scrbl).


## Unicode grapheme measurements

```rhombus
check "é".length() ~is 2
check "é".grapheme_count() ~is 1
check "é".grapheme_span() ~is 2
check String.grapheme_count("🇯🇵🇺🇸") ~is 2
check "aéz".grapheme_span(1, 3) ~is 2
```

`String.grapheme_count(text, start = 0, end = text.length())` and the receiver
form count extended Unicode grapheme clusters in the selected substring.
`String.grapheme_span` with the same arguments returns the number of Unicode
scalars in the first cluster of that substring, or zero for an empty substring.
As in public Rhombus, span assumes the start is a cluster boundary; it does not
search backward through text before the selected start. The end truncates the
substring, so a cluster that would extend past it is shortened at that bound.

Indices and span results remain code-point counts, not UTF-8 byte offsets or
cluster indices. Bounds use the existing substring validation: exact
nonnegative integer positions, start no greater than end, both within the
string. A default start/end, an end at string length, and empty slices are
supported. Counting a slice starts a new segmentation context even when its
start or end divides a cluster of the original string. Ordinary indexing,
length, equality and substring operations retain their existing scalar behavior.

The runtime calls the public `unicode-segmentation` 1.12.0 iterators with extended
grapheme mode, pinned to Unicode 16.0.0 data on both supported Rust toolchains.
This is a separate versioned data source from normalization's Unicode 17.0.0;
newer Unicode grapheme rules or newly assigned characters can differ from other
Rhombus versions. The frontend/compiler remain standard-library-only. Both
lockfiles pin the dependency and checksum, and standalone exports include its
MIT license and copyright notice. No Unicode implementation or tables are copied.

Measurement iterates over borrowed slices without building a cluster list or
normalized copy. It does not apply the string-construction result budget,
normalize text, mutate storage or promise a user-perceived display width.
Aliases, imports/shadowing, callbacks, defaults, composition, positional splices
and native tail transfers work. Namespace callback arity is one to three,
including validation on empty collections. Arguments and errors retain existing
call order and source locations. Keyword arguments, mutable strings, grapheme
iteration/indexing, word/sentence boundaries and the full static protocol remain
gaps.

`examples/graphemes.rhm` matches the public reference with empty stderr and is
registered in the optional reference suite. The current public reference has
an arity bug when `grapheme_span` omits its start; shared span checks pass an
explicit start, while native runtime tests separately verify the documented
default. This backend follows the documented default rather than that bug.
Tests cover combining marks, CRLF,
regional indicators, emoji modifiers/ZWJ/keycap sequences, Hangul, NUL, scalar
slice boundaries, long clusters, contracts, effects, imports and 10,000 tail
transfers. Native binaries execute without compilers or runtimes on PATH, and
export tests check dependency notices. Public references:
[Rhombus string grapheme operations](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/string.scrbl),
[unicode-segmentation APIs](https://docs.rs/unicode-segmentation/1.12.0/unicode_segmentation/)
and its [public source and licensing](https://github.com/unicode-rs/unicode-segmentation).


## Real inverse trigonometry

```rhombus
check math.asin(0) ~is 0
check math.acos(1) ~is 0
check math.atan(0) ~is 0
check math.atan(-0.0, 0) ~is -0.0
```

`math.asin(value)` and `math.acos(value)` accept real values in the closed
interval from minus one to one. An exact input is compared against these bounds
before float conversion, so even an exact rational just outside the interval is
rejected when it would round to a valid float endpoint. Values outside the real
domain, including infinities, report a source-located unsupported-complex-result
error. NaN passes through as an inexact NaN. Exact zero has exact arcsine zero,
and exact one has exact arccosine zero; other accepted inputs produce inexact
angles in radians using Rust's standard floating-point functions.

`math.atan(value)` accepts any supported real. Exact zero produces exact zero;
other inputs use `f64::atan`, including signed zero, infinities and NaN.
`math.atan(y, x)` computes the quadrant-aware angle using `atan2`, with y first.
Two exact zeros are undefined and report an error. An exact zero y with a
nonnegative x produces exact zero, including positive inexact zero/infinity;
negative floating zero x is distinguished and yields positive pi instead.

When both coordinates are exact, the runtime first divides both by the larger
absolute coordinate using exact rational arithmetic, then converts the scaled
values to floats. This preserves their ratio when independent conversion would
overflow both coordinates to infinity or underflow both to zero. It also avoids
forming an enormous floating quotient. The scaled floats and final angle still
have ordinary binary64 rounding and host-function precision; extreme ratios may
underflow one coordinate to signed zero. Other mixed/inexact coordinate calls
use the existing individual binary64 conversion and Rust `atan2` behavior. This
is not arbitrary-precision angle evaluation. Ordinary exact arithmetic retains
its existing resource behavior.

These first-class functions support imports/shadowing, aliases, defaults,
callbacks, composition, positional splices and native tail transfers. Unary
callback arity is required for arcsine/arccosine; arctangent accepts one or two
arguments, even when validating an empty callback collection. Argument effects
and source errors follow existing call order. No dependency is added. Complex
inputs/results, receiver-style numeric methods and static numeric specialization
remain gaps. Rust documents host-dependent precision for the underlying
functions; portable checks of nontrivial angles use tolerances and make no
NaN-payload guarantee.

`examples/inverse-trigonometry.rhm` matches public Rhombus with empty stderr and
is registered in the optional reference suite. It covers exactness, signed axes,
infinities/NaN, quadrants, huge/tiny exact coordinates, imports, callbacks, effects
and 10,000 tail transfers. Runtime regressions test just-outside-domain exact
rationals, all signed-zero/non-finite float coordinate pairs and scaling in all
quadrants. Native regressions test invalid domains, zero coordinates, arity and
effect ordering without compilers or runtimes on PATH. Public references:
[Rhombus numeric functions](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/number.scrbl)
and [Rust inverse tangent](https://doc.rust-lang.org/std/primitive.f64.html#method.atan2).


## Real exponential and pi

```rhombus
check math.exp(0) ~is 1
check math.exp(-0.0) ~is 1.0
check math.pi ~is 3.141592653589793
check math.pi is_a Flonum ~is #true
```

`math.exp(value)` is a first-class unary native function over the supported real
numbers. Exact zero produces exact one; every other input produces an inexact
result after conversion through the existing binary64 path and Rust `f64::exp`.
Both floating zeros produce inexact one, positive infinity produces infinity,
negative infinity produces positive floating zero, and NaN produces NaN.

Large positive exact inputs can overflow to infinity and large negative inputs
can underflow to zero. A tiny nonzero exact input can round to floating zero
before exponentiation and consequently produce inexact one. The function is not
an arbitrary-precision exponential and does not promise correctly rounded
results across hosts. Rust's documented host-dependent precision applies;
nontrivial reference comparisons use a tolerance. No NaN-payload guarantee is made.

`math.pi` is an inexact number supplied by Rust's standard binary64 pi constant.
It can be saved, exported, captured, checked with numeric annotations, or passed
to the existing real trigonometric functions. It is a value rather than a
function: calling it or using it as a callback reports a source-located error,
including on empty callback collections. Native namespaces now support immutable
constant exports alongside function exports; module binding exports retain their
existing environment lookup behavior. Imported and lexical `math` names retain
precedence over the native namespace, and bare native namespace values remain
unsupported by the frontend.

Exponential aliases, defaults, imports, callbacks, composition, positional splices
and native tail transfers follow existing evaluation order and contracts. The
runtime adds no dependency. Logarithms are covered below. Complex inputs/results, receiver-style
numeric methods, static numeric specialization and additional math constants
remain gaps.

`examples/exponential-constant.rhm` matches public Rhombus with empty stderr and
is registered in the optional reference suite. It covers numeric constant type,
trigonometric use, exactness, rational and huge/tiny inputs, signed zero,
infinities/NaN, imports/shadowing, defaults, callbacks, effects and 10,000 tail
transfers. Runtime tests also cover subnormal/overflow/underflow float inputs and
constant-versus-function contracts. Native failures check arity, types, callback
validation and argument effects without compilers or runtimes on PATH.
Public references: [Rhombus numeric functions and pi](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/number.scrbl)
and [Rust exponential](https://doc.rust-lang.org/std/primitive.f64.html#method.exp).


## Real logarithms with optional bases

```rhombus
check math.log(1) ~is 0
check math.log(1.0) ~is 0.0
check math.log(0.0) ~is #neginf
check math.log(2, 1.0) ~is #inf
```

`math.log(value)` computes the natural logarithm; `math.log(value, base)` divides
the natural logarithms of value and base. The first-class function accepts one
or two positional arguments, including callback validation on empty collections.
Aliases, imports/shadowing, defaults, composition, splices and native tail calls
use the existing call behavior. Both numeric argument types are validated before
numeric domain evaluation, and all source errors retain their call locations.

Exact one has exact logarithm zero. Exact zero and exact base one are undefined
and report errors. Negative arguments or bases require unsupported complex
results and report an explicit error. Inexact positive or negative zero has
logarithm negative infinity; positive infinity and NaN propagate through the
host logarithm. An exact-one value retains exact zero with a supported base,
including a NaN base. This subset validates the base's real domain even for that
identity; complex bases are not supported.

Inexact inputs use Rust `f64::ln`. Ordinary positive exact inputs first convert
to binary64, so an exact value near one can round to one and produce inexact
zero. If an exact positive input would instead convert to infinity or zero,
the runtime derives a binary exponent from numerator/denominator bit lengths,
scales to an exact mantissa between one half and two, and computes the float
mantissa logarithm plus exponent times ln(2). This keeps logarithms of huge or
tiny exact values finite without enumerating or narrowing their original value.
Scaling uses the existing arbitrary-precision rational library and normal
resource behavior; platform-sized shifts are checked.

The two-argument operation deliberately uses floating division of the computed
logarithms. For example, inexact base one yields a zero denominator, and
`math.log(2, 1.0)` produces infinity; an inexact zero base can yield signed zero.
General `/` behavior is unchanged: exact zero divisors still report errors,
while inexact zero divisors retain floating behavior. Other
supported bases whose logarithm rounds to zero likewise follow floating division.
Neither this division nor the scaled path promises arbitrary precision or
correctly rounded results. Rust's host-dependent transcendental precision and
binary64 cancellation/rounding apply; tests of nontrivial reference results use
tolerances and make no cross-host NaN-payload guarantee.

`examples/logarithms.rhm` matches public Rhombus with empty stderr and is
registered in the optional reference suite. It covers exactness, optional bases,
near-one rounding, signed zero, infinities/NaN, 400-digit inputs, powers beyond
float range, imports, callbacks, effects and 10,000 tail transfers. Runtime tests
also cover float special-value pairs, scaling identities, invalid domains and
source contracts; native error binaries run without compilers or runtimes on
PATH. No dependency is added. Complex logarithms, keyword parameters for these
numeric operations,
receiver-style numeric methods and numeric static specialization remain gaps.
Public references: [Rhombus logarithms](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/number.scrbl)
and [Rust natural logarithm](https://doc.rust-lang.org/std/primitive.f64.html#method.ln).


## Finite range constructor functions

```rhombus
check Range.from_to(1, 4) ~is (1..4)
check Range.from_to_inclusive(1, 4) ~is (1..=4)
check Function.map(Range.from_to, [1, 2], [3, 4]) ~is [1..3, 2..4]
```

`Range.from_to(start, end)` and `Range.from_to_inclusive(start, end)` are
first-class binary native functions corresponding to the existing finite range
operators. Both include the starting endpoint; the former excludes the ending
endpoint and the latter includes it. They share the operator implementation and
require exact integer bounds with start no greater than end. Integer-valued
exact rationals are accepted. Equal bounds produce an empty exclusive range or
an inclusive singleton. Inexact integers and reversed bounds report errors.

Construction compares arbitrary-precision endpoints without enumerating members
or converting them to floats/machine indices. The result is an ordinary immutable
range usable with inspection, iteration, set operations, canonicalization,
collection slicing and list/call splices already covered by this backend.
Eager conversion retains its separate list-size limit.

The function values can be aliased, imported/exported, captured, supplied as
defaults, composed, called through positional splices or used in native tail
transfers. Their two-argument callback metadata is validated even when a
collection is empty. Imported and lexical `Range` names retain precedence over
the native namespace. Arguments evaluate once in existing call order; errors
retain source locations. No new dependency is required.

These are namespace constructor functions, not receiver methods. Other range
constructors, exclusive/omitted lower endpoints, descending ranges and the public static range subclass protocol remain gaps.
The existing `Range.from(start)` still creates a start-only range.

`examples/range-constructors.rhm` matches public Rhombus with empty stderr and is
registered in the optional reference suite. It covers endpoint inclusion,
empty/singleton ranges, exact rational and 400-digit endpoints, slicing,
iteration, imports/shadowing, callbacks, composition, effects and 10,000 tail
transfers. Runtime and native error tests cover arity, invalid bounds, unary
callback rejection and argument order. Native executables run without compilers
or runtimes on PATH. Public reference:
[Rhombus range constructors](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/range.scrbl).


### Character ISO controls

```rhombus
check Char"\0".is_iso_control() ~is #true
check Char"\u009f".is_iso_control() ~is #true
check Char"\u200b".is_iso_control() ~is #false
def control = Char.is_iso_control
check control.map([Char"\t", Char"a"]) ~is [#true, #false]
```

`Char.is_iso_control(character)` and `character.is_iso_control()` return a
Boolean identifying exactly U+0000–U+001F and U+007F–U+009F, inclusive.
This includes NUL, DEL and C1 controls such as NEL. Format characters, line
separators, whitespace outside those intervals and all other Unicode scalars
return false. The definition is independent of the Rust Unicode data version.
The namespace function is a unary first-class value supporting imports,
callbacks, composition, positional call splices and optional function defaults.
The receiver method takes no arguments. Wrong types and arities report
source-located errors, with normal argument evaluation and inner error sites.

ISO control classification uses explicit scalar intervals and needs no Unicode
table or dependency. General categories, character case conversion,
extended-pictographic classification and grapheme break properties are described
in their later sections. Multi-value grapheme stepping remains unsupported.
Existing character and string dispatch remains unchanged.

Regression coverage checks every valid Unicode scalar in both call forms,
checks source diagnostics, and runs a native fixture covering boundary values,
imports, callbacks, effects and tail calls. Native programs
execute without compiler/runtime tools in PATH. Public specification:
[Rhombus character reference](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/char.scrbl).


The current public reference implementation calls `char-blank?` for
`Char.is_iso_control`, contrary to its documented C0/C1 intervals: NUL returns
false and space returns true. This backend follows the documented intervals.
The full `character-controls.rhm` fixture therefore runs as native regression
coverage; only the explicit agreement cases in `character-controls/reference.rhm`
are registered in the optional differential suite. The discrepancy is visible in
the public [character implementation](https://github.com/donomii/rhombus/blob/master/rhombus-lib/rhombus/private/amalgam/char.rkt).


### Numeric components and angles for real inputs

```rhombus
check math.real_part(-2/3) ~is -2/3
check math.imag_part(-0.0) ~is 0
check math.magnitude(-2/3) ~is 2/3
check math.angle(-0.0) ~is math.pi
check math.angle(2.0) ~is 0
```

`math.real_part`, `math.imag_part`, `math.magnitude`, and `math.angle` are unary
first-class native functions for all currently supported numbers (exact
integers/rationals and inexact real numbers). Real part preserves the input's
representation, including signed zero, infinity and NaN. Imaginary part returns
exact zero after validating the number argument. Magnitude is absolute value:
it preserves exact rational precision, retains inexact results, and maps -0.0
to +0.0 and negative infinity to positive infinity.

For positive reals, +0.0 and positive infinity, angle returns **exact zero**,
even for inexact input. Negative reals, -0.0 and negative infinity return the
inexact binary64 pi constant; NaN returns NaN. Exact zero has no angle and reports
a source-located error. Signs of exact inputs are inspected without conversion
to binary64, so huge integers and tiny rationals neither overflow nor underflow
while computing their angles. These rules match the public reference for real
inputs.

Saved values, imports/exports, namespace shadowing, unary callbacks, composition,
positional splices, optional defaults and tail calls use existing function
semantics. Wrong types and arities remain source-located errors; imaginary part
does not discard argument effects or suppress argument errors. The functions
are namespace members, not numeric receiver methods. No dependency is added.

This increment does **not** add complex values, `math.i`, `math.complex`,
`math.complex_polar`, `math.cis`, complex literals, or complex arithmetic and
transcendental results. The component functions currently cover real inputs only.
The runtime still has no general complex-number representation.

Regression coverage includes exact/rational and 400-digit extremes, binary64
subnormal and maximum values, signed zeros, infinities, NaN payload preservation,
callback arity and diagnostics. `examples/real-components.rhm` exercises native
execution without compiler/runtime tools in PATH and matches public Rhombus
stdout/stderr in the optional differential suite. Public specification:
[Rhombus numeric component operations](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/number.scrbl).


### Inline annotation checks

```rhombus
check 1/3 ~is_a Rational
check -0.0 ~is_a Flonum
check [1] ~is_a NonemptyList
fun verify(x):
  check x ~is_a Int
check verify(1) ~is_a Void
```

`check expression ~is_a PrimitiveAnnotation` evaluates the expression exactly
once and checks it with the same closed primitive predicates as `is_a` and
expression annotations. Parenthesized primitive names are accepted. Successful
checks produce void, print nothing themselves, and do not convert the checked
value. The form works as a statement in modules, function/block bodies and loop
bodies, including a body's final statement. Function calls inside the checked
expression are evaluated before the assertion; later enclosing tail calls retain
the existing trampoline behavior.

A failed check reports `check failed: expected Int; given 1.0`, for example, at
the check's source file/line/column. Errors from the expression retain their inner
source location and prior output. Like the existing `~is` subset, failure stops
the native program with nonzero status; it does not implement the public testing
framework's failure reporting and continuation behavior or exception capture.

Only the existing primitive annotations are supported, with their existing
shadowing rules: binding a primitive name in the expression space prevents its
use as an annotation. User-defined and combined annotations remain unsupported; the literal
`Function.of_arity` and list element subsets below are supported qualified/parameterized exceptions. Check blocks, `~eval`, repeated expected-result
clauses, `~is_a:` blocks, other check modes and expression-position checks are
also unsupported. Existing `~is` equality checks keep their behavior.

Regression coverage parses every supported primitive, checks scopes and bounded
invalid syntax, and verifies successful/failed assertions, quoted diagnostics,
void results, one-time effects, imported functions and 10,000 tail transfers.
`examples/type-checks.rhm` runs natively without compiler/runtime tools in PATH;
its successful output matches the public reference and is registered in the
optional differential suite. No dependency is added. Public specification:
[Rhombus unit testing](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/check.scrbl).


### Signed numeric annotations

```rhombus
check 1 ~is_a PosInt
check -1 ~is_a NegInt
check 0 ~is_a NonnegInt
check 1/3 ~is_a PosReal
check -1/3 ~is_a NegReal
check -0.0 ~is_a NonnegReal
fun increase(x :: NonnegInt) :: PosInt: x + 1
```

`PosInt`, `NegInt` and `NonnegInt` match exact integers greater than zero,
less than zero and greater than or equal to zero, respectively. `NonnegInt`
is the same predicate as `Nat`. Inexact integers, including 1.0 and both
floating zero signs, do not satisfy any of these three integer annotations.

`PosReal`, `NegReal` and `NonnegReal` accept exact or inexact real values
with the corresponding numeric sign. Exact signs are inspected directly, so
arbitrarily large integers and tiny rationals do not overflow or underflow
through binary64 conversion. Both floating zero signs satisfy `NonnegReal`
and neither strict sign annotation. Positive/negative infinity satisfy the
corresponding real sign annotation; NaN satisfies none of the three.
Nonnumeric values do not match any signed numeric annotation.

All six names participate in the existing closed primitive annotation paths:
`is_a`/`!is_a`, expression `::`, supported immutable `def`/`let` checks,
positional parameter/default checks, single-value result checks and inline
`check ... ~is_a`. They retain the existing lexical shadowing rules and bounded
annotation parser. Checks do not convert values; accepted -0.0 retains its sign.
Converting annotations, parameterized numeric ranges, rest/nested
annotation patterns and complex values remain unsupported. Primitive result
contracts now preserve structural tail transfers as described below; ordinary
non-tail calls and expression annotation checks retain their existing limits.

Regression coverage includes contract failures in each supported context,
400-digit exact extremes, subnormal/maximal binary64 values, NaN/infinities,
imports, callbacks, one-time effects and parameter-checked tail transfers.
`examples/signed-annotations.rhm` runs natively without compiler/runtime tools
in PATH and matches the public reference in the optional differential suite.
No dependency is added. Public specification:
[Rhombus numeric annotations](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/number.scrbl).


### Tail transfers through primitive result contracts

```rhombus
fun count(n :: NonnegInt) :: PosInt:
  if n == 0 | 1 | count(n - 1)
check count(10000) ~is 1
```

Function result annotations no longer force the whole body into ordinary call
lowering. Structural tail positions use the native trampoline, including direct
and mutual recursion, module members, positional splices, blocks, conditional
and match branches, and short-circuit right operands. Terminal builtin calls
and composed-function post calls apply deferred checks too. Immediate returns
check their result directly, and `Any` is still elided.

A tail transfer carries pending primitive result predicates and their original
annotation sites. The eventual value is checked from the innermost return
outward, preserving the first failing contract and its source position. A body
error retains its own inner site and skips result predicates. Body/argument
effects still run once, and successful checks preserve the original value.
Pending state is local to one runtime call and is discarded on success or error.

This avoids Rust stack growth through checked tail transfers. It does **not**
provide constant-space execution: deferred metadata grows with the number of
checked tail transfers, and the existing environment arena is not garbage
collected. There is no new fixed recursion limit for those transfers; normal
memory/resource limits still apply. Genuinely non-tail calls retain the depth
limit of 256. Expression `value :: Annotation` checks still materialize their
operand, and general conversion/result annotation protocols remain unsupported.

Runtime regressions run 20,000 checked transfers on a 64 KiB Rust stack and
exercise builtin/composition returns, nested predicate order, error recovery and
immediate returns. Native regressions cover 10,000-transfer direct/mutual/module
calls, branch forms, callbacks, defaults/rest/splices, effects and failure sites,
while retaining non-tail-limit coverage. `examples/result-tailcalls.rhm` matches
the public reference in the optional differential suite. Native executables run
without compiler/runtime tools in PATH. No dependency is added. Public reference:
[Rhombus functions and checked results](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/function.scrbl).


### Reusable list sequence wrappers

```rhombus
def seq = [1, 2, 3].to_sequence()
def paired = for List (a in seq, b in seq): [a, b]
check paired ~is [[1, 1], [2, 2], [3, 3]]
```

`list.to_sequence()` returns a reusable sequence of the immutable list's elements
in order. Construction retains the shared list storage without copying its
vector or walking/cloning its elements. Each iteration creates an independent
cursor starting at the first element. Aliases of the same wrapper therefore
work in repeated, parallel and nested loops, with existing shortest-sequence
termination, guards and reducers. Exhausted cursors stay exhausted, and a later
loop starts over. Empty lists yield empty sequences.

The wrapper has identity: aliases compare equal, while separate conversions
produce distinct wrappers. It is not a List or NonemptyList. Replacing the source
binding or making a new list with `set` does not alter a saved wrapper's source.
Existing string/range `to_sequence` dispatch is preserved. List conversion takes
no arguments; wrong receivers and arities use source-located diagnostics, and
receiver/argument effects retain their normal order.

This increment supports the receiver method only. General List namespace
functions, the Sequenceable interface protocol and generic sequence methods
remain gaps. The predicate-only Sequence annotation is supported as described
below. A sequence wrapper is not implicitly a list for indexing,
list callbacks or list/call splices; use `for List (x in seq): x` to collect it.
The existing opaque sequence printer remains an initial representation rather
than the complete public pretty printer. No dependency is added.

Regression coverage verifies shared source storage, wrapper identity, independent
fused cursors, empty inputs, preserved string/range dispatch, source contracts,
imports, effects and tail returns. `examples/list-sequences.rhm` runs natively
without compiler/runtime tools in PATH and matches the public reference in the
optional differential suite. Public specification:
[Rhombus List.to_sequence](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/list.scrbl).


### Sequence predicate annotation

```rhombus
fun collect(seq :: Sequence) :: List: for List (x in seq): x
check collect("λ😀".to_sequence()) ~is [Char"λ", Char"😀"]
def saved :: Sequence = [1, 2, 3].to_sequence()
check saved ~is_a Sequence
```

`Sequence` is available in `is_a`/`!is_a`, checked expressions, outer `def`/`let`
bindings, positional parameters (including defaults), function results, and
inline `check ... ~is_a`. It accepts all iterable value kinds currently present
in the native runtime: lists, strings, mutable/immutable byte strings, finite/unbounded ranges, and the reusable
list/string/byte-string/range sequence wrappers. Empty containers and empty range sequences
also match. Other values, including numbers, functions, and namespaces, do not.

This is a constant-time predicate, not a conversion. Checks neither instantiate
nor consume an iterator, and preserve original shared storage and wrapper
identity. Checked function results retain structural tail-call lowering and the
existing innermost-first contract diagnostics. Annotation scope, evaluation
order, and source locations follow the existing primitive subset.

`Sequence` adds no static element information. `Sequence.assume_of(...)`, general
sequence constructors/generation, multiple-valued elements, and the Sequenceable
interface/class protocol remain unsupported. Sequenceable is an interface, not
an annotation. Types not yet represented by the native runtime (such as maps,
sets and user-defined sequence classes) remain gaps. The annotation
name is not a first-class value. Existing list-only indexing/callback/splice
restrictions still apply to wrappers. No dependency is added.

`examples/sequence-annotations.rhm` covers imports, reusable cursors, defaults,
contract positions, effects, Unicode strings, bounded/unbounded ranges and
10,000 checked tail transfers. It runs natively without compiler/runtime tools
in PATH and is included in the optional public-reference comparison. Public
specification: [Rhombus sequences](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/sequence.scrbl).

### Exact integer decimal strings

```rhombus
def format = String.from_int
check format(9007199254740993) ~is "9007199254740993"
check Function.map(format, [-2, 0, 3]) ~is ["-2", "0", "3"]
```

`String.from_int(integer)` supports the public function's default decimal form.
It accepts one exact integer, including exact rational values that simplify to
integers, and returns its signed base-10 representation. Zero is `"0"`, positive
values have no leading plus, and negative values retain their minus sign.
Formatting uses the arbitrary-precision integer directly, without machine-size
narrowing or floating-point conversion. Inexact integer-valued numbers, NaN,
infinities, nonintegral rationals and other value kinds are rejected.

The function is a first-class unary callback: it can be saved, imported,
exported, captured, called through existing argument splices, or used by
`Function.map` and tail calls. Existing arity checks apply even to empty callback
inputs; argument effects and source locations retain their normal behavior.
Result strings use the existing 16 MiB string-construction result-byte limit;
formatting temporary storage follows the underlying arbitrary-precision library.

`String.from_int(n, ~radix: radix)` accepts an optional exact integer base from
2 through 16, defaulting to 10. Digits above nine are lowercase. This follows the
public reference's `Int.in(2 ..= 16)` contract. The current public Racket-backed
implementation rejects bases other than 2, 8, 10 and 16 in its underlying
`number->string`; native tests cover the entire documented range, while the
shared reference fixture covers the four mutually accepted bases.

Calls now support explicit named arguments, before or after positional values
and positional list splices. Values are evaluated once in source order, retaining
the existing ordinary/final-splice callee-first and general-splice arguments-first
ordering. Labels do not become positional arguments. Duplicate labels are frontend
errors; quoted keywords remain ordinary values. Saved/exported/imported native
functions and composed functions carry keywords normally, with composition
forwarding them only to `pre`. Native tail transfers retain keywords and deferred
result predicates without growing the Rust call stack.

Native keyword support currently covers `String.from_int` (`~radix`),
`String.join` (`~before_last`), both forms of `String.replace` (`~all`) and
`String.trim` (`~start`, `~end`, `~repeat`) and `String.split` (`~trim`, `~repeat`). Other
native and user functions report unsupported keywords at the call site after
evaluating arguments. User-defined keyword parameter declarations, keyword-map splices
(`~&`), repetition splices, receiver-style integer conversion,
string-to-number parsing, and converter annotations remain outside this subset.
The existing immutable String annotation and namespace-shadowing rules are unchanged. No dependencies are added.

`examples/integer-strings.rhm` exercises precision beyond floating/machine integer
ranges, signs, callbacks, imports, evaluation effects and checked tail results.
It runs natively without compiler/runtime tools in PATH and is registered in the
optional public-reference comparison. `examples/keyword-radix.rhm` adds explicit
keywords, splice/callee evaluation order, namespace shadows, module exports,
composition and 10,000 checked keyword tail transfers. Public specifications:
[Rhombus function calls](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/function.scrbl),
[Rhombus String.from_int](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/string.scrbl).


### Mutable boxes and value properties

```rhombus
def cell :: Box = Box(1)
def alias :: MutableBox = cell
cell.value := 2
check alias.value ~is 2
check cell == Box(2) ~is #false
```

`Box(value)` constructs a mutable single-value cell. The constructor is a
first-class unary function, including callbacks, imports/exports and existing
argument splices. `.value` reads its current value, and `receiver.value := expr`
updates the same cell through every alias. The binding holding a box need not be
mutable. The receiver is evaluated once before the replacement, which is also
evaluated once; wrong receiver errors follow both evaluations, matching the
public dynamic assignment behavior. Assignment yields Void. Receiver errors
prevent replacement evaluation, and replacement errors preserve old contents.

Boxes can contain any represented value, including lists, functions, other boxes
and themselves. A function stored in `.value` can be called normally, through
splices, or in tail position; no cell borrow is held across a Rhombus call.
Mutable boxes compare by identity, regardless of equal contents. `Box` and
`MutableBox` primitive predicate annotations match these cells in all existing
annotation contexts. Checks preserve identity and do not inspect contents.
Boxes are neither lists, sequences nor functions.

Immutable snapshots and mutable copies are described below. Compare-and-set/
atomic memory operations, compound assignment operators,
and delayed/converting box annotations remain gaps. Basic Box namespace functions are
described below. The runtime is single-threaded and has no cycle collector;
self-referential cells retain their storage until the cycle is broken. The
initial printer deliberately renders every box as `Box(...)`, without traversing
contents, so cyclic graphs print safely. This opaque representation is not the
public graph/contents printer. No dependency is added.

`examples/mutable-boxes.rhm` covers shared module state, nested properties,
constructor callbacks, stored callbacks that mutate their own box, effects and
10,000 checked tail transfers. It runs natively without compiler/runtime tools
in PATH and matches the public reference in the optional differential suite.
Separate native tests cover cycles/opaque printing and failure effects; module
checks validate receiver and replacement exports even in dead branches. Public
specification: [Rhombus boxes](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/box.scrbl).


### Immutable box snapshots and mutable copies

```rhombus
def original = Box([1, 2])
def frozen :: ImmutableBox = original.snapshot()
original.value := [3]
check frozen.value ~is [1, 2]
def mutable_copy :: MutableBox = frozen.copy()
mutable_copy.value := [9]
check frozen.value ~is [1, 2]
```

`box.snapshot()` returns an immutable cell containing the current field value.
Snapshotting an immutable box returns the original object. `box.copy()` always
returns a fresh mutable cell, whether the source is mutable or immutable. Both
methods take no arguments and retain the field's shared value rather than making
a deep copy: nested boxes, lists, strings, functions and other objects keep their
existing identities/storage. Replacing a source or copy's field does not change
a saved snapshot, while mutation of a shared nested mutable box remains visible.

`Box` matches both cell kinds, `MutableBox` only mutable cells, and `ImmutableBox`
only immutable cells, in all supported primitive annotation positions. Attempting
`.value :=` on an immutable box reports a source-located error after the receiver
and replacement have been evaluated in normal order; the old value stays intact.
Immutable boxes compare by their contents with existing `==` rules. Mutable boxes
retain identity comparison, and mutable/immutable cells compare unequal. Content
equality stops at nested mutable identities, including references back to a
snapshot. Successful checks and repeated snapshots preserve the original value.

Basic Box namespace functions are described below. Static method information,
delayed/converting annotations, atomic operations, graph/contents printing, and
automatic cycle collection remain unsupported. Both cell kinds
keep the documented opaque `Box(...)` printer. No dependency is added.

`examples/box-snapshots.rhm` covers imports, all three box annotations, shallow
sharing, independent copies, nested content equality, stored callbacks, effects
and 10,000 checked tail transfers. It runs natively without compiler/runtime tools
in PATH and is included in the optional public-reference comparison. Runtime and
native regressions also cover snapshot identity reuse, immutable write rejection,
wrong argument/receiver contracts and cyclic mutable boundaries. Public
specification: [Rhombus boxes](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/box.scrbl).


### First-class Box namespace functions

```rhombus
def cell = Box(1)
def get_or_set = Box.value
check get_or_set(cell) ~is 1
check get_or_set(cell, 2) ~is #void
check Function.map(Box.value, [cell]) ~is [2]
check Box.snapshot(cell) ~is_a ImmutableBox
check Box.copy(cell) ~is_a MutableBox
```

`Box.value(box)` returns the original field value, and `Box.value(box, value)`
sets a mutable cell and returns Void. The getter accepts both cell kinds; the
setter rejects immutable cells after normal argument evaluation. `Box.copy(box)`
and `Box.snapshot(box)` are unary equivalents of the receiver methods. They
retain shallow storage sharing, fixed mutability, immutable snapshot identity
reuse, and the existing box contracts. Namespace functions accept actual boxes,
not arbitrary objects or namespaces with similarly named fields/methods.

These functions can be saved, exported, imported, captured, used as callbacks,
or called through argument splices and checked tail returns. Box.value's one-
or two-argument callback arity is validated even for empty inputs. Ordinary and
single-final-splice calls retain callee-first evaluation; general splices retain
the existing argument-first rules, including lexical Box bindings changed by
an argument. Actual imports named Box still validate their exported members.

The bare `Box` value remains the unary constructor. Namespace lookup applies
only to a direct, unshadowed Box prefix in member position. Saving the constructor
under another name, or grouping it as `(Box).value`, does not transfer namespace
members. Lexical expression bindings and imports named Box retain their normal
meaning, including property reads and calls on box values. Other Box namespace
functions, static method information, annotation protocols, atomic
operations, the public graph printer and cycle collection remain gaps. No
dependency is added.

`examples/box-namespace.rhm` covers constructor/function distinctions, callbacks,
module exports/import shadowing, grouped function selection, setter Void results,
splices, rebinding order and 10,000 checked tail transfers. It runs natively
without compiler/runtime tools in PATH and is included in the optional public
reference comparison. Regression coverage includes namespace-versus-constructor
lookup, uninitialized shadows, box-only contracts and empty callback arities.
Public specification: [Rhombus boxes](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/box.scrbl).


### First-class list accessors

`List.first(list)`, `List.last(list)`, and `List.rest(list)` are unary,
first-class functions. All require a nonempty immutable list. They use the same
operations as the receiver properties: first/last preserve the selected value's
identity, and rest allocates a new vector sharing the remaining element values.
First/last take constant time; rest takes linear time in the native vector
representation. This differs from the public implementation's tree complexity.

Saved functions, exports, positional splices, callbacks, and checked tail calls
are supported. Bare `List` remains the variadic constructor. Constructor aliases
and grouped `(List)` values do not acquire namespace members; `(List.first)`
groups the selected function. Lexical and imported bindings shadow the namespace.
Additional structural namespace functions are described below. Mutable lists,
general binding patterns, and static method information remain gaps.

Regression fixture: `examples/list-accessors.rhm`, also checked against the public
reference implementation. Technical reference: [Rhombus list properties](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/list.scrbl),
publicly available under the component's MIT/Apache-2.0 dual license. No source
was copied and no dependencies were added.


### Qualified immutable list operations

The native `List` namespace also provides first-class functions for the existing
structural receiver operations:

| Functions | Positional arguments |
| --- | --- |
| `List.length`, `List.reverse`, `List.to_sequence` | list |
| `List.get`, `List.add`, `List.delete`, `List.take`, `List.take_last`, `List.drop`, `List.drop_last` | list, index/count/element |
| `List.set`, `List.insert` | list, index, element |
| `List.sublist` | list, range; or list, start, end |
| `List.slice` | list, start, optional end |
| `List.append` | zero or more lists |

The explicit receiver must be an immutable List, including for names shared with
strings and ranges. Index/count and slice bounds use the same exact-integer
checks as the receiver operations. `List.append()` returns an empty list. Slice
supports relative negative indexes and a default end at the list length.

These functions support exports, aliases, callbacks (with arities checked even
on empty input lists), positional splices, and checked tail transfers. Constructor
values, grouping, and lexical/import shadows follow the accessor rules above.
`List.to_sequence` retains the source vector and creates reusable wrappers with
independent cursors. List results clone element handles and preserve element
identity; input lists remain unchanged. Native vector operations retain their
existing allocation behavior: length/get are constant time, sequence wrapping is
constant time, and structural copies/concatenation are linear in copied elements.
No persistent-tree performance or additional allocation budget is promised.

Partition operations, mutable lists, general binding patterns and static
method information remain gaps. List builders/conversion are described below.
Shared fixture: `examples/list-namespace.rhm`. The public technical reference is
[Rhombus List documentation](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/list.scrbl),
available under the component MIT/Apache-2.0 dual license. No source copied;
no new dependencies and no Racket build or runtime path.


### Qualified list callbacks, searching, removal and sorting

The native List namespace also provides these first-class functions:

| Functions | Positional arguments |
| --- | --- |
| `List.map`, `List.for_each`, `List.find`, `List.find_index` | list, unary callback |
| `List.contains`, `List.index` | list, searched value, optional binary comparator |
| `List.remove` | list, searched value |
| `List.sort` | list, optional binary less-than comparator |

They require an immutable List as the explicit receiver and reuse the existing
receiver semantics. Map/for_each visit left to right; find/find_index and
contains/index stop at the first match. Only `#false` is false for predicate
results. Contains/index pass the searched value before the candidate element to
the comparator. Defaults use structural equality, so exact/inexact numbers remain
distinct. Remove drops the first structurally equal element. Sort is stable and
defaults to the native `<` operation.

Callback contracts apply even to empty lists; saved functions, imports, supported
builtins, optional/rest parameter functions, positional splices, and checked tail
transfers are supported. Errors stop traversal and retain callback source
locations and preceding effects. Existing ordinary call-depth, environment arena
and vector allocation limits apply. Results share element handles and inputs
remain unchanged. Ordinary aliased/grouped constructor values retain function
iteration: `make.map(xs, ys)` with `def make = List` builds paired lists, while
`List.map(xs, callback)` applies a unary callback to each list element.

`filter` is described below. `partition` needs multiple return values and remains
unsupported. Mutable lists, saved receiver methods, custom-comparator
removal, static method information, and general sequence callback protocols are
also gaps. Shared fixture: `examples/list-namespace-callbacks.rhm`.
Public reference: [Rhombus List documentation](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/list.scrbl),
under the component MIT/Apache-2.0 dual license. No copied source, new dependencies,
or Racket build/runtime path.


### List builders and identity conversion

`List.cons(element, list)` prepends an element to an immutable list. It is a
binary first-class function; the result is a new vector retaining the original
element handles, and the source list is unchanged. Construction takes linear
time/storage in the source list length. The binding pattern is described below;
the persistent tree representation remains unsupported.

`List.iota(count)` is a unary first-class function producing exact integers from
zero up to count (exclusive). Count must be an exact nonnegative integer;
inexact integral numbers are rejected. It reuses the eager range builder, which
checks the exact length against the existing 1,000,000-element limit before
allocation or enumeration, including counts too large for a machine index.
This is an explicit native resource limit, not a public language restriction.
Construction takes linear time/storage, with fallible vector reservation.

`List.to_list(list)` and `list.to_list()` return the same immutable list storage
without copying, in constant time. The namespace function requires a List even
though the existing string/byte-string/range receiver methods also support `to_list`.
This does not implement the general Listable protocol or add mutable collections.

Saved/exported functions, callbacks, positional splices, checked tail transfers,
and lexical/import shadows follow the other List namespace rules. Shared fixture:
`examples/list-builders.rhm`. Public reference: [Rhombus List documentation](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/list.scrbl),
under the component MIT/Apache-2.0 dual license. No copied source, new dependencies,
or Racket build/runtime execution path.


### Qualified list binding patterns and the empty value

`List.cons(head_pattern, tail_pattern)` matches a nonempty immutable list: its
head matches the first element and its tail matches the remaining list. Nested
forms, literals, discards, mutable leaves and existing list/rest patterns work.
`List.empty` matches exactly an empty list and introduces no bindings. Both forms
work in definitions, let, positional/default/rest parameters, match clauses,
`matches` probes, loop bindings and fold accumulators. Existing duplicate-name,
checked-binding, initialization and 128-level pattern-depth rules still apply.

The frontend preserves the qualified prefix, validates that List is unshadowed,
and lowers these closed forms to the existing list matcher. Pattern probes do
not initialize bindings; committed bindings become visible only after the whole
pattern succeeds. This does not implement user-defined binding macros, imported
binding namespaces, aliases of pattern prefixes or static element information.
Value and import bindings named List prevent using these built-in patterns.

In expressions, `List.empty` is an immutable empty List value, suitable for saving,
exporting and passing as an argument. It is not a function. Expression-prefix
shadowing follows the existing List namespace rules. Cons-pattern matching uses
the native vector-backed list matcher: rest extraction copies element handles
in linear time/storage. Repeated traversal by cons patterns can therefore be
quadratic; no persistent-tail-sharing or garbage-collection improvement is implied.

Native `List.empty` probes return no match for non-list values. The current
public reference instead raises a `treelist-empty?` contract error in that case.
The shared fixture excludes that reference quirk, which has separate native-only
regression coverage.

Shared fixture: `examples/list-cons-patterns.rhm`. Public reference:
[Rhombus List binding forms](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/list.scrbl),
under the component MIT/Apache-2.0 dual license. No source copied, new dependencies,
or Racket compiler/runtime dependency.


### Box binding patterns

`Box(pattern)` matches either a mutable or immutable box, then matches the nested
pattern against its current field value. It works in definitions, let,
positional/default/rest parameters, match clauses, `matches` probes, loop
bindings and fold accumulators. Nested boxes and existing list/cons/literal
patterns are supported. Non-box probes return no match; committed shape failures
report the Box prefix location, and nested failures retain their own locations.

Field extraction clones the current value and releases the RefCell borrow before
matching inner patterns or running later defaults or bodies. Bindings retain a
snapshot of the field at matching time. Replacing the original field does not
replace a bound value; a mutable leaf changes its lexical variable, not the box.
Nested mutable objects remain shared. Finite patterns can follow cyclic boxes;
this adds neither recursive graph matching nor cycle collection.

These are closed built-in patterns: Box must be unshadowed, and aliases,
imported binding namespaces, now/later converter
annotations and user-defined binding protocols remain unsupported. Existing
128-level pattern limits, duplicate-name checks and checked-mutable-pattern
restrictions apply. Value-level Box constructor calls and namespace functions
keep their existing behavior. Public technical reference:
[Rhombus Box binding form](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/box.scrbl),
under the component MIT/Apache-2.0 dual license. Shared fixture:
`examples/box-patterns.rhm`. No copied source, new dependencies or Racket
compiler/runtime execution path.


### Checked primitive annotations inside binding patterns

Delimited subpatterns now accept `::` followed by a supported primitive
annotation, including `Box(x :: Int)`, `[name :: String, & tail :: List]`,
`List.cons(first :: Int, rest :: List)`, and `(pattern :: Annotation)`.
These forms work in definitions, sequential `let`, positional/default/rest
parameters, match clauses, `matches`/`!matches` probes, loop bindings and fold
accumulators. Existing whole-value definition and parameter annotations retain
their behavior. Parentheses are required for an annotation on a whole pattern in
contexts such as probes, where an unparenthesized `::` checks the Boolean result.

Each annotation checks its incoming value before its enclosed pattern. List
subpatterns check from left to right. Failed annotations produce a non-match in
probes and match clauses, and a source-located error at the annotation name in
committed bindings. Operand/RHS effects happen once before checking; failed
parameters skip later defaults. All checks complete before bindings are exposed.
Box extraction retains the field snapshot semantics described above, even if a
later default changes the original box. Checks add no Scheme/Racket dependency.

The closed primitive annotation set and existing shadowing restrictions apply.
A checked subpattern containing any mutable binding is rejected; an unrelated
mutable sibling remains allowed. Converting annotations, other parameterized
annotations, `:~` and static information remain
unsupported. Existing 128-level syntax limits and duplicate-name rules apply.
This increment adds no runtime representation or dependency. Public references:
[Rhombus binding annotations](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/annotation.scrbl)
and [Box binding examples](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/box.scrbl),
under the component MIT/Apache-2.0 dual license. The shared executable fixture is
`examples/nested-pattern-annotations.rhm`.


### Qualified range binding patterns

`Range.from_to(start_pattern, end_pattern)`,
`Range.from_to_inclusive(start_pattern, end_pattern)` and
`Range.from(start_pattern)` now match the corresponding represented range
shapes. They work in definitions, local `let`, positional/default/rest parameters,
match clauses, `matches`/`!matches`, loop bindings and fold accumulators. Bound
patterns support the existing primitive annotations, literals, discards and
mutable variables. A single trailing comma is accepted.

Matching extracts exact integer bounds without iteration, machine-integer
narrowing, endpoint canonicalization or eager-list limits. Exclusive, inclusive
and unbounded upper bounds remain distinct, even when two ranges contain the
same integer members. Empty ranges retain their position. Each incoming value
is evaluated once; bound checks run in source order before bindings are exposed.
Probes and match clauses treat the wrong shape as a non-match; committed bindings
report a source-located shape mismatch. The range itself stays immutable.

These are closed built-in forms and require an unshadowed Range prefix. Aliases,
imported binding namespaces, other range constructors, omitted/exclusive lower
bounds and general binding protocols remain unsupported. Existing duplicate-name, checked mutable pattern
and 128-level syntax limits apply. No runtime file, dependency or Racket execution
path is added. Shared fixture: `examples/range-patterns.rhm`. Public reference:
[Rhombus range constructor bindings](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/range.scrbl),
under the component MIT/Apache-2.0 dual license.


### Range operator binding patterns

`start_pattern .. end_pattern`, `start_pattern ..= end_pattern` and
`start_pattern ..` now lower to the same matcher as the three qualified range
constructor patterns above. They work in definitions, local bindings, function
parameters/defaults/rest, match clauses, loop bindings and fold accumulators.
Nested list and Box patterns can contain these forms. Checks preserve the exact
represented bounds, distinguish all three shapes, retain empty-range positions,
and do not enumerate ranges or narrow large integers.

Range operators bind less tightly than `matches`/`!matches`, so use grouped
patterns in probes: `r matches (a .. b)` and `r !matches (_ ..)`.
The resulting Boolean can participate in following equality, logical and type
checks. Group an annotated bound, as in `(a :: Int) .. (b :: Int)`.
In definitions and parameters, `a .. b :: Range` annotates the whole incoming
range; use `(a .. b :: Range)` for a checked subpattern in other contexts. Chained unparenthesized
range binding operators are rejected.

Operator forms are independent of expression bindings named Range. Qualified
`Range.from_to`/`Range.from_to_inclusive`/`Range.from` patterns still require their
unshadowed prefix. Annotation names retain their existing scope checks. Omitted
lower bounds, exclusive lower bounds, other constructors and user-defined
binding operators remain unsupported. Existing duplicate-name, mutable-contract
and 128-level nesting limits apply. Container parsing is split into small
functions to retain bounded diagnostics for deeply nested patterns.

The shared fixture is `examples/range-operator-patterns.rhm`, including imported
helpers, lexical Range shadowing, bounds of 400 digits, loops, defaults, probe
precedence and 10,000 checked tail calls. No runtime representation, dependency
or Scheme/Racket execution path is added. Public technical reference:
[Rhombus range binding operators](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/range.scrbl),
under the component MIT/Apache-2.0 dual license.


### Immutable string snapshots and constrained conversion

`String.snapshot(text)` and `String.to_string(text)` are first-class unary
functions. Immutable string receivers also support `text.snapshot()` and
`text.to_string()`, with no arguments. These operations return the original
string and retain its shared storage. They perform no Unicode normalization,
case conversion, encoding change or new string construction. Existing strings
above the construction-byte budget remain valid inputs because no output is
allocated or copied.

Both namespace functions require an actual native String. In contrast, the
global `to_string` keeps its existing generic conversion behavior. Saved
functions work with composition, positional splices, callbacks, defaults,
imports and native checked tail calls; callback arity is validated even for
empty input lists. Imported or lexical String prefixes retain their existing
meaning and export checks. User module methods named snapshot/to_string retain
normal module dispatch, and Box snapshots keep their separate cell semantics.

All currently represented native strings are immutable. MutableString,
`String.copy`, the general ReadableString protocol and the
`ReadableString.to_string` converting annotation remain unsupported. The closed
predicate and namespace function are described below. The shared
fixture is `examples/string-snapshots.rhm`. Public reference:
[Rhombus string snapshots and conversion](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/string.scrbl),
under the component MIT/Apache-2.0 dual license. This increment adds no dependency,
runtime file, or Scheme/Racket build/compiler/runtime path.


### Readable and NUL-free text contracts

`ReadableString` and `StringNoNull` join the closed primitive annotation set.
ReadableString accepts native strings, including embedded NUL characters. All
currently represented native strings are immutable, so its current accepted
value set is the same as String. StringNoNull additionally rejects any embedded
U+0000 character; empty strings, Unicode, combining sequences and the visible
U+2400 symbol remain accepted. It checks the existing content without copying,
normalizing or changing a string. Non-string values are rejected by both.

Both predicates work in `is_a`/`!is_a`, inline checks, checked expressions,
definitions/let, parameter and result contracts, and nested annotated patterns.
Successful checks preserve the original storage. Failed parameter checks skip
later defaults; result predicates retain the existing checked-tail-call
trampoline behavior. Header annotation resolution and lexical/import shadowing
follow the same rules as the other closed primitives.

`ReadableString.to_string(text)` is a first-class unary namespace function that
shares the existing strict immutable String conversion implementation. It
accepts native strings even when they contain NUL, preserving their original
storage. Saved values, callbacks, splices and composition retain unary arity
checks, including empty iteration. Imported/lexical ReadableString prefixes keep
their meaning and export validation.

This does not add mutable strings, the general ReadableString protocol, the
qualified `ReadableString.to_string` converting annotation, user-defined
annotations or static method information. StringNoNull is an annotation rather
than a namespace. Predicate cost is constant for ReadableString and linear in
the scanned string content for StringNoNull. No dependency, runtime file or
Scheme/Racket execution path is added. Shared fixture: `examples/text-contracts.rhm`.
Public reference: [Rhombus string annotations and conversion](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/string.scrbl),
under the component MIT/Apache-2.0 dual license.


### Unicode character categories

```rhombus
check Char.general_category(Char"ǅ") ~is #'lt
check Char"ǅ".is_titlecase() ~is #true
check Char"🙂".is_symbolic() ~is #true
check Char"—".is_punctuation() ~is #true
check Char"\u0301".is_graphic() ~is #true
check Char"\u200d".is_graphic() ~is #false
```

`Char.general_category(character)` returns the lowercase Unicode two-letter
category as a Symbol. `Char.is_titlecase`, `is_symbolic`, `is_punctuation` and
`is_graphic` return Booleans. All five support receiver calls with zero arguments
and first-class unary namespace functions, including callbacks, composition and
positional splices. They require an actual Char and preserve lexical/import
shadowing and normal evaluation order. Empty callback inputs still validate
function arity.

Titlecase matches Lt; symbolic matches Sc/Sm/Sk/So; punctuation matches the seven
P categories. Graphic matches letters, marks, numbers, punctuation and symbols
(categories L/M/N/P/S), including isolated combining marks. Whitespace separators,
controls, format characters such as ZWJ, private-use characters and unassigned
scalars are not graphic. Native characters exclude surrogate code points, so
`general_category` never returns #'cs. All other 29 category results are covered.

These operations use `unicode-general-category` 1.1.0, a public Apache-2.0 crate
by YesLogic, with Unicode 16.0.0 data and no external dependencies. Its license
ships with exported projects; both lockfiles pin its version and checksum.
Results for characters newly assigned or reclassified in later Unicode releases
can differ from newer reference implementations. Alphabetic and lower/uppercase
predicates are separately pinned to Unicode 16 as described below. Whitespace
still uses the Rust toolchain's Unicode tables; normalization uses Unicode 17
and grapheme segmentation uses Unicode 16. Numeric classification is separately
pinned to Unicode 16. The category source does not change those operations. Character case
conversions are described below. Extended-pictographic and grapheme-property functions are supported below.
Multi-value grapheme stepping remains unsupported.

`examples/character-categories.rhm` covers all representable categories, receiver
and namespace forms, imports/shadowing, callbacks and 10,000 checked tail calls;
it is also in the optional public differential suite. Native regressions cover
strict type/arity errors, empty callback validation, source sites and one-time
receiver/argument effects. Public references:
[Rhombus characters](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/char.scrbl)
and [the Unicode category crate](https://github.com/yeslogic/unicode-general-category).


### Uninterned and unreadable symbols

```rhombus
def unique = Symbol.uninterned_from_string("ready")
check unique == unique ~is #true
check unique == Symbol.uninterned_from_string("ready") ~is #false
check Symbol.unreadable_from_string("ready") == #'ready ~is #false
def hidden = Symbol.unreadable_from_string("ready")
check hidden == Symbol.unreadable_from_string("ready") ~is #true
```

`Symbol.uninterned_from_string` allocates a fresh symbol identity on each call,
even for an empty name. Assignments, list elements, box contents, callbacks and
checked argument/result paths retain that identity when cloning the value.
`Symbol.unreadable_from_string` produces symbols equal only to unreadable symbols
with exactly the same name. Neither kind equals an ordinary interned symbol,
each other, a keyword or a string. Names may contain Unicode, combining marks,
spaces and NUL; no normalization is applied.

Both constructors are strict, first-class unary namespace functions accepting a
native immutable String. All three symbol kinds satisfy the Symbol annotation
in every supported contract/probe context. List equality, membership, removal
and immutable-box equality use the same symbol equality rules. Ordinary symbol
literal patterns still match only ordinary symbols with the same name.

Strict `<` and `>` compare names across all three symbol kinds. In accordance
with the public Symbol comparators, `<=` and `>=` accept either actual symbol
equality or a strict name comparison. Distinct same-name symbols therefore
satisfy neither `<=` nor `>=`; aliases satisfy both. These relations do not
provide a total order over distinct same-name identities. Symbols still cannot
be compared with keywords or strings. Numeric comparisons retain their existing
rules, including mixed exact/inexact equality for ordering.

`Keyword.from_symbol` accepts any symbol kind and returns the interned keyword
with that name. `to_string`, printing and `+&` likewise use just the name. Quoted
list/diagnostic output does not encode symbol identity or unreadability, so it
cannot reconstruct either property. There is no global symbol interning arena:
ordinary and unreadable symbols compare immutable names, while uninterned
symbols compare their shared Rc allocation. The language still lacks `===`, syntax objects and escaped datum readers.
Generated symbols are supported as described below.

`examples/symbol-kinds.rhm` covers imports/shadows, Unicode and NUL names,
identity aliases, all equality domains, name ties, annotations, literal probes,
list/box behavior, saved callbacks, splices/composition and 10,000 checked tail
transfers; it is also in the optional public differential suite. Native
regressions preserve source sites, strict type/arity failures and argument
effects. No dependency or Scheme/Racket build/runtime path is added. Public
references: [Rhombus symbols](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/symbol.scrbl)
and [the public Symbol comparators](https://github.com/donomii/rhombus/blob/master/rhombus-lib/rhombus/private/amalgam/symbol.rkt).


### Generated symbols

```rhombus
def token = Symbol.gen()
check token ~is_a Symbol
check token == token ~is #true
check token == Symbol.gen() ~is #false
check Symbol.gen("node") ~is_a Symbol
check Symbol.gen(#'node) ~is_a Symbol
```

`Symbol.gen()` and `Symbol.gen(name)` create fresh uninterned symbol identities.
The optional name accepts a native immutable String or any of the three symbol
kinds. Keywords, characters, lists and numbers are rejected. Generated symbols
retain identity through clones, checked Symbol parameters/results, list/box
storage and callbacks. Converting the generated name back through any symbol
constructor never recreates its identity. Keyword conversion intentionally
retains only the name.

The native implementation appends a decimal debug counter to the supplied name,
or to `g` when omitted. Names are not normalized, including Unicode and embedded
NUL. The counter is local to one Runtime and uses the existing arbitrary-precision
integer dependency, avoiding a fixed-width overflow limit. Distinct runtimes
can reuse debug labels while producing unequal identities. Exact generated
spellings are debugging details: they need not match the public implementation,
remain stable across runs, or be globally unique. Equality uses the Rc identity,
not the counter or label. Ordinary allocation limits still apply.

The namespace function supports zero or one positional argument, saved/exported
function values, optional function defaults, empty/list call splices, composition
and callbacks over one list. Empty callback inputs still reject a callback use
requiring two arguments. Keyword arguments, receiver-style `.gen()` calls,
identity operators, syntax objects and full macro hygiene remain outside the
native subset. No new dependency or compiler/runtime execution path is added.

`examples/generated-symbols.rhm` covers defaults, named/unnamed calls, symbol
name kinds, identity/name separation, annotations, nested storage, imports and
shadowing, callbacks/splices/composition and 10,000 checked tail transfers. The
shared fixture compares behavioral properties with the optional public reference
instead of comparing generated labels. Native regressions cover source sites,
invalid names/arity, empty callback arity and preceding effects. Reference:
[Rhombus Symbol.gen](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/symbol.scrbl).


### Simple Unicode character case folding

```rhombus
check Char.foldcase(Char"Σ") ~is Char"σ"
check Char"ς".foldcase() ~is Char"σ"
check Char.foldcase(Char"ẞ") ~is Char"ß"
check Char.foldcase(Char"ß") ~is Char"ß"
```

`Char.foldcase(character)` and `character.foldcase()` perform Unicode default
simple (non-Turkic) case folding and return exactly one Char. Sharp S and the
ffi ligature stay single scalars; capital sharp S folds to sharp S. Greek final
sigma folds to sigma, Kelvin sign to k, long S to s and micro sign to Greek mu.
Cherokee folds toward uppercase. ASCII I folds to i, while dotted capital I and
dotless i remain themselves. Unmapped scalars, including NUL, combining marks,
emoji and noncharacters, are preserved. Folding is idempotent.

The namespace function is a strict first-class unary function, usable in saved
exports, callbacks, composition, positional splices and checked tail transfers.
Receivers must be actual Char values. Empty callback inputs still check unary
arity. Import/lexical shadowing and normal argument effects/source sites retain
existing behavior. String.foldcase is supported in the later full string folding
section. Scalar folding remains distinct from lowercase conversion. Char upcase/downcase/titlecase are described below;
locale-sensitive case operations remain unsupported.

The public Apache-2.0 `unicode-case-mapping` crate by YesLogic is pinned to 1.0.0
and Unicode 16.0.0 independently of the host Rust toolchain. Its public simple
folding API is used without copying tables or implementation. Both lockfiles and
the embedded runtime manifest pin the dependency, and exported projects include
its license. It has no external dependencies or non-Rust build/runtime path.
Assignments/mappings added by later Unicode versions may differ from newer
reference implementations. Other existing string case operations still use
their previously documented data sources and behavior.

Runtime regressions check scalar preservation and idempotence over every Unicode
scalar, plus known script mappings, strict contracts and a Unicode-16 assignment.
`examples/character-foldcase.rhm` covers shared public-reference cases, imports,
shadowing, callbacks/splices/composition, defaults and 10,000 checked tail calls.
Native regressions cover errors, source sites and preceding effects. References:
[Rhombus characters](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/char.scrbl)
and [Unicode simple folding API](https://docs.rs/unicode-case-mapping/1.0.0/unicode_case_mapping/fn.case_folded.html).


### Simple uppercase, lowercase and titlecase for characters

```rhombus
check Char.upcase(Char"ǆ") ~is Char"Ǆ"
check Char"ǆ".titlecase() ~is Char"ǅ"
check Char.downcase(Char"İ") ~is Char"i"
check Char.upcase(Char"ß") ~is Char"ß"
check Char.upcase(Char"\u1f80") ~is Char"\u1f88"
```

`Char.upcase`, `Char.downcase` and `Char.titlecase` are strict first-class unary
namespace functions with zero-argument receiver forms. They return one Char
using Unicode 16.0.0 simple, locale-independent mappings. They accept neither
strings nor numeric scalar codes. Calls support exports, callbacks, optional
function defaults, composition, positional splices and checked tail transfers.

These are scalar conversions. Sharp S and ligatures cannot expand, dotted
capital I downcases to i, and the Greek prosgegrammeni cases retain their simple
precomposed mappings. A full string uppercase mapping for those Greek characters
can contain two scalars; taking its first scalar would be incorrect. Titlecase
handles the titlecase digraphs. NUL, combining marks, emoji, private-use and
unassigned characters without a simple mapping are unchanged. Existing string
`.upcase()`/`.downcase()` calls retain their full string behavior and diagnostics;
String.titlecase and locale-sensitive conversions remain gaps. Full
String.foldcase is supported below.

No dependency or table copy is added. The existing pinned Apache-2.0
`unicode-case-mapping` 1.0.0 crate supplies Unicode 16 full mappings. For that
pinned data, simple titlecase uses a one-scalar title mapping or identity; simple
lowercase uses the first lowercase scalar (the only unconditional expansion is
dotted I); simple uppercase uses a one-scalar uppercase mapping or a one-scalar
title mapping for the Greek expansion cases, otherwise identity. These precise
relationships are version-specific and must be revalidated before upgrading the
crate. Invalid table output reports an error rather than constructing a non-scalar.

The optional exhaustive oracle builds a standalone native Rust harness and
compares all Unicode scalars exactly against the public Unicode 16 UnicodeData
simple mapping fields (12/13/14). Set `RHOMBUS_UNICODE_DATA` to a downloaded
[Unicode 16 UnicodeData.txt](https://www.unicode.org/Public/16.0.0/ucd/UnicodeData.txt)
and run from this directory:

```sh
cargo test -p rhombus-rust-compiler --test reference \
  exported_simple_character_case_matches_public_unicode_data --locked --offline -- --ignored
```

This test is optional, reads only the supplied public data file and performs no
network access. Neither the UCD file nor Racket is needed by the compiler,
builds or runtime. Normal regressions additionally check idempotence and scalar
preservation across every Unicode scalar, known exceptional mappings, namespace
contracts and unchanged string dispatch. `examples/character-case.rhm` covers
public-reference agreement, imports/shadows, callbacks, errors/effects and 10,000
checked tail calls. Other Unicode releases can differ for new assignments.
References: [Rhombus characters](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/char.scrbl),
[Unicode special casing](https://www.unicode.org/Public/16.0.0/ucd/SpecialCasing.txt)
and [the pinned mapping API](https://docs.rs/unicode-case-mapping/1.0.0/unicode_case_mapping/).


## Unicode numeric character classification

```rhombus
check Char.is_numeric(Char"一") ~is #true
check Char"億".is_numeric() ~is #true
check [Char"½", Char"一", Char"a"].map(Char.is_numeric) ~is [#true, #true, #false]
```

`Char.is_numeric` now follows Unicode 16.0.0 Numeric_Type=Decimal, Digit or
Numeric for all 2,002 numeric scalars, including Han numeric ideographs. The
previous use of Rust's general-category-based `char::is_numeric` omitted those
ideographs. This property is pinned independently of the Rust toolchain, matching
the version of the existing native general-category and scalar case tables.
Alphabetic and lower/uppercase classifiers are also pinned to Unicode 16 below.
Whitespace retains its documented Rust-toolchain-dependent Unicode version. This does not add numeric parsing or
convert characters to their numeric values; `Char.to_int` still returns the code
point. Strict Char arguments, Boolean results, receiver arity, saved namespace
functions, imports, callbacks and tail calls keep their existing behavior.

The generated, sorted, merged property ranges are checked in and embedded in
exported projects alongside their Unicode License V3 notice. Builds and native
executables need neither a Unicode data file nor a network connection. See
[THIRD_PARTY.md](THIRD_PARTY.md) for attribution. Public references:
[Rhombus Char](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/char.scrbl)
and [Unicode 16 Numeric_Type](https://www.unicode.org/Public/16.0.0/ucd/extracted/DerivedNumericType.txt).

For maintenance, obtain that exact public Unicode data file and regenerate with
Rust alone from the `rust-backend` directory:

```sh
rustc --edition=2021 tools/generate_numeric.rs -o /tmp/generate-numeric
/tmp/generate-numeric /path/to/DerivedNumericType.txt > crates/runtime/src/numeric_data.rs
cargo fmt --all
RHOMBUS_NUMERIC_DATA=/path/to/DerivedNumericType.txt cargo test -p rhombus-rust-compiler --test reference exported_numeric_characters_match_public_unicode_property_data --locked --offline -- --ignored
```

The optional oracle checks the actual embedded runtime over every valid Unicode
scalar, including negative results. It never invokes Racket. The native
`examples/character-numeric.rhm` fixture separately exercises language lowering.
The `character-numeric/reference.rhm` subset agrees with the public Rhombus
implementation for established non-Han characters. Unicode 16 digits
newer than that optional reference implementation are covered by native unit
checks and the complete Unicode data oracle.


Compatibility difference: the current public implementation delegates
`Char.is_numeric` to Racket's `char-numeric?`, returning false for `一`, `四`,
`億` and other numeric Han ideographs. This backend deliberately follows the
public Rhombus documentation's Numeric_Type rule instead. The native-only Han
regressions and Unicode oracle verify that choice; the optional differential
suite uses the explicitly named agreement subset and does not claim that Han
results match Racket. The earlier `character-properties` agreement fixture uses
nonnumeric `中` rather than asserting the old result for `四`. Public
[implementation reference](https://github.com/donomii/rhombus/blob/master/rhombus-lib/rhombus/private/amalgam/char.rkt).


## Character grapheme properties

```rhombus
check Char.grapheme_break_property(Char"\u0301") ~is #'Extend
check Char"\u200d".grapheme_break_property() ~is #'ZWJ
check Char.is_extended_pictographic(Char"🙂") ~is #true
check Char"1".is_extended_pictographic() ~is #false
```

`Char.grapheme_break_property` is a strict unary first-class function returning
one of the public case-sensitive Symbols: `Other`, `CR`, `LF`, `Control`,
`Extend`, `ZWJ`, `Regional_Indicator`, `Prepend`, `SpacingMark`, `L`, `V`, `T`,
`LV` or `LVT`. `Char.is_extended_pictographic` returns a Boolean. Both have
zero-argument receiver forms and support saved exports, namespace shadowing,
callbacks, defaults, composition, positional splices and checked tail calls.
Strings and other non-Char values are rejected.

These properties use pinned Unicode 16.0.0 data, independently of the Rust
compiler and consistently with existing grapheme segmentation. Extended
pictographic is a Unicode property, not a test for an entire emoji sequence or
for every Emoji character: regional indicators, ASCII keycap digits and skin-tone
modifiers are false, while some reserved scalars have the property. A property
of one scalar alone does not specify every grapheme boundary. `Char.grapheme_step`
and its multiple return values remain unsupported; use the existing
`String.grapheme_count` and `String.grapheme_span` for complete cluster handling.
Other Unicode versions can differ for new assignments or reclassifications.

The checked-in tables derive from public Unicode 16 `GraphemeBreakProperty.txt`
and `emoji-data.txt` under Unicode License V3. Sorted ranges use logarithmic
lookup; Hangul LV/LVT values are computed from their 28-scalar cycle, which the
maintenance generator validates against every input Hangul record. No crate,
network access, Unicode file or generator is added to builds or native runtime
execution. Exported projects include the tables and full Unicode license notice;
see [THIRD_PARTY.md](THIRD_PARTY.md).

Optional regeneration and exhaustive verification, from `rust-backend`:

```sh
rustc --edition=2021 tools/generate_grapheme_properties.rs -o /tmp/generate-grapheme-properties
/tmp/generate-grapheme-properties /path/to/GraphemeBreakProperty.txt /path/to/emoji-data.txt > crates/runtime/src/grapheme_data.rs
cargo fmt --all
RHOMBUS_GRAPHEME_DATA=/path/to/GraphemeBreakProperty.txt RHOMBUS_EMOJI_DATA=/path/to/emoji-data.txt cargo test -p rhombus-rust-compiler --test reference exported_character_grapheme_properties_match_public_unicode_data --locked --offline -- --ignored
```

The optional oracle checks both properties in the actual embedded runtime for
every valid Unicode scalar, including defaults and the entire Hangul block.
`examples/character-grapheme-properties.rhm` separately checks language lowering
and all 14 property values, and is registered in the optional public Rhombus
reference suite. Unicode 16-specific assignments and reserved pictographic
values are covered by native tests and the exhaustive Unicode oracle.

Public references: [Rhombus characters](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/char.scrbl),
[Unicode grapheme properties](https://www.unicode.org/Public/16.0.0/ucd/auxiliary/GraphemeBreakProperty.txt)
and [Unicode emoji properties](https://www.unicode.org/Public/16.0.0/ucd/emoji/emoji-data.txt).


## Full Unicode string case folding

```rhombus
check String.foldcase("Straße ẞ ﬃ") ~is "strasse ss ffi"
check "ΟΣ".foldcase() ~is "οσ"
check "İIıi".foldcase() ~is "i\u0307iıi"
check Char"ß".foldcase() ~is Char"ß"
```

`String.foldcase(text)` is a strict first-class unary function with a
zero-argument receiver form. It performs locale-independent default full Unicode
16.0.0 case folding (CaseFolding statuses C+F, excluding Turkic T mappings).
Expansions are preserved: sharp S becomes `ss`, ligatures can produce several
characters, and Greek final sigma folds to ordinary sigma even at the end of a
word. Cherokee folds to uppercase. This differs from contextual lowercasing and
from the existing simple `Char.foldcase`, which always returns a single Char.
Folding does not normalize Unicode: composed and decomposed strings can remain
different. Existing upcase/downcase behavior is unchanged.

Saved exports, imported String namespace shadowing, callbacks, default
callbacks, composition, splices and checked tail transfers work normally.
Non-String namespace arguments are rejected, including Char values; a Char
receiver still selects simple character folding. Mutable strings, full
ReadableString protocol participation, String.titlecase and locale-sensitive
conversions remain unsupported.

The existing pinned `unicode-case-mapping` 1.0.0 crate supplies Unicode 16 C+S
simple mappings. A small generated table of all 104 F expansions overrides every
S mapping, producing exactly C+F. The Rust-only maintenance tool validates that
relationship against public Unicode data; the optional oracle checks every
actual scalar result. The generated data and Unicode License V3 notice ship
with exported projects, with attribution in [THIRD_PARTY.md](THIRD_PARTY.md).
No crate or network access is added to the build or runtime path.

As with other bounded string constructors, the full result is counted before
allocation against the 16 MiB UTF-8 output limit. Expansions crossing the limit
report a source-located error. Input size alone is not rejected: larger text
that folds to a result within the limit is accepted.

From `rust-backend`, optional regeneration and exhaustive verification:

```sh
rustc --edition=2021 tools/generate_full_fold.rs -o /tmp/generate-full-fold
/tmp/generate-full-fold /path/to/CaseFolding.txt > crates/runtime/src/fold_data.rs
cargo fmt --all
RHOMBUS_CASE_FOLDING_DATA=/path/to/CaseFolding.txt cargo test -p rhombus-rust-compiler --test reference exported_full_string_foldcase_matches_public_unicode_data --locked --offline -- --ignored
```

The oracle uses the actual embedded runtime for every valid Unicode scalar,
checking all 1,557 changed results and all unchanged defaults. The
`examples/string-foldcase.rhm` fixture separately covers language lowering,
imports/shadowing, callbacks, defaults and 10,000 checked tail calls,
and is registered in the optional public Rhombus reference suite. New Unicode
assignments can differ from other versions; the backend remains pinned to 16.

Public references: [Rhombus string operations](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/string.scrbl),
[Unicode 16 CaseFolding data](https://www.unicode.org/Public/16.0.0/ucd/CaseFolding.txt)
and [the existing simple-fold API](https://docs.rs/unicode-case-mapping/1.0.0/unicode_case_mapping/fn.case_folded.html).


## Stable Unicode letter classification

`Char.is_alphabetic`, `Char.is_lowercase` and `Char.is_uppercase` now use the
public Unicode 16.0.0 derived Alphabetic, Lowercase and Uppercase properties on
every Rust toolchain. This aligns their Unicode version with the native category,
character case and folding tables. A newer Rust compiler no longer silently
classifies newly assigned letters whose Unicode 16 category/case mapping is
still unassigned or unchanged. In particular, Cyrillic U+1C89/U+1C8A are
recognized while the later Beria Erfe assignments U+16EA0/U+16EBB remain false
under the pinned version.

The derived properties are retained exactly, including non-letter lowercase
and uppercase values and alphabetic combining marks. They are not reduced to
Lu/Ll category checks: `ª` and U+0345 are lowercase; Roman numeral `Ⅷ` is
uppercase; Hebrew point U+05B0 is alphabetic. Existing strict Char contracts,
Boolean results, zero-argument receivers, first-class namespace functions,
imports/shadowing, callbacks, defaults, splices, effects and tail calls retain
their behavior. String upcase/downcase and Char whitespace still use their
previously documented data sources; String.titlecase remains unsupported.

The sorted table packs the three independent property flags into merged ranges
and uses logarithmic lookup. It is checked in and embedded in exported projects
with the complete Unicode License V3 notice. No new crate, Unicode data file,
network connection or generator is needed to build or execute native code.
Attribution is recorded in [THIRD_PARTY.md](THIRD_PARTY.md).

Optional regeneration and exhaustive verification from `rust-backend`:

```sh
rustc --edition=2021 tools/generate_letter_properties.rs -o /tmp/generate-letter-properties
/tmp/generate-letter-properties /path/to/DerivedCoreProperties.txt > crates/runtime/src/letter_data.rs
cargo fmt --all
RHOMBUS_DERIVED_CORE_DATA=/path/to/DerivedCoreProperties.txt cargo test -p rhombus-rust-compiler --test reference exported_character_letter_properties_match_public_unicode_data --locked --offline -- --ignored
```

The oracle calls all three functions in the actual embedded runtime for every
valid Unicode scalar and checks every positive and negative result. The data
contains 142,759 Alphabetic, 2,569 Lowercase and 1,978 Uppercase scalars. The
existing `examples/character-properties.rhm` agreement fixture now includes
additional derived-property cases and can be run against the public reference.
The native-only `examples/character-letter-properties.rhm` checks version
boundaries and agreement with the pinned case/category operations without
claiming equality across Unicode versions.

Public references: [Rhombus character properties](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/char.scrbl),
[Unicode 16 derived properties](https://www.unicode.org/Public/16.0.0/ucd/DerivedCoreProperties.txt)
and [Unicode 17 version comparison](https://www.unicode.org/Public/17.0.0/ucd/DerivedCoreProperties.txt).


### List filtering with keyword predicates

`List.filter(list, ~keep: predicate, ~skip: predicate)` and
`list.filter(~keep: predicate, ~skip: predicate)` select immutable list elements.
Both predicates are optional unary functions; defaults keep every element and
skip none. An element survives when keep returns any value except `#false` and
skip returns `#false`. Visits
proceed left to right, keep runs first, and skip is not called for a rejected
element. Both callback contracts are checked before traversal, including on an
empty list. Callback failures stop traversal and preserve preceding effects and
source locations.

The namespace function is first-class and supports imports, positional splices,
composition and checked tail transfers. Results retain element handles and order;
inputs remain unchanged. Construction uses a linear native vector and existing
call-depth limits apply to callbacks. No persistent-tree complexity or additional
list allocation budget is promised. Saved receiver methods, general user keyword
parameter declarations and multiple-value `List.partition` remain unsupported.

Shared regression fixture: `examples/list-filter.rhm`, checked against the public
reference implementation. Technical reference: [Rhombus List documentation](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/list.scrbl),
publicly available under the component MIT/Apache-2.0 dual license. No source was
copied, no dependencies were added, and no Racket compiler/build/runtime path was
introduced.


### Formatting numbers as strings

`String.from_number(number)` is a first-class unary function for native exact
integers, exact rationals and binary64 values. Exact values retain arbitrary
precision and reduced fractions. Inexact whole values retain a decimal marker,
negative zero retains its sign, and special values produce `+inf.0`, `-inf.0`
and `+nan.0`. Positive scientific exponents include `+`. The namespace function
supports imports/shadows, positional splices, callbacks, composition and checked
tail transfers. It rejects nonnumbers and all keyword arguments; `~radix` belongs
to `String.from_int`.

Finite inexact values use the existing Rust shortest formatting, with a positive
exponent sign added. The choice between fixed and scientific notation can differ
from the public reference (for example native `100000000000000.0` versus reference
`1e+14`); byte-for-byte agreement for all finite floats is not promised. The
16 MiB final string construction budget applies after numeric formatting, as for
`from_int`; the temporary formatting allocation is not preflighted. General
numeric reader/converter annotations, `String.to_int`/`to_number`, complex numbers
and a Racket-compatible float printer remain gaps.

Shared regression fixture: `examples/string-from-number.rhm`, verified against
the public reference. Public technical references: [Rhombus String documentation](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/string.scrbl)
and [Rust f64 formatting](https://doc.rust-lang.org/std/primitive.f64.html).
The Rhombus component is MIT/Apache-2.0 dual licensed. No implementation source
was copied, no dependencies were added, and no Racket build/runtime path was
introduced.


### Function arity annotation predicates

`Function.of_arity(count, ..., ~keyword, ...)` supports unsigned decimal integer
literals (including digit separators) and distinct keyword names, with at least
one argument. Every listed positional count must be accepted; this is an
intersection of requirements, not a union of cases. Counts have arbitrary
precision and are compared to metadata without constructing an arity bitmask.
All listed keywords must be accepted. Currently supported keyword parameters are
optional, so there are no required keyword obligations in the native subset.

The predicate works with ordinary/optional/rest functions, supported native
functions and compositions. Compositions retain the pre-function's keyword
metadata. No code, default expression, callback or sequence cursor is run while
testing. Annotations work in `is_a`/`!is_a`, `check ~is_a`, checked expressions,
immutable bindings and nested patterns, parameter checks and single-value result
checks, including deferred checks on native tail transfers. Successful checks
preserve the original function identity. Lexical/import shadows of `Function`
are diagnosed consistently with other primitive annotations.

Computed count expressions, signed/radix literals, required/user-defined keyword
parameters, multi-case functions, annotation exports/conversions and static arity
propagation remain gaps. Empty argument lists and duplicate keywords are errors.
Shared fixture: `examples/function-arity.rhm`, verified against the public
reference with representable counts. Native-only tests cover counts beyond a
machine word without the reference implementation's bitmask allocation.

Public reference: [Rhombus Function annotations](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/function-annot.scrbl),
MIT/Apache-2.0 dual licensed. No source copied, no dependencies added, and no
Scheme/Racket build or runtime execution path introduced.


### List element annotation predicates

`List.of(annotation)` matches immutable lists whose elements all satisfy the
supported predicate annotation. Empty lists satisfy `List.of`, including
`List.of(Never)`. `NonemptyList.of(annotation)` additionally requires an element.
Both forms nest with each other and accept primitive predicates or the literal
`Function.of_arity` subset at their leaves. Numeric exactness and existing
predicate semantics are unchanged.

These annotations work in type predicates, `check ~is_a`, checked expressions,
immutable bindings, nested patterns, parameters and deferred single-value result
checks, including native tail transfers. Checks inspect elements left to right,
stop on mismatch, and retain the original list and element identities. They do
not copy lists or invoke functions. All prefixes and leaf annotation names obey
lexical/import shadowing rules, even for an empty or wrongly shaped input.
Runtime descriptors are validated before traversal so malformed leaf annotations
do not silently pass on empty lists.

The existing frontend syntax limit applies; runtime descriptor handling also
bounds list nesting to 128 layers. Checks take time proportional to visited list
nodes and do not use static element-type information. Converters, lazy/static
annotations and mutable lists remain gaps.
Shared fixture:
`examples/list-element-annotations.rhm`, verified against the public reference.
Public technical reference: [Rhombus List annotations](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/list.scrbl),
under the component MIT/Apache-2.0 dual license. No implementation source copied,
no dependencies added, and no Scheme/Racket build/runtime path introduced.


### Positional list annotation predicates

`List.tuple_of[Int, String]` requires exactly two elements satisfying the
corresponding predicates. `List.tuple_of[Int, String, ...]` requires the first
integer and zero or more strings. `List.tuple_of[]` accepts only an empty list.
Qualified tuple annotations nest with `List.of`, `NonemptyList.of`, other tuples
and literal `Function.of_arity` predicates, in all existing checked positions,
including imported parameters, patterns and deferred tail result checks.
All descriptors are validated before value traversal; successful checks retain
the original storage. The existing 128-layer runtime bound covers mixed lists
and tuples; frontend syntax nesting retains its existing limit.

General repetition expressions, converters, static element information and
user-defined annotations remain unsupported. Shared reference/native
fixture:
`examples/list-tuple-annotations.rhm`. Public technical reference:
[Rhombus List annotations](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/list.scrbl),
under the component MIT/Apache-2.0 dual license. No implementation source copied,
no dependencies added and no Scheme/Racket compiler, build or runtime dependency.


### Bracket annotation shorthand

`[Int, String]` is a positional list annotation equivalent to
`List.tuple_of[Int, String]`; `[Int, String, ...]` accepts one integer followed
by zero or more strings, and `[]` accepts only an empty list. Shorthand and
qualified forms nest freely with each other, `List.of`, `NonemptyList.of` and
literal `Function.of_arity` predicates. They work in the same checked expressions,
bindings, patterns, parameters and deferred function results. Ordinary bracket
expressions and list binding patterns retain their existing meaning.

Implicit brackets do not resolve an expression or imported prefix named `List`.
Explicit `List` prefixes and leaf annotation names retain existing shadowing
checks. Descriptors preserve their bracket spelling in diagnostics, use the same
validated runtime tuple predicates and nesting bounds, and retain original list
storage on success. General repetition expressions, converters, static element
information and user-defined annotations remain gaps.

Shared native/reference fixture: `examples/bracket-annotations.rhm`, also
registered in the optional reference comparison suite. Public technical reference:
[Rhombus List annotations](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/list.scrbl),
under the component MIT/Apache-2.0 dual license. No implementation source copied,
no dependencies added, and no Scheme/Racket build or runtime path introduced.


### Negated annotation predicates

`!Int` accepts exactly the values rejected by `Int`; `![Int, String]` accepts
values that do not match that positional list shape. Negation nests with
parenthesized negation, primitive predicates, `List.of`, `NonemptyList.of`,
qualified or bracket tuples and literal `Function.of_arity` predicates. For
example, `List.of(!String)` accepts lists with no string elements, while
`!List.of(String)` rejects an empty list because it satisfies `List.of(String)`.

Negation works in the existing checked expression, binding, pattern, parameter
and deferred result positions, including native tail calls. It performs no
conversion, preserves the original value on success and checks the inner
predicate once. All closed descriptors are validated before value traversal;
negating an unknown or malformed annotation is still an error. Lexical/import
shadowing applies inside negation, and mixed runtime annotation nesting remains
bounded to 128 layers. Use `!(!Int)` or separated `! !Int` for nested negation;
adjacent `!!` is not an annotation operator. Binary `&&`/`||` combinations of
closed predicates are supported as described below. Converters, user-defined
annotations and static information propagation remain unsupported.

Shared native/reference fixture: `examples/negated-annotations.rhm`, registered
in the optional reference comparison suite. Public technical reference:
[Rhombus Boolean annotation operators](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/boolean.scrbl),
under the component MIT/Apache-2.0 dual license. No implementation source copied,
no dependencies added and no Scheme/Racket compiler/build/runtime path introduced.


### Binary annotation predicates

`Int || String` accepts values satisfying either closed predicate; `Int && Exact`
requires both. `!` binds most tightly, then `&&`, then `||`; parentheses override
that order. Combinations nest with lists, tuple annotations, negation and literal
function-arity predicates. They work directly in checked expressions, bindings,
parameters, result declarations and `check ... ~is_a`. After `is_a` or `!is_a`,
put a binary annotation in parentheses: `x is_a (Int || String)`. Without those
parentheses, `x is_a Int || #false` retains its expression Boolean operator.
To apply a Boolean expression operator after a checked expression, group the
checked expression, as in `(x :: Int) || #false`.

The runtime validates both descriptors before inspecting the value, so an
unknown annotation is an error even in a branch that would not be visited.
Predicate evaluation then visits operands left to right and short-circuits.
Checks preserve original value identity and deferred tail result checks. Both
syntax and canonical descriptor nesting remain bounded; runtime nesting across
binary predicates, negation and list shapes is limited to 128 layers. Flat
operator chains are also bounded. All prefixes and leaves retain lexical/import
shadowing checks. This supports closed predicate combinations only; converters,
user-defined annotations, annotation exports and static information propagation
remain unsupported.

Shared native/reference fixture: `examples/binary-annotations.rhm`, registered
in the optional reference comparison suite. Public technical reference:
[Rhombus Boolean annotation operators](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/boolean.scrbl),
under the component MIT/Apache-2.0 dual license. No implementation source copied,
no dependencies added and no Scheme/Racket compiler/build/runtime path introduced.


### Current box content annotation predicates

`Box.now_of(Int)` matches a mutable or immutable box whose current value
satisfies `Int`. Its closed inner predicate may contain lists, tuples, negation,
binary combinations, nested `Box.now_of` and literal function-arity predicates.
It works in all existing checked expression, immutable binding, nested pattern,
parameter and deferred result positions, including native tail calls.

This is a check of current contents: successful checks return the original box,
and later assignments through any alias remain unrestricted by the annotation.
A later check observes the new contents. Snapshot contents and mutability keep
their existing behavior. Checks borrow contents without copying or invoking
functions; finite nested predicates also handle self-referential boxes. No
static information about future contents is propagated. All descriptor branches
and names are validated before shape/value checks, with the existing lexical
shadowing rules and shared 128-layer runtime annotation bound. `Box.later_of`,
converting annotations, `MutableBox.now_of` and `ImmutableBox.now_of` are outside
this subset.

Shared native/reference fixture: `examples/box-current-annotations.rhm`,
registered in the optional reference comparison suite. Public technical reference:
[Rhombus Box annotations](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/box.scrbl),
under the component MIT/Apache-2.0 dual license. No implementation source copied,
no dependencies added and no Scheme/Racket compiler/build/runtime path introduced.


### Literal real bound annotation predicates

`Real.at_least(1)`, `Real.above(0)`, `Real.below(#inf)` and
`Real.at_most(1/2)` accept real numbers satisfying the corresponding inclusive
or strict comparison. This subset accepts one numeric literal bound, with an
optional trailing comma: signed integers, rationals, radix integers, decimal
flonums, exponents, `#inf`, `#neginf` and `#nan`. Comparisons preserve arbitrary
precision and compare finite flonums by their exact binary values when mixed
with exact numbers. Both zero signs compare equally; comparisons involving NaN
fail, including when NaN is the bound. Non-number values do not match.

These predicates work in all existing checked expression, binding, nested
pattern, parameter and deferred result positions, including native tail calls.
They compose with closed Boolean, list, tuple and current box predicates.
Successful checks preserve the original value and its exactness/float bits.
Bounds are parsed once per descriptor check, before traversing values; all
branches are validated even when a value check would short-circuit. The existing
`Real` lexical/import shadowing rules and 128-layer runtime nesting bound apply.
Literal two-bound `Real.in` and `Int.in` intervals are described below. Computed
bounds, converters, static information propagation and complex numbers remain
unsupported.

Shared native/reference fixture: `examples/real-bound-annotations.rhm`,
registered in the optional reference comparison suite. Public technical reference:
[Rhombus numeric annotations](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/number.scrbl),
under the component MIT/Apache-2.0 dual license. No implementation source copied,
no dependencies added and no Scheme/Racket compiler/build/runtime path introduced.


### Literal numeric interval annotation predicates

`Real.in(-1/2, 2.0)` matches real numbers between two numeric literal bounds.
`Int.in(0, 2 ~exclusive)` additionally requires the checked value and both bounds
to be exact integers. Bounds are inclusive by default; each can independently
carry `~inclusive` or `~exclusive`. A trailing comma is accepted. Reversed bounds
and an equal endpoint excluded by either side describe empty intervals.
`Int.in` accepts exact rational literals that reduce to integers, such as `2/1`;
inexact or nonintegral bounds are errors before value traversal, even for empty
containers or unvisited Boolean branches. Bound type validation occurs at
runtime, so the syntax-only compiler check can accept an invalid bound type.

Comparisons preserve arbitrary precision, compare mixed finite flonums using
exact binary values and treat both zero signs equally. `Real.in` permits infinite
and NaN bounds; comparisons involving NaN never match. Successful checks preserve
the original value and its exactness/float bits. Both bounds are parsed once per
descriptor check, before inspecting values. These predicates compose with the
existing closed Boolean, list, tuple, box-content and unary real-bound predicates,
and work in checked expressions, bindings, nested patterns, imported parameters
and deferred native tail results. Existing lexical/import shadowing rules and
128-layer runtime annotation nesting limits apply.

The two-literal-bound form is complemented by direct literal `Int.in` ranges
described below. Computed bounds, range-valued expressions, converters, annotation
exports and static information propagation remain unsupported.

Shared native/reference fixture: `examples/numeric-interval-annotations.rhm`,
registered in the optional reference comparison suite. Public technical reference:
[Rhombus numeric annotations](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/number.scrbl),
under the component MIT/Apache-2.0 dual license. No implementation source copied,
no dependencies added and no Scheme/Racket compiler/build/runtime path introduced.


### Direct literal integer range annotations

`Int.in(0 .. 2)` matches exact integers from zero inclusive to two exclusive.
The four direct range operators are supported with literal bounds: `..`, `..=`,
`<..` and `<..=`. The `<` forms exclude the lower endpoint; `=` includes the upper
endpoint. `Int.in(.. 2)` and `Int.in(..= 2)` omit the lower bound;
`Int.in(2 ..)` and `Int.in(2 <..)` omit the upper bound. `Int.in(..)` matches every
exact integer. A trailing comma is accepted. Bounds must be exact integers,
including rational literals that reduce to integers, and retain arbitrary
precision. Flonums, nonintegral rationals, infinities and NaN never match even an
unbounded integer annotation.

Direct ranges retain their range validation: a starting point greater than the
ending point is an error before value traversal, including inside empty lists
or an unvisited Boolean branch. This differs from the two-bound form
`Int.in(2, 0)`, which describes an empty interval. Equal bounds are valid and
endpoint inclusivity determines whether the interval is empty. Exclusive-lower
operators require a lower bound; inclusive-upper operators require an upper
bound. No intermediate range value, list or sequence cursor is constructed.

The annotation works in all existing checked expression, binding, nested pattern,
imported parameter and deferred result positions, including native tail calls.
It composes with the existing closed predicates, preserves successful values,
validates complete descriptors before matching and retains lexical/import
shadowing and the 128-layer runtime nesting bound. Computed range endpoints,
range-valued expressions, parenthesized range expressions, `Real.in(range)`,
converters and static information propagation remain unsupported. General
expression/binding support for `<..` and `<..=` is still outside this subset.

Shared native/reference fixture: `examples/integer-range-annotations.rhm`,
registered in the optional reference comparison suite. Public technical reference:
[Rhombus numeric annotations](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/number.scrbl),
under the component MIT/Apache-2.0 dual license. No implementation source copied,
no dependencies added and no Scheme/Racket compiler/build/runtime path introduced.


### Byte annotations and single-byte literals

`Byte` matches exact integers from 0 through 255 inclusive. `Byte#"a"` is the
exact integer 97, and `Byte#"\377"` or `Byte#"\xFF"` is 255. These are ordinary
exact integer values, so arithmetic, equality and integer operations retain their
existing behavior. Inexact numbers, nonintegral rationals, characters and strings
do not satisfy `Byte`. Exact rational literals that reduce to integers in range
are accepted. The annotation works in all existing checked expression, binding,
nested pattern, imported parameter and deferred result positions and composes
with the closed list/tuple, Boolean and current box-content predicates.

The literal form requires a literal byte-string operand that decodes to exactly
one byte. It supports raw characters with code points 0–255, the existing control/quote/backslash escapes,
one-to-three-digit octal escapes up to 255 and one-to-two-digit hexadecimal
escapes. Raw characters in the byte range contribute their code-point value directly;
characters above 255 are rejected. For example, `Byte#"é"` is 233. Unicode escapes are not byte-string escapes; use a byte escape
such as `\xFF` for values above ASCII. Complete source spans include the `Byte`
prefix. Literals also work in definitions, function parameter patterns, list
patterns, match probes and loop bindings, matching exact integer values only.

Checks preserve the original value and numeric exactness, evaluate operands
once, retain annotation shadowing rules and support native checked tail calls.
Immutable byte-string values, literal patterns and basic operations are described
below. Mutable byte strings are described in the later mutable-bytes section;
multiline/continued byte strings and the full Bytes API remain unsupported.

Shared native/reference fixture: `examples/byte-literals.rhm`, registered in the
optional reference comparison suite and covering all 256 literal values. Public
technical references: [Rhombus Byte annotations and literal/binding forms](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/number.scrbl)
(component MIT/Apache-2.0 dual license) and the
[public reader's byte-string escape specification](https://docs.racket-lang.org/reference/reader.html#%28part._parse-string%29).
No implementation source copied, no dependencies added and no Scheme/Racket
compiler/build/runtime path introduced.

### Immutable byte-string values

Byte-string literals such as `#"ab"` now produce shared immutable byte vectors.
Equality and literal patterns compare contents; ordering is unsigned
lexicographic. Indexing, `bytes.get(index)`, `bytes.length()`,
`Bytes.get(bytes, index)` and `Bytes.length(bytes)` work with checked indices
and source-located errors. Namespace functions can be saved, passed as callbacks
or shadowed by ordinary bindings/imports. Direct `for` iteration yields exact
byte integers using independent cursors over shared storage.

`Bytes` and `ImmutableBytes` match these values, `BytesNoNull` additionally
rejects zero bytes, and `Sequence` includes them. `MutableBytes` distinguishes
the mutable values described below. These predicates work in existing checked
bindings, parameters, nested patterns and deferred tail-call results.

`print` and `println` write byte-string arguments as raw bytes, including zero
and invalid UTF-8. Generic `to_string` decodes UTF-8, replacing each invalid byte
with U+FFFD. Nested list output uses readable byte-string notation with fixed
three-digit octal escapes for nonprinting bytes; the public printer's choice of
shortest escapes and full graph-printing behavior are outside this subset.
Raw literal characters must have code points 0–255 and contribute that byte
directly: `#"é"` contains 233, while `#"\xc3\xa9"` contains the UTF-8 bytes
for é. This also corrects the earlier single-byte reader's non-ASCII behavior.

Append/concatenation, locale decoding, general sequence protocols and static
information remain unsupported. Mutable constructors, copying and writes are
described below. `.set` rejects immutable byte strings after evaluating its
arguments. No dependencies or runtime source files are added.

Shared native/reference fixture: `examples/immutable-bytes.rhm`, including all
256 byte values, raw binary output, malformed UTF-8, imports, literal patterns,
callbacks, independent cursors and 10,000 checked tail transfers. Public technical
references: [Rhombus Bytes](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/bytes.scrbl)
(component MIT/Apache-2.0 dual license) and the
[public byte-string reader specification](https://docs.racket-lang.org/reference/reader.html).
No implementation source copied and no Scheme/Racket compiler/build/runtime
execution path introduced.

### Explicit byte-string conversions and reusable sequences

`bytes.snapshot()` and `Bytes.snapshot(bytes)` return an immutable byte string
as-is, retaining its original shared storage. Mutable inputs are copied to
independent immutable storage. `bytes.to_list()` and `Bytes.to_list(bytes)` allocate
a list of exact byte integers in source order, including zero and bytes above
127. Conversion is explicit: byte strings and their sequence wrappers do not
become listable for splicing or list-only callback operations.

`bytes.to_sequence()` and `Bytes.to_sequence(bytes)` create reusable,
identity-bearing sequence wrappers over the original byte storage. Aliases
retain wrapper identity; separate conversions create distinct wrappers. Each
loop opens a fresh cursor, including nested and parallel loops, without making
an intermediate byte list. Empty sequences remain empty, and completed cursors
stay exhausted. Wrappers satisfy `Sequence`, but not `Bytes` or `List`; they
remain opaque and do not gain indexing, conversion or general sequence methods.

The three namespace functions are first-class unary callbacks, respect lexical
and module-prefix shadowing, and preserve ordinary argument effects, arity
validation and source-located contract errors. Existing checked parameters and
deferred tail-call results accept byte or sequence values as appropriate.
Mutable byte creation and copies are described below. Append operations, locale
decoding, general Sequenceable protocols and static information remain gaps. Existing
string and box snapshot behavior is retained.

Shared native/reference fixture: `examples/bytes-conversions.rhm`, covering
binary and empty inputs, saved callbacks, module imports, independent cursors,
reducers, captured iteration values and 10,000 checked tail transfers. Runtime
regressions verify shared storage, exact contents for all 256 byte values,
wrapper identity and fused cursor exhaustion. Public technical reference:
[Rhombus Bytes methods](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/bytes.scrbl),
under the component MIT/Apache-2.0 dual license. No source copied, dependencies
added or Scheme/Racket compiler/build/runtime execution path introduced.

### Explicit UTF-8 and Latin-1 byte decoding

`bytes.utf8_string()` decodes a byte string as UTF-8 and rejects malformed input
by default. `bytes.latin1_string()` maps each byte directly to the same Unicode
code point. `Bytes.utf8_string(bytes, ...)` and `Bytes.latin1_string(bytes, ...)`
provide first-class namespace equivalents. Both accept three optional positional
arguments after the receiver: a replacement character or `#false`, a starting
byte index (default 0), and an exclusive ending byte index (default byte length).
Replacement and index arguments are validated even when decoding an empty slice.

```rhombus
check #"hi \316\273".utf8_string() ~is "hi λ"
check #"\377".utf8_string(Char"?") ~is "?"
check Bytes.latin1_string(#"\377") ~is "ÿ"
check #"x\316\273y".utf8_string(#false, 1, 3) ~is "λ"
```

UTF-8 replacement operates on each invalid byte, including separate bytes in
truncated sequences or encoded surrogates; valid sequences preserve every
Unicode scalar without normalization. Byte bounds may split encoded characters,
which are then handled by the same strict/replacement rule. Unselected bytes are
never decoded. Latin-1 accepts all 256 byte values. Replacement may be any
character, including zero or a supplementary scalar. Generic `to_string` retains
its existing replacement behavior.

The native decoded-result budget is 16,777,216 UTF-8 bytes, shared with existing
string construction operations. Final decoded length is checked before allocation,
including replacement expansion and Latin-1 expansion. Large inputs with small
selected slices remain valid. This budget is an implementation resource limit,
not a public language restriction. Argument effects, exact natural index checks,
source locations, import shadowing, callback arity 1–4 and deferred checked tail
returns follow the existing native call semantics.

Locale decoding, string-to-byte encoders and the full Bytes API remain gaps. No dependency is added;
the new Rust decoder module is embedded in native compiler output.

Shared native/reference fixture: `examples/bytes-text-decoding.rhm`, covering
malformed byte classes, zero/supplementary replacements, sliced UTF-8, all 256
Latin-1 values, saved callbacks, imports and 10,000 checked tail transfers.
Public reference: [Rhombus Bytes decoding methods](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/bytes.scrbl),
under the component MIT/Apache-2.0 dual license. No source copied and no
Scheme/Racket compiler/build/runtime execution path introduced.

### UTF-8 length, character and byte-index inspection

`bytes.utf8_length()` counts decoded Unicode scalars; `bytes.utf8_ref(skip)`
returns a decoded character; `bytes.utf8_index(skip)` returns its starting byte
index relative to the original byte string. Namespace equivalents are
`Bytes.utf8_length`, `Bytes.utf8_ref` and `Bytes.utf8_index`. Length accepts the
same optional replacement/start/end arguments as `utf8_string`; ref/index take
an exact natural skip count first. The namespace callbacks accept arities 1–4
for length and 2–5 for ref/index, with normal import shadowing and argument effects.

Strict inspection returns `#false` for malformed input up to the requested
result. Index queries validate only preceding characters: `#"a\377".utf8_index(1)`
is 1, while the corresponding `utf8_ref(1)` is `#false`. Replacement characters
consume each invalid byte separately. Empty length is 0; an unavailable character
or index is `#false`, including arbitrary-precision skip counts too large to fit
a machine index. Bounds and replacement contracts are still validated for those
large skips and for empty selections. Returned byte indices use the original
source offset rather than the selected slice's offset.

Inspection scans in linear time without constructing a decoded string. Ref/index
stop when their result is known, so malformed suffixes do not invalidate earlier
results. The string-construction output budget does not apply; runtime coverage
includes inputs larger than that budget. Locale decoding, byte encoders and the
full mutable Bytes API remain gaps.

**Known reference compatibility gap:** the public reference tested here (Racket
v9.3 [cs] with this checkout's public Rhombus) exposes an extra end-sentinel result
after replacing a malformed trailing byte. For example,
`#"a\377".utf8_ref(2, Char"?")` produces an extra zero character, and
`#"a\377".utf8_index(2, Char"?")` produces 2, equal to the byte length. Native
inspection follows the documented byte bounds and returns `#false` for both.
This difference is covered by a separate native regression and is excluded from
the shared differential fixture; full reference compatibility is not claimed
for this boundary case.

Shared native/reference fixture: `examples/bytes-utf8-inspection.rhm`, including
all 256 isolated byte values, Unicode scalars, malformed sequences, absolute
slice offsets, saved callbacks, imports and 10,000 checked tail transfers.
Public technical reference: [Rhombus UTF-8 inspection methods](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/bytes.scrbl),
under the component MIT/Apache-2.0 dual license. No source copied, dependencies
added or Scheme/Racket compiler/build/runtime execution path introduced.


### Mutable byte-string construction, copies and writes

`Bytes.make(length, byte = 0)` and `Bytes.from_list(list)` create fresh mutable
byte strings. Lengths must be nonnegative exact integers; fills and list elements
must satisfy `Byte`, even for an empty result. `bytes.copy()` and `Bytes.copy(bytes)`
make independent mutable copies of either kind of byte string. `bytes.set(index, byte)`
and `Bytes.set(bytes, index, byte)` validate mutability, exact bounds and the byte
before writing, then return `#void`. Aliases observe successful writes. Immutable
literals continue to reject mutation. Arguments are evaluated once, in order,
before runtime contracts, and errors retain the source site.

Snapshots of mutable bytes copy current contents to independent immutable
storage; snapshots of immutable bytes retain storage. Constructors, copies and
mutable snapshots preflight a native limit of 16,777,216 result bytes and use
fallible reservation. This is a native resource limit, not a public Rhombus
language restriction. Existing list conversion and printing allocation behavior
is unchanged; UTF-8 decoding retains its separate decoded-result budget.

All existing byte operations accept both storage kinds: indexing, get, length,
UTF-8/Latin-1 decoding, UTF-8 inspection, list conversion, sequence conversion,
raw printing and content ordering. `Bytes` accepts either kind, `MutableBytes`
and `ImmutableBytes` distinguish them, and `BytesNoNull` tests current contents.
As in the public runtime, `==` compares nonempty mutable values by identity;
zero-length mutable byte values compare equal to each other. Immutable values
and literal patterns compare immutable contents. A mutable value does
not match an immutable literal pattern. Nested mutable-byte output adds
`.copy()` to readable byte notation. Content comparison via `is_now` remains
outside the native operator subset.

Direct loops and reusable byte-sequence wrappers read live storage at each
step, releasing the read borrow before executing the body. Each loop keeps its
own cursor; mutations of later positions are observed on subsequent steps.
Saved namespace functions, imports/shadowing, callback arities, nested annotation
checks and checked tail calls work with mutable values. Indexed assignment
syntax, append/concatenation, subbytes/slice, fill/copy_from, locale decoding,
string encoders and the full sequence protocols remain gaps. The documented
malformed-trailing-byte UTF-8 inspection discrepancy above is unchanged.

Shared native/reference fixture: `examples/mutable-bytes.rhm`, covering all 256
bytes, alias writes, copy/snapshot isolation, live independent cursors, imports,
first-class callbacks, exact contracts and 10,000 checked tail transfers.
Public technical reference: [Rhombus byte strings](https://github.com/donomii/rhombus/blob/master/rhombus/rhombus/scribblings/reference/bytes.scrbl),
publicly available under the [component MIT/Apache-2.0 dual license](https://github.com/donomii/rhombus/blob/master/rhombus/LICENSE).
No implementation source copied, no dependency added and no Scheme/Racket
compiler/build/runtime execution path introduced.
