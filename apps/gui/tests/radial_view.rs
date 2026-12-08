//! Radial-view regression tests. The geometry itself lives in `dist/radial.js`
//! and is exercised by a Node test suite; this wrapper makes `cargo test`
//! cover it when Node is available (CI runners ship Node).

use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn gui_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn radial_geometry_suite_passes() {
    let output = Command::new("node")
        .args(["--test", "tests/radial-layout.test.cjs"])
        .current_dir(gui_dir())
        .output();

    match output {
        Ok(output) => {
            assert!(
                output.status.success(),
                "radial layout tests failed\nstdout:\n{}\nstderr:\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(
                stdout.contains("pass 8"),
                "expected all radial tests to run: {stdout}"
            );
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            eprintln!("node is not installed; skipping the radial JS suite");
        }
        Err(error) => panic!("cannot run node: {error}"),
    }
}

#[test]
fn radial_view_is_wired_into_the_shell() {
    let dist = gui_dir().join("dist");
    let html = fs::read_to_string(dist.join("index.html")).expect("dist/index.html");
    let main = fs::read_to_string(dist.join("main.js")).expect("dist/main.js");
    let radial = fs::read_to_string(dist.join("radial.js")).expect("dist/radial.js");

    assert_eq!(html.matches("data-view-choice=").count(), 4);
    assert!(html.contains("<script src=\"radial.js\"></script>"));
    assert!(main.contains("layoutSunburst"));
    assert!(main.contains("layoutDots"));
    assert!(main.contains("renderTileBoard"));
    assert!(main.contains("case \"v\":"));
    assert!(radial.contains("function layoutSunburst"));
    assert!(radial.contains("function layoutDots"));
    assert!(radial.contains("function sectorAt"));
}
