//! Manual scan demo with live progress.
//!
//! ```text
//! cargo run -p diskravel-scanner --example scan -- /path/to/scan
//! cargo run -p diskravel-scanner --example scan -- ~/Projects --follow --no-hidden
//! ```
//!
//! Options: `--follow`, `--cross-fs`, `--no-hidden`, `--max-depth N`,
//! `--workers N`, `--total-bytes N`.

use std::path::PathBuf;
use std::time::Duration;

use diskravel_scanner::{spawn_scan, ProgressSnapshot, ScanOptions, ScanResult};

#[tokio::main]
async fn main() {
    let mut args = std::env::args().skip(1);
    let Some(target) = args.next() else {
        eprintln!("usage: scan <path> [--follow] [--cross-fs] [--no-hidden] [--max-depth N]");
        std::process::exit(2);
    };

    let mut options = ScanOptions {
        progress_interval: Duration::from_millis(200),
        ..ScanOptions::default()
    };
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--follow" => options.follow_symlinks = true,
            "--cross-fs" => options.cross_filesystems = true,
            "--no-hidden" => options.include_hidden = false,
            "--max-depth" => {
                options.max_depth = args.next().and_then(|value| value.parse().ok());
            }
            "--workers" => {
                if let Some(value) = args.next().and_then(|value| value.parse().ok()) {
                    options.workers = value;
                }
            }
            "--total-bytes" => {
                options.total_bytes = args.next().and_then(|value| value.parse().ok());
            }
            other => {
                eprintln!("unknown option: {other}");
                std::process::exit(2);
            }
        }
    }

    let target = PathBuf::from(target);
    println!("scanning {}", target.display());

    let session = spawn_scan([target], options);
    let mut progress = session.progress();
    let printer = tokio::spawn(async move {
        loop {
            let snapshot = progress.snapshot();
            print_progress(&snapshot);
            if snapshot.finished {
                break;
            }
            if progress.changed().await.is_err() {
                break;
            }
        }
    });

    let result = session.wait().await;
    let _ = printer.await;
    print_result(&result);
}

fn print_progress(snapshot: &ProgressSnapshot) {
    let eta = snapshot
        .eta
        .map(|eta| format!(" eta={}s", eta.as_secs()))
        .unwrap_or_default();
    let current = snapshot
        .current_path
        .as_ref()
        .map(|path| format!(" {}", path.display()))
        .unwrap_or_default();
    eprintln!(
        "[{:>6.1}s] files={} dirs={} bytes={} speed={:.0}/s{} {}",
        snapshot.elapsed.as_secs_f64(),
        snapshot.files_scanned,
        snapshot.dirs_scanned,
        format_bytes(snapshot.bytes_scanned),
        snapshot.files_per_second,
        eta,
        current,
    );
}

fn print_result(result: &ScanResult) {
    println!(
        "\nfinished in {:.3}s{}",
        result.elapsed.as_secs_f64(),
        if result.cancelled {
            " (cancelled, partial result)"
        } else {
            ""
        }
    );
    println!(
        "files: {}  dirs: {}  size: {}  apparent: {}  issues: {}",
        result.index.total_files(),
        result.index.total_dirs(),
        format_bytes(result.index.total_size()),
        format_bytes(result.index.total_apparent_size()),
        result.index.issue_count(),
    );

    for &root in result.index.roots() {
        let entry = result.index.entry(root).unwrap();
        println!(
            "\n{}  {}  ({} files)",
            result
                .index
                .path_of(root)
                .map(|path| path.display().to_string())
                .unwrap_or_default(),
            format_bytes(entry.size),
            entry.file_count,
        );
        for &child in result.index.children(root).iter().take(20) {
            let child = result.index.entry(child).unwrap();
            let marker = if child.skipped { " [skipped]" } else { "" };
            println!(
                "  {:>10}  {:>10}  {}{}",
                format_bytes(child.size),
                format!("{} f", child.file_count),
                child.name_lossy(),
                marker,
            );
        }
    }
}

fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 6] = ["B", "KiB", "MiB", "GiB", "TiB", "PiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}
