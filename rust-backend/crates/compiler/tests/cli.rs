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
    for command in ["check", "build", "emit-project"] {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_rhombusc"));
        cmd.arg(command).arg(&entry).env("CARGO", "/no-such-cargo");
        if command != "check" {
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
