//! Standalone Rust projects and native builds, using Cargo's normal toolchain.
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT: AtomicU64 = AtomicU64::new(0);

const MANIFEST: &str = "[package]\nname = \"rhombus-native-program\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n\n[dependencies]\nrhombus-rust-runtime = { path = \"runtime\" }\n";
const RUNTIME_MANIFEST: &str = "[package]\nname = \"rhombus-rust-runtime\"\nversion = \"0.1.0\"\nedition = \"2021\"\nlicense = \"MIT OR Apache-2.0\"\n\n[dependencies]\nnum-bigint = \"=0.4.6\"\nnum-rational = \"=0.4.2\"\nnum-traits = \"=0.2.19\"\nunicode-normalization = \"=0.1.25\"\nunicode-segmentation = \"=1.12.0\"\nunicode-general-category = \"=1.1.0\"\nunicode-case-mapping = \"=1.0.0\"\n";

/// The directory must not already exist. Embedding the runtime sources makes
/// both the compiler binary and exported projects independent of checkout paths.
pub fn export_project(directory: &Path, rust: &str) -> io::Result<()> {
    fs::create_dir(directory)?;
    fs::create_dir(directory.join("src"))?;
    fs::create_dir_all(directory.join("runtime/src"))?;
    fs::write(directory.join("Cargo.toml"), MANIFEST)?;
    fs::write(
        directory.join("Cargo.lock"),
        include_str!("../native.Cargo.lock"),
    )?;
    fs::write(
        directory.join("THIRD_PARTY.md"),
        include_str!("../../../THIRD_PARTY.md"),
    )?;
    fs::create_dir(directory.join("licenses"))?;
    for (name, text) in [
        (
            "Unicode-3.0.txt",
            include_str!("../../../licenses/Unicode-3.0.txt"),
        ),
        (
            "unicode-case-mapping-APACHE.txt",
            include_str!("../../../licenses/unicode-case-mapping-APACHE.txt"),
        ),
        (
            "unicode-general-category-APACHE.txt",
            include_str!("../../../licenses/unicode-general-category-APACHE.txt"),
        ),
        (
            "num-bigint-MIT.txt",
            include_str!("../../../licenses/num-bigint-MIT.txt"),
        ),
        (
            "num-rational-MIT.txt",
            include_str!("../../../licenses/num-rational-MIT.txt"),
        ),
        (
            "num-traits-MIT.txt",
            include_str!("../../../licenses/num-traits-MIT.txt"),
        ),
        (
            "num-integer-MIT.txt",
            include_str!("../../../licenses/num-integer-MIT.txt"),
        ),
        (
            "unicode-normalization-MIT.txt",
            include_str!("../../../licenses/unicode-normalization-MIT.txt"),
        ),
        (
            "unicode-normalization-COPYRIGHT.txt",
            include_str!("../../../licenses/unicode-normalization-COPYRIGHT.txt"),
        ),
        (
            "unicode-segmentation-MIT.txt",
            include_str!("../../../licenses/unicode-segmentation-MIT.txt"),
        ),
        (
            "unicode-segmentation-COPYRIGHT.txt",
            include_str!("../../../licenses/unicode-segmentation-COPYRIGHT.txt"),
        ),
        (
            "tinyvec-MIT.txt",
            include_str!("../../../licenses/tinyvec-MIT.txt"),
        ),
        (
            "autocfg-MIT.txt",
            include_str!("../../../licenses/autocfg-MIT.txt"),
        ),
    ] {
        fs::write(directory.join("licenses").join(name), text)?;
    }
    fs::write(directory.join("src/main.rs"), rust)?;
    fs::write(directory.join("runtime/Cargo.toml"), RUNTIME_MANIFEST)?;
    fs::write(
        directory.join("runtime/src/lib.rs"),
        include_str!("../../runtime/src/lib.rs"),
    )?;
    fs::write(
        directory.join("runtime/src/number.rs"),
        include_str!("../../runtime/src/number.rs"),
    )?;
    fs::write(
        directory.join("runtime/src/string.rs"),
        include_str!("../../runtime/src/string.rs"),
    )?;
    fs::write(
        directory.join("runtime/src/bytes.rs"),
        include_str!("../../runtime/src/bytes.rs"),
    )?;
    fs::write(
        directory.join("runtime/src/letter_data.rs"),
        include_str!("../../runtime/src/letter_data.rs"),
    )?;
    fs::write(
        directory.join("runtime/src/fold_data.rs"),
        include_str!("../../runtime/src/fold_data.rs"),
    )?;
    fs::write(
        directory.join("runtime/src/grapheme_data.rs"),
        include_str!("../../runtime/src/grapheme_data.rs"),
    )?;
    fs::write(
        directory.join("runtime/src/numeric_data.rs"),
        include_str!("../../runtime/src/numeric_data.rs"),
    )?;
    fs::write(
        directory.join("runtime/src/character.rs"),
        include_str!("../../runtime/src/character.rs"),
    )?;
    fs::write(
        directory.join("runtime/src/range.rs"),
        include_str!("../../runtime/src/range.rs"),
    )?;
    Ok(())
}

/// Build a native executable. Existing output files are preserved: callers must
/// choose a fresh path. Cargo is launched with arguments, never through a shell.
pub fn build(rust: &str, output: &Path, offline: bool) -> std::result::Result<(), String> {
    let output = if output.is_absolute() {
        output.to_owned()
    } else {
        std::env::current_dir()
            .map_err(|e| e.to_string())?
            .join(output)
    };
    if output.exists() {
        return Err(format!(
            "output already exists: {}; choose a new -o path",
            output.display()
        ));
    }
    let temp = Temp::new().map_err(|e| e.to_string())?;
    // Temp reserves a directory atomically; export_project reserves its child.
    let project = temp.0.join("program");
    export_project(&project, rust).map_err(|e| e.to_string())?;
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut command = Command::new(cargo);
    command
        .args([
            "build",
            "--release",
            "--quiet",
            "--locked",
            "--manifest-path",
        ])
        .arg(project.join("Cargo.toml"));
    if offline {
        command.arg("--offline");
    }
    // Use an explicit target directory so a caller's CARGO_TARGET_DIR cannot
    // change where the finished executable is expected.
    command.arg("--target-dir").arg(temp.0.join("target"));
    let result = command
        .output()
        .map_err(|e| format!("could not start Cargo: {e}"))?;
    if !result.status.success() {
        return Err(format!(
            "native compilation failed:\n{}",
            String::from_utf8_lossy(&result.stderr)
        ));
    }
    let binary = temp.0.join("target/release").join(format!(
        "rhombus-native-program{}",
        std::env::consts::EXE_SUFFIX
    ));
    let bytes = fs::read(&binary).map_err(|e| e.to_string())?;
    use io::Write;
    let mut destination = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&output)
        .map_err(|e| e.to_string())?;
    destination.write_all(&bytes).map_err(|e| e.to_string())?;
    fs::set_permissions(
        &output,
        fs::metadata(&binary)
            .map_err(|e| e.to_string())?
            .permissions(),
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub struct Temp(pub PathBuf);
impl Temp {
    pub fn new() -> io::Result<Self> {
        for _ in 0..100 {
            let path = std::env::temp_dir().join(format!(
                "rhombus-rust-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "could not reserve a build directory",
        ))
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
