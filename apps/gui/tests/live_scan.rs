use std::process::Command;

#[test]
fn live_scan_updates_aggregate_into_the_tree() {
    let output = Command::new("node")
        .arg("tests/live-scan.test.cjs")
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output();
    match output {
        Ok(output) => assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        ),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            eprintln!("node unavailable; skipping live scan JS test")
        }
        Err(error) => panic!("cannot run node: {error}"),
    }
}
