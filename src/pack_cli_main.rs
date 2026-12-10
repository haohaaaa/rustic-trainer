use std::collections::BTreeMap;
use std::path::Path;
use std::process::ExitCode;

use rustic_trainer::authoring::{self, PlanOptions};
use serde_json::{Value, json};

const HELP: &str = "RE4R Pack authoring CLI

Usage:
  re4r-pack init <directory> --id <id> [--name <name>] [--template <template>]
  re4r-pack validate <folder-or-zip> [--library <directory>]
  re4r-pack validate-library <directory>
  re4r-pack inspect <folder-or-zip>
  re4r-pack build <directory> <output.zip> [--library <directory>]
  re4r-pack plan <folder-or-zip> [--library <directory>] [--entry <id>]
              [--branch <id>] [--preset <id>] [--selection <json>]
              [--with <pack-id-or-entry>]...

Templates: resource, outfit, parts, patch, dependency, options
Results are JSON; failures return a nonzero exit code.";

fn run(args: Vec<String>) -> Result<Value, String> {
    let (command, rest) = args.split_first().ok_or("Missing command")?;
    let (count, allowed): (usize, &[&str]) = match command.as_str() {
        "init" => (1, &["--id", "--name", "--template"]),
        "validate" => (1, &["--library"]),
        "validate-library" | "inspect" => (1, &[]),
        "build" => (2, &["--library"]),
        "plan" => (
            1,
            &[
                "--library",
                "--entry",
                "--branch",
                "--preset",
                "--selection",
                "--with",
            ],
        ),
        _ => return Err(format!("Unknown command {command:?}; use --help.")),
    };
    let mut paths = Vec::new();
    let mut flags = BTreeMap::new();
    let mut with = Vec::new();
    let mut iter = rest.iter();
    while let Some(argument) = iter.next() {
        if argument.starts_with("--") {
            if !allowed.contains(&argument.as_str()) {
                return Err(format!("Unknown flag {argument:?} for {command}"));
            }
            let value = iter
                .next()
                .filter(|value| !value.starts_with("--"))
                .ok_or_else(|| format!("Missing value for {argument}"))?;
            if argument == "--with" {
                with.push(value.clone());
            } else if flags.insert(argument.as_str(), value.as_str()).is_some() {
                return Err(format!("Duplicate flag {argument:?}"));
            }
        } else {
            paths.push(Path::new(argument));
        }
    }
    if paths.len() != count {
        return Err(format!(
            "{command} requires {count} path argument(s); use --help."
        ));
    }
    let flag = |name: &str| flags.get(name).copied();
    let library = flag("--library").map(Path::new);
    match command.as_str() {
        "init" => authoring::init(
            paths[0],
            flag("--id").ok_or("--id is required")?,
            flag("--name"),
            flag("--template").unwrap_or("resource"),
        ),
        "validate" => authoring::validate(paths[0], library),
        "validate-library" => authoring::validate_library(paths[0]),
        "inspect" => authoring::inspect(paths[0]),
        "build" => authoring::build(paths[0], paths[1], library),
        "plan" => authoring::plan(
            paths[0],
            PlanOptions {
                library,
                entry: flag("--entry"),
                branch: flag("--branch"),
                preset: flag("--preset"),
                selection: flag("--selection"),
                with: &with,
            },
        ),
        _ => unreachable!(),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args
        .first()
        .is_some_and(|arg| arg == "--help" || arg == "-h")
        || args.is_empty()
    {
        println!("{HELP}");
        return ExitCode::SUCCESS;
    }
    if args == ["--version"] {
        println!("re4r-pack {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    match run(args) {
        Ok(result) => {
            println!(
                "{}",
                serde_json::to_string_pretty(&result).expect("JSON output")
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{}", json!({"error": error}));
            ExitCode::FAILURE
        }
    }
}
