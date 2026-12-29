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
