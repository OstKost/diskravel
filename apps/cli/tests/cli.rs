use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use tempfile::TempDir;

fn fixture() -> TempDir {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir_all(root.join("nested")).unwrap();
    fs::write(root.join("big.bin"), vec![0u8; 4096]).unwrap();
    fs::write(root.join("small.bin"), vec![0u8; 16]).unwrap();
    fs::write(root.join("nested").join("medium.txt"), vec![0u8; 1024]).unwrap();
    temp
}

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_diskravel"))
        .args(args)
        .output()
        .expect("run diskravel")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn path_arg(path: &Path) -> &str {
    path.to_str().unwrap()
}

#[test]
fn scan_prints_summary_and_top_files() {
    let temp = fixture();
    let output = run(&["scan", path_arg(temp.path()), "--quiet", "-n", "1"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("Scanned in"));
    assert!(text.contains("Files: 3"));
    assert!(text.contains("Top 1 files:"));
    let top_section = text.split("Top 1 files:").nth(1).unwrap();
    assert!(top_section.contains("big.bin"));
    assert!(!top_section.contains("small.bin"));
}

#[test]
fn scan_with_json_format_is_machine_readable() {
    let temp = fixture();
    let output = run(&["scan", path_arg(temp.path()), "--quiet", "--format", "json"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let value: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(value["totals"]["files"], 3);
    assert_eq!(value["roots"][0]["children"].as_array().unwrap().len(), 3);
}

#[test]
fn top_json_lists_largest_files_first() {
    let temp = fixture();
    let output = run(&["top", path_arg(temp.path()), "--quiet", "-n", "2", "--json"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let value: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    let files = value.as_array().unwrap();
    assert_eq!(files.len(), 2);
    assert!(files[0]["path"].as_str().unwrap().ends_with("big.bin"));
    assert_eq!(files[0]["size"], 4096);
}

#[test]
fn export_writes_inferred_format_from_extension() {
    let temp = fixture();
    let report = temp.path().join("report.md");
    let output = run(&[
        "export",
        path_arg(temp.path()),
        "--quiet",
        "--output",
        path_arg(&report),
    ]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = fs::read_to_string(&report).unwrap();
    assert!(text.contains("# Diskravel report"));
    assert!(text.contains("## Totals"));
    assert!(text.contains("```text"));
    assert!(stderr(&output).contains("wrote markdown report"));
}

#[test]
fn export_dry_run_does_not_create_a_file() {
    let temp = fixture();
    let report = temp.path().join("report.json");
    let output = run(&[
        "export",
        path_arg(temp.path()),
        "--quiet",
        "--format",
        "json",
        "--dry-run",
        "--output",
        path_arg(&report),
    ]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(!report.exists());
    assert!(stderr(&output).contains("dry run"));
    assert!(stderr(&output).contains("bytes"));
}

#[test]
fn export_csv_to_stdout_contains_header_and_rows() {
    let temp = fixture();
    let output = run(&[
        "export",
        path_arg(temp.path()),
        "--quiet",
        "--format",
        "csv",
    ]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    let mut lines = text.lines();
    assert!(lines.next().unwrap().starts_with("path,name,kind,size"));
    assert!(lines.count() >= 5); // root + nested + 3 files
}

#[test]
fn export_html_contains_escaped_document() {
    let temp = fixture();
    let output = run(&[
        "export",
        path_arg(temp.path()),
        "--quiet",
        "--format",
        "html",
    ]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.starts_with("<!doctype html>"));
    assert!(text.contains("<h2>Size map</h2>"));
}

#[test]
fn unknown_format_is_a_usage_error() {
    let temp = fixture();
    let output = run(&[
        "export",
        path_arg(temp.path()),
        "--quiet",
        "--format",
        "yaml",
    ]);
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn delete_dry_run_keeps_the_files_and_prints_a_plan() {
    let temp = fixture();
    let output = run(&[
        "delete",
        path_arg(temp.path()),
        "--dry-run",
        "--yes",
        "--journal",
        path_arg(&temp.path().join("journal.jsonl")),
    ]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(temp.path().exists());
    let text = stdout(&output);
    assert!(text.contains("Deletion plan (trash)"));
    assert!(text.contains("Total:"));
    assert!(stderr(&output).contains("dry run"));
    assert!(!temp.path().join("journal.jsonl").exists());
}

#[test]
fn delete_permanent_removes_a_file_and_writes_the_journal() {
    let temp = fixture();
    let target = temp.path().join("big.bin");
    let journal = temp.path().join("journal.jsonl");
    let output = run(&[
        "delete",
        path_arg(&target),
        "--permanent",
        "--yes",
        "--journal",
        path_arg(&journal),
        "--json",
    ]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(!target.exists());
    let value: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(value["results"][0]["status"], "deleted");
    let line = fs::read_to_string(&journal).unwrap();
    assert!(line.contains("\"mode\":\"permanent\""));
    assert!(line.contains("big.bin"));
}

#[test]
fn delete_without_yes_is_refused_for_non_interactive_input() {
    let temp = fixture();
    let target = temp.path().join("big.bin");
    let output = run(&["delete", path_arg(&target)]);
    assert!(!output.status.success());
    assert!(target.exists());
    assert!(stderr(&output).contains("--yes"));
}

#[cfg(unix)]
#[test]
fn system_directories_are_blocked() {
    let output = run(&["delete", "/usr", "--yes", "--dry-run"]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("blocklist"));
}

#[cfg(windows)]
#[test]
fn system_directories_are_blocked() {
    let output = run(&["delete", r"C:\Windows", "--yes", "--dry-run"]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("blocklist"));
}

#[test]
fn multiple_paths_are_scanned_together() {
    let first = fixture();
    let second = fixture();
    let output = run(&[
        "scan",
        path_arg(first.path()),
        path_arg(second.path()),
        "--quiet",
        "-n",
        "0",
    ]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("Files: 6"));
    assert_eq!(text.matches("(3 files)").count(), 2);
}
