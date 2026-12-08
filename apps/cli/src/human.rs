//! Human-readable terminal output.

use diskravel_core::Index;
use diskravel_report::human_bytes;
use diskravel_scanner::ScanResult;

pub fn print_scan(result: &ScanResult, top: usize) {
    println!();
    println!(
        "Scanned in {:.3}s{}",
        result.elapsed.as_secs_f64(),
        if result.cancelled {
            " (cancelled, partial result)"
        } else {
            ""
        }
    );
    println!(
        "Size: {} on disk ({} apparent)",
        human_bytes(result.index.total_size()),
        human_bytes(result.index.total_apparent_size())
    );
    println!(
        "Files: {}  Dirs: {}  Max depth: {}",
        result.index.total_files(),
        result.index.total_dirs(),
        result.index.max_depth()
    );
    if result.index.issue_count() > 0 || result.index.skipped_count() > 0 {
        println!(
            "Issues: {}  Skipped: {}",
            result.index.issue_count(),
            result.index.skipped_count()
        );
    }

    for &root in result.index.roots() {
        let Some(entry) = result.index.entry(root) else {
            continue;
        };
        println!(
            "\n{}  {}  ({} files)",
            result
                .index
                .path_of(root)
                .map(|path| path.display().to_string())
                .unwrap_or_default(),
            human_bytes(entry.size),
            entry.file_count
        );
        for &child in result.index.children(root).iter().take(10) {
            let Some(child) = result.index.entry(child) else {
                continue;
            };
            let marker = if child.skipped {
                " [skipped]"
            } else if child.is_dir() {
                "/"
            } else {
                ""
            };
            println!(
                "  {:>10}  {:>10}  {}{}",
                human_bytes(child.size),
                format!("{} f", child.file_count),
                child.name_lossy(),
                marker
            );
        }
    }

    if top > 0 {
        println!();
        print_top(&result.index, top);
    }
}

pub fn print_top(index: &Index, limit: usize) {
    let mut files: Vec<(u64, String)> = index
        .iter()
        .filter(|(_, entry)| entry.kind.is_file() && entry.size > 0)
        .map(|(id, entry)| {
            (
                entry.size,
                index
                    .path_of(id)
                    .map(|path| path.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            )
        })
        .collect();
    files.sort_unstable_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    files.truncate(limit);

    if files.is_empty() {
        println!("No files found.");
        return;
    }

    println!("Top {} files:", files.len());
    for (rank, (size, path)) in files.iter().enumerate() {
        println!("{:>6}  {:>12}  {}", rank + 1, human_bytes(*size), path);
    }
}
