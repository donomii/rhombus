use rhombus_rust_compiler::{build, emit_rust};
use std::{fs, process::Command};

fn native(source: &str) -> (build::Temp, std::path::PathBuf) {
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(&emit_rust(source, "case.rhm").unwrap(), &binary, true).unwrap();
    (temp, binary)
}

#[test]
fn native_matches_supports_literals_lists_rest_imports_scope_and_tail_calls() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/matches.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native matches checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_matches_preserves_operand_errors_effects_and_non_tail_limits() {
    for (source, expected, output) in [
        (
            "fun fail():\n  print(\"inside\")\n  error(\"value failed\")\nfail() matches _",
            "case.rhm:3:3: value failed",
            "inside",
        ),
        (
            "fun f(): 1\nf(print(\"argument\")) !matches []",
            "case.rhm:2:1: expected 0 arguments; got 1",
            "argument",
        ),
        (
            "1 matches x + print(\"right\")",
            "case.rhm:1:1: expected a number",
            "right",
        ),
        (
            "fun loop(): loop() matches _\nloop()",
            "native non-tail call depth limit",
            "",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn compiled_core_program_runs_without_scheme_or_rust_on_path() {
    let (_temp, binary) = native(include_str!("../../../examples/core.rhm"));
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native core checks passed\n");
}

#[test]
fn native_runtime_error_preserves_prior_output_and_source_location() {
    let (_temp, binary) = native("print(\"before\")\n1 / 0\n");
    let result = Command::new(binary).output().unwrap();
    assert!(!result.status.success());
    assert_eq!(result.stdout, b"before");
    assert!(String::from_utf8_lossy(&result.stderr).contains("case.rhm:2:1: division by zero"));
}

#[test]
fn read_before_initialization_is_not_silently_zero() {
    let (_temp, binary) = native("def x = y\ndef y = 1\nprintln(x)");
    let result = Command::new(binary).output().unwrap();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("y used before initialization"));
}

#[test]
fn invalid_source_and_existing_outputs_are_preserved() {
    assert!(emit_rust("class Posn(x, y)", "unsupported.rhm").is_err());
    let temp = build::Temp::new().unwrap();
    let output = temp.0.join("keep");
    fs::write(&output, "existing work").unwrap();
    assert!(build::build(&emit_rust("1", "test.rhm").unwrap(), &output, true).is_err());
    assert_eq!(fs::read_to_string(&output).unwrap(), "existing work");
    assert!(build::export_project(&temp.0, "").is_err());
}

#[test]
fn dynamic_failures_exit_with_language_errors_instead_of_panicking() {
    for (source, message) in [
        ("fun f(x): x\nf()", "expected 1 arguments; got 0"),
        ("1(2)", "value is not callable"),
        ("[1][2]", "list index out of range"),
        ("check 1 ~is 2", "check failed"),
        ("\"text\" + 1", "expected a number"),
        (
            "fun loop(): 1 + loop()\nloop()",
            "native non-tail call depth limit",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(message), "{source}: {error}");
        assert!(!error.contains("panicked"), "{source}: {error}");
    }
}

#[test]
fn deep_tail_calls_through_branches_blocks_closures_and_modules_are_native() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/tailcalls.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native tail-call checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn errors_after_tail_transfers_keep_the_inner_call_site_and_prior_output() {
    for (source, expected) in [
        ("fun run(n):\n  if n == 0\n  | error(\"stopped\")\n  | run(n - 1)\nprint(\"before\")\nrun(10000)", "case.rhm:3:5: stopped"),
        ("fun target(x): x\nfun run(n):\n  if n == 0\n  | target()\n  | run(n - 1)\nprint(\"before\")\nrun(10000)", "case.rhm:4:5: expected 1 arguments; got 0"),
        ("fun run(n):\n  if n == 0\n  | 42()\n  | run(n - 1)\nprint(\"before\")\nrun(10000)", "case.rhm:3:5: value is not callable"),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, b"before");
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn optional_parameters_evaluate_at_call_time_with_lexical_prefix_scopes() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/defaults.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native default-argument checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn optional_parameter_errors_check_arity_before_defaults_and_locate_default_failures() {
    for (source, expected) in [
        (
            "fun f(x, y = error(\"default evaluated\")): x\nf()",
            "expected 1 to 2 arguments; got 0",
        ),
        (
            "fun f(x = error(\"default evaluated\")): x\nf(1, 2)",
            "expected 0 to 1 arguments; got 2",
        ),
        (
            "fun f(x = error(\"default failure\")): x\nf()",
            "case.rhm:1:11: default failure",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{error}");
        assert!(!error.contains("default evaluated"), "{error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn cond_and_guard_forms_preserve_results_effects_scope_and_tail_position() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/conditionals.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native conditional checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn unmatched_cond_is_a_source_located_language_error_even_if_error_is_shadowed() {
    for (source, location) in [
        ("def error = fun (x): 42\nprint(\"before\")\ncond\n| #false: 1\n", "case.rhm:3:1"),
        ("def error = fun (x): 42\nprint(\"before\")\nfun fail():\n  cond\n  | #false: 1\nfail()\n", "case.rhm:4:3"),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, b"before");
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(&format!("{location}: cond: no matching clause")), "{error}");
        assert!(!error.contains("panicked"));
    }
}

#[test]
fn cond_supports_the_documented_test_clause_limit_and_a_final_else() {
    let mut source = "fun choose(n):\n  cond\n".to_owned();
    for n in 0..64 {
        source.push_str(&format!("  | n == {n}: {n}\n"));
    }
    source.push_str("  | ~else: -1\ncheck choose(63) ~is 63\ncheck choose(100) ~is -1\n");
    let (_temp, binary) = native(&source);
    let result = Command::new(binary).output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(result.stdout.is_empty());
}

#[test]
fn rest_and_splicing_work_with_defaults_modules_closures_and_native_tail_calls() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/rest.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native rest-argument checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn invalid_splices_and_rest_arity_fail_before_function_bodies_or_defaults() {
    for (source, expected, output) in [
        ("fun f(x, y = error(\"default evaluated\"), & rest): x\nf(& [])", "case.rhm:2:1: expected at least 1 arguments; got 0", ""),
        ("fun f(& rest): error(\"body evaluated\")\nprint(\"before\")\nf(print(\"arg\"), & 0)", "case.rhm:3:17: expected a list", "beforearg"),
        ("[1].get(& #false)", "case.rhm:1:9: expected a list", ""),
        ("fun loop(n):\n  if n == 0\n  | List(& #void)\n  | loop(n - 1)\nprint(\"before\")\nloop(10000)", "case.rhm:3:10: expected a list", "before"),
        ("fun f(x): x\nf(& [1, 2])", "expected 1 arguments; got 2", ""),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        for skipped in ["default evaluated", "body evaluated", "panicked"] {
            assert!(!error.contains(skipped), "{source}: {error}");
        }
    }
}

#[test]
fn native_list_edits_slicing_and_concatenation_preserve_values_and_effects() {
    let (_temp, binary) = native(include_str!("../../../examples/lists.rhm"));
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native list-operation checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_invalid_list_bounds_do_not_panic_or_discard_prior_output() {
    for (expression, expected) in [
        ("[1].insert(2, 9)", "list insertion index out of range"),
        ("[].delete(0)", "list deletion index out of range"),
        (
            "[1].drop_last(2)",
            "list drop_last count exceeds list length",
        ),
        ("[1].sublist(1, 0)", "invalid list sublist bounds"),
        (
            "[1].slice(-999999999999999999999999999999999999)",
            "slice index out of range",
        ),
        ("[1].append([], #false)", "expected a list"),
    ] {
        let (_temp, binary) = native(&format!("print(\"before\")\n{expression}"));
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, b"before");
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(
            error.contains(&format!("case.rhm:2:1: {expected}")),
            "{expression}: {error}"
        );
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn linked_modules_preserve_value_methods_prefixes_and_lexical_shadowing() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/linking.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native module-linking checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_string_methods_use_scalar_positions_with_no_runtime_on_path() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/strings.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native string-operation checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_string_errors_keep_the_source_location_and_prior_output() {
    for (expression, expected) in [
        ("\"😀\".substring(0, 2)", "string index out of range"),
        (
            "\"😀\".slice(-999999999999999999999999999999)",
            "slice index out of range",
        ),
        ("\"😀\".utf8_length(1, 0)", "invalid string bounds"),
        ("\"a\".append(1)", "expected a string"),
        ("\"a\".find(#false)", "expected a string"),
    ] {
        let (_temp, binary) = native(&format!("print(\"before\")\n{expression}"));
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, b"before");
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(
            error.contains(&format!("case.rhm:2:1: {expected}")),
            "{expression}: {error}"
        );
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_let_preserves_sequential_scope_closures_exports_and_tail_calls() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/let.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native sequential-binding checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn let_initializers_keep_errors_at_their_source_and_def_initialization_checks() {
    for (source, expected) in [
        (
            "print(\"before\")\nlet value = 1 / 0",
            "case.rhm:2:13: division by zero",
        ),
        (
            "print(\"before\")\nlet prefix = 1\ndef value = later\ndef later = 2",
            "case.rhm:3:13: later used before initialization",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, b"before");
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_list_splices_preserve_values_order_imports_defaults_and_tail_calls() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/list-splices.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native list-splicing checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn invalid_list_splices_stop_before_later_effects_and_keep_the_ampersand_site() {
    for (source, expected, output) in [
        (
            "print(\"before\")\n[1, & 2, print(\"after\")]",
            "case.rhm:2:5: expected a list",
            "before",
        ),
        (
            "print(\"before\")\n[& [], & \"abc\", print(\"after\")]",
            "case.rhm:2:8: expected a list",
            "before",
        ),
        (
            "print(\"before\")\n[& [], 1, & #false, print(\"after\")]",
            "case.rhm:2:11: expected a list",
            "before",
        ),
        (
            "fun item(n):\n  print(n)\n  n\n[item(1), & item(2), item(3)]",
            "case.rhm:4:11: expected a list",
            "12",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_binding_patterns_preserve_scope_mutation_exports_and_tail_calls() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/binding-patterns.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native binding-pattern checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_binding_mismatches_keep_the_pattern_site_and_prior_effects() {
    for (source, expected) in [
        (
            "print(\"before\")\ndef [x, y] = [1]",
            "case.rhm:2:5: binding pattern expected exactly 2 list elements, got 1",
        ),
        (
            "print(\"before\")\nlet [x, & xs] = []",
            "case.rhm:2:5: binding pattern expected at least 1 list element, got 0",
        ),
        (
            "print(\"before\")\ndef [x, [y]] = [1, 2]",
            "case.rhm:2:9: binding pattern expected a list",
        ),
        (
            "print(\"before\")\ndef [] = [1]",
            "case.rhm:2:5: binding pattern expected exactly 0 list elements, got 1",
        ),
        (
            "print(\"before\")\ndef [a, b] = [1, b]",
            "case.rhm:2:18: b used before initialization",
        ),
        (
            "print(\"before\")\ndef [a] = 1 / 0",
            "case.rhm:2:11: division by zero",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, b"before");
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_parameter_patterns_preserve_defaults_captures_rest_exports_and_tail_calls() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/parameter-patterns.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native parameter-pattern checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn parameter_mismatches_preserve_matching_order_arity_and_source_locations() {
    for (source, expected, output) in [
        ("fun f([x], y = error(\"default\")): error(\"body\")\nprint(\"before\")\nf([])", "case.rhm:1:7: binding pattern expected exactly 1 list element, got 0", "before"),
        ("fun f([x] = 1): error(\"body\")\nprint(\"before\")\nf()", "case.rhm:1:7: binding pattern expected a list", "before"),
        ("fun f([x, [y]]): x\nprint(\"before\")\nf([1, 2])", "case.rhm:1:11: binding pattern expected a list", "before"),
        ("fun f(& [x, y]): x\nprint(\"before\")\nf(1)", "case.rhm:1:9: binding pattern expected exactly 2 list elements, got 1", "before"),
        ("fun f([x], y = error(\"default\")): x\nprint(\"before\")\nf()", "case.rhm:3:1: expected 1 to 2 arguments; got 0", "before"),
        ("fun mark():\n  print(\"argument\")\n  2\nfun f([x], y = error(\"default\")): error(\"body\")\nprint(\"before\")\nf([], mark())", "case.rhm:4:7: binding pattern expected exactly 1 list element, got 0", "beforeargument"),
        ("fun mark(): print(\"default\")\nfun f(x = mark(), & [y]): error(\"body\")\nprint(\"before\")\nf()", "case.rhm:2:21: binding pattern expected exactly 1 list element, got 0", "beforedefault"),
        ("fun f(_, _): 9\nprint(\"before\")\nf(1)", "case.rhm:3:1: expected 2 arguments; got 1", "before"),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_match_preserves_literal_equality_scopes_effects_and_tail_calls() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/match.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native match checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_match_failures_keep_the_source_and_prior_output_without_falling_through() {
    for (source, expected) in [
        ("print(\"before\")\nmatch [] | [x]: x", "case.rhm:2:1: match: no matching clause"),
        ("print(\"before\")\nmatch 1 / 0 | _: 1", "case.rhm:2:7: division by zero"),
        ("print(\"before\")\ndef [\"ok\", x] = [\"bad\", 1]", "case.rhm:2:6: literal binding pattern did not match"),
        ("fun f(7 = 8): 1\nprint(\"before\")\nf()", "case.rhm:1:7: literal binding pattern did not match"),
        ("fun f(error):\n  match 0 | 1: 2\nprint(\"before\")\nf(fun (): 9)", "case.rhm:2:3: match: no matching clause"),
        ("fun loop(n):\n  if n == 0\n  | match n | 1: 0\n  | loop(n - 1)\nprint(\"before\")\nloop(10000)", "case.rhm:3:5: match: no matching clause"),
        ("print(\"before\")\nmatch 9 | 9: error(\"selected body\") | _: print(\"late\")", "selected body"),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, b"before");
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_match_supports_the_full_documented_clause_limit() {
    use std::fmt::Write;
    let mut clauses = String::new();
    for n in 0..64 {
        writeln!(clauses, "| {n}: {n}").unwrap();
    }
    let source = format!("def answer = match 63\n{clauses}| ~else: error(\"wrong branch\")\ncheck answer ~is 63\nprintln(\"native match limit passed\")");
    let (_temp, binary) = native(&source);
    let result = Command::new(binary).output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native match limit passed\n");
}

#[test]
fn native_for_lists_preserve_parallel_order_scopes_patterns_captures_and_results() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/for.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native for checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_for_errors_stop_later_effects_and_preserve_sequence_pattern_and_body_sites() {
    for (source, expected, output) in [
        (
            "print(\"before\")\nfor (x in 1, y in error(\"later\")): print(\"body\")",
            "case.rhm:2:11: for expected a list, string, byte string or range sequence",
            "before",
        ),
        (
            "print(\"before\")\nfor (x in [], y in 1): print(\"body\")",
            "case.rhm:2:20: for expected a list, string, byte string or range sequence",
            "before",
        ),
        (
            "print(\"before\")\nfor (x in 1 / 0): x",
            "case.rhm:2:11: division by zero",
            "before",
        ),
        (
            "print(\"before\")\nfor ([x] in [[1], []]): print(x)",
            "case.rhm:2:6: binding pattern expected exactly 1 list element, got 0",
            "before1",
        ),
        (
            "print(\"before\")\nfor (7 in [7, 8]): print(7)",
            "case.rhm:2:6: literal binding pattern did not match",
            "before7",
        ),
        (
            "print(\"before\")\nfor (n in [1, 0, 2]): print(1 / n)",
            "case.rhm:2:29: division by zero",
            "before1",
        ),
        (
            "print(\"before\")\nfor List (x in [1]):\n  def x = x + 1\n  x",
            "case.rhm:3:11: x used before initialization",
            "before",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{error}");
        assert!(!error.contains("panicked"), "{error}");
        assert!(!error.contains("later"), "{error}");
    }
}

#[test]
fn native_for_supports_the_documented_parallel_binding_limit() {
    let bindings = (0..64)
        .map(|n| format!("x{n} in [{n}]"))
        .collect::<Vec<_>>()
        .join(", ");
    let source = format!(
        "check (for List ({bindings}): x0 + x63) ~is [63]\nprintln(\"parallel limit passed\")"
    );
    let (_temp, binary) = native(&source);
    let result = Command::new(binary).output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"parallel limit passed\n");
}

#[test]
fn native_ranges_are_lazy_exact_reusable_and_work_with_lists_modules_and_tail_calls() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/ranges.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native range checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_range_errors_keep_prior_output_and_stop_later_sequences_or_bodies() {
    for (source, expected) in [
        (
            "print(\"before\")\nfor (n in 3..1, _ in error(\"later\")): print(\"body\")",
            "case.rhm:2:11: range starting point must be less than or equal",
        ),
        (
            "print(\"before\")\nfor (n in 1.0..3): print(\"body\")",
            "case.rhm:2:11: range expected an exact integer",
        ),
        (
            "print(\"before\")\nfor (n in 1..=3/2): print(\"body\")",
            "case.rhm:2:11: range expected an exact integer",
        ),
        (
            "print(\"before\")\n(1..3).contains(1.0)",
            "case.rhm:2:1: range expected an exact integer",
        ),
        (
            "print(\"before\")\n(1..3).is_empty(0)",
            "case.rhm:2:1: expected 0 arguments",
        ),
        (
            "print(\"before\")\nfor (n in 0..0, _ in 9..2): print(\"body\")",
            "case.rhm:2:22: range starting point must be less than or equal",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, b"before");
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_reducers_short_circuit_and_fold_with_fresh_scopes_captures_and_final_checks() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/reducers.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native reducer checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_reducer_failures_preserve_order_pattern_sites_and_prior_output() {
    for (source, expected, output) in [
        (
            "print(\"before\")\nfor fold([x] = []) (n in []): [1]",
            "case.rhm:2:10: binding pattern expected exactly 1 list element, got 0",
            "before",
        ),
        (
            "print(\"before\")\nfor fold([x] = [0]) (n in [1]):\n  print(\"body\")\n  []",
            "case.rhm:2:10: binding pattern expected exactly 1 list element, got 0",
            "beforebody",
        ),
        (
            "print(\"before\")\nfor fold(7 = 7) (n in [1]): 8",
            "case.rhm:2:10: literal binding pattern did not match",
            "before",
        ),
        (
            "print(\"before\")\nfor fold([x] = []) (n in 9): x",
            "for expected a list, string, byte string or range sequence",
            "before",
        ),
        (
            "print(\"before\")\nfor fold([x] = []) ([y] in [[]]): [1]",
            "case.rhm:2:21: binding pattern expected exactly 1 list element, got 0",
            "before",
        ),
        (
            "print(\"before\")\nfor fold(x = error(\"initial\")) (n in error(\"later\")): x",
            "initial",
            "before",
        ),
        (
            "print(\"before\")\nfor any (n in [] , _ in 1): error(\"body\")",
            "for expected a list, string, byte string or range sequence",
            "before",
        ),
        (
            "print(\"before\")\nfor all (n in [1, 2]):\n  print(n)\n  error(\"body failure\")",
            "body failure",
            "before1",
        ),
        (
            "print(\"before\")\nfor fold([x] = [0]) (n in [1, 2]):\n  print(n)\n  []",
            "case.rhm:2:10: binding pattern expected exactly 1 list element, got 0",
            "before1",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{error}");
        assert!(!error.contains("panicked"), "{error}");
        assert!(!error.contains("later"), "{error}");
    }
}

#[test]
fn native_for_guards_preserve_filters_final_state_reducers_scopes_and_nested_control() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/for-guards.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native for guard checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_for_guard_errors_preserve_pattern_condition_body_order_and_output() {
    for (source, expected, output) in [
        ("print(\"before\")\nfor (n in [1]):\n  keep_when 1 / 0\n  n", "case.rhm:3:13: division by zero", "before"),
        ("print(\"before\")\nfor (n in [1]):\n  skip_when:\n    print(\"guard\")\n    1 / 0\n  n", "case.rhm:5:5: division by zero", "beforeguard"),
        ("print(\"before\")\nfor (n in [1]):\n  final_when #true\n  keep_when error(\"filter failed\")\n  n", "filter failed", "before"),
        ("print(\"before\")\nfor ([x] in [[]]):\n  keep_when print(\"guard\")\n  x", "case.rhm:2:6: binding pattern expected exactly 1 list element, got 0", "before"),
        ("print(\"before\")\nfor fold([x] = []) (n in [1]):\n  keep_when print(\"guard\")\n  x", "case.rhm:2:10: binding pattern expected exactly 1 list element, got 0", "before"),
        ("print(\"before\")\nfor (n in [0, 1, 2]):\n  keep_when n == 1\n  print(n)\n  error(\"body failed\")", "body failed", "before1"),
        ("print(\"before\")\nfor (n in [], _ in 1):\n  keep_when #false\n  n", "for expected a list, string, byte string or range sequence", "before"),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_for_supports_the_documented_guard_limit() {
    let prefix = "  keep_when #true\n".repeat(63);
    let source = format!("def found = for List (n in 0..10):\n{prefix}  final_when #true\n  n\ncheck found ~is [0]\nprintln(\"guard limit passed\")");
    let (_temp, binary) = native(&source);
    let result = Command::new(binary).output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"guard limit passed\n");
}

#[test]
fn native_range_list_conversion_and_splices_preserve_order_defaults_and_tail_calls() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/range-lists.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native range list checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_range_list_failures_stop_later_effects_with_conversion_or_ampersand_sites() {
    for (source, expected) in [
        ("print(\"before\")\n(0..1000001).to_list()", "case.rhm:2:1: range list conversion exceeds"),
        ("print(\"before\")\n[1, & 0..=1000000, print(\"after\")]", "case.rhm:2:5: range list conversion exceeds"),
        ("fun f(& xs): error(\"body\")\nprint(\"before\")\nf(& 0..100000000000000000000000000000000000000)", "case.rhm:3:3: range list conversion exceeds"),
        ("print(\"before\")\n(0..1).to_list(2)", "case.rhm:2:1: expected 0 arguments"),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, b"before");
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_range_sequences_support_reuse_modules_reducers_and_exact_lazy_stepping() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/range-sequences.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native range sequence checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_range_sequence_errors_validate_before_later_sequences_and_loop_effects() {
    for (source, expected) in [
        ("print(\"before\")\nfor (n in (0..5).step_by(0), _ in error(\"later\")): error(\"body\")", "case.rhm:2:11: range step_by expected a positive exact integer"),
        ("print(\"before\")\nfor (_ in [], n in (0..0).step_by(2.0)): error(\"body\")", "range step_by expected a positive exact integer"),
        ("print(\"before\")\n(0..1).to_sequence(2)", "case.rhm:2:1: expected 0 arguments"),
        ("print(\"before\")\n[& (0..5).step_by(2), print(\"later\")]", "case.rhm:2:2: expected a list"),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, b"before");
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_range_slices_preserve_unicode_aliases_imports_order_and_tail_transfers() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/range-slices.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native range slice checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_range_slice_failures_preserve_output_and_method_sites() {
    for (source, expected) in [
        (
            "print(\"before\")\n\"a😀\".substring(0..=2)",
            "case.rhm:2:1: slice range exceeds collection length",
        ),
        (
            "print(\"before\")\n[0, 1].sublist(-1 .. 1)",
            "case.rhm:2:1: slice range starting point must be nonnegative",
        ),
        (
            "print(\"before\")\n[0, 1].sublist(0..1000000000000000000000000000000000000)",
            "case.rhm:2:1: slice range exceeds collection length",
        ),
        (
            "print(\"before\")\n\"abc\".substring((0..2).step_by(1))",
            "case.rhm:2:1: substring with one argument expected a range",
        ),
        (
            "print(\"before\")\n[0, 1].sublist(1)",
            "case.rhm:2:1: sublist with one argument expected a range",
        ),
        ("print(\"before\")\n[0, 1][0..1]", "expected a number"),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, b"before");
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_characters_support_literals_patterns_order_modules_and_tail_transfers() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/characters.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native character checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_character_errors_preserve_prior_output_and_source_locations() {
    for (source, expected) in [
        (
            "print(\"before\")\nChar\"a\" < 1",
            "case.rhm:2:1: comparison expected two numbers, two characters, or two strings",
        ),
        (
            "print(\"before\")\n\"a\".to_int()",
            "case.rhm:2:1: to_int expected a character",
        ),
        (
            "print(\"before\")\nChar\"a\".to_int(1)",
            "case.rhm:2:1: expected 0 arguments",
        ),
        (
            "fun f(Char\"a\"): error(\"body\")\nprint(\"before\")\nf(Char\"b\")",
            "case.rhm:1:7: literal binding pattern did not match",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, b"before");
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_string_sequences_support_unicode_reuse_modules_reducers_and_tail_transfers() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/string-sequences.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native string sequence checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_string_sequence_errors_keep_arity_pattern_sites_and_nonlistable_rules() {
    for (source, expected) in [
        (
            "print(\"before\")\n\"😀\".to_sequence(1)",
            "case.rhm:2:1: expected 0 arguments",
        ),
        (
            "print(\"before\")\n\"\".to_list(1)",
            "case.rhm:2:1: expected 0 arguments",
        ),
        (
            "print(\"before\")\nfor (Char\"a\" in \"ab\"): print(\"body\")",
            "case.rhm:2:6: literal binding pattern did not match",
        ),
        (
            "print(\"before\")\n[& \"😀\".to_sequence(), print(\"later\")]",
            "case.rhm:2:2: expected a list",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success());
        let expected_output = if source.contains("Char\"a\"") {
            b"beforebody".as_slice()
        } else {
            b"before".as_slice()
        };
        assert_eq!(result.stdout, expected_output);
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_numeric_reducers_preserve_exactness_order_guards_and_tail_transfers() {
    let (_temp, binary) = native(include_str!("../../../examples/numeric-reducers.rhm"));
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native numeric reducer checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_numeric_reducers_report_bad_results_after_prior_effects_even_after_zero() {
    for reducer in ["math.sum", "math.product"] {
        let source =
            format!("for {reducer} (n in [0, 1, 2]):\n  print(n)\n  if n == 1 | \"bad\" | n");
        let (_temp, binary) = native(&source);
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, b"01");
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains("case.rhm:3:3: expected a number"), "{error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_list_callbacks_preserve_search_order_modules_defaults_identity_and_tail_transfers() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/list-callbacks.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native list callback checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_list_callback_failures_validate_empty_contracts_and_preserve_inner_sites() {
    for (source, expected, output) in [
        (
            "print(\"before\")\n[].map(9)",
            "case.rhm:2:1: expected a function accepting 1 argument",
            "before",
        ),
        (
            "[].find(fun (): error(\"not called\"))",
            "expected a function accepting 1 argument",
            "",
        ),
        (
            "[].find_index(fun (a, b): a)",
            "expected a function accepting 1 argument",
            "",
        ),
        (
            "fun bad(x):\n  print(x)\n  error(\"callback failure\")\n[1, 2, 3].for_each(bad)",
            "case.rhm:3:3: callback failure",
            "1",
        ),
        (
            "fun bad(x):\n  print(x)\n  error(\"callback failure\")\n[1, 2, 3].find(bad)",
            "case.rhm:3:3: callback failure",
            "1",
        ),
        ("[].find_index()", "expected 1 arguments; got 0", ""),
        (
            "[].for_each(println, error(\"argument failure\"))",
            "argument failure",
            "",
        ),
        ("(1).for_each(println)", "expected a list", ""),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert_eq!(result.status.success(), expected.is_empty());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_call_splices_preserve_public_order_defaults_methods_modules_and_tail_transfers() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/call-splices.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native call splice checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_call_splice_errors_stop_later_operands_and_preserve_callee_order() {
    for (source, expected, output) in [
        (
            "print(\"before\")\nList(1, & [], 2, & 9, error(\"later\"))",
            "case.rhm:2:18: expected a list",
            "before",
        ),
        (
            "fun choose():\n  print(\"callee\")\n  List\nchoose()(& 9, error(\"later\"))",
            "case.rhm:4:10: expected a list",
            "",
        ),
        (
            "error(\"callee failure\")(& [], print(\"args\"))",
            "case.rhm:1:1: callee failure",
            "args",
        ),
        (
            "error(\"callee failure\")(print(\"args\"), & [])",
            "case.rhm:1:1: callee failure",
            "",
        ),
        (
            "fun f(x): x\nf(& [print(\"first\")], print(\"second\"), & [])",
            "expected 1 arguments; got 2",
            "firstsecond",
        ),
        (
            "print(\"before\")\nList(& [], & \"ab\".to_sequence(), error(\"later\"))",
            "case.rhm:2:12: expected a list",
            "before",
        ),
        (
            "List(& [], & 0..1000001, error(\"later\"))",
            "range list conversion exceeds the current limit",
            "",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success(), "{source}");
        assert_eq!(result.stdout, output.as_bytes(), "{source}");
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
        assert!(!error.contains("later"), "{error}");
    }
}

#[test]
fn native_namespace_functions_support_saved_exports_callbacks_unicode_and_tail_transfers() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/native-functions.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native namespace function checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_namespace_function_errors_preserve_argument_effects_and_call_sites() {
    for (source, expected, output) in [
        (
            "print(\"before\")\nChar.from_int(0xD800)",
            "case.rhm:2:1: Char.from_int expected an exact Unicode scalar",
            "before",
        ),
        (
            "def convert = Char.from_int\nconvert(65.0)",
            "case.rhm:2:1: Char.from_int expected an exact Unicode scalar",
            "",
        ),
        (
            "Char.from_int()",
            "case.rhm:1:1: expected 1 arguments; got 0",
            "",
        ),
        (
            "Char.from_int(65, print(\"argument\"))",
            "expected 1 arguments; got 2",
            "argument",
        ),
        (
            "math.product(0, \"bad\", print(\"last\"))",
            "case.rhm:1:1: expected a number",
            "last",
        ),
        (
            "def sum = math.sum\nsum(1, \"bad\")",
            "case.rhm:2:1: expected a number",
            "",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_function_iteration_supports_parallel_lists_callbacks_exports_and_tail_transfers() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/function-iteration.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native function iteration checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_function_iteration_errors_validate_before_callbacks_and_keep_inner_sites() {
    for (source, expected, output) in [
        ("fun f(a): print(\"body\")\nf.map([1], [2, 3])", "lists with the same length", ""),
        ("fun f(a): a\nf.map([], [])", "function accepting 2 arguments", ""),
        ("fun f(a): a\nf.map([], 9)", "expected a list", ""),
        ("Function.map(9, [])", "case.rhm:1:1: expected a function", ""),
        ("math.sum.map()", "expected at least 1 arguments; got 0", ""),
        ("math.sum.map([1], print(\"argument\"))", "expected a list", "argument"),
        ("fun bad(a, b):\n  print(a + b)\n  error(\"callback failure\")\nbad.for_each([1, 2], [3, 4])", "case.rhm:3:3: callback failure", "4"),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_list_sort_preserves_stability_callbacks_exports_exactness_and_tail_transfers() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/list-sort.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native list sort checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_list_sort_errors_validate_small_inputs_and_preserve_inner_sites_and_prior_output() {
    for (source, expected, output) in [
        ("[].sort(9)", "case.rhm:1:1: expected a function accepting 2 arguments", ""),
        ("fun unary(x): print(\"body\")\n[1].sort(unary)", "function accepting 2 arguments", ""),
        ("[1].sort(1, 2)", "expected 0 to 1 arguments; got 2", ""),
        ("print(\"before\")\n[1, \"a\"].sort()", "case.rhm:2:1: comparison expected two numbers, two characters, or two strings", "before"),
        ("fun bad(a, b):\n  print(\"comparison\")\n  error(\"sort failure\")\n[3, 2, 1].sort(bad)", "case.rhm:3:3: sort failure", "comparison"),
        ("[2, 1].sort(print(\"argument\"))", "function accepting 2 arguments", "argument"),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_while_retests_conditions_preserves_guards_scopes_modules_and_tail_transfers() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/while.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native while checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_while_failures_keep_condition_guard_and_body_sites_without_later_effects() {
    for (source, expected, output) in [
        ("fun test():\n  print(\"test\")\n  error(\"condition failed\")\nwhile test(): print(\"body\")", "case.rhm:3:3: condition failed", "test"),
        ("while #true:\n  keep_when (block: print(\"guard\") && error(\"guard failed\"))\n  print(\"body\")", "guard failed", "guard"),
        ("fun test():\n  print(\"test\")\n  #true\nwhile test():\n  print(\"body\")\n  error(\"body failed\")\nprint(\"after\")", "case.rhm:6:3: body failed", "testbody"),
        ("while #true:\n  final_when #true\n  print(x)\n  def x = 1", "case.rhm:3:9: x used before initialization", ""),
        ("def mutable n = 0\nfun test():\n  n := n + 1\n  if n == 2 | error(\"second test\") | #true\nwhile test(): print(\"once\")", "case.rhm:4:15: second test", "once"),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_while_accepts_all_64_explicit_prefix_guards_in_addition_to_its_condition() {
    let guards = "  keep_when #true\n".repeat(63);
    let source = format!("while #true:\n{guards}  final_when #true\n  println(\"once\")\n");
    let (_temp, binary) = native(&source);
    let result = Command::new(binary).output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"once\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_numeric_rounding_supports_exactness_signed_zero_exports_callbacks_and_tail_transfers() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/numeric-rounding.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native numeric rounding checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_numeric_rounding_errors_preserve_arity_callback_validation_sites_and_argument_effects() {
    for (source, expected, output) in [
        (
            "math.round()",
            "case.rhm:1:1: expected 1 arguments; got 0",
            "",
        ),
        (
            "math.abs(print(\"argument\"))",
            "case.rhm:1:1: expected a number",
            "argument",
        ),
        (
            "math.floor(print(\"a\"), print(\"b\"))",
            "case.rhm:1:1: expected 1 arguments; got 2",
            "ab",
        ),
        ("[].sort(math.round)", "function accepting 2 arguments", ""),
        (
            "math.ceiling.map([1/2, \"bad\", 2/3])",
            "case.rhm:1:1: expected a number",
            "",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_composition_preserves_arities_effects_exports_callbacks_identity_and_tail_transfers() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/compose.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native composition checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_composition_errors_keep_factory_call_and_inner_sites_and_stop_later_effects() {
    for (source, expected, output) in [
        ("fun id(x): x\nfun choose():\n  print(\"right\")\n  id\n9 compose choose()", "case.rhm:5:1: compose expected a post function", "right"),
        ("fun pair(a, b): a\npair compose 9", "compose expected a pre function", ""),
        ("fun id(x): x\nList compose - id", "case.rhm:2:14: expected a number", ""),
        ("fun pair(a, b): a\npair compose math.abs", "function accepting 1 argument", ""),
        ("fun pair(a, b): print(\"body\")\ndef f = List compose pair\nf(1)", "case.rhm:3:1: expected 2 arguments; got 1", ""),
        ("fun pair(a, b): a\n[].map(List compose pair)", "function accepting 1 argument", ""),
        ("fun bad(x):\n  print(\"pre\")\n  error(\"pre failed\")\n(math.abs compose bad)(1)", "case.rhm:3:3: pre failed", "pre"),
        ("fun bad(x):\n  print(\"post\")\n  error(\"post failed\")\n(bad compose math.abs)(1)\nprint(\"after\")", "case.rhm:3:3: post failed", "post"),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_string_ordering_handles_unicode_callbacks_effects_and_tail_calls() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/string-ordering.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native string ordering checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_string_comparison_errors_keep_sites_and_operand_effects() {
    for (source, expected, output) in [
        ("\"a\" < Char\"a\"", "case.rhm:1:1: comparison expected two numbers, two characters, or two strings", ""),
        ("1 >= \"a\"", "case.rhm:1:1: comparison expected two numbers, two characters, or two strings", ""),
        ("fun left():\n  print(\"L\")\n  \"a\"\nfun right():\n  print(\"R\")\n  #false\nleft() <= right()\nprint(\"after\")", "case.rhm:7:1: comparison expected two numbers, two characters, or two strings", "LR"),
        ("fun bad():\n  error(\"operand failed\")\nbad() > print(\"later\")", "case.rhm:2:3: operand failed", ""),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_numeric_extrema_support_exactness_signed_zero_exports_callbacks_and_tail_transfers() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/numeric-extrema.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native numeric extrema checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_numeric_extrema_errors_preserve_contracts_sites_and_argument_effects() {
    for (source, expected, output) in [
        (
            "math.min()",
            "case.rhm:1:1: expected at least 1 arguments; got 0",
            "",
        ),
        (
            "math.max(print(\"a\"), print(\"b\"))",
            "case.rhm:1:1: expected a number",
            "ab",
        ),
        (
            "math.min(0.0 / 0.0, print(\"after nan\"))",
            "case.rhm:1:1: expected a number",
            "after nan",
        ),
        (
            "fun bad():\n  error(\"operand failed\")\nmath.max(1, bad(), print(\"later\"))",
            "case.rhm:2:3: operand failed",
            "",
        ),
        (
            "(List compose math.min)()",
            "expected at least 1 arguments; got 0",
            "",
        ),
        (
            "math.max.map([1, 2], [3, \"bad\"])",
            "case.rhm:1:1: expected a number",
            "",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_special_real_literals_support_modules_patterns_arithmetic_and_tail_calls() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/special-reals.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native special real checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_special_real_literals_retain_integer_contract_and_pattern_failure_sites() {
    for (source, expected) in [
        (
            "print(\"before\")\n[1][#inf]",
            "case.rhm:2:1: expected a nonnegative exact index",
        ),
        (
            "print(\"before\")\n#nan .. 2",
            "case.rhm:2:1: range expected an exact integer",
        ),
        (
            "print(\"before\")\ndef #inf = #neginf",
            "case.rhm:2:5: literal binding pattern did not match",
        ),
        (
            "fun f(#nan): 1\nprint(\"before\")\nf(#inf)",
            "case.rhm:1:7: literal binding pattern did not match",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, b"before");
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_unbounded_ranges_support_lazy_guards_cursors_slices_exports_and_tail_calls() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/unbounded-ranges.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native unbounded range checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_unbounded_range_errors_keep_constructor_splice_slice_and_inner_sites() {
    for (source, expected, output) in [
        (
            "print(\"before\")\n1.0 ..",
            "case.rhm:2:1: range expected an exact integer",
            "before",
        ),
        (
            "Range.from()",
            "case.rhm:1:1: expected 1 arguments; got 0",
            "",
        ),
        (
            "print(\"before\")\n1 .. #inf",
            "case.rhm:2:1: range expected an exact integer",
            "before",
        ),
        (
            "print(\"before\")\n(1 ..).to_list()",
            "case.rhm:2:1: unbounded range is not listable",
            "before",
        ),
        (
            "print(\"before\")\n[& 1 .., print(\"later\")]",
            "case.rhm:2:2: unbounded range is not listable",
            "before",
        ),
        (
            "print(\"before\")\nList(& (1 ..), print(\"later\"))",
            "unbounded range is not listable",
            "before",
        ),
        (
            "print(\"before\")\n\"abc\".substring(4 ..)",
            "case.rhm:2:1: slice range starting point is out of range",
            "before",
        ),
        (
            "fun bad():\n  print(\"before\")\n  error(\"start failed\")\nbad() ..",
            "case.rhm:3:3: start failed",
            "before",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_range_inspection_supports_exact_bounds_canonicalization_modules_and_tail_calls() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/range-inspection.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native range inspection checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_range_inspection_errors_preserve_argument_order_and_inner_source_sites() {
    for (source, expected, output) in [
        (
            "fun choose():\n  print(\"receiver\")\n  1 ..= 3\nchoose().canonicalize(print(\"argument\"))",
            "case.rhm:4:1: expected 0 arguments; got 1", "receiverargument",
        ),
        (
            "fun fail():\n  print(\"before\")\n  error(\"endpoint failed\")\n(1 .. fail()).end()",
            "case.rhm:3:3: endpoint failed", "before",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_list_membership_supports_custom_equality_aliases_modules_splices_and_tail_calls() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/list-membership.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native list membership checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_list_membership_errors_check_empty_callbacks_effect_order_and_inner_sites() {
    for (source, expected, output) in [
        ("print(\"before\")\n[].contains(1, to_string)",
         "case.rhm:2:1: expected a function accepting 2 arguments", "before"),
        ("print(\"before\")\n[].index(1, 2)",
         "case.rhm:2:1: expected a function accepting 2 arguments", "before"),
        ("fun compare(a,b):\n  print(\"before\")\n  error(\"equality failed\")\n[1,2].index(2, compare)",
         "case.rhm:3:3: equality failed", "before"),
        ("fun source():\n  print(\"receiver\")\n  [1,2]\nsource().remove(print(\"target\"), print(\"extra\"))",
         "case.rhm:4:1: expected 1 arguments; got 2", "receivertargetextra"),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_string_constructors_support_unicode_exports_callbacks_splices_and_tail_calls() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/string-constructors.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native string constructor checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_string_constructor_errors_preserve_contracts_budget_effects_and_inner_sites() {
    for (source, expected, output) in [
        ("String.make(0, print(\"argument\"))", "case.rhm:1:1: String.make expected a character", "argument"),
        ("String.from_list([Char\"a\", print(\"element\")])", "case.rhm:1:1: String.from_list expected a list of characters", "element"),
        ("print(\"before\")\nString.make(4194305, Char\"😀\")", "case.rhm:2:1: string construction exceeds the current limit (16777216 UTF-8 bytes)", "before"),
        ("fun fail():\n  print(\"before\")\n  error(\"character failed\")\nString.make(2, fail())", "case.rhm:3:3: character failed", "before"),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_membership_operators_preserve_equality_lazy_ranges_guards_order_and_tail_calls() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/membership-operators.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native membership operator checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_membership_errors_evaluate_left_then_right_and_preserve_inner_locations() {
    for (source, expected, output) in [
        (
            "print(\"before\")\n\"a\" in \"abc\"",
            "case.rhm:2:1: membership expected a list or range on the right",
            "before",
        ),
        (
            "print(\"before\")\n2.0 !in (0 .. 3)",
            "case.rhm:2:1: range expected an exact integer",
            "before",
        ),
        (
            "print(\"left\") !in print(\"right\")",
            "case.rhm:1:1: membership expected a list or range on the right",
            "leftright",
        ),
        (
            "fun fail():\n  print(\"left\")\n  error(\"left failed\")\nfail() in print(\"right\")",
            "case.rhm:3:3: left failed",
            "left",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_range_precedence_supports_ungrouped_membership_equality_bounds_and_tail_calls() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/range-precedence.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native range precedence checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_range_precedence_errors_preserve_inner_bound_and_operand_sites() {
    for (source, expected, output) in [
        ("print(\"before\")\n1 in 0 .. print(\"end\")", "case.rhm:2:6: range expected an exact integer", "beforeend"),
        ("print(\"before\")\n2.0 in 0 ..", "case.rhm:2:1: range expected an exact integer", "before"),
        ("fun fail():\n  print(\"start\")\n  error(\"bound failed\")\n1 in fail() .. print(\"end\")", "case.rhm:3:3: bound failed", "start"),
        ("print(\"before\")\n(1 .. 2) < 3", "case.rhm:2:1: expected a number", "before"),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_numeric_conversions_support_binary_rationals_boundaries_exports_callbacks_and_tail_calls()
{
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/numeric-conversions.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native numeric conversion checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_numeric_conversions_reject_nonfinite_exactness_and_preserve_validation_sites_and_effects()
{
    for (source, expected, output) in [
        (
            "math.exact(#inf)",
            "case.rhm:1:1: math.exact expected a finite real number",
            "",
        ),
        (
            "math.exact(#neginf)",
            "case.rhm:1:1: math.exact expected a finite real number",
            "",
        ),
        (
            "math.exact(#nan)",
            "case.rhm:1:1: math.exact expected a finite real number",
            "",
        ),
        (
            "math.inexact(print(\"argument\"))",
            "case.rhm:1:1: expected a number",
            "argument",
        ),
        (
            "math.exact(print(\"a\"), print(\"b\"))",
            "case.rhm:1:1: expected 1 arguments; got 2",
            "ab",
        ),
        (
            "math.inexact()",
            "case.rhm:1:1: expected 1 arguments; got 0",
            "",
        ),
        ("[].sort(math.exact)", "function accepting 2 arguments", ""),
        (
            "math.inexact.map([], [])",
            "function accepting 2 arguments",
            "",
        ),
        (
            "fun convert(x):\n  print(x)\n  math.exact(x)\n[1.0, #nan, 2.0].map(convert)",
            "case.rhm:3:3: math.exact expected a finite real number",
            "1.0#nan",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_string_composition_supports_unicode_exports_callbacks_splices_effect_order_and_tail_calls(
) {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/string-composition.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native string composition checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_string_composition_errors_preserve_validation_locations_and_argument_effects() {
    for (source, expected, output) in [
        (
            "String.join([\"a\", 1])",
            "case.rhm:1:1: String.join expected a list of strings",
            "",
        ),
        ("String.join([], 1)", "case.rhm:1:1: expected a string", ""),
        (
            "String.join()",
            "case.rhm:1:1: expected 1 to 2 arguments; got 0",
            "",
        ),
        (
            "String.replace(\"a\", \"b\")",
            "case.rhm:1:1: expected 3 arguments; got 2",
            "",
        ),
        (
            "\"abc\".replace(\"absent\", print(\"replacement\"))",
            "case.rhm:1:1: expected a string",
            "replacement",
        ),
        (
            "String.join(print(\"parts\"), print(\"sep\"))",
            "case.rhm:1:1: String.join expected a list of strings",
            "partssep",
        ),
        (
            "[].map(String.replace)",
            "function accepting 1 argument",
            "",
        ),
        (
            "\"a\".replace(& [print(\"first\")], print(\"second\"))",
            "case.rhm:1:1: expected a string",
            "firstsecond",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_symbols_and_keywords_support_patterns_exports_unicode_callbacks_and_tail_calls() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/symbols-keywords.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native symbol and keyword checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_symbol_keyword_errors_preserve_literal_pattern_sites_and_argument_effects() {
    for (source, expected, output) in [
        (
            "Symbol.from_string(print(\"argument\"))",
            "case.rhm:1:1: expected a string",
            "argument",
        ),
        (
            "Keyword.from_symbol(#'~a)",
            "case.rhm:1:1: expected a symbol",
            "",
        ),
        (
            "Keyword.from_string(print(\"a\"), print(\"b\"))",
            "case.rhm:1:1: expected 1 arguments; got 2",
            "ab",
        ),
        (
            "[].sort(Keyword.from_symbol)",
            "function accepting 2 arguments",
            "",
        ),
        (
            "#'a < #'~a",
            "case.rhm:1:1: comparison expected two symbols or two keywords of the same kind",
            "",
        ),
        (
            "print(\"before\")\ndef [#'ok, value] = [#'~ok, 1]",
            "case.rhm:2:6: literal binding pattern did not match",
            "before",
        ),
        (
            "fun f(#'ok = #'~ok): 1\nprint(\"before\")\nf()",
            "case.rhm:1:7: literal binding pattern did not match",
            "before",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_type_predicates_support_numeric_classes_imports_guards_short_circuiting_and_tail_calls() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/type-predicates.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native type predicate checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_type_predicates_preserve_operand_errors_effects_and_non_tail_call_limits() {
    for (source, expected, output) in [
        (
            "fun fail():\n  print(\"inside\")\n  error(\"value failed\")\nfail() is_a Any",
            "case.rhm:3:3: value failed",
            "inside",
        ),
        (
            "fun f(): 1\nf(print(\"argument\")) is_a Int",
            "case.rhm:2:1: expected 0 arguments; got 1",
            "argument",
        ),
        (
            "1 is_a Int + print(\"right\")",
            "case.rhm:1:1: expected a number",
            "right",
        ),
        (
            "fun loop(): loop() is_a Any\nloop()",
            "native non-tail call depth limit",
            "",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_checked_expressions_preserve_values_effects_imports_precedence_and_tail_transfers() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/checked-expressions.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native checked expression checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_checked_expressions_fail_before_following_effects_and_keep_operand_errors() {
    for (source, expected, output) in [
        (
            "fun once():\n  print(\"inside\")\n  1.0\nonce() :: Int\nprint(\"after\")",
            "case.rhm:4:1: annotation check failed: expected Int; given 1.0",
            "inside",
        ),
        (
            "fun fail():\n  error(\"operand failed\")\nfail() :: Any",
            "case.rhm:2:3: operand failed",
            "",
        ),
        (
            "fun f(x): x\nf(\"wrong\" :: Int, print(\"later argument\"))",
            "case.rhm:2:3: annotation check failed: expected Int; given \"wrong\"",
            "",
        ),
        (
            "#void :: Never",
            "case.rhm:1:1: annotation check failed: expected Never; given #void",
            "",
        ),
        (
            "fun loop(): loop() :: Any\nloop()",
            "native non-tail call depth limit",
            "",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_string_segmentation_supports_unicode_boundaries_imports_callbacks_splices_and_tail_calls()
{
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/string-segmentation.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native string segmentation checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_string_segmentation_reports_contracts_arities_and_argument_effects() {
    for (source, expected, output) in [
        ("\"\".split(1)", "case.rhm:1:1: expected a string", ""),
        (
            "String.trim(\"\", 1)",
            "case.rhm:1:1: expected a string",
            "",
        ),
        (
            "\"x\".trim(1, 2)",
            "case.rhm:1:1: expected 0 to 1 arguments; got 2",
            "",
        ),
        (
            "String.split()",
            "case.rhm:1:1: expected 1 to 2 arguments; got 0",
            "",
        ),
        (
            "fun receiver():\n  print(\"receiver\")\n  1\nreceiver().trim(print(\"separator\"))",
            "case.rhm:4:1: expected a string",
            "receiverseparator",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_rational_components_preserve_exactness_imports_callbacks_splices_and_tail_calls() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/rational-components.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native rational component checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_rational_components_report_domains_arities_and_argument_effects() {
    for (source, expected, output) in [
        (
            "math.numerator(#inf)",
            "case.rhm:1:1: math.numerator expected a finite rational number",
            "",
        ),
        (
            "math.denominator(#nan)",
            "case.rhm:1:1: math.denominator expected a finite rational number",
            "",
        ),
        (
            "math.numerator(\"1/3\")",
            "case.rhm:1:1: expected a number",
            "",
        ),
        (
            "math.denominator()",
            "case.rhm:1:1: expected 1 arguments; got 0",
            "",
        ),
        (
            "math.numerator(print(\"a\"), print(\"b\"))",
            "case.rhm:1:1: expected 1 arguments; got 2",
            "ab",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_string_escapes_support_import_paths_character_patterns_controls_and_surrogates() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/string-escapes.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native string escape checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_string_escapes_preserve_error_locations_after_decoding_and_in_patterns() {
    for (source, expected) in [
        (
            "def text = \"\\n\\x41\\u3bb\"\nerror(\"after\")",
            "case.rhm:2:1: after",
        ),
        (
            "fun f(Char\"\\x41\"): 1\nf(Char\"\\x42\")",
            "case.rhm:1:7: literal binding pattern did not match",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_rational_divisors_support_exactness_imports_callbacks_splices_and_tail_calls() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/rational-divisors.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native rational divisor checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_rational_divisors_report_domains_and_preserve_argument_effects_after_zero() {
    for (source, expected, output) in [
        (
            "math.gcd(#inf)",
            "case.rhm:1:1: math.gcd expected a finite rational number",
            "",
        ),
        (
            "math.lcm(0, #nan)",
            "case.rhm:1:1: math.lcm expected a finite rational number",
            "",
        ),
        ("math.gcd(\"1/3\")", "case.rhm:1:1: expected a number", ""),
        (
            "math.lcm(0, print(\"later\"))",
            "case.rhm:1:1: expected a number",
            "later",
        ),
        (
            "fun bad():\n  error(\"operand failed\")\nmath.lcm(0, bad(), print(\"unreached\"))",
            "case.rhm:2:3: operand failed",
            "",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_result_annotations_support_imports_defaults_patterns_callbacks_and_any_tail_transfers() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/result-annotations.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native result annotation checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_result_annotations_check_after_body_effects_keep_inner_errors_and_prevent_false_tail_calls(
) {
    for (source, expected, output) in [
        (
            "fun bad() :: Int:\n  print(\"inside\")\n  1.0\nbad()\nprint(\"unreached\")",
            "case.rhm:1:14: function result annotation failed: expected Int; given 1.0",
            "inside",
        ),
        (
            "fun bad() :: Int:\n  error(\"inner failure\")\nbad()",
            "case.rhm:2:3: inner failure",
            "",
        ),
        (
            "fun bad() :: Never: #void\nbad()",
            "case.rhm:1:14: function result annotation failed: expected Never; given #void",
            "",
        ),
        (
            "fun bad() :: Int: 1.0\nfun use(a, b): a\nuse(bad(), print(\"unreached\"))",
            "case.rhm:1:14: function result annotation failed",
            "",
        ),
        (
            "fun loop() :: Int: 1 + loop()\nloop()",
            "native non-tail call depth limit",
            "",
        ),
        (
            "fun any_body_error() :: Any:\n  error(\"inner failure\")\nany_body_error()",
            "case.rhm:2:3: inner failure",
            "",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_character_properties_support_unicode_exports_callbacks_splices_and_tail_calls() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/character-properties.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native character property checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_character_properties_preserve_receiver_argument_effects_contracts_and_inner_sites() {
    for (source, expected, output) in [
        (
            "Char.is_alphabetic(\"a\")",
            "case.rhm:1:1: is_alphabetic expected a character",
            "",
        ),
        (
            "Char.is_lowercase()",
            "case.rhm:1:1: expected 1 arguments; got 0",
            "",
        ),
        (
            "Char\"λ\".is_uppercase(print(\"argument\"))",
            "case.rhm:1:1: expected 0 arguments; got 1",
            "argument",
        ),
        (
            "fun receiver():\n  print(\"receiver\")\n  1\nreceiver().is_numeric()",
            "case.rhm:4:1: is_numeric expected a character",
            "receiver",
        ),
        (
            "Char.to_int(print(\"a\"), print(\"b\"))",
            "case.rhm:1:1: expected 1 arguments; got 2",
            "ab",
        ),
        (
            "Char.utf8_length(1)",
            "case.rhm:1:1: utf8_length expected a character",
            "",
        ),
        (
            "fun bad():\n  error(\"inner failure\")\nChar.is_blank(bad())",
            "case.rhm:2:3: inner failure",
            "",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_string_functions_support_unicode_imports_callbacks_splices_and_tail_calls() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/string-functions.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native string function checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_string_functions_preserve_type_arity_bound_and_inner_error_sites() {
    for (source, expected, output) in [
        ("String.length([1])", "case.rhm:1:1: expected a string", ""),
        ("String.get(\"λ\", 1)", "case.rhm:1:1: string index out of range", ""),
        ("String.length(\"a\", print(\"argument\"))", "case.rhm:1:1: expected 1 arguments; got 2", "argument"),
        ("[].map(String.get)", "case.rhm:1:1: expected a function accepting 1 argument", ""),
        ("fun fail():\n  print(\"inside\")\n  error(\"argument failed\")\nString.contains(\"a\", fail())", "case.rhm:3:3: argument failed", "inside"),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_expt_supports_exactness_imports_callbacks_splices_and_tail_calls() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/expt.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native exponent function checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_expt_errors_preserve_sites_effects_and_callback_arity() {
    for (source, expected, output) in [
        ("math.expt(0, -1)", "case.rhm:1:1: division by zero", ""),
        (
            "math.expt(4, 1/2)",
            "case.rhm:1:1: exact fractional exponents are not implemented yet",
            "",
        ),
        (
            "math.expt(-1.0, 0.5)",
            "case.rhm:1:1: complex exponent results are not implemented yet",
            "",
        ),
        (
            "math.expt(2, 1000001)",
            "case.rhm:1:1: exact exponent exceeds the current native resource limit (1000000)",
            "",
        ),
        (
            "math.expt(print(\"base\"), print(\"power\"))",
            "case.rhm:1:1: expected a number",
            "basepower",
        ),
        (
            "math.expt(print(\"argument\"))",
            "case.rhm:1:1: expected 2 arguments; got 1",
            "argument",
        ),
        ("[].map(math.expt)", "function accepting 1 argument", ""),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_string_case_supports_unicode_context_imports_callbacks_and_tail_calls() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/string-case.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native string case checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_string_case_errors_preserve_sites_effects_and_callback_arity() {
    for (source, expected, output) in [
        ("String.upcase(1)", "case.rhm:1:1: expected a string", ""),
        ("(1).downcase()", "case.rhm:1:1: expected a string", ""),
        (
            "String.downcase()",
            "case.rhm:1:1: expected 1 arguments; got 0",
            "",
        ),
        (
            "String.upcase(print(\"a\"), print(\"b\"))",
            "case.rhm:1:1: expected 1 arguments; got 2",
            "ab",
        ),
        (
            "\"a\".downcase(print(\"argument\"))",
            "case.rhm:1:1: expected 0 arguments; got 1",
            "argument",
        ),
        (
            "[].sort(String.upcase)",
            "function accepting 2 arguments",
            "",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_range_relations_support_exact_bounds_imports_callbacks_and_tail_calls() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/range-relations.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native range relation checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_range_relations_errors_validate_late_arguments_sites_and_effects() {
    for (source, expected, output) in [
        (
            "Range.encloses(2..3, 1..4, 0)",
            "case.rhm:1:1: expected a range",
            "",
        ),
        (
            "(2..3).encloses(1..4, print(\"argument\"))",
            "case.rhm:1:1: expected a range",
            "argument",
        ),
        (
            "Range.is_connected(print(\"argument\"))",
            "case.rhm:1:1: expected 2 arguments; got 1",
            "argument",
        ),
        (
            "(1..3).is_connected()",
            "case.rhm:1:1: expected 1 arguments; got 0",
            "",
        ),
        ("(1).encloses()", "case.rhm:1:1: expected a range", ""),
        (
            "Range.is_connected((1..).step_by(1), 1..3)",
            "case.rhm:1:1: expected a range",
            "",
        ),
        (
            "[].map(Range.is_connected)",
            "function accepting 1 argument",
            "",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_expt_identities_preserve_exactness_effects_callbacks_and_tail_calls() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/expt-identities.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native exponent identity checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_expt_identities_keep_domains_number_checks_and_argument_effects() {
    for (source, expected, output) in [
        ("math.expt(0, -1.0)", "case.rhm:1:1: division by zero", ""),
        (
            "0 ** (-1 / (10 ** 400))",
            "case.rhm:1:1: division by zero",
            "",
        ),
        (
            "math.expt(1, print(\"power\"))",
            "case.rhm:1:1: expected a number",
            "power",
        ),
        (
            "print(\"base\") ** 0",
            "case.rhm:1:1: expected a number",
            "base",
        ),
        (
            "0 ** print(\"power\")",
            "case.rhm:1:1: expected a number",
            "power",
        ),
        (
            "fun fail(): error(\"power failed\")\n1 ** fail()",
            "case.rhm:1:13: power failed",
            "",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_range_span_supports_exact_bounds_imports_callbacks_slicing_and_tail_calls() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/range-span.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native range span checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_range_span_validates_all_arguments_and_preserves_sites_and_effects() {
    for (source, expected, output) in [
        (
            "Range.span()",
            "case.rhm:1:1: expected at least 1 arguments; got 0",
            "",
        ),
        ("Range.span(1.., 0)", "case.rhm:1:1: expected a range", ""),
        (
            "(1..).span(2..3, print(\"argument\"))",
            "case.rhm:1:1: expected a range",
            "argument",
        ),
        ("(1).span()", "case.rhm:1:1: expected a range", ""),
        (
            "Range.span((1..).step_by(1))",
            "case.rhm:1:1: expected a range",
            "",
        ),
        (
            "Range.span(print(\"first\"), print(\"second\"))",
            "case.rhm:1:1: expected a range",
            "firstsecond",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_numeric_comparisons_support_precision_imports_callbacks_splices_and_tail_calls() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/numeric-comparisons.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native numeric comparison checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_numeric_comparisons_validate_singletons_late_arguments_and_effects() {
    for (source, expected, output) in [
        ("math.equal(\"1\")", "case.rhm:1:1: expected a number", ""),
        (
            "math.less(2, 1, print(\"argument\"))",
            "case.rhm:1:1: expected a number",
            "argument",
        ),
        (
            "math.less_or_equal(#nan, 0, #false)",
            "case.rhm:1:1: expected a number",
            "",
        ),
        (
            "math.greater(1, 2, Char\"a\")",
            "case.rhm:1:1: expected a number",
            "",
        ),
        (
            "math.greater_or_equal(1, 1, \"1\")",
            "case.rhm:1:1: expected a number",
            "",
        ),
        (
            "math.equal(print(\"first\"), print(\"second\"))",
            "case.rhm:1:1: expected a number",
            "firstsecond",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_numeric_operators_support_precision_imports_callbacks_effects_and_tail_calls() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/numeric-operators.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native numeric operator checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_numeric_operators_validate_numeric_types_and_evaluate_both_operands() {
    for (source, expected, output) in [
        ("\"a\" .< \"b\"", "case.rhm:1:1: expected a number", ""),
        (
            "Char\"a\" .<= Char\"b\"",
            "case.rhm:1:1: expected a number",
            "",
        ),
        ("#false .= #false", "case.rhm:1:1: expected a number", ""),
        (
            "1 .!= print(\"right\")",
            "case.rhm:1:1: expected a number",
            "right",
        ),
        (
            "print(\"left\") .>= print(\"right\")",
            "case.rhm:1:1: expected a number",
            "leftright",
        ),
        ("(1..3) .= (1..3)", "case.rhm:1:1: expected a number", ""),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_list_properties_support_exports_function_values_effect_order_and_tail_calls() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/list-properties.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native list property checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_list_properties_preserve_lookup_errors_call_order_and_non_callable_element_errors() {
    for (source, expected, output) in [
        (
            "[].first",
            "case.rhm:1:1: list property expected a nonempty list",
            "",
        ),
        (
            "[].last",
            "case.rhm:1:1: list property expected a nonempty list",
            "",
        ),
        (
            "[].rest",
            "case.rhm:1:1: list property expected a nonempty list",
            "",
        ),
        (
            "[].first(print(\"argument\"))",
            "case.rhm:1:1: list property expected a nonempty list",
            "",
        ),
        (
            "[].first(& [], print(\"argument\"))",
            "case.rhm:1:1: list property expected a nonempty list",
            "argument",
        ),
        (
            "[1].first(print(\"argument\"))",
            "case.rhm:1:1: value is not callable",
            "argument",
        ),
        (
            "#false.first(print(\"argument\"))",
            "case.rhm:1:1: list property expected a nonempty list",
            "",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_nonempty_list_annotations_support_imports_callbacks_properties_and_tail_transfers() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/nonempty-list.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native nonempty list checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_nonempty_list_annotations_preserve_errors_effects_and_deferred_result_checks() {
    for (source, expected, output) in [
        (
            "print(\"before\")\n[] :: NonemptyList\nprint(\"unreached\")",
            "case.rhm:2:1: annotation check failed: expected NonemptyList; given []",
            "before",
        ),
        (
            "fun bad() :: NonemptyList:\n  print(\"inside\")\n  []\nbad()",
            "case.rhm:1:14: function result annotation failed: expected NonemptyList; given []",
            "inside",
        ),
        (
            "fun fail():\n  error(\"inner failure\")\nfail() is_a NonemptyList",
            "case.rhm:2:3: inner failure",
            "",
        ),
        (
            "fun bad() :: NonemptyList: \"text\"\nfun use(a, b): a\nuse(bad(), print(\"unreached\"))",
            "function result annotation failed: expected NonemptyList; given \"text\"",
            "",
        ),
        (
            "fun loop(n) :: NonemptyList: if n == 0 | [] | loop(n - 1)\nloop(10000)",
            "case.rhm:1:16: function result annotation failed: expected NonemptyList; given []",
            "",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_function_utilities_support_callbacks_imports_splices_and_tail_transfers() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/function-utilities.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native function utility checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_function_utilities_preserve_argument_effects_errors_and_callback_contracts() {
    for (source, expected, output) in [
        (
            "Function.black_box()",
            "case.rhm:1:1: expected 1 arguments; got 0",
            "",
        ),
        (
            "Function.black_box(print(\"a\"), print(\"b\"))",
            "case.rhm:1:1: expected 1 arguments; got 2",
            "ab",
        ),
        (
            "Function.pass(print(\"before\"), error(\"argument failed\"), print(\"after\"))",
            "case.rhm:1:32: argument failed",
            "before",
        ),
        (
            "Function.count(error(\"argument failed\"))",
            "case.rhm:1:16: argument failed",
            "",
        ),
        (
            "Function.map(Function.black_box, [], [])",
            "expected a function accepting 2 arguments",
            "",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_bit_inspection_supports_exact_integers_imports_callbacks_splices_and_tail_transfers() {
    for (name, expected) in [
        ("bit-inspection", "native bit inspection checks passed\n"),
        (
            "bit-inspection-native",
            "native huge bit position checks passed\n",
        ),
    ] {
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../examples/{name}.rhm"));
        let temp = build::Temp::new().unwrap();
        let binary = temp
            .0
            .join(format!("native{}", std::env::consts::EXE_SUFFIX));
        build::build(
            &rhombus_rust_compiler::compile_file(&source).unwrap(),
            &binary,
            true,
        )
        .unwrap();
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{name}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert_eq!(result.stdout, expected.as_bytes());
        assert!(result.stderr.is_empty());
    }
}

#[test]
fn native_bit_inspection_reports_located_contract_bounds_and_budget_errors_after_effects() {
    for (source, expected, output) in [
        (
            "bits.length(1.0)",
            "case.rhm:1:1: bits.length expected an exact integer",
            "",
        ),
        (
            "bits.field(print(\"a\"), 0, 0)",
            "case.rhm:1:1: expected a number",
            "a",
        ),
        (
            "bits.field(1, -1, 0)",
            "case.rhm:1:1: bits.field start must be nonnegative",
            "",
        ),
        (
            "bits.field(0, 2, 1)",
            "case.rhm:1:1: bits.field end must be greater than or equal to start",
            "",
        ),
        (
            "bits.field(-1, 0, 1000001)",
            "case.rhm:1:1: bits.field mask exceeds the current limit",
            "",
        ),
        (
            "bits.field(print(\"a\"), print(\"b\"))",
            "case.rhm:1:1: expected 3 arguments; got 2",
            "ab",
        ),
        (
            "Function.map(bits.field, [], [])",
            "expected a function accepting 2 arguments",
            "",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_bitwise_operators_support_signed_big_integers_precedence_imports_callbacks_and_effects() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/bitwise-operators.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native bitwise operator checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_bitwise_operators_preserve_eager_effects_and_source_located_contract_errors() {
    for (source, expected, output) in [
        (
            "1.0 bits.and 3",
            "case.rhm:1:1: bits.and expected an exact integer",
            "",
        ),
        (
            "1 bits.or 3.0",
            "case.rhm:1:1: bits.or expected an exact integer",
            "",
        ),
        (
            "bits.not 1/2",
            "case.rhm:1:1: bits.not expected an exact integer",
            "",
        ),
        ("bits.not #false", "case.rhm:1:1: expected a number", ""),
        (
            "print(\"a\") bits.xor print(\"b\")",
            "case.rhm:1:1: expected a number",
            "ab",
        ),
        (
            "bits.not print(\"a\")",
            "case.rhm:1:1: expected a number",
            "a",
        ),
        (
            "error(\"left failed\") bits.and print(\"unreached\")",
            "case.rhm:1:1: left failed",
            "",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_bitwise_shifts_and_tests_support_signed_huge_integers_imports_precedence_and_effects() {
    for (name, expected) in [
        ("bitwise-shifts", "native bitwise shift checks passed\n"),
        ("bitwise-shifts-native", "native huge shift checks passed\n"),
    ] {
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../examples/{name}.rhm"));
        let temp = build::Temp::new().unwrap();
        let binary = temp
            .0
            .join(format!("native{}", std::env::consts::EXE_SUFFIX));
        build::build(
            &rhombus_rust_compiler::compile_file(&source).unwrap(),
            &binary,
            true,
        )
        .unwrap();
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{name}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert_eq!(result.stdout, expected.as_bytes());
        assert!(result.stderr.is_empty());
    }
}

#[test]
fn native_bitwise_shifts_and_tests_validate_operands_positions_growth_and_source_effects() {
    for (source, expected, output) in [
        (
            "1.0 bits.(<<) 1",
            "case.rhm:1:1: bits.<< expected an exact integer",
            "",
        ),
        (
            "1 bits.(>>) 1.0",
            "case.rhm:1:1: bits.>> count expected an exact integer",
            "",
        ),
        (
            "0 bits.(<<) -1",
            "case.rhm:1:1: bits.<< count must be nonnegative",
            "",
        ),
        (
            "0 bits.(?) -1",
            "case.rhm:1:1: bits.? position must be nonnegative",
            "",
        ),
        (
            "-1 bits.(<<) 1000001",
            "case.rhm:1:1: left shift exceeds the current limit",
            "",
        ),
        (
            "print(\"a\") bits.(>>) print(\"b\")",
            "case.rhm:1:1: expected a number",
            "ab",
        ),
        (
            "error(\"left failed\") bits.(?) print(\"unreached\")",
            "case.rhm:1:1: left failed",
            "",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_parameter_annotations_support_defaults_patterns_imports_callbacks_and_tail_transfers() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/parameter-annotations.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        result.stdout,
        b"native parameter annotation checks passed\n"
    );
    assert!(result.stderr.is_empty());
}

#[test]
fn native_parameter_annotations_check_before_patterns_later_defaults_and_body_effects() {
    for (source, expected, output) in [
        (
            "fun f(x :: Int, y): print(\"body\")\nf(1.0, print(\"argument\"))",
            "function parameter annotation failed: expected Int", "argument",
        ),
        (
            "fun f(x :: Int, y = print(\"later\")): print(\"body\")\nf(1.0)\nprint(\"unreached\")",
            "case.rhm:1:12: function parameter annotation failed: expected Int; given 1.0",
            "",
        ),
        (
            "fun bad():\n  print(\"default\")\n  1.0\nfun f(x :: Int = bad()): print(\"body\")\nf()",
            "function parameter annotation failed: expected Int",
            "default",
        ),
        (
            "fun f([x] :: NonemptyList): x\nf([])",
            "function parameter annotation failed: expected NonemptyList",
            "",
        ),
        (
            "fun f([x] :: List): x\nf([])",
            "binding pattern expected exactly 1 list element, got 0",
            "",
        ),
        (
            "fun f(x :: Int = error(\"default failure\")): x\nf()",
            "default failure",
            "",
        ),
        (
            "fun f(x :: Int): print(\"body\")\nf(print(\"argument\"))",
            "function parameter annotation failed: expected Int",
            "argument",
        ),
        (
            "fun loop(n :: Nat): loop(n - 1)\nloop(1000)",
            "function parameter annotation failed: expected Nat; given -1",
            "",
        ),
        (
            "fun f(x :: Never): #void\nf(#void)",
            "function parameter annotation failed: expected Never",
            "",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes(), "{source}");
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_binding_annotations_support_exports_patterns_prefix_closures_and_tail_transfers() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/binding-annotations.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native binding annotation checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_binding_annotations_check_discards_before_patterns_and_keep_initializer_errors() {
    for (source, expected, output) in [
        (
            "def x :: Int = 1.0\nprint(\"unreached\")",
            "case.rhm:1:10: annotation check failed: expected Int; given 1.0",
            "",
        ),
        (
            "let x :: Int = 1.0\nprint(\"unreached\")",
            "case.rhm:1:10: annotation check failed: expected Int; given 1.0",
            "",
        ),
        (
            "def _ :: Never = #void\nprint(\"unreached\")",
            "annotation check failed: expected Never; given #void",
            "",
        ),
        (
            "let _ :: Int = print(\"initializer\")\nprint(\"unreached\")",
            "annotation check failed: expected Int; given #void",
            "initializer",
        ),
        (
            "def [x] :: NonemptyList = []",
            "annotation check failed: expected NonemptyList",
            "",
        ),
        (
            "let [x] :: List = []",
            "binding pattern expected exactly 1 list element, got 0",
            "",
        ),
        (
            "def value :: Int:\n  print(\"initializer\")\n  1.0\nprint(\"unreached\")",
            "case.rhm:1:14: annotation check failed: expected Int",
            "initializer",
        ),
        (
            "let x :: Int = error(\"initializer failure\")",
            "case.rhm:1:16: initializer failure",
            "",
        ),
        ("def x :: Int = x", "used before initialization", ""),
        (
            "fun loop(n :: Nat):\n  let x :: Nat = n - 1\n  loop(x)\nloop(1000)",
            "annotation check failed: expected Nat; given -1",
            "",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes(), "{source}");
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_normalization_supports_forms_imports_callbacks_splices_and_tail_transfers() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/string-normalization.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        result.stdout,
        b"native string normalization checks passed\n"
    );
    assert!(result.stderr.is_empty());
}

#[test]
fn native_normalization_errors_keep_contracts_order_sources_and_result_limits() {
    for (source, expected, output) in [
        (
            "String.normalize_nfc()",
            "case.rhm:1:1: expected 1 arguments; got 0",
            "",
        ),
        (
            "\"\".normalize_nfd(1)",
            "case.rhm:1:1: expected 0 arguments; got 1",
            "",
        ),
        (
            "String.normalize_nfkc(1)",
            "case.rhm:1:1: expected a string",
            "",
        ),
        (
            "(1).normalize_nfkd()",
            "case.rhm:1:1: expected a string",
            "",
        ),
        ("Char\"a\".normalize_nfc()", "expected a string", ""),
        (
            "String.normalize_nfkc(error(\"operand failure\"))",
            "case.rhm:1:23: operand failure",
            "",
        ),
        (
            "fun use(a, b): a\nuse(String.normalize_nfd(1), print(\"unreached\"))",
            "expected a string",
            "",
        ),
        (
            "[].sort(String.normalize_nfc)",
            "function accepting 2 arguments",
            "",
        ),
        (
            "String.make(1398102, Char\"㍿\").normalize_nfkd()",
            "string construction exceeds the current limit",
            "",
        ),
        (
            "print(\"before\")\nString.normalize_nfc(print(\"argument\"))",
            "expected a string",
            "beforeargument",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes(), "{source}");
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_square_roots_support_exactness_extremes_imports_callbacks_and_tail_transfers() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/square-root.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native square root checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_square_root_errors_preserve_arity_sources_order_and_real_only_scope() {
    for (source, expected, output) in [
        (
            "math.sqrt()",
            "case.rhm:1:1: expected 1 arguments; got 0",
            "",
        ),
        ("math.sqrt(4, 9)", "expected 1 arguments; got 2", ""),
        ("math.sqrt(\"4\")", "expected a number", ""),
        ("math.sqrt(-1)", "complex results are not implemented", ""),
        ("math.sqrt(-1.0)", "complex results are not implemented", ""),
        (
            "math.sqrt(#neginf)",
            "complex results are not implemented",
            "",
        ),
        (
            "math.sqrt(error(\"operand failure\"))",
            "case.rhm:1:11: operand failure",
            "",
        ),
        (
            "fun use(a, b): a\nuse(math.sqrt(-1), print(\"unreached\"))",
            "complex results are not implemented",
            "",
        ),
        ("[].sort(math.sqrt)", "function accepting 2 arguments", ""),
        (
            "print(\"before\")\nmath.sqrt(print(\"argument\"))",
            "expected a number",
            "beforeargument",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes(), "{source}");
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_trigonometry_supports_exactness_special_values_imports_callbacks_and_tail_transfers() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/trigonometry.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native trigonometry checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_trigonometry_errors_preserve_arity_sources_and_effect_order() {
    for (source, expected, output) in [
        (
            "math.sin()",
            "case.rhm:1:1: expected 1 arguments; got 0",
            "",
        ),
        ("math.cos(0, 1)", "expected 1 arguments; got 2", ""),
        ("math.tan(\"0\")", "expected a number", ""),
        (
            "math.sin(error(\"operand failure\"))",
            "case.rhm:1:10: operand failure",
            "",
        ),
        ("[].sort(math.cos)", "function accepting 2 arguments", ""),
        (
            "print(\"before\")\nmath.tan(print(\"argument\"))",
            "expected a number",
            "beforeargument",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes(), "{source}");
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_range_intersection_supports_exact_bounds_imports_callbacks_slicing_and_tail_calls() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/range-intersection.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native range intersection checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_range_intersection_validates_all_arguments_and_preserves_sites_and_effects() {
    for (source, expected, output) in [
        (
            "Range.intersect()",
            "case.rhm:1:1: expected at least 1 arguments; got 0",
            "",
        ),
        (
            "Range.intersect(1..2, 3..4, 0)",
            "case.rhm:1:1: expected a range",
            "",
        ),
        (
            "(1..).intersect(2..3, print(\"argument\"))",
            "case.rhm:1:1: expected a range",
            "argument",
        ),
        ("(1).intersect()", "case.rhm:1:1: expected a range", ""),
        (
            "Range.intersect((1..).step_by(1))",
            "case.rhm:1:1: expected a range",
            "",
        ),
        (
            "Range.intersect(print(\"first\"), print(\"second\"))",
            "case.rhm:1:1: expected a range",
            "firstsecond",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_graphemes_support_unicode_bounds_imports_callbacks_and_tail_transfers() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/graphemes.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native grapheme checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_grapheme_errors_preserve_contracts_source_locations_and_effect_order() {
    for (source, expected, output) in [
        (
            "String.grapheme_count()",
            "case.rhm:1:1: expected 1 to 3 arguments",
            "",
        ),
        (
            "\"a\".grapheme_span(0, 1, 2)",
            "expected 0 to 2 arguments",
            "",
        ),
        ("String.grapheme_count(1)", "expected a string", ""),
        ("\"a\".grapheme_count(1, 0)", "invalid string bounds", ""),
        ("\"a\".grapheme_span(0, 2)", "string index out of range", ""),
        (
            "print(\"before\")\nString.grapheme_span(print(\"argument\"))",
            "expected a string",
            "beforeargument",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_inverse_trigonometry_supports_domains_imports_callbacks_and_tail_transfers() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/inverse-trigonometry.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        result.stdout,
        b"native inverse trigonometry checks passed\n"
    );
    assert!(result.stderr.is_empty());
}

#[test]
fn native_inverse_trigonometry_errors_preserve_domains_arity_sources_and_effects() {
    for (source, expected, output) in [
        ("math.asin(2)", "complex results are not implemented", ""),
        ("math.acos(#inf)", "complex results are not implemented", ""),
        ("math.atan(0, 0)", "undefined for two exact zeros", ""),
        ("math.atan()", "expected 1 to 2 arguments; got 0", ""),
        ("math.asin(0, 1)", "expected 1 arguments; got 2", ""),
        ("math.atan(0, print(\"x\"))", "expected a number", "x"),
        (
            "fun use(a,b): a\nuse(math.asin(2), print(\"unreached\"))",
            "complex results are not implemented",
            "",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"));
    }
}

#[test]
fn native_exponential_and_pi_support_exactness_imports_callbacks_and_tail_transfers() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/exponential-constant.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        result.stdout,
        b"native exponential and constant checks passed\n"
    );
    assert!(result.stderr.is_empty());
}

#[test]
fn native_exponential_and_constant_errors_preserve_types_arity_and_effects() {
    for (source, expected, output) in [
        (
            "math.exp()",
            "case.rhm:1:1: expected 1 arguments; got 0",
            "",
        ),
        ("math.exp(0, 1)", "expected 1 arguments; got 2", ""),
        ("math.exp(\"0\")", "expected a number", ""),
        ("math.pi()", "case.rhm:1:1: value is not callable", ""),
        (
            "math.pi(print(\"argument\"))",
            "value is not callable",
            "argument",
        ),
        ("[].map(math.pi)", "expected a function", ""),
        (
            "print(\"before\")\nmath.exp(print(\"argument\"))",
            "expected a number",
            "beforeargument",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"));
    }
}

#[test]
fn native_logarithms_support_exactness_extremes_imports_callbacks_and_tail_transfers() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/logarithms.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native logarithm checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_logarithm_errors_preserve_domains_optional_arity_sources_and_order() {
    for (source, expected, output) in [
        (
            "math.log()",
            "case.rhm:1:1: expected 1 to 2 arguments; got 0",
            "",
        ),
        ("math.log(0)", "undefined for exact zero", ""),
        ("math.log(-1)", "complex results are not implemented", ""),
        ("math.log(2, 1)", "undefined for exact base 1", ""),
        ("math.log(2, -1)", "complex results are not implemented", ""),
        ("math.log(1, print(\"base\"))", "expected a number", "base"),
        (
            "fun use(a,b): a\nuse(math.log(0), print(\"unreached\"))",
            "undefined for exact zero",
            "",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"));
    }
}

#[test]
fn native_finite_range_constructors_support_bounds_imports_callbacks_and_tail_transfers() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/range-constructors.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        result.stdout,
        b"native finite range constructor checks passed\n"
    );
    assert!(result.stderr.is_empty());
}

#[test]
fn native_finite_range_constructor_errors_preserve_contracts_and_effect_order() {
    for (source, expected, output) in [
        (
            "Range.from_to(1)",
            "case.rhm:1:1: expected 2 arguments; got 1",
            "",
        ),
        (
            "Range.from_to_inclusive(1, 2, 3)",
            "expected 2 arguments; got 3",
            "",
        ),
        (
            "Range.from_to(3, 1)",
            "starting point must be less than or equal",
            "",
        ),
        (
            "Range.from_to_inclusive(1.0, 3)",
            "expected an exact integer",
            "",
        ),
        ("[].map(Range.from_to)", "function accepting 1 argument", ""),
        (
            "Range.from_to(print(\"start\"), print(\"end\"))",
            "expected an exact integer",
            "startend",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"));
    }
}

#[test]
fn native_character_controls_support_unicode_exports_callbacks_splices_and_tail_calls() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/character-controls.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native character control checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_character_controls_report_contracts_arity_and_preserve_effects() {
    for (source, expected, output) in [
        (
            "Char.is_iso_control(0)",
            "is_iso_control expected a character",
            "",
        ),
        ("Char.is_iso_control()", "expected 1 arguments; got 0", ""),
        (
            "Char\"a\".is_iso_control(print(\"argument\"))",
            "expected 0 arguments; got 1",
            "argument",
        ),
        (
            "def f = Char.is_iso_control\n[[]].map(f)",
            "is_iso_control expected a character",
            "",
        ),
        (
            "fun bad():\n  error(\"inner failure\")\nChar.is_iso_control(bad())",
            "case.rhm:2:3: inner failure",
            "",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_character_controls_reference_agreement_cases() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/character-controls/reference.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        result.stdout,
        b"native character control reference checks passed\n"
    );
    assert!(result.stderr.is_empty());
}

#[test]
fn native_real_components_support_imports_callbacks_splices_effects_and_tail_calls() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/real-components.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native real component checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_real_components_reject_zero_angle_contracts_and_bad_callback_arity() {
    for (source, expected, output) in [
        (
            "math.angle(0)",
            "case.rhm:1:1: math.angle is undefined for exact zero",
            "",
        ),
        ("math.real_part()", "expected 1 arguments; got 0", ""),
        (
            "math.magnitude(print(\"a\"), print(\"b\"))",
            "expected 1 arguments; got 2",
            "ab",
        ),
        ("math.imag_part(\"1\")", "expected a number", ""),
        (
            "Function.map(math.angle, [], [])",
            "expected a function accepting 2 arguments",
            "",
        ),
        (
            "fun bad():\n  error(\"inner failure\")\nmath.imag_part(bad())",
            "case.rhm:2:3: inner failure",
            "",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_type_checks_preserve_scopes_single_evaluation_void_and_tail_calls() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/type-checks.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native type check checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_type_checks_fail_with_expected_type_value_and_original_source_site() {
    for (source, expected, output) in [
        (
            "check 1.0 ~is_a Int\nprintln(\"after\")",
            "case.rhm:1:1: check failed: expected Int; given 1.0",
            "",
        ),
        (
            "check \"x\" ~is_a Number",
            "check failed: expected Number; given \"x\"",
            "",
        ),
        (
            "check [] ~is_a NonemptyList",
            "check failed: expected NonemptyList; given []",
            "",
        ),
        (
            "fun run():\n  check #void ~is_a Never\nrun()",
            "case.rhm:2:3: check failed: expected Never; given #void",
            "",
        ),
        (
            "fun actual():\n  print(\"once\")\n  #false\ncheck actual() ~is_a True",
            "case.rhm:4:1: check failed: expected True; given #false",
            "once",
        ),
        (
            "fun bad():\n  error(\"inner failure\")\ncheck bad() ~is_a Int",
            "case.rhm:2:3: inner failure",
            "",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_signed_annotations_preserve_exactness_contracts_imports_effects_and_tail_calls() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/signed-annotations.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native signed annotation checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_signed_annotations_report_failures_in_each_supported_check_context() {
    for (source, expected, output) in [
        (
            "check 0 ~is_a PosInt",
            "check failed: expected PosInt; given 0",
            "",
        ),
        (
            "def x :: NegInt = 0",
            "annotation check failed: expected NegInt; given 0",
            "",
        ),
        (
            "let x :: NonnegReal = -1",
            "annotation check failed: expected NonnegReal; given -1",
            "",
        ),
        (
            "fun f(x :: PosInt): print(\"body\")\nf(1.0)",
            "function parameter annotation failed: expected PosInt; given 1.0",
            "",
        ),
        (
            "fun f() :: PosReal: -0.0\nf()",
            "function result annotation failed: expected PosReal; given -0.0",
            "",
        ),
        (
            "1.0 :: NonnegInt",
            "annotation check failed: expected NonnegInt; given 1.0",
            "",
        ),
        (
            "check #nan ~is_a NonnegReal",
            "check failed: expected NonnegReal; given #nan",
            "",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains("case.rhm:"), "{error}");
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_result_tailcalls_preserve_contracts_branches_imports_callbacks_and_effects() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/result-tailcalls.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native result tail-call checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_result_tailcalls_check_inner_contracts_first_and_keep_non_tail_limits() {
    for (source, expected, output) in [
        (
            "fun inner() :: String: List()\nfun outer() :: Int: inner()\nouter()",
            "case.rhm:1:16: function result annotation failed: expected String; given []",
            "",
        ),
        (
            "fun inner() :: List: List()\nfun outer() :: Int: inner()\nouter()",
            "case.rhm:2:16: function result annotation failed: expected Int; given []",
            "",
        ),
        (
            "fun f(n) :: PosInt: if n == 0 | 0 | f(n - 1)\nf(10000)",
            "function result annotation failed: expected PosInt; given 0",
            "",
        ),
        (
            "fun f(n) :: Int: if n == 0 | error(\"inner failure\") | f(n - 1)\nf(10000)",
            "case.rhm:1:30: inner failure",
            "",
        ),
        (
            "fun f(n) :: Int:\n  print(\"once\")\n  List()\nf(1)\nprint(\"after\")",
            "function result annotation failed: expected Int; given []",
            "once",
        ),
        (
            "fun f(n) :: Int: if n == 0 | 0 | 1 + f(n - 1)\nf(10000)",
            "native non-tail call depth limit reached (256)",
            "",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_list_sequences_share_sources_and_restart_nested_parallel_and_reduced_iteration() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/list-sequences.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native list sequence checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_list_sequences_keep_arity_effects_and_nonlist_contract_diagnostics() {
    for (source, expected, output) in [
        (
            "[1].to_sequence(print(\"argument\"))",
            "expected 0 arguments; got 1",
            "argument",
        ),
        (
            "(1).to_sequence()",
            "to_sequence expects a list, string or range",
            "",
        ),
        ("[1].to_sequence().map(fun (x): x)", "expected a list", ""),
        ("[& [1].to_sequence()]", "expected a list", ""),
        (
            "fun f() :: List: [1].to_sequence()\nf()",
            "function result annotation failed: expected List; given Sequence.make(...)",
            "",
        ),
        (
            "fun receiver():\n  error(\"inner failure\")\nreceiver().to_sequence()",
            "case.rhm:2:3: inner failure",
            "",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_sequence_annotations_preserve_iterables_imports_effects_and_checked_tail_transfers() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/sequence-annotations.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native sequence annotation checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_sequence_annotations_keep_contract_sites_failure_order_and_prior_effects() {
    for (source, expected, output) in [
        (
            "print(\"before\")\n1 :: Sequence",
            "case.rhm:2:1: annotation check failed: expected Sequence; given 1",
            "before",
        ),
        (
            "def x :: Sequence = 1",
            "annotation check failed: expected Sequence; given 1",
            "",
        ),
        (
            "let x :: Sequence = #void",
            "annotation check failed: expected Sequence; given #void",
            "",
        ),
        (
            "fun f(x :: Sequence): print(\"body\")\nf(print(\"argument\"))",
            "function parameter annotation failed: expected Sequence; given #void",
            "argument",
        ),
        (
            "fun f(x :: Sequence = 1): print(\"body\")\nf()",
            "function parameter annotation failed: expected Sequence; given 1",
            "",
        ),
        (
            "fun f() :: Sequence: 1\nf()",
            "function result annotation failed: expected Sequence; given 1",
            "",
        ),
        (
            "check 1 ~is_a Sequence",
            "check failed: expected Sequence; given 1",
            "",
        ),
        (
            "fun f(n) :: Sequence: if n == 0 | #false | f(n - 1)\nf(10000)",
            "case.rhm:1:13: function result annotation failed: expected Sequence; given #false",
            "",
        ),
        (
            "fun inner() :: List: 1\nfun outer() :: Sequence: inner()\nouter()",
            "case.rhm:1:16: function result annotation failed: expected List; given 1",
            "",
        ),
        (
            "fun f() :: Sequence: error(\"body failure\")\nf()",
            "body failure",
            "",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_integer_strings_preserve_precision_callbacks_imports_effects_and_tail_results() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/integer-strings.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native integer string checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_integer_strings_preserve_type_arity_and_callback_failure_effects() {
    for (source, expected, output) in [
        (
            "String.from_int(1.0)",
            "String.from_int expected an exact integer",
            "",
        ),
        (
            "String.from_int(1/2)",
            "String.from_int expected an exact integer",
            "",
        ),
        ("String.from_int()", "expected 1 arguments; got 0", ""),
        (
            "String.from_int(print(\"a\"), print(\"b\"))",
            "expected 1 arguments; got 2",
            "ab",
        ),
        (
            "String.from_int(print(\"argument\"))",
            "case.rhm:1:1: String.from_int expected an exact integer",
            "argument",
        ),
        (
            "Function.map(String.from_int, [], [])",
            "function accepting 2 arguments",
            "",
        ),
        (
            "def f = String.from_int\nf(error(\"inner failure\"))",
            "case.rhm:2:3: inner failure",
            "",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_mutable_boxes_preserve_aliases_properties_imports_callbacks_and_tail_calls() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/mutable-boxes.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native mutable box checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_mutable_boxes_keep_assignment_errors_contracts_and_effect_order() {
    for (source, expected, output) in [
        ("Box()", "expected 1 arguments; got 0", ""),
        (
            "Box(print(\"a\"), print(\"b\"))",
            "expected 1 arguments; got 2",
            "ab",
        ),
        ("(1).value", "case.rhm:1:1: box property expected a box", ""),
        (
            "(1).value := print(\"rhs\")",
            "case.rhm:1:1: box property assignment expected a mutable box",
            "rhs",
        ),
        (
            "fun receiver():\n  print(\"receiver\")\n  1\nreceiver().value := print(\"rhs\")",
            "box property assignment expected a mutable box",
            "receiverrhs",
        ),
        (
            "fun receiver(): error(\"receiver failure\")\nreceiver().value := print(\"rhs\")",
            "receiver failure",
            "",
        ),
        ("Box(0).value := error(\"rhs failure\")", "rhs failure", ""),
        ("Box(1).value()", "value is not callable", ""),
        (
            "Function.map(Box, [], [])",
            "function accepting 2 arguments",
            "",
        ),
        (
            "fun keep(x :: Box): x\nkeep(1)",
            "function parameter annotation failed: expected Box",
            "",
        ),
        (
            "fun f() :: MutableBox: 1\nf()",
            "function result annotation failed: expected MutableBox",
            "",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_mutable_box_cycles_have_safe_opaque_printing_and_assignments_return_void() {
    let (_temp, binary) = native("def b = Box(0)\nb.value := b\ncheck b.value == b ~is #true\nprintln(b)\nprintln([b])\nfun set(b): b.value := #void\ncheck set(b) ~is #void\ncheck b.value ~is #void");
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"Box(...)\n[Box(...)]\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_mutable_box_snapshots_preserve_immutability_sharing_imports_and_checked_tail_returns() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/box-snapshots.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native box snapshot checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_mutable_box_snapshots_reject_writes_wrong_contracts_and_method_arguments_in_order() {
    for (source, expected, output) in [
        ("def b = Box(1).snapshot()\nb.value := print(\"rhs\")", "case.rhm:2:1: cannot assign to an immutable box", "rhs"),
        ("def b = Box(1).snapshot()\nfun receiver():\n  print(\"receiver\")\n  b\nreceiver().value := print(\"rhs\")", "cannot assign to an immutable box", "receiverrhs"),
        ("Box(1).copy(print(\"arg\"))", "expected 0 arguments; got 1", "arg"),
        ("Box(1).snapshot(print(\"arg\"))", "expected 0 arguments; got 1", "arg"),
        ("(1).snapshot()", "box copy/snapshot expected a box", ""),
        ("[].copy()", "box copy/snapshot expected a box", ""),
        ("fun f(x :: MutableBox): print(\"body\")\nf(Box(1).snapshot())", "function parameter annotation failed: expected MutableBox", ""),
        ("fun f(x :: ImmutableBox): print(\"body\")\nf(Box(1))", "function parameter annotation failed: expected ImmutableBox", ""),
        ("fun f() :: ImmutableBox: Box(1)\nf()", "function result annotation failed: expected ImmutableBox", ""),
        ("fun f() :: MutableBox: Box(1).snapshot()\nf()", "function result annotation failed: expected MutableBox", ""),
        ("fun f(n) :: ImmutableBox: if n == 0 | Box(1) | f(n - 1)\nf(10000)", "function result annotation failed: expected ImmutableBox", ""),
        ("fun receiver(): error(\"inner failure\")\nreceiver().snapshot()", "inner failure", ""),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).env("PATH", "/no-compilers-or-runtimes").output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_mutable_box_namespace_functions_preserve_constructor_values_scope_splices_and_tail_calls()
{
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/box-namespace.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native box namespace checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_mutable_box_namespace_functions_keep_box_contracts_alias_errors_and_argument_effects() {
    for (source, expected, output) in [
        ("Box.value()", "expected 1 to 2 arguments; got 0", ""),
        ("Box.value(1)", "Box.value expected a box", ""),
        (
            "Box.value(1, print(\"rhs\"))",
            "Box.value expected a box",
            "rhs",
        ),
        (
            "Box.value(Box(1).snapshot(), print(\"rhs\"))",
            "cannot assign to an immutable box",
            "rhs",
        ),
        ("Box.copy(1)", "box copy/snapshot expected a box", ""),
        ("Box.snapshot()", "expected 1 arguments; got 0", ""),
        (
            "Box.copy(print(\"a\"), print(\"b\"))",
            "expected 1 arguments; got 2",
            "ab",
        ),
        (
            "Function.map(Box.value, [], [], [])",
            "function accepting 3 arguments",
            "",
        ),
        (
            "Function.map(Box.copy, [], [])",
            "function accepting 2 arguments",
            "",
        ),
        (
            "def c = Box\nc.value(print(\"not reached\"))",
            "box property expected a box",
            "",
        ),
        (
            "(Box).value(print(\"not reached\"))",
            "box property expected a box",
            "",
        ),
        (
            "def c = Box\nfun args():\n  print(\"arg\")\n  []\nc.value(& args(), 1)",
            "box property expected a box",
            "arg",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_list_accessors_preserve_functions_constructor_values_imports_and_tail_calls() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/list-accessors.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native list accessor checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_list_accessors_enforce_contracts_arities_and_argument_order() {
    for (source, expected, output) in [
        ("List.first([])", "nonempty list", ""),
        ("List.last(1)", "nonempty list", ""),
        ("List.rest(\"abc\")", "nonempty list", ""),
        ("List.rest()", "expected 1 arguments; got 0", ""),
        (
            "List.first(print(\"a\"), print(\"b\"))",
            "expected 1 arguments; got 2",
            "ab",
        ),
        (
            "Function.map(List.last, [], [])",
            "function accepting 2 arguments",
            "",
        ),
        (
            "def make = List\nmake.first(print(\"unreached\"))",
            "nonempty list",
            "",
        ),
        ("(List).rest(print(\"unreached\"))", "nonempty list", ""),
        (
            "def make = List\nfun args():\n  print(\"arg\")\n  []\nmake.first(& args(), 1)",
            "nonempty list",
            "arg",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_list_namespace_operations_preserve_imports_callbacks_edits_slices_sequences_and_tail_calls(
) {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/list-namespace.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native list namespace checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_list_namespace_operations_keep_list_contracts_bounds_arities_and_evaluation_order() {
    for (source, expected, output) in [
        ("List.length(\"abc\")", "expected a list", ""),
        ("List.get(\"abc\", 0)", "expected a list", ""),
        ("List.to_sequence(0..3)", "expected a list", ""),
        ("List.append([], print(\"arg\"))", "expected a list", "arg"),
        (
            "List.get([1], 99999999999999999999999999999999999)",
            "index",
            "",
        ),
        ("List.take([1], 2)", "exceeds list length", ""),
        ("List.slice([1], -2)", "index", ""),
        ("List.set([1], 1, print(\"arg\"))", "out of range", "arg"),
        ("List.sublist([1])", "expected 2 to 3 arguments; got 1", ""),
        (
            "List.length(print(\"a\"), print(\"b\"))",
            "expected 1 arguments; got 2",
            "ab",
        ),
        (
            "Function.map(List.insert, [], [])",
            "function accepting 2 arguments",
            "",
        ),
        (
            "def make = List\nmake.length(print(\"arg\"))",
            "expected 0 arguments; got 1",
            "arg",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_list_namespace_callbacks_preserve_search_sort_imports_constructor_iteration_and_tail_calls(
) {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/list-namespace-callbacks.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        result.stdout,
        b"native list namespace callback checks passed\n"
    );
    assert!(result.stderr.is_empty());
}

#[test]
fn native_list_namespace_callbacks_reject_bad_contracts_and_preserve_failure_effects() {
    for (source, expected, output) in [
        ("List.find(\"abc\", math.abs)", "expected a list", ""),
        ("List.map(math.abs, [1])", "expected a list", ""),
        ("List.contains([], 1, 7)", "expected a function", ""),
        ("List.find([], fun (a, b): a)", "function accepting 1 argument", ""),
        ("List.sort([], math.abs)", "function accepting 2 arguments", ""),
        ("List.remove([1], 1, print(\"arg\"))", "expected 2 arguments; got 3", "arg"),
        ("Function.map(List.map, [])", "function accepting 1 argument", ""),
        ("List.contains(print(\"a\"), print(\"b\"))", "expected a list", "ab"),
        ("fun f(x):\n  println(x)\n  if x == 2 | error(\"callback failed\") | x\nList.map([1, 2, 3], f)", "callback failed", "1\n2\n"),
        ("fun less(a, b):\n  print(\"cmp\")\n  error(\"sort failed\")\nList.sort([2, 1, 3], less)", "sort failed", "cmp"),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).env("PATH", "/no-compilers-or-runtimes").output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_list_builders_preserve_imports_callbacks_identity_conversions_and_tail_calls() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/list-builders.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native list builder checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_list_builders_reject_bad_counts_receivers_arities_and_retain_argument_effects() {
    for (source, expected, output) in [
        (
            "List.cons(print(\"a\"), print(\"b\"))",
            "expected a list",
            "ab",
        ),
        ("List.cons()", "expected 2 arguments; got 0", ""),
        ("List.iota(-1)", "nonnegative exact integer", ""),
        ("List.iota(3.0)", "nonnegative exact integer", ""),
        ("List.iota(1000001)", "1000000 elements", ""),
        (
            "List.iota(999999999999999999999999999999999999)",
            "1000000 elements",
            "",
        ),
        (
            "List.iota(print(\"a\"), print(\"b\"))",
            "expected 1 arguments; got 2",
            "ab",
        ),
        ("List.to_list(\"abc\")", "expected a list", ""),
        ("List.to_list(0..3)", "expected a list", ""),
        (
            "Function.map(List.iota, [], [])",
            "function accepting 2 arguments",
            "",
        ),
        ("(List).to_list()", "expected a list", ""),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_qualified_list_patterns_work_in_definitions_parameters_matches_loops_folds_and_tail_calls(
) {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/list-cons-patterns.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native list cons pattern checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_qualified_list_patterns_preserve_mismatch_locations_initialization_order_and_effects() {
    for (source, expected, output) in [
        (
            "def List.cons(x, xs) = []",
            "binding pattern expected at least 1",
            "",
        ),
        (
            "def List.empty = [1]",
            "binding pattern expected exactly 0",
            "",
        ),
        ("def List.empty = 1", "binding pattern expected a list", ""),
        (
            "fun f(List.cons(x, xs), y = print(\"late\")): x\nf([])",
            "binding pattern expected at least 1",
            "",
        ),
        (
            "def List.cons(x, xs) = block:\n  print(\"rhs\")\n  []",
            "binding pattern expected at least 1",
            "rhs",
        ),
        (
            "for fold(List.cons(x, List.empty) = [0]) (n in [1, 2]):\n  print(\"body\")\n  []",
            "binding pattern expected at least 1",
            "body",
        ),
        ("List.empty(print(\"arg\"))", "value is not callable", "arg"),
        ("Function.map(List.empty, [])", "expected a function", ""),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains("case.rhm:"), "{source}: {error}");
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_qualified_list_empty_probes_reject_nonlists_without_reference_contract_errors() {
    let (_temp, binary) = native("check 9 matches List.empty ~is #false\ncheck \"x\" matches List.empty ~is #false\ncheck #void !matches List.empty ~is #true\ncheck (match 9 | List.empty: 1 | ~else: 2) ~is 2\nprintln(\"native empty pattern type checks passed\")");
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native empty pattern type checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_box_patterns_preserve_snapshots_imports_defaults_callbacks_loops_and_tail_calls() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/box-patterns.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native box pattern checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_box_patterns_preserve_mismatch_sites_skipped_defaults_and_preceding_effects() {
    for (source, expected, output) in [
        (
            "def Box(x) = 1",
            "case.rhm:1:5: binding pattern expected a box",
            "",
        ),
        (
            "def Box(0) = Box(1)",
            "literal binding pattern did not match",
            "",
        ),
        (
            "def Box([x, y]) = Box([1])",
            "binding pattern expected exactly 2",
            "",
        ),
        (
            "fun f(Box(x), y = print(\"late\")): x\nf(1)",
            "binding pattern expected a box",
            "",
        ),
        (
            "def Box(x) = block:\n  print(\"rhs\")\n  1",
            "binding pattern expected a box",
            "rhs",
        ),
        (
            "for fold(Box(x) = Box(0)) (n in [1, 2]):\n  print(\"body\")\n  1",
            "binding pattern expected a box",
            "body",
        ),
        (
            "for List (Box(x) in [Box(1), 2]): println(x)",
            "binding pattern expected a box",
            "1\n",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(error.contains("case.rhm:"), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_nested_pattern_annotations_support_probes_defaults_loops_and_checked_tail_calls() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/nested-pattern-annotations.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        result.stdout,
        b"native nested pattern annotation checks passed\n"
    );
    assert!(result.stderr.is_empty());
}

#[test]
fn native_nested_pattern_annotations_preserve_error_sites_and_effect_order() {
    for (source, expected, output) in [
        ("def [x :: Int] = [\"bad\"]", "case.rhm:1:11: annotation check failed: expected Int", ""),
        ("def (Box(x) :: Int) = Box(1)", "annotation check failed: expected Int", ""),
        ("fun f(Box(x :: Int), y = print(\"late\")): x\nf(Box(\"bad\"))", "annotation check failed: expected Int", ""),
        ("fun rhs():\n  print(\"rhs\")\n  [\"bad\"]\ndef [x :: Int] = rhs()", "annotation check failed: expected Int", "rhs"),
        ("for List ([x :: Int] in [[1], [\"bad\"]]): println(x)", "annotation check failed: expected Int", "1\n"),
        ("for fold([n :: Int] = [0]) (x in [1, 2]):\n  print(\"body\")\n  [\"bad\"]", "annotation check failed: expected Int", "body"),
        ("fun value():\n  print(\"once\")\n  Box(\"bad\")\ncheck value() matches Box(_ :: Int) ~is #false", "", "once"),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert_eq!(result.status.success(), expected.is_empty(), "{source}: {}", String::from_utf8_lossy(&result.stderr));
        assert_eq!(result.stdout, output.as_bytes(), "{source}");
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_range_patterns_support_exact_bounds_probes_loops_defaults_and_tail_calls() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/range-patterns.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native range pattern checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_range_patterns_preserve_shape_errors_operand_effects_and_skipped_defaults() {
    for (source, expected, output) in [
        ("def Range.from_to(a, b) = 1..=3", "case.rhm:1:5: binding pattern expected the matching range constructor shape", ""),
        ("def Range.from(a) = 1..3", "matching range constructor shape", ""),
        ("def Range.from_to(0, b) = 1..3", "literal binding pattern did not match", ""),
        ("fun f(Range.from(a), b = print(\"late\")): a\nf(1)", "matching range constructor shape", ""),
        ("fun rhs():\n  print(\"rhs\")\n  1\ndef Range.from(a) = rhs()", "matching range constructor shape", "rhs"),
        ("for List (Range.from_to(a, b) in [1..3, 1..=3]): println(a)", "matching range constructor shape", "1\n"),
        ("for fold(Range.from(a) = 0..) (n in [1]):\n  print(\"body\")\n  1", "matching range constructor shape", "body"),
        ("fun once():\n  print(\"once\")\n  1..3\ncheck once() matches Range.from_to(1, 3) ~is #true", "", "once"),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert_eq!(result.status.success(), expected.is_empty(), "{source}: {}", String::from_utf8_lossy(&result.stderr));
        assert_eq!(result.stdout, output.as_bytes(), "{source}");
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_range_operator_patterns_preserve_bounds_precedence_shadows_loops_and_tail_calls() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/range-operator-patterns.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        result.stdout,
        b"native range operator pattern checks passed\n"
    );
    assert!(result.stderr.is_empty());
}

#[test]
fn native_range_operator_patterns_preserve_failures_effects_defaults_and_single_evaluation() {
    for (source, expected, output) in [
        (
            "def a..b = 1..=3",
            "case.rhm:1:5: binding pattern expected the matching range constructor shape",
            "",
        ),
        ("def a.. = 1..3", "matching range constructor shape", ""),
        (
            "def 0..b = 1..3",
            "literal binding pattern did not match",
            "",
        ),
        (
            "fun f(a.., b = print(\"late\")): a\nf(1)",
            "matching range constructor shape",
            "",
        ),
        (
            "fun rhs():\n  print(\"rhs\")\n  1\ndef a..b = rhs()",
            "matching range constructor shape",
            "rhs",
        ),
        (
            "for List (a..b in [1..3, 1..=3]): println(a)",
            "matching range constructor shape",
            "1\n",
        ),
        (
            "fun once():\n  print(\"once\")\n  1..3\ncheck once() matches (1..3) ~is #true",
            "",
            "once",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert_eq!(
            result.status.success(),
            expected.is_empty(),
            "{source}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert_eq!(result.stdout, output.as_bytes(), "{source}");
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_immutable_string_snapshots_support_imports_unicode_callbacks_and_tail_calls() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/string-snapshots.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        result.stdout,
        b"native immutable string snapshot checks passed\n"
    );
    assert!(result.stderr.is_empty());
}

#[test]
fn native_immutable_string_snapshots_preserve_errors_effects_and_callback_contracts() {
    for (source, expected, output) in [
        ("String.snapshot(1)", "case.rhm:1:1: expected a string", ""),
        ("String.to_string(#false)", "expected a string", ""),
        ("String.snapshot()", "expected 1 arguments; got 0", ""),
        ("\"a\".snapshot(1)", "expected 0 arguments; got 1", ""),
        ("Function.map(String.to_string, [], [])", "expected a function accepting 2 arguments", ""),
        ("fun rhs():\n  print(\"rhs\")\n  1\nString.snapshot(rhs())", "expected a string", "rhs"),
        ("fun once():\n  print(\"once\")\n  \"abc\"\ncheck once().to_string().snapshot() ~is \"abc\"", "", "once"),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert_eq!(result.status.success(), expected.is_empty(), "{source}: {}", String::from_utf8_lossy(&result.stderr));
        assert_eq!(result.stdout, output.as_bytes(), "{source}");
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_text_contracts_support_unicode_null_probes_imports_callbacks_and_checked_tail_calls() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/text-contracts.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native text contract checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_text_contracts_preserve_error_sites_effects_defaults_and_deferred_result_checks() {
    for (source, expected, output) in [
        (
            "def s :: StringNoNull = \"a\\0b\"",
            "case.rhm:1:10: annotation check failed: expected StringNoNull",
            "",
        ),
        (
            "fun f(s :: StringNoNull, later = print(\"late\")): s\nf(\"a\\0b\")",
            "function parameter annotation failed: expected StringNoNull",
            "",
        ),
        (
            "fun f() :: StringNoNull:\n  print(\"body\")\n  \"a\\0b\"\nf()",
            "function result annotation failed: expected StringNoNull",
            "body",
        ),
        (
            "fun f(n) :: StringNoNull: if n == 0 | \"a\\0b\" | f(n - 1)\nf(10000)",
            "function result annotation failed: expected StringNoNull",
            "",
        ),
        (
            "fun rhs():\n  print(\"rhs\")\n  \"a\\0b\"\ndef s :: StringNoNull = rhs()",
            "annotation check failed: expected StringNoNull",
            "rhs",
        ),
        ("ReadableString.to_string(1)", "expected a string", ""),
        (
            "Function.map(ReadableString.to_string, [], [])",
            "expected a function accepting 2 arguments",
            "",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).output().unwrap();
        assert!(!result.status.success(), "{source}");
        assert_eq!(result.stdout, output.as_bytes(), "{source}");
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_character_categories_support_imports_callbacks_all_scalar_categories_and_tail_calls() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/character-categories.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native character category checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_character_categories_reject_types_wrong_arity_and_preserve_evaluation_effects() {
    for (source, expected, output) in [
        ("Char.general_category(0)", "case.rhm:1:1: general_category expected a character", ""),
        ("Char.is_graphic(\"a\")", "is_graphic expected a character", ""),
        ("Char.is_punctuation()", "expected 1 arguments; got 0", ""),
        ("Char\"a\".is_titlecase(print(\"argument\"))", "expected 0 arguments; got 1", "argument"),
        ("Function.map(Char.general_category, [], [])", "expected a function accepting 2 arguments", ""),
        ("fun bad():\n  error(\"inner failure\")\nChar.is_symbolic(bad())", "case.rhm:2:3: inner failure", ""),
        ("fun receiver():\n  print(\"receiver\")\n  Char\"a\"\nreceiver().general_category(print(\"argument\"))", "expected 0 arguments; got 1", "receiverargument"),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).env("PATH", "/no-compilers-or-runtimes").output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_symbol_kinds_support_identity_patterns_imports_callbacks_and_checked_tail_calls() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/symbol-kinds.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native symbol kind checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_symbol_kinds_preserve_type_arity_pattern_errors_and_argument_effects() {
    for (source, expected, output) in [
        (
            "Symbol.uninterned_from_string(1)",
            "case.rhm:1:1: expected a string",
            "",
        ),
        (
            "Symbol.unreadable_from_string(#'ready)",
            "expected a string",
            "",
        ),
        (
            "Symbol.uninterned_from_string()",
            "expected 1 arguments; got 0",
            "",
        ),
        (
            "Symbol.unreadable_from_string(print(\"first\"), print(\"second\"))",
            "expected 1 arguments; got 2",
            "firstsecond",
        ),
        (
            "Function.map(Symbol.uninterned_from_string, [], [])",
            "expected a function accepting 2 arguments",
            "",
        ),
        (
            "fun bad():\n  error(\"inner failure\")\nSymbol.unreadable_from_string(bad())",
            "case.rhm:2:3: inner failure",
            "",
        ),
        (
            "def #'ready = Symbol.uninterned_from_string(\"ready\")",
            "binding pattern",
            "",
        ),
        (
            "Symbol.unreadable_from_string(\"ready\") < #'~ready",
            "comparison expected two symbols or two keywords",
            "",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_generated_symbols_support_optional_names_imports_callbacks_splices_and_checked_tail_calls(
) {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/generated-symbols.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native generated symbol checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_generated_symbols_enforce_name_domains_arity_and_evaluation_order() {
    for (source, expected, output) in [
        (
            "Symbol.gen(1)",
            "case.rhm:1:1: Symbol.gen expected a string or symbol",
            "",
        ),
        (
            "Symbol.gen(#'~name)",
            "Symbol.gen expected a string or symbol",
            "",
        ),
        (
            "Symbol.gen(Char\"a\")",
            "Symbol.gen expected a string or symbol",
            "",
        ),
        (
            "Symbol.gen(print(\"first\"), print(\"second\"))",
            "expected 0 to 1 arguments; got 2",
            "firstsecond",
        ),
        (
            "Function.map(Symbol.gen, [], [])",
            "expected a function accepting 2 arguments",
            "",
        ),
        (
            "fun bad():\n  error(\"inner failure\")\nSymbol.gen(bad())",
            "case.rhm:2:3: inner failure",
            "",
        ),
        (
            "def [#'g, x] = [Symbol.gen(), print(\"rhs\")]",
            "binding pattern",
            "rhs",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_character_foldcase_supports_unicode_exports_callbacks_and_checked_tail_calls() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/character-foldcase.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native character foldcase checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_character_foldcase_enforces_types_arity_and_argument_effects() {
    for (source, expected, output) in [
        (
            "Char.foldcase(\"A\")",
            "case.rhm:1:1: foldcase expected a character",
            "",
        ),
        ("Char.foldcase()", "expected 1 arguments; got 0", ""),
        (
            "Char\"A\".foldcase(print(\"argument\"))",
            "expected 0 arguments; got 1",
            "argument",
        ),
        (
            "Function.map(Char.foldcase, [], [])",
            "expected a function accepting 2 arguments",
            "",
        ),
        (
            "fun bad():\n  error(\"inner failure\")\nChar.foldcase(bad())",
            "case.rhm:2:3: inner failure",
            "",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_character_case_supports_unicode_imports_callbacks_and_checked_tail_transfers() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/character-case.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        result.stdout,
        b"native simple character case checks passed\n"
    );
    assert!(result.stderr.is_empty());
}

#[test]
fn native_character_case_preserves_type_arity_errors_and_argument_effects() {
    for (source, expected, output) in [
        (
            "Char.upcase(\"a\")",
            "case.rhm:1:1: upcase expected a character",
            "",
        ),
        ("Char.downcase()", "expected 1 arguments; got 0", ""),
        (
            "Char\"a\".titlecase(print(\"argument\"))",
            "expected 0 arguments; got 1",
            "argument",
        ),
        (
            "Function.map(Char.upcase, [], [])",
            "expected a function accepting 2 arguments",
            "",
        ),
        (
            "fun bad():\n  error(\"inner failure\")\nChar.titlecase(bad())",
            "case.rhm:2:3: inner failure",
            "",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_character_numeric_matches_han_numeric_types_and_preserves_callbacks() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/character-numeric.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        result.stdout,
        b"native Unicode numeric character checks passed\n"
    );
    assert!(result.stderr.is_empty());
}

#[test]
fn native_character_numeric_reference_subset_matches_established_classifications() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/character-numeric/reference.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        result.stdout,
        b"native numeric character reference checks passed\n"
    );
    assert!(result.stderr.is_empty());
}

#[test]
fn native_character_grapheme_properties_support_unicode_imports_callbacks_and_tail_calls() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/character-grapheme-properties.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        result.stdout,
        b"native character grapheme property checks passed\n"
    );
    assert!(result.stderr.is_empty());
}

#[test]
fn native_character_grapheme_properties_preserve_contracts_arity_sites_and_effects() {
    for (source, expected, output) in [
        (
            "Char.grapheme_break_property(\"a\")",
            "case.rhm:1:1: grapheme_break_property expected a character",
            "",
        ),
        (
            "Char.is_extended_pictographic()",
            "expected 1 arguments; got 0",
            "",
        ),
        (
            "Char\"a\".is_extended_pictographic(print(\"argument\"))",
            "expected 0 arguments; got 1",
            "argument",
        ),
        (
            "Function.map(Char.grapheme_break_property, [], [])",
            "expected a function accepting 2 arguments",
            "",
        ),
        (
            "fun bad():\n  error(\"inner failure\")\nChar.is_extended_pictographic(bad())",
            "case.rhm:2:3: inner failure",
            "",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_string_full_foldcase_supports_unicode_expansions_imports_callbacks_and_tail_calls() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/string-foldcase.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        result.stdout,
        b"native full string foldcase checks passed\n"
    );
    assert!(result.stderr.is_empty());
}

#[test]
fn native_string_full_foldcase_errors_preserve_sites_effects_and_callback_arity() {
    for (source, expected, output) in [
        ("String.foldcase(1)", "case.rhm:1:1: expected a string", ""),
        ("(1).foldcase()", "case.rhm:1:1: expected a string", ""),
        (
            "String.foldcase()",
            "case.rhm:1:1: expected 1 arguments; got 0",
            "",
        ),
        (
            "String.foldcase(print(\"a\"), print(\"b\"))",
            "case.rhm:1:1: expected 1 arguments; got 2",
            "ab",
        ),
        (
            "\"a\".foldcase(print(\"argument\"))",
            "case.rhm:1:1: expected 0 arguments; got 1",
            "argument",
        ),
        (
            "[].sort(String.foldcase)",
            "function accepting 2 arguments",
            "",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_character_letter_properties_match_the_pinned_unicode_version() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/character-letter-properties.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        result.stdout,
        b"native Unicode 16 letter property checks passed\n"
    );
    assert!(result.stderr.is_empty());
}

#[test]
fn native_keyword_radix_supports_saved_composed_spliced_and_checked_tail_calls() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/keyword-radix.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native keyword radix checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_keyword_radix_reports_contracts_shadowing_and_argument_errors() {
    for (source, expected, output) in [
        (
            "String.from_int(3, ~radix: 1)",
            "~radix expected an exact integer",
            "",
        ),
        (
            "String.from_int(3, ~radix: 17)",
            "~radix expected an exact integer",
            "",
        ),
        (
            "String.from_int(3, ~radix: 2.0)",
            "~radix expected an exact integer",
            "",
        ),
        (
            "String.from_int(~radix: 2)",
            "expected 1 arguments; got 0",
            "",
        ),
        (
            "String.from_int(3, ~unknown: 2)",
            "does not accept keyword ~unknown",
            "",
        ),
        (
            "fun f(x): x\nf(3, ~radix: 2)",
            "function does not accept keyword ~radix",
            "",
        ),
        (
            "fun f(x) :: Int: String.from_int(x, ~radix: 2)\nf(3)",
            "function result annotation failed",
            "",
        ),
        (
            "fun f(x) :: Int: String.from_int(x, ~radix: 1)\nf(3)",
            "~radix expected",
            "",
        ),
        (
            "String.from_int(print(\"p\"), ~radix: error(\"keyword failed\"))",
            "keyword failed",
            "p",
        ),
        (
            "String.from_int(& 3, ~radix: print(\"later\"))",
            "expected a list",
            "",
        ),
        (
            "\"x\".length(~radix: 2)",
            "does not accept keyword ~radix",
            "",
        ),
        (
            "String.length(\"x\", ~radix: 2)",
            "does not accept keyword ~radix",
            "",
        ),
        (
            "def String = fun (x): x\nString(3, ~radix: 2)",
            "does not accept keyword ~radix",
            "",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success(), "{source}");
        assert_eq!(result.stdout, output.as_bytes(), "{source}");
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(error.contains("case.rhm:"), "{error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_string_keyword_options_support_saved_values_receivers_exports_splices_and_tail_calls() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/string-keyword-options.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        result.stdout,
        b"native string keyword option checks passed\n"
    );
    assert!(result.stderr.is_empty());
}

#[test]
fn native_string_keyword_option_errors_preserve_contracts_sources_and_effects() {
    for (source, expected, output) in [
        (
            "String.join([], ~all: #true)",
            "does not accept keyword ~all",
            "",
        ),
        (
            "String.replace(\"a\", \"a\", \"b\", ~before_last: \"\")",
            "does not accept keyword ~before_last",
            "",
        ),
        (
            "\"a\".replace(\"a\", \"b\", ~radix: 2)",
            "does not accept keyword ~radix",
            "",
        ),
        ("String.join([], ~before_last: 0)", "expected a string", ""),
        (
            "String.join([0], ~before_last: \"\")",
            "expected a list of strings",
            "",
        ),
        (
            "String.join(~before_last: \"\")",
            "expected 1 to 2 arguments",
            "",
        ),
        (
            "String.replace(\"a\", \"a\", ~all: #true)",
            "expected 3 arguments; got 2",
            "",
        ),
        (
            "(1).replace(\"a\", \"b\", ~all: #true)",
            "expected a string",
            "",
        ),
        (
            "fun f() :: Int: \"aaa\".replace(\"a\", \"b\", ~all: #true)\nf()",
            "function result annotation failed",
            "",
        ),
        (
            "String.join(print(\"p\"), ~before_last: error(\"keyword failed\"))",
            "keyword failed",
            "p",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success(), "{source}");
        assert_eq!(result.stdout, output.as_bytes(), "{source}");
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(error.contains("case.rhm:"), "{error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_string_trim_options_support_saved_values_receivers_imports_splices_and_checked_tail_calls(
) {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/string-trim-options.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native string trim option checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_string_trim_options_report_contracts_arity_empty_repetition_and_effects() {
    for (source, expected, output) in [
        (
            "String.trim(\"abc\", ~all: #true)",
            "does not accept keyword ~all",
            "",
        ),
        (
            "\"abc\".trim(~before_last: \"x\")",
            "does not accept keyword ~before_last",
            "",
        ),
        (
            "\"\".trim(1, ~start: #false, ~end: #false)",
            "expected a string",
            "",
        ),
        ("(1).trim(~repeat: #true)", "expected a string", ""),
        (
            "String.trim(~start: #false)",
            "expected 1 to 2 arguments",
            "",
        ),
        (
            "String.trim(\"a\", \"a\", \"a\", ~repeat: #true)",
            "expected 1 to 2 arguments",
            "",
        ),
        (
            "\"abc\".trim(\"\", ~repeat: #true)",
            "cannot repeat an empty separator",
            "",
        ),
        (
            "\"abc\".trim(\"\", ~repeat: #true, ~start: #false, ~end: #false)",
            "cannot repeat an empty separator",
            "",
        ),
        (
            "fun f() :: Int: \"aaXaa\".trim(\"a\", ~repeat: #true)\nf()",
            "function result annotation failed",
            "",
        ),
        (
            "\"abc\".trim(print(\"p\"), ~repeat: error(\"keyword failed\"))",
            "keyword failed",
            "p",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success(), "{source}");
        assert_eq!(result.stdout, output.as_bytes(), "{source}");
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(error.contains("case.rhm:"), "{error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_string_split_options_support_saved_values_receivers_imports_splices_and_checked_tail_calls(
) {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/string-split-options.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native string split option checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_string_split_options_report_contracts_empty_repetition_and_argument_effects() {
    for (source, expected, output) in [
        (
            "String.split(\"abc\", ~start: #false)",
            "does not accept keyword ~start",
            "",
        ),
        (
            "\"abc\".split(~all: #true)",
            "does not accept keyword ~all",
            "",
        ),
        ("\"\".split(1, ~trim: #false)", "expected a string", ""),
        ("(1).split(~trim: #false)", "expected a string", ""),
        (
            "String.split(~trim: #false)",
            "expected 1 to 2 arguments",
            "",
        ),
        (
            "String.split(\"a\", \"a\", \"a\", ~repeat: #true)",
            "expected 1 to 2 arguments",
            "",
        ),
        (
            "\"abc\".split(\"\", ~repeat: #true)",
            "cannot repeat an empty separator",
            "",
        ),
        (
            "\"\".split(\"\", ~repeat: #true, ~trim: #false)",
            "cannot repeat an empty separator",
            "",
        ),
        (
            "fun f() :: String: \"a\".split(~trim: #false)\nf()",
            "function result annotation failed",
            "",
        ),
        (
            "\"abc\".split(print(\"p\"), ~trim: error(\"keyword failed\"))",
            "keyword failed",
            "p",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success(), "{source}");
        assert_eq!(result.stdout, output.as_bytes(), "{source}");
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(error.contains("case.rhm:"), "{error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_list_filter_preserves_predicates_imports_identity_splices_and_checked_tail_calls() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/list-filter.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native list filter checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_list_filter_rejects_invalid_contracts_before_traversal_and_keeps_callback_failures() {
    for (source, expected, output) in [
        ("List.filter()", "expected 1 arguments; got 0", ""),
        ("List.filter(\"abc\")", "expected a list", ""),
        ("[].filter(1)", "expected 0 arguments; got 1", ""),
        ("List.filter([], ~keep: #false)", "expected a function", ""),
        ("[].filter(~skip: fun (a, b): a)", "function accepting 1 argument", ""),
        ("List.filter([], ~other: math.abs)", "does not accept keyword ~other", ""),
        ("fun keep(x): print(\"visited\")\n[1].filter(~keep: keep, ~skip: 7)", "expected a function", ""),
        ("fun keep(x):\n  print(x)\n  if x == 2 | error(\"keep failed\") | #true\n[1, 2, 3].filter(~keep: keep)", "keep failed", "12"),
        ("fun skip(x):\n  print(x)\n  if x == 2 | error(\"skip failed\") | #false\nList.filter([1, 2, 3], ~skip: skip)", "skip failed", "12"),
        ("List.filter(print(\"receiver\"), ~keep: print(\"predicate\"))", "expected a list", "receiverpredicate"),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).env("PATH", "/no-compilers-or-runtimes").output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_string_from_number_preserves_exactness_specials_imports_and_tail_transfers() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/string-from-number.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        result.stdout,
        b"native string number formatting checks passed\n"
    );
    assert!(result.stderr.is_empty());
}

#[test]
fn native_string_from_number_rejects_bad_contracts_arities_and_retains_argument_effects() {
    for (source, expected, output) in [
        ("String.from_number()", "expected 1 arguments; got 0", ""),
        (
            "String.from_number(1, print(\"extra\"))",
            "expected 1 arguments; got 2",
            "extra",
        ),
        (
            "String.from_number(print(\"arg\"))",
            "expected a number",
            "arg",
        ),
        ("String.from_number(\"1\")", "expected a number", ""),
        (
            "String.from_number(1, ~radix: print(\"keyword\"))",
            "does not accept keyword",
            "keyword",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_function_arity_annotations_preserve_imports_keywords_checked_patterns_and_tail_calls() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/function-arity.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        result.stdout,
        b"native function arity annotation checks passed\n"
    );
    assert!(result.stderr.is_empty());
}

#[test]
fn native_function_arity_annotations_reject_mismatches_before_later_effects() {
    for (source, expected, output) in [
        ("def f :: Function.of_arity(2) = math.abs\nprint(\"after\")", "Function.of_arity(2)", ""),
        ("fun use(f :: Function.of_arity(2)): print(\"body\")\nuse(math.abs)", "parameter annotation", ""),
        ("fun make() :: Function.of_arity(2): math.abs\nmake()", "result annotation", ""),
        ("fun make() :: Function.of_arity(1):\n  print(\"inside\")\n  error(\"inner failed\")\nmake()", "inner failed", "inside"),
        ("def f = print(\"operand\") :: Function.of_arity(0)", "Function.of_arity(0)", "operand"),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).env("PATH", "/no-compilers-or-runtimes").output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_list_element_annotations_preserve_nested_patterns_imports_identity_and_tail_checks() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/list-element-annotations.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        result.stdout,
        b"native list element annotation checks passed\n"
    );
    assert!(result.stderr.is_empty());
}

#[test]
fn native_list_element_annotations_reject_mismatches_and_preserve_operand_failures() {
    for (source, expected, output) in [
        (
            "def xs :: List.of(Int) = [1, 2.0]\nprint(\"after\")",
            "List.of(Int)",
            "",
        ),
        (
            "fun use(xs :: NonemptyList.of(Int)): print(\"body\")\nuse([])",
            "parameter annotation",
            "",
        ),
        (
            "fun make() :: List.of(Int): [1.0]\nmake()",
            "result annotation",
            "",
        ),
        ("def [part :: List.of(Int)] = [[1.0]]", "List.of(Int)", ""),
        (
            "fun make():\n  print(\"before\")\n  error(\"inner failed\")\nmake() :: List.of(Int)",
            "inner failed",
            "before",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}
#[test]
fn native_list_tuple_annotations_preserve_nested_patterns_imports_identity_and_tail_checks() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/list-tuple-annotations.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        result.stdout,
        b"native list tuple annotation checks passed\n"
    );
    assert!(result.stderr.is_empty());
}

#[test]
fn native_list_tuple_annotations_reject_mismatches_and_preserve_operand_failures() {
    for (source, expected, output) in [
        (
            "def xs :: List.tuple_of[Int] = [1, 2.0]\nprint(\"after\")",
            "List.tuple_of[Int]",
            "",
        ),
        (
            "fun use(xs :: List.tuple_of[Int, String]): print(\"body\")\nuse([])",
            "parameter annotation",
            "",
        ),
        (
            "fun make() :: List.tuple_of[Int]: [1.0]\nmake()",
            "result annotation",
            "",
        ),
        ("def [part :: List.tuple_of[Int]] = [[1.0]]", "List.tuple_of[Int]", ""),
        (
            "fun make():\n  print(\"before\")\n  error(\"inner failed\")\nmake() :: List.tuple_of[Int]",
            "inner failed",
            "before",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_bracket_annotations_preserve_nested_patterns_imports_identity_and_tail_checks() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/bracket-annotations.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native bracket annotation checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_bracket_annotations_reject_mismatches_and_preserve_operand_failures() {
    for (source, expected, output) in [
        ("def xs :: [Int] = [1, 2.0]\nprint(\"after\")", "[Int]", ""),
        (
            "fun use(xs :: [Int, String]): print(\"body\")\nuse([])",
            "parameter annotation",
            "",
        ),
        (
            "fun make() :: [Int]: [1.0]\nmake()",
            "result annotation",
            "",
        ),
        ("def [part :: [Int]] = [[1.0]]", "[Int]", ""),
        (
            "fun make():\n  print(\"before\")\n  error(\"inner failed\")\nmake() :: [Int]",
            "inner failed",
            "before",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_negated_annotations_preserve_nested_patterns_imports_identity_and_tail_checks() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/negated-annotations.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native negated annotation checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_negated_annotations_reject_mismatches_and_preserve_operand_failures() {
    for (source, expected, output) in [
        ("def xs :: !Int = 1\nprint(\"after\")", "!(Int)", ""),
        (
            "fun use(xs :: ![String]): print(\"body\")\nuse([\"a\"])",
            "parameter annotation",
            "",
        ),
        ("fun make() :: !Int: 1\nmake()", "result annotation", ""),
        ("def [part :: !String] = [\"a\"]", "!(String)", ""),
        (
            "fun make():\n  print(\"before\")\n  error(\"inner failed\")\nmake() :: !String",
            "inner failed",
            "before",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_binary_annotations_preserve_nested_patterns_imports_identity_and_tail_checks() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/binary-annotations.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native binary annotation checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_binary_annotations_reject_mismatches_and_preserve_operand_failures() {
    for (source, expected, output) in [
        (
            "def xs :: Int || String = #false\nprint(\"after\")",
            "(Int||String)",
            "",
        ),
        (
            "fun use(xs :: List.of(Int) && NonemptyList): print(\"body\")\nuse([\"a\"])",
            "parameter annotation",
            "",
        ),
        (
            "fun make() :: Int || String: #false\nmake()",
            "result annotation",
            "",
        ),
        ("def [part :: Int && Real] = [\"a\"]", "(Int&&Real)", ""),
        (
            "fun make():\n  print(\"before\")\n  error(\"inner failed\")\nmake() :: Int && Real",
            "inner failed",
            "before",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_box_current_annotations_preserve_nested_patterns_imports_identity_and_tail_checks() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/box-current-annotations.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        result.stdout,
        b"native box current annotation checks passed\n"
    );
    assert!(result.stderr.is_empty());
}

#[test]
fn native_box_current_annotations_reject_mismatches_and_preserve_operand_failures() {
    for (source, expected, output) in [
        ("def x :: Box.now_of(Int) = Box(1.0)\nprint(\"after\")", "Box.now_of(Int)", ""),
        ("fun use(x :: Box.now_of(Int)): print(\"body\")\nuse(Box(\"a\"))", "parameter annotation", ""),
        ("fun make() :: Box.now_of(Int): Box(\"a\")\nmake()", "result annotation", ""),
        ("def [x :: Box.now_of(Int)] = [Box(\"a\")]", "Box.now_of(Int)", ""),
        ("fun make():\n  print(\"before\")\n  error(\"inner failed\")\nmake() :: Box.now_of(Int)", "inner failed", "before"),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_real_bound_annotations_preserve_nested_patterns_imports_identity_and_tail_checks() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/real-bound-annotations.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        result.stdout,
        b"native real bound annotation checks passed\n"
    );
    assert!(result.stderr.is_empty());
}

#[test]
fn native_real_bound_annotations_reject_mismatches_and_preserve_operand_failures() {
    for (source, expected, output) in [
        (
            "def x :: Real.above(0) = 0\nprint(\"after\")",
            "Real.above(0)",
            "",
        ),
        (
            "fun use(x :: Real.above(0)): print(\"body\")\nuse(-1)",
            "parameter annotation",
            "",
        ),
        (
            "fun make() :: Real.above(0): -1\nmake()",
            "result annotation",
            "",
        ),
        ("def [x :: Real.above(0)] = [-1]", "Real.above(0)", ""),
        (
            "fun make():\n  print(\"before\")\n  error(\"inner failed\")\nmake() :: Real.above(0)",
            "inner failed",
            "before",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_numeric_interval_annotations_preserve_nested_patterns_imports_identity_and_tail_checks() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/numeric-interval-annotations.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        result.stdout,
        b"native numeric interval annotation checks passed\n"
    );
    assert!(result.stderr.is_empty());
}

#[test]
fn native_numeric_interval_annotations_reject_mismatches_invalid_bounds_and_preserve_failures() {
    for (source, expected, output) in [
        (
            "def x :: Int.in(0, 2 ~exclusive) = 2\nprint(\"after\")",
            "Int.in",
            "",
        ),
        (
            "fun use(x :: Real.in(0 ~exclusive, 1)): print(\"body\")\nuse(0)",
            "parameter annotation",
            "",
        ),
        (
            "fun make() :: Int.in(0, 2): 1.0\nmake()",
            "result annotation",
            "",
        ),
        ("def [x :: Real.in(0, 1)] = [2]", "Real.in", ""),
        (
            "[] is_a List.of(Int.in(0.0, 2))",
            "bounds must be exact integers",
            "",
        ),
        (
            "1 :: Any || Int.in(0, #inf)",
            "bounds must be exact integers",
            "",
        ),
        (
            "fun tail(n) :: Int.in(0, 2 ~exclusive):\n  if n == 0 | 2 | tail(n - 1)\ntail(10000)",
            "result annotation",
            "",
        ),
        (
            "fun make():\n  print(\"before\")\n  error(\"inner failed\")\nmake() :: Real.in(0, 1)",
            "inner failed",
            "before",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_integer_range_annotations_preserve_nested_patterns_imports_identity_and_tail_checks() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/integer-range-annotations.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        result.stdout,
        b"native integer range annotation checks passed\n"
    );
    assert!(result.stderr.is_empty());
}

#[test]
fn native_integer_range_annotations_reject_mismatches_invalid_ranges_and_preserve_failures() {
    for (source, expected, output) in [
        (
            "def x :: Int.in(0 .. 2) = 2\nprint(\"after\")",
            "Int.in",
            "",
        ),
        (
            "fun use(x :: Int.in(0 <..)): print(\"body\")\nuse(0)",
            "parameter annotation",
            "",
        ),
        (
            "fun make() :: Int.in(..): 1.0\nmake()",
            "result annotation",
            "",
        ),
        ("def [x :: Int.in(..= 1)] = [2]", "Int.in", ""),
        (
            "[] is_a List.of(Int.in(0.0 ..))",
            "bounds must be exact integers",
            "",
        ),
        (
            "1 :: Any || Int.in(.. #inf)",
            "bounds must be exact integers",
            "",
        ),
        (
            "[] is_a List.of(Int.in(2 .. 0))",
            "starting point must be less than or equal",
            "",
        ),
        (
            "fun tail(n) :: Int.in(0 .. 2):\n  if n == 0 | 2 | tail(n - 1)\ntail(10000)",
            "result annotation",
            "",
        ),
        (
            "fun make():\n  print(\"before\")\n  error(\"inner failed\")\nmake() :: Int.in(..)",
            "inner failed",
            "before",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_immutable_bytes_preserve_binary_output_patterns_imports_and_tail_checks() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/immutable-bytes.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        result.stdout,
        b"\0\xff[#\"ab\", #\"\\377\"]\nnative immutable byte-string checks passed\n"
    );
    assert!(result.stderr.is_empty());
}

#[test]
fn native_immutable_bytes_reject_invalid_operations_and_preserve_effects() {
    for (source, expected, output) in [
        (
            "print(\"before\")\nBytes.get(#\"a\", 1)",
            "index out of range",
            "before",
        ),
        (
            "Bytes.length(print(\"arg\"))",
            "expected a byte string",
            "arg",
        ),
        (
            "fun use(x :: Bytes): print(\"body\")\nuse(\"a\")",
            "parameter annotation",
            "",
        ),
        (
            "#\"a\".set(0, print(\"arg\"))",
            "cannot mutate an immutable byte string",
            "arg",
        ),
        (
            "fun use(#\"a\"): print(\"body\")\nuse(#\"b\")",
            "literal binding pattern did not match",
            "",
        ),
        (
            "Function.map(Bytes.get, [])",
            "expected a function accepting 1 argument",
            "",
        ),
        (
            "fun tail(n) :: BytesNoNull:\n  if n == 0 | #\"\\0\" | tail(n - 1)\ntail(10000)",
            "result annotation",
            "",
        ),
        (
            "fun make():\n  print(\"before\")\n  error(\"inner failed\")\nmake() :: Bytes",
            "inner failed",
            "before",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_byte_literals_preserve_nested_patterns_imports_identity_and_tail_checks() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/byte-literals.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native byte literal checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_byte_literals_reject_mismatches_and_preserve_operand_failures() {
    for (source, expected, output) in [
        ("def x :: Byte = 256\nprint(\"after\")", "Byte", ""),
        (
            "fun use(x :: Byte): print(\"body\")\nuse(255.0)",
            "parameter annotation",
            "",
        ),
        ("fun make() :: Byte: -1\nmake()", "result annotation", ""),
        (
            "fun use(Byte#\"a\"): print(\"body\")\nuse(97.0)",
            "literal binding pattern did not match",
            "",
        ),
        (
            "def [Byte#\"a\"] = [98]",
            "literal binding pattern did not match",
            "",
        ),
        (
            "fun tail(n) :: Byte:\n  if n == 0 | 256 | tail(n - 1)\ntail(10000)",
            "result annotation",
            "",
        ),
        (
            "fun make():\n  print(\"before\")\n  error(\"inner failed\")\nmake() :: Byte",
            "inner failed",
            "before",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_bytes_conversions_preserve_imports_callbacks_cursors_and_checked_tail_calls() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/bytes-conversions.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native byte conversion checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_bytes_conversions_check_arity_effects_contracts_and_nonlistable_wrappers() {
    for (source, expected, output) in [
        (
            "Bytes.snapshot(print(\"arg\"))",
            "expected a byte string",
            "arg",
        ),
        ("Bytes.to_list(\"a\")", "expected a byte string", ""),
        ("Bytes.to_sequence([])", "expected a byte string", ""),
        (
            "#\"a\".snapshot(print(\"arg\"))",
            "expected 0 arguments",
            "arg",
        ),
        (
            "Bytes.to_list(#\"a\", print(\"arg\"))",
            "expected 1 argument",
            "arg",
        ),
        (
            "def x :: Bytes = #\"a\".to_sequence()\nprint(\"after\")",
            "annotation check failed",
            "",
        ),
        (
            "Function.map(Bytes.to_sequence, [], [])",
            "expected a function accepting 2 arguments",
            "",
        ),
        ("[& #\"a\".to_sequence()]", "expected a list", ""),
        ("#\"a\".to_sequence()[0]", "value is not indexable", ""),
        (
            "fun make():\n  print(\"before\")\n  error(\"inner failed\")\nBytes.snapshot(make())",
            "inner failed",
            "before",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(error.contains("case.rhm:"), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_bytes_text_decoding_preserves_unicode_bounds_imports_callbacks_and_tail_checks() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/bytes-text-decoding.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native byte text decoding checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_bytes_text_decoding_preserves_strict_errors_argument_effects_and_contract_sites() {
    for (source, expected, output) in [
        ("print(\"before\")\n#\"é\".utf8_string()\nprint(\"after\")", "not valid UTF-8", "before"),
        ("#\"a\".latin1_string(#true)", "character or #false", ""),
        ("#\"ab\".utf8_string(#false, 2, 1)", "slice out of range", ""),
        ("Bytes.utf8_string(#\"a\", #false, 0, 1, print(\"arg\"))", "expected 1 to 4 arguments", "arg"),
        ("Bytes.latin1_string(\"a\")", "expected a byte string", ""),
        ("Bytes.utf8_string(#\"a\", print(\"r\"), print(\"s\"), print(\"e\"))", "character or #false", "rse"),
        ("Function.map(Bytes.utf8_string, [], [], [], [], [])", "accepting 5 arguments", ""),
        ("fun tail(n) :: StringNoNull:\n  if n == 0 | #\"\\0\".utf8_string() | tail(n - 1)\ntail(10000)", "result annotation", ""),
        ("fun make():\n  print(\"before\")\n  error(\"inner failed\")\nBytes.utf8_string(make())", "inner failed", "before"),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).env("PATH", "/no-compilers-or-runtimes").output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(error.contains("case.rhm:"), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_bytes_utf8_inspection_preserves_indices_imports_callbacks_and_checked_tail_calls() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/bytes-utf8-inspection.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native UTF-8 inspection checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_bytes_utf8_inspection_bounds_results_after_malformed_trailing_bytes() {
    // Follow the documented slice bounds rather than the reference runtime's
    // extra end-sentinel result after replacing a malformed trailing byte.
    let (_temp, binary) = native(
        r##"
check #"a\xff".utf8_ref(2, Char"?") ~is #false
check #"a\xff".utf8_index(2, Char"?") ~is #false
check #"x\xffy".utf8_ref(1, Char"?", 1, 2) ~is #false
check #"x\xffy".utf8_index(1, Char"?", 1, 2) ~is #false
println("native UTF-8 bounds checks passed")
"##,
    );
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native UTF-8 bounds checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_bytes_utf8_inspection_preserves_skip_contracts_arity_effects_and_result_sites() {
    for (source, expected, output) in [
        ("print(\"before\")\n#\"a\".utf8_ref(0.0)", "UTF-8 skip", "before"),
        ("#\"\".utf8_length(#true)", "character or #false", ""),
        ("#\"a\".utf8_index(999999999999999999999999999999, #false, 2)", "slice out of range", ""),
        ("Bytes.utf8_ref(print(\"arg\"), 0)", "expected a byte string", "arg"),
        ("Function.map(Bytes.utf8_index, [])", "accepting 1 argument", ""),
        ("fun tail(n) :: Nat:\n  if n == 0 | #\"\\xff\".utf8_length() | tail(n - 1)\ntail(10000)", "result annotation", ""),
        ("Bytes.utf8_index(#\"a\", 0, #false, 0, 1, print(\"arg\"))", "expected 2 to 5 arguments", "arg"),
        ("fun make():\n  print(\"before\")\n  error(\"inner failed\")\nBytes.utf8_length(make())", "inner failed", "before"),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary).env("PATH", "/no-compilers-or-runtimes").output().unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(error.contains("case.rhm:"), "{source}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
}

#[test]
fn native_mutable_bytes_preserve_aliases_snapshots_live_cursors_imports_and_tail_checks() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/mutable-bytes.rhm");
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &rhombus_rust_compiler::compile_file(&source).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native mutable byte checks passed\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn native_mutable_bytes_report_contracts_effects_and_resource_limits() {
    for (source, expected, output) in [
        ("Bytes.make(-1)", "nonnegative exact integer", ""),
        ("Bytes.make(0, 256)", "expected a Byte", ""),
        ("Bytes.make(16777217)", "16777216 bytes", ""),
        ("Bytes.from_list([1, 2.0])", "expected a Byte", ""),
        ("Bytes.from_list(1)", "expected a list", ""),
        ("Bytes.copy(1)", "expected a byte string", ""),
        ("Bytes.make(1).set(1, 0)", "index out of range", ""),
        ("Bytes.set(Bytes.make(1), 0, -1)", "expected a Byte", ""),
        (
            "#\"a\".set(0, print(\"effect\"))",
            "immutable byte string",
            "effect",
        ),
        (
            "Bytes.make(print(\"one\"), print(\"two\"), print(\"three\"))",
            "expected 1 to 2 arguments",
            "onetwothree",
        ),
        (
            "Bytes.make(1).copy(print(\"effect\"))",
            "expected 0 arguments",
            "effect",
        ),
        (
            "Function.map(Bytes.set, [], [])",
            "accepting 2 arguments",
            "",
        ),
        (
            "def x :: ImmutableBytes = Bytes.make(1)\nprint(\"after\")",
            "annotation check failed",
            "",
        ),
    ] {
        let (_temp, binary) = native(source);
        let result = Command::new(binary)
            .env("PATH", "/no-compilers-or-runtimes")
            .output()
            .unwrap();
        assert!(!result.status.success(), "{source}");
        assert_eq!(result.stdout, output.as_bytes());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{source}: {error}");
        assert!(error.contains("case.rhm:"), "{source}: {error}");
        assert!(!error.contains("panicked"), "{source}: {error}");
    }
}

#[test]
fn native_mutable_bytes_print_raw_binary_and_readable_nested_values() {
    let (_temp, binary) = native(
        r##"def bytes = Bytes.make(2)
bytes.set(1, 255)
print(bytes)
println([bytes])
"##,
    );
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"\0\xff[#\"\\000\\377\".copy()]\n");
    assert!(result.stderr.is_empty());
}
