use std::{
    ffi::OsStr,
    fs,
    path::PathBuf,
    process::{Command, Output},
    sync::atomic::{AtomicU64, Ordering},
};
static NEXT: AtomicU64 = AtomicU64::new(0);
struct Inputs(PathBuf);
impl Inputs {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "alkahest-verify-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn write(&self, name: &str, text: &str) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, text).unwrap();
        path
    }
}
impl Drop for Inputs {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}
fn run(args: &[&OsStr]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_alkahest-verify"))
        .args(args)
        .output()
        .unwrap()
}
fn compare(old: &str, new: &str, format: &str) -> Output {
    let files = Inputs::new();
    let old = files.write("old.rs", old);
    let new = files.write("new.rs", new);
    run(&[
        OsStr::new("check"),
        old.as_os_str(),
        new.as_os_str(),
        OsStr::new("--format"),
        OsStr::new(format),
    ])
}
#[test]
fn source_inputs_pass_without_compiling_application() {
    let output = compare(
        "#[derive(Formula)] struct F{v:u8}",
        "#[derive(Formula)] struct F{v:u8}",
        "json",
    );
    assert!(output.status.success());
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["status"], "passed");
}
#[test]
fn published_edit_has_violation_exit() {
    let output = compare(
        "#[derive(Formula)] struct F{v:u8}",
        "#[derive(Formula)] struct F{v:u16}",
        "json",
    );
    assert_eq!(output.status.code(), Some(1));
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["status"], "failed");
    assert!(!json["violations"].as_array().unwrap().is_empty());
}
#[test]
fn unsupported_source_has_error_exit() {
    let output = compare(
        "#[derive(Formula)] struct F{v:u8}",
        "#[derive(Formula)] struct F{v:Unknown}",
        "json",
    );
    assert_eq!(output.status.code(), Some(2));
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["status"], "error");
}
#[test]
fn github_annotations_and_help() {
    let output = compare(
        "#[derive(Formula)] struct F{v:u8}",
        "#[derive(Formula)] struct F{v:u16}",
        "github",
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(
        String::from_utf8(output.stdout)
            .unwrap()
            .contains("::error title=Formula source check::")
    );
    let output = run(&[OsStr::new("--help")]);
    assert!(output.status.success());
    assert!(
        String::from_utf8(output.stdout)
            .unwrap()
            .contains("source files")
    );
}
