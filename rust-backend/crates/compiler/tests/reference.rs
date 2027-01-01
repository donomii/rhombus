//! Optional development oracle, never a compiler/runtime dependency.
use rhombus_rust_compiler::{build, compile_file};
use std::{path::Path, process::Command};

#[test]
#[ignore = "set RHOMBUS_REFERENCE_RACKET to a Racket with the public Rhombus packages installed"]
fn native_output_matches_the_public_reference() {
    let racket =
        std::env::var_os("RHOMBUS_REFERENCE_RACKET").expect("RHOMBUS_REFERENCE_RACKET is required");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let temp = build::Temp::new().unwrap();
    for name in [
        "core",
        "factorial",
        "expressions",
        "modules/main",
        "tailcalls",
        "defaults",
        "conditionals",
        "rest",
        "lists",
        "linking",
        "strings",
        "let",
        "list-splices",
        "binding-patterns",
        "parameter-patterns",
        "match",
        "for",
        "ranges",
        "reducers",
        "for-guards",
        "range-lists",
        "range-sequences",
        "range-slices",
        "characters",
        "string-sequences",
        "numeric-reducers",
        "list-callbacks",
        "call-splices",
        "native-functions",
        "function-iteration",
        "list-sort",
        "while",
        "numeric-rounding",
        "compose",
        "string-ordering",
        "numeric-extrema",
        "special-reals",
        "unbounded-ranges",
        "range-inspection",
        "list-membership",
        "string-constructors",
        "membership-operators",
        "range-precedence",
        "numeric-conversions",
        "string-composition",
        "symbols-keywords",
        "symbol-kinds",
        "generated-symbols",
        "type-predicates",
        "checked-expressions",
        "string-segmentation",
        "rational-components",
        "string-escapes",
        "rational-divisors",
        "result-annotations",
        "character-properties",
        "character-categories",
        "character-foldcase",
        // The full controls fixture follows the documented C0/C1 definition;
        // the current public implementation mistakenly calls char-blank?.
        "character-controls/reference",
        "matches",
        "string-functions",
        "expt",
        "string-case",
        "range-relations",
        "expt-identities",
        "range-span",
        "range-intersection",
        "range-constructors",
        "numeric-comparisons",
        "numeric-operators",
        "list-properties",
        "nonempty-list",
        "function-utilities",
        "bit-inspection",
        "bitwise-operators",
        "bitwise-shifts",
        "parameter-annotations",
        "binding-annotations",
        "string-normalization",
        "graphemes",
        "square-root",
        "trigonometry",
        "inverse-trigonometry",
        "exponential-constant",
        "logarithms",
        "real-components",
        "type-checks",
        "signed-annotations",
        "result-tailcalls",
        "list-sequences",
        "sequence-annotations",
        "integer-strings",
        "mutable-boxes",
        "box-snapshots",
        "box-namespace",
        "list-accessors",
        "list-namespace",
        "list-namespace-callbacks",
        "list-builders",
        "list-cons-patterns",
        "box-patterns",
        "nested-pattern-annotations",
        "range-patterns",
        "range-operator-patterns",
        "string-snapshots",
        "text-contracts",
    ] {
        let source = root.join(format!("{name}.rhm"));
        let binary = temp.0.join(format!(
            "{}{}",
            name.replace('/', "-"),
            std::env::consts::EXE_SUFFIX
        ));
        build::build(&compile_file(&source).unwrap(), &binary, true).unwrap();
        let native = Command::new(binary).output().unwrap();
        let reference = Command::new(&racket).arg(&source).output().unwrap();
        assert!(
            native.status.success(),
            "{}",
            String::from_utf8_lossy(&native.stderr)
        );
        assert!(
            reference.status.success(),
            "{}",
            String::from_utf8_lossy(&reference.stderr)
        );
        assert_eq!(native.stdout, reference.stdout, "{name}");
        assert_eq!(native.stderr, reference.stderr, "{name}");
    }
}
