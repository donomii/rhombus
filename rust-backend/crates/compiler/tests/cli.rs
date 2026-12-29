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
        error.contains(":2:1: error: import is not implemented"),
        "{error}"
    );
}
