//! Demonstrates cancellation with partial results.
//!
//! ```text
//! cargo run -p diskravel-scanner --example cancel -- /path/to/scan
//! ```
//!
//! The scan runs for `--delay-ms` (default 100) and is then stopped. The
//! printed result contains everything collected before the request, which is
//! what a GUI "Stop" button would show.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use diskravel_scanner::{spawn_scan, ScanOptions};

#[tokio::main]
async fn main() {
    let mut args = std::env::args().skip(1);
    let Some(target) = args.next() else {
        eprintln!("usage: cancel <path> [--delay-ms N]");
        std::process::exit(2);
    };
    let mut delay = Duration::from_millis(100);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--delay-ms" => {
                if let Some(value) = args.next().and_then(|value| value.parse().ok()) {
                    delay = Duration::from_millis(value);
                }
            }
            other => {
                eprintln!("unknown option: {other}");
                std::process::exit(2);
            }
        }
    }

    let session = spawn_scan(
        [PathBuf::from(target)],
        ScanOptions {
            progress_interval: Duration::from_millis(10),
            ..ScanOptions::default()
        },
    );
    println!("scanning; will stop after {delay:?}");

    tokio::time::sleep(delay).await;
    let requested = Instant::now();
    session.cancel();
    let result = session.wait().await;
    let latency = requested.elapsed();

    println!("cancel latency: {latency:?}");
    println!(
        "partial: {} files, {} dirs, {} bytes, {} issues, cancelled={}",
        result.index.total_files(),
        result.index.total_dirs(),
        result.index.total_size(),
        result.index.issue_count(),
        result.cancelled,
    );
}
