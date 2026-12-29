use rhombus_rust_compiler::build;
use std::{
    env, fs,
    io::{self, Write},
    path::PathBuf,
    process,
};

const HELP: &str = "rhombusc: experimental Rust-native Rhombus compiler\n\n\
Usage:\n\
  rhombusc check FILE.rhm\n\
  rhombusc emit-rust FILE.rhm [-o FILE.rs]\n\
  rhombusc emit-project FILE.rhm -o NEW_DIRECTORY\n\
  rhombusc build FILE.rhm -o NEW_EXECUTABLE [--offline]\n\n\
Only the documented initial subset is implemented. Unsupported forms are errors.\n\
Native builds require Cargo/rustc and the public rust-num dependencies;\n\
compiled executables need neither Cargo nor Racket at execution time.\n";

fn main() {
    if let Err(error) = run() {
        eprint!("{error}");
        if !error.ends_with('\n') {
            eprintln!();
        }
        process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let mut args = env::args_os().skip(1);
    let Some(command) = args.next() else {
        print!("{HELP}");
        return Ok(());
    };
    if command == "--help" || command == "-h" {
        print!("{HELP}");
        return Ok(());
    }
    let command = command.to_str().ok_or("invalid command")?;
    if !matches!(command, "check" | "emit-rust" | "emit-project" | "build") {
        return Err(format!("unknown command {command}\n{HELP}"));
    }
    let file = PathBuf::from(args.next().ok_or("expected a source file")?);
    let mut output = None;
    let mut offline = false;
    while let Some(arg) = args.next() {
        if arg == "-o" {
            if output.is_some() {
                return Err("-o specified more than once".into());
            }
            output = Some(PathBuf::from(
                args.next().ok_or("expected a path after -o")?,
            ));
        } else if arg == "--offline" && command == "build" {
            offline = true;
        } else {
            return Err(format!("unrecognized option {}", arg.to_string_lossy()));
        }
    }
    if command == "check" && output.is_some() {
        return Err("check does not accept -o".into());
    }
    let source = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let filename = file.to_string_lossy();
    let program =
        rhombus_rust_frontend::check(&source).map_err(|e| e.render(&filename, &source))?;
    if command == "check" {
        return Ok(());
    }
    let rust = rhombus_rust_compiler::codegen::generate(&program, &filename);
    match command {
        "emit-rust" => match output {
            Some(path) => {
                let mut out = fs::OpenOptions::new()
                    .create_new(true)
                    .write(true)
                    .open(&path)
                    .map_err(|e| format!("{}: {e}", path.display()))?;
                out.write_all(rust.as_bytes()).map_err(|e| e.to_string())?;
            }
            None => io::stdout()
                .write_all(rust.as_bytes())
                .map_err(|e| e.to_string())?,
        },
        "emit-project" => build::export_project(
            &output.ok_or("emit-project requires -o NEW_DIRECTORY")?,
            &rust,
        )
        .map_err(|e| e.to_string())?,
        "build" => build::build(
            &rust,
            &output.ok_or("build requires -o NEW_EXECUTABLE")?,
            offline,
        )?,
        _ => unreachable!(),
    }
    Ok(())
}
