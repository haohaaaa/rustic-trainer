#![cfg(all(feature = "pack-cli", target_os = "windows", target_arch = "x86_64"))]

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;

fn examples() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/packs"))
}

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_re4r-pack"))
        .args(args)
        .output()
        .unwrap()
}

fn success(args: &[&str]) -> Value {
    let output = run(args);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

fn failure(args: &[&str], expected: &str) {
    let output = run(args);
    assert!(!output.status.success());
    let diagnostic: Value = serde_json::from_slice(&output.stderr).unwrap();
    assert!(
        diagnostic["error"].as_str().unwrap().contains(expected),
        "{diagnostic}"
    );
}

fn text(path: &Path) -> &str {
    path.to_str().unwrap()
}

#[test]
fn official_templates_validate_and_resolve() {
    let library = text(examples());
    assert_eq!(success(&["validate-library", library])["count"], 6);
    let dependency = examples().join("dependency");
    failure(&["validate", text(&dependency)], "example-parts");
    let plan = success(&["plan", text(&dependency), "--library", library]);
    assert_eq!(plan["plans"][0]["parts"][0]["pack"], "example-parts");
    let patch = examples().join("patch");
    failure(&["plan", text(&patch)], "Multiple patch branches");
    let plan = success(&["plan", text(&patch), "--branch", "ada"]);
    assert_eq!(plan["plans"][0]["parts"][0]["id"], "hair");
    let options = examples().join("options");
    let plan = success(&["plan", text(&options), "--preset", "alternate"]);
    assert_eq!(
        plan["files"]["_example/options.tex.143221013"],
        "example-options:assets/alternate.txt"
    );
    failure(
        &[
            "plan",
            text(&options),
            "--selection",
            r#"{"color":"invalid"}"#,
        ],
        "Invalid single selection",
    );
}

#[test]
fn init_and_zip_round_trip_preserve_source_and_reject_existing_output() {
    let dir = tempfile::tempdir().unwrap();
    let pack = dir.path().join("pack");
    let zip = dir.path().join("pack.zip");
    success(&[
        "init",
        text(&pack),
        "--id",
        "new-pack",
        "--template",
        "options",
    ]);
    let before = fs::read(pack.join("pack.json")).unwrap();
    failure(&["init", text(&pack), "--id", "other"], "exists");
    success(&["build", text(&pack), text(&zip)]);
    assert_eq!(success(&["inspect", text(&zip)])["id"], "new-pack");
    assert_eq!(
        success(&["plan", text(&pack)]),
        success(&["plan", text(&zip)])
    );
    failure(&["build", text(&pack), text(&zip)], "new ZIP");
    assert_eq!(before, fs::read(pack.join("pack.json")).unwrap());
}

#[test]
fn library_conflict_duplicate_and_failed_build() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a");
    let b = dir.path().join("b");
    success(&["init", text(&a), "--id", "pack-a"]);
    success(&["init", text(&b), "--id", "pack-b"]);
    failure(
        &[
            "plan",
            text(&a),
            "--library",
            text(dir.path()),
            "--with",
            "pack-b",
        ],
        "Resource conflict",
    );
    let duplicate = dir.path().join("duplicate");
    success(&["init", text(&duplicate), "--id", "pack-b"]);
    failure(&["validate-library", text(dir.path())], "Duplicate pack id");
    fs::remove_file(a.join("assets/placeholder.txt")).unwrap();
    let zip = dir.path().join("failed.zip");
    assert!(!run(&["build", text(&a), text(&zip)]).status.success());
    assert!(!zip.exists());
}
