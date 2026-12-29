//! Optional development oracle, never a compiler/runtime dependency.
use rhombus_rust_compiler::{build, emit_rust};
use std::{path::Path, process::Command};

#[test]
#[ignore = "set RHOMBUS_REFERENCE_RACKET to a Racket with the public Rhombus packages installed"]
fn native_output_matches_the_public_reference() {
    let racket =
        std::env::var_os("RHOMBUS_REFERENCE_RACKET").expect("RHOMBUS_REFERENCE_RACKET is required");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let temp = build::Temp::new().unwrap();
    for name in ["core", "factorial", "expressions"] {
        let source = root.join(format!("{name}.rhm"));
        let text = std::fs::read_to_string(&source).unwrap();
        let binary = temp
            .0
            .join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
        build::build(
            &emit_rust(&text, &source.to_string_lossy()).unwrap(),
            &binary,
            true,
        )
        .unwrap();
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
