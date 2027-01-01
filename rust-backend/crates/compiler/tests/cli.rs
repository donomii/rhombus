use rhombus_rust_compiler::build::Temp;
use std::{fs, process::Command};

#[test]
fn check_and_emission_handle_paths_with_spaces_and_report_invalid_sources() {
    let temp = Temp::new().unwrap();
    let file = temp.0.join("source with spaces é.rhm");
    fs::write(&file, "#lang rhombus\nprintln(\"hello\")\n").unwrap();
    let check = Command::new(env!("CARGO_BIN_EXE_rhombusc"))
        .arg("check")
        .arg(&file)
        .output()
        .unwrap();
    assert!(check.status.success());
    assert!(check.stdout.is_empty());
    assert!(check.stderr.is_empty());
    let directory = temp.0.join("exported project");
    let emit = Command::new(env!("CARGO_BIN_EXE_rhombusc"))
        .arg("emit-project")
        .arg(&file)
        .arg("-o")
        .arg(&directory)
        .output()
        .unwrap();
    assert!(
        emit.status.success(),
        "{}",
        String::from_utf8_lossy(&emit.stderr)
    );
    assert!(directory.join("Cargo.lock").exists());
    assert!(directory.join("runtime/src/number.rs").exists());
    assert!(directory.join("runtime/src/string.rs").exists());
    assert!(directory.join("licenses/num-bigint-MIT.txt").exists());
    assert!(directory.join("runtime/src/numeric_data.rs").exists());
    assert!(directory.join("runtime/src/grapheme_data.rs").exists());
    assert!(directory.join("runtime/src/fold_data.rs").exists());
    assert!(directory.join("runtime/src/letter_data.rs").exists());
    for name in [
        "Unicode-3.0.txt",
        "unicode-general-category-APACHE.txt",
        "unicode-case-mapping-APACHE.txt",
        "unicode-normalization-MIT.txt",
        "unicode-normalization-COPYRIGHT.txt",
        "tinyvec-MIT.txt",
        "unicode-segmentation-MIT.txt",
        "unicode-segmentation-COPYRIGHT.txt",
    ] {
        assert!(
            directory.join("licenses").join(name).exists(),
            "missing {name}"
        );
    }
    fs::write(&file, "#lang rhombus\nimport rhombus/date\n").unwrap();
    let check = Command::new(env!("CARGO_BIN_EXE_rhombusc"))
        .arg("check")
        .arg(&file)
        .output()
        .unwrap();
    assert!(!check.status.success());
    let error = String::from_utf8_lossy(&check.stderr);
    assert!(
        error.contains("expected a quoted local .rhm file path"),
        "{error}"
    );
}

#[test]
fn check_visits_imports_and_reports_the_dependency_filename() {
    let temp = Temp::new().unwrap();
    let entry = temp.0.join("entry.rhm");
    fs::write(
        &entry,
        "import \"dependency.rhm\"\nprintln(dependency.value)",
    )
    .unwrap();
    let dependency = temp.0.join("dependency.rhm");
    fs::write(&dependency, "def value = missing\nexport value").unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_rhombusc"))
        .arg("check")
        .arg(&entry)
        .output()
        .unwrap();
    assert!(!result.status.success());
    let error = String::from_utf8_lossy(&result.stderr);
    assert!(
        error.contains("dependency.rhm:1:13: error: unbound identifier missing"),
        "{error}"
    );
    fs::write(&dependency, "def value = 42\nexport value").unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_rhombusc"))
        .arg("check")
        .arg(&entry)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
fn check_and_build_reject_missing_exports_without_starting_a_native_build() {
    let temp = Temp::new().unwrap();
    fs::write(temp.0.join("lib.rhm"), "def hidden = 42").unwrap();
    let entry = temp.0.join("main.rhm");
    fs::write(
        &entry,
        "import \"lib.rhm\"\nprint(\"never executed\")\nif #false | lib.hidden | 0",
    )
    .unwrap();
    let output = temp.0.join("never-created");
    for command in ["check", "build", "emit-project", "run"] {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_rhombusc"));
        cmd.arg(command).arg(&entry).env("CARGO", "/no-such-cargo");
        if matches!(command, "build" | "emit-project") {
            cmd.arg("-o").arg(&output);
        }
        let result = cmd.output().unwrap();
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(
            error.contains("main.rhm:3:13: error: module does not export hidden"),
            "{command}: {error}"
        );
        assert!(!output.exists());
    }
}

fn run_command(temp: &Temp) -> Command {
    let scratch = temp.0.join("native temporary files é");
    fs::create_dir_all(&scratch).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_rhombusc"));
    command
        .arg("run")
        .current_dir(&temp.0)
        .env("TMPDIR", &scratch)
        .env("TEMP", &scratch)
        .env("TMP", &scratch);
    command
}

fn assert_run_cleaned_up(temp: &Temp) {
    assert_eq!(
        fs::read_dir(temp.0.join("native temporary files é"))
            .unwrap()
            .count(),
        0,
        "temporary native builds/executables were left behind"
    );
}

#[test]
fn run_executes_native_imports_from_relative_paths_with_spaces_and_cleans_up() {
    let temp = Temp::new().unwrap();
    let source = temp.0.join("source files é");
    fs::create_dir(&source).unwrap();
    fs::write(
        source.join("value é.rhm"),
        "#lang rhombus\ndef value = [1, 2]\nexport value\n",
    )
    .unwrap();
    fs::write(
        source.join("main file.rhm"),
        "#lang rhombus\nimport \"value é.rhm\" as saved\ncheck saved.value matches [1, 2] ~is #true\nprintln(\"native run checks passed\")\n",
    )
    .unwrap();
    let keep = temp
        .0
        .join(format!("program{}", std::env::consts::EXE_SUFFIX));
    fs::write(&keep, "existing user output").unwrap();
    let result = run_command(&temp)
        .args(["source files é/main file.rhm", "--offline"])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"native run checks passed\n");
    assert!(result.stderr.is_empty());
    assert_eq!(fs::read_to_string(keep).unwrap(), "existing user output");
    assert_run_cleaned_up(&temp);
}

#[test]
fn run_propagates_native_errors_and_output_without_duplicate_diagnostics() {
    let temp = Temp::new().unwrap();
    fs::write(
        temp.0.join("failure.rhm"),
        "#lang rhombus\nprint(\"before\")\nerror(\"program failed\")\n",
    )
    .unwrap();
    let result = run_command(&temp)
        .args(["failure.rhm", "--offline"])
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(1));
    assert_eq!(result.stdout, b"before");
    let error = String::from_utf8_lossy(&result.stderr);
    assert!(error.contains("failure.rhm:3:1: program failed"), "{error}");
    assert_eq!(error.matches("program failed").count(), 1, "{error}");
    assert!(!error.contains("native compilation failed"), "{error}");
    assert_run_cleaned_up(&temp);
}

#[test]
fn run_validates_options_and_sources_before_starting_cargo() {
    let temp = Temp::new().unwrap();
    let file = temp.0.join("valid.rhm");
    fs::write(&file, "println(\"must not execute\")").unwrap();
    let keep = temp.0.join("existing");
    fs::write(&keep, "keep").unwrap();
    for (args, expected) in [
        (
            vec!["valid.rhm", "-o", "existing"],
            "run does not accept -o",
        ),
        (
            vec!["valid.rhm", "--unknown"],
            "unrecognized option --unknown",
        ),
        (vec!["valid.rhm", "--"], "unrecognized option --"),
        (
            vec!["valid.rhm", "extra.rhm"],
            "unrecognized option extra.rhm",
        ),
        (vec![], "expected a source file"),
        (vec!["missing.rhm", "--offline"], "missing.rhm"),
    ] {
        let result = run_command(&temp)
            .args(args)
            .env("CARGO", temp.0.join("no-such-cargo"))
            .output()
            .unwrap();
        assert_eq!(result.status.code(), Some(1));
        assert!(result.stdout.is_empty());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{error}");
        assert!(!error.contains("could not start Cargo"), "{error}");
        assert_run_cleaned_up(&temp);
    }
    fs::write(&file, "def value = unknown").unwrap();
    let result = run_command(&temp)
        .args(["valid.rhm", "--offline"])
        .env("CARGO", temp.0.join("no-such-cargo"))
        .output()
        .unwrap();
    let error = String::from_utf8_lossy(&result.stderr);
    assert!(
        error.contains("valid.rhm:1:13: error: unbound identifier unknown"),
        "{error}"
    );
    assert!(!result.status.success());
    assert!(result.stdout.is_empty());
    assert!(!error.contains("could not start Cargo"), "{error}");
    assert_eq!(fs::read_to_string(keep).unwrap(), "keep");
    assert_run_cleaned_up(&temp);
}

#[test]
fn run_cleans_up_when_the_toolchain_cannot_start_or_compile() {
    let temp = Temp::new().unwrap();
    fs::write(temp.0.join("main.rhm"), "println(\"must not execute\")").unwrap();
    for (variable, expected) in [
        ("CARGO", "could not start Cargo"),
        ("RUSTC", "native compilation failed"),
    ] {
        let result = run_command(&temp)
            .args(["main.rhm", "--offline"])
            .env(variable, temp.0.join("no-such-tool"))
            .output()
            .unwrap();
        assert_eq!(result.status.code(), Some(1));
        assert!(result.stdout.is_empty());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(expected), "{error}");
        assert_run_cleaned_up(&temp);
    }
}

#[test]
fn help_advertises_native_run_and_preserves_successful_output() {
    for args in [vec![], vec!["--help"], vec!["-h"]] {
        let result = Command::new(env!("CARGO_BIN_EXE_rhombusc"))
            .args(args)
            .output()
            .unwrap();
        assert!(result.status.success());
        assert!(result.stderr.is_empty());
        let help = String::from_utf8_lossy(&result.stdout);
        assert!(help.contains("rhombusc run FILE.rhm [--offline]"), "{help}");
        assert!(help.ends_with('\n'));
    }
}
