//! Measures elapsed time to the first streamed child and to scan completion.

use std::path::PathBuf;
use std::time::Instant;

use diskravel_scanner::{spawn_scan_live, LiveEvent, ScanOptions};
use tokio_util::sync::CancellationToken;

#[tokio::main]
async fn main() {
    let Some(path) = std::env::args_os().nth(1) else {
        eprintln!("usage: live_latency <path>");
        std::process::exit(2);
    };

    let started = Instant::now();
    let (session, mut batches) = spawn_scan_live(
        [PathBuf::from(path)],
        ScanOptions::default(),
        CancellationToken::new(),
    );
    let mut first_child = None;
    while let Some(batch) = batches.recv().await {
        if first_child.is_none()
            && batch
                .iter()
                .any(|event| matches!(event, LiveEvent::Entry { root: false, .. }))
        {
            first_child = Some(started.elapsed());
        }
    }
    let result = session.wait().await;
    println!("first streamed child: {first_child:?}");
    println!(
        "finished in {:?}: {} files, {} issues",
        started.elapsed(),
        result.index.total_files(),
        result.index.issue_count(),
    );
}
