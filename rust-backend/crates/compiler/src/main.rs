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
  rhombusc build FILE.rhm -o NEW_EXECUTABLE [--offline]\n\
  rhombusc run FILE.rhm [--offline]\n\n\
Only the documented initial subset is implemented. Unsupported forms are errors.\n\
Native builds require Cargo/rustc and the public rust-num dependencies;\n\
compiled executables need neither Cargo nor Racket at execution time.\n";

fn main() {
    // run's temporary build/executable owners are dropped before exiting,
    // including when a native program returns a nonzero status.
    match run() {
        Ok(0) => {}
        Ok(code) => process::exit(code),
        Err(error) => {
            eprint!("{error}");
            if !error.ends_with('\n') {
                eprintln!();
            }
            process::exit(1);
        }
    }
}

fn run() -> Result<i32, String> {
    let mut args = env::args_os().skip(1);
    let Some(command) = args.next() else {
        print!("{HELP}");
        return Ok(0);
    };
    if command == "--help" || command == "-h" {
        print!("{HELP}");
        return Ok(0);
    }
    let command = command.to_str().ok_or("invalid command")?;
    if !matches!(
        command,
        "check" | "emit-rust" | "emit-project" | "build" | "run"
    ) {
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
        } else if arg == "--offline" && matches!(command, "build" | "run") {
            offline = true;
        } else {
            return Err(format!("unrecognized option {}", arg.to_string_lossy()));
        }
    }
    if matches!(command, "check" | "run") && output.is_some() {
        return Err(format!("{command} does not accept -o"));
    }
    let graph = rhombus_rust_compiler::modules::load(&file)?;
    if command == "check" {
        return Ok(0);
    }
    let rust = rhombus_rust_compiler::codegen::generate_graph(&graph);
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
        "run" => {
            let temp = build::Temp::new().map_err(|e| e.to_string())?;
            let binary = temp.0.join(format!("program{}", env::consts::EXE_SUFFIX));
            build::build(&rust, &binary, offline)?;
            let binary = fs::canonicalize(binary)
                .map_err(|e| format!("could not locate native executable: {e}"))?;
            // status inherits the caller's standard streams, environment and
            // working directory. Use an absolute executable path, not a shell.
            let status = process::Command::new(&binary)
                .status()
                .map_err(|e| format!("could not start native executable: {e}"))?;
            return status
                .code()
                .ok_or_else(|| format!("native program terminated: {status}"));
        }
        _ => unreachable!(),
    }
    Ok(0)
}
