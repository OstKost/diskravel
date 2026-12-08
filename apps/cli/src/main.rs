//! `diskravel` command-line interface.
//!
//! ```text
//! diskravel scan ~/Projects
//! diskravel top ~/Projects --limit 10
//! diskravel export ~/Projects --format json --output report.json
//! diskravel cleanup ~/Projects --profile developer
//! diskravel snapshot save ~/Projects --output before.json
//! diskravel snapshot diff before.json after.json
//! ```

mod human;

use std::io::{IsTerminal, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use clap::{Args, Parser, Subcommand, ValueEnum};
use diskravel_cleanup::{
    CleanupOptions, CleanupReport, Profile, Snapshot, SnapshotDiff, SnapshotOptions,
};
use diskravel_delete::{
    execute as execute_delete, DeleteMode, DeletePlan, DeleteRequest, PERMANENT_PHRASE,
};
use diskravel_report::{export, human_bytes, Format, Report, ReportOptions};
use diskravel_scanner::{spawn_scan, ProgressSnapshot, ScanOptions, ScanResult};
use tokio::runtime::Runtime;

#[derive(Parser, Debug)]
#[command(
    name = "diskravel",
    version,
    about = "Analyze disk usage without risking your data",
    arg_required_else_help = true
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Scan one or more paths and print a summary
    Scan(ScanArgs),
    /// Show the largest files from a scan
    Top(TopArgs),
    /// Export a scan report as JSON, CSV, Markdown or HTML
    Export(ExportArgs),
    /// Move paths to the OS trash, or delete them permanently with --permanent
    Delete(DeleteArgs),
    /// Find regenerable build artifacts, caches, downloads and media
    Cleanup(CleanupArgs),
    /// Save a disk snapshot or compare two snapshots
    Snapshot(SnapshotArgs),
}

#[derive(Args, Debug)]
struct DeleteArgs {
    /// Paths to delete
    #[arg(value_name = "PATH", required = true)]
    paths: Vec<PathBuf>,

    /// Delete irreversibly instead of moving to the trash
    #[arg(long)]
    permanent: bool,

    /// Show the plan without touching anything
    #[arg(long)]
    dry_run: bool,

    /// Skip the interactive "y/N" confirmation
    #[arg(long)]
    yes: bool,

    /// Typed phrase for large permanent deletions
    #[arg(long, value_name = "PHRASE")]
    confirm: Option<String>,

    /// Append the operation to FILE
    #[arg(long, value_name = "FILE")]
    journal: Option<PathBuf>,

    /// Print the plan or outcome as JSON
    #[arg(long)]
    json: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
enum ProfileArg {
    Developer,
    Downloads,
    Media,
    #[value(name = "system-safe")]
    SystemSafe,
    All,
}

impl ProfileArg {
    fn profiles(self) -> Option<Vec<Profile>> {
        match self {
            Self::Developer => Some(vec![Profile::Developer]),
            Self::Downloads => Some(vec![Profile::Downloads]),
            Self::Media => Some(vec![Profile::Media]),
            Self::SystemSafe => Some(vec![Profile::SystemSafe]),
            Self::All => None,
        }
    }
}

#[derive(Args, Debug)]
struct CleanupArgs {
    #[command(flatten)]
    source: SourceArgs,

    /// Cleanup profile to apply
    #[arg(long, value_enum, default_value = "developer")]
    profile: ProfileArg,

    /// Ignore candidates smaller than BYTES
    #[arg(long, value_name = "BYTES", default_value_t = 0)]
    min_size: u64,

    /// Only show entries not modified for DAYS
    #[arg(long, value_name = "DAYS")]
    older_than: Option<u32>,

    /// Maximum number of rows in the human-readable preview
    #[arg(long, value_name = "N", default_value_t = 50)]
    limit: usize,

    /// Print the cleanup report as JSON
    #[arg(long)]
    json: bool,

    /// Move the reported candidates to the trash (or permanent with --permanent)
    #[arg(long)]
    delete: bool,

    /// Use permanent deletion; requires --delete
    #[arg(long)]
    permanent: bool,

    /// Skip the interactive "y/N" confirmation
    #[arg(long)]
    yes: bool,

    /// Typed phrase for large permanent deletions
    #[arg(long, value_name = "PHRASE")]
    confirm: Option<String>,

    /// Append the deletion to FILE
    #[arg(long, value_name = "FILE")]
    journal: Option<PathBuf>,
}

#[derive(Args, Debug)]
struct SnapshotArgs {
    #[command(subcommand)]
    action: SnapshotAction,
}

#[derive(Subcommand, Debug)]
enum SnapshotAction {
    /// Scan paths and write a snapshot JSON file
    Save(SnapshotSaveArgs),
    /// Compare two snapshots
    Diff(SnapshotDiffArgs),
}

#[derive(Args, Debug)]
struct SnapshotSaveArgs {
    #[command(flatten)]
    source: SourceArgs,

    /// Write to FILE instead of stdout
    #[arg(short, long, value_name = "FILE")]
    output: Option<PathBuf>,

    /// Store directory sizes only; skip files and symlinks
    #[arg(long)]
    dirs_only: bool,
}

#[derive(Args, Debug)]
struct SnapshotDiffArgs {
    /// Older snapshot
    #[arg(value_name = "BEFORE")]
    before: PathBuf,

    /// Newer snapshot
    #[arg(value_name = "AFTER")]
    after: PathBuf,

    /// Print the diff as JSON
    #[arg(long)]
    json: bool,

    /// Maximum number of rows in the human-readable output
    #[arg(long, value_name = "N", default_value_t = 50)]
    limit: usize,

    /// Hide changes smaller than BYTES in the human-readable output
    #[arg(long, value_name = "BYTES", default_value_t = 0)]
    min_delta: u64,
}

#[derive(Args, Debug, Clone)]
struct SourceArgs {
    /// Paths to scan
    #[arg(value_name = "PATH", required = true)]
    paths: Vec<PathBuf>,

    /// Follow symlinks and Windows reparse points
    #[arg(long = "follow")]
    follow_symlinks: bool,

    /// Descend into mounts on another filesystem
    #[arg(long = "cross-fs")]
    cross_filesystems: bool,

    /// Skip dotfiles and Windows hidden entries
    #[arg(long = "no-hidden")]
    no_hidden: bool,

    /// Stop descending after N levels (a root is level 0)
    #[arg(long, value_name = "N")]
    max_depth: Option<u32>,

    /// Number of directory reads in flight (0 = automatic)
    #[arg(long, value_name = "N")]
    workers: Option<usize>,

    /// Known total size in bytes, used for progress ETA
    #[arg(long, value_name = "BYTES")]
    total_bytes: Option<u64>,

    /// Do not print live progress to stderr
    #[arg(long)]
    quiet: bool,
}

#[derive(Args, Debug)]
struct ScanArgs {
    #[command(flatten)]
    source: SourceArgs,

    /// Number of largest files to list
    #[arg(short = 'n', long, value_name = "N", default_value_t = 20)]
    top: usize,

    /// Print a machine-readable report instead of the human summary
    #[arg(long, value_enum)]
    format: Option<OutputFormat>,
}

#[derive(Args, Debug)]
struct TopArgs {
    #[command(flatten)]
    source: SourceArgs,

    /// Number of files to list
    #[arg(short = 'n', long, value_name = "N", default_value_t = 20)]
    limit: usize,

    /// Print the list as JSON
    #[arg(long)]
    json: bool,
}

#[derive(Args, Debug)]
struct ExportArgs {
    #[command(flatten)]
    source: SourceArgs,

    /// Output format; inferred from the file extension when omitted
    #[arg(short, long, value_enum)]
    format: Option<OutputFormat>,

    /// Write to FILE instead of stdout
    #[arg(short, long, value_name = "FILE")]
    output: Option<PathBuf>,

    /// Number of largest files to include
    #[arg(short = 'n', long, value_name = "N", default_value_t = 20)]
    top: usize,

    /// Build the report and report its size without writing anything
    #[arg(long)]
    dry_run: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
enum OutputFormat {
    Json,
    Csv,
    Markdown,
    Html,
}

impl From<OutputFormat> for Format {
    fn from(format: OutputFormat) -> Self {
        match format {
            OutputFormat::Json => Self::Json,
            OutputFormat::Csv => Self::Csv,
            OutputFormat::Markdown => Self::Markdown,
            OutputFormat::Html => Self::Html,
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let runtime = match Runtime::new() {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("error: failed to start async runtime: {error}");
            return ExitCode::FAILURE;
        }
    };

    match runtime.block_on(run(cli)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error:#}");
            ExitCode::FAILURE
        }
    }
}

async fn run(cli: Cli) -> Result<()> {
    match cli.command {
        Command::Scan(args) => scan(args).await,
        Command::Top(args) => top(args).await,
        Command::Export(args) => export_report(args).await,
        Command::Delete(args) => delete(args),
        Command::Cleanup(args) => cleanup(args).await,
        Command::Snapshot(args) => snapshot(args).await,
    }
}

fn delete(args: DeleteArgs) -> Result<()> {
    let mode = if args.permanent {
        DeleteMode::Permanent
    } else {
        DeleteMode::Trash
    };
    let plan = DeletePlan::build(&args.paths, mode);

    if args.json && (args.dry_run || !plan.executable) {
        println!(
            "{}",
            serde_json::to_string_pretty(&plan).context("failed to serialize the deletion plan")?
        );
    } else if !args.json {
        print_delete_plan(&plan);
    }

    if plan.blocked > 0 {
        bail!(
            "refusing to delete: {} target(s) match the system-path blocklist",
            plan.blocked
        );
    }
    if !plan.executable {
        bail!("nothing to delete: every target is missing");
    }

    if args.dry_run {
        if !args.json {
            eprintln!("dry run: nothing was moved or removed");
        }
        return Ok(());
    }

    run_plan(&plan, args.yes, args.confirm, args.journal, args.json)
}

/// Confirms, executes and prints a deletion plan. Used by `delete` and
/// `cleanup --delete`.
fn run_plan(
    plan: &DeletePlan,
    yes: bool,
    confirm: Option<String>,
    journal: Option<PathBuf>,
    json: bool,
) -> Result<()> {
    if !yes {
        confirm_delete(plan)?;
    }
    let phrase = if plan.requires_phrase {
        Some(resolve_phrase(confirm)?)
    } else {
        confirm
    };

    let outcome = execute_delete(
        plan,
        &DeleteRequest {
            dry_run: false,
            confirmation: phrase,
            journal,
        },
    )
    .context("deletion was refused by a safety gate")?;

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&outcome)
                .context("failed to serialize the deletion outcome")?
        );
    } else {
        print_delete_outcome(&outcome);
    }

    if let Some(error) = &outcome.journal_error {
        eprintln!("warning: could not write the deletion journal: {error}");
    }
    if outcome.failures() > 0 {
        bail!("{} target(s) failed", outcome.failures());
    }
    Ok(())
}

async fn cleanup(args: CleanupArgs) -> Result<()> {
    if args.permanent && !args.delete {
        bail!("--permanent requires --delete");
    }
    let result = execute(&args.source).await?;
    let report = CleanupReport::from_index(
        &result.index,
        &args.source.paths,
        CleanupOptions {
            profiles: args.profile.profiles(),
            min_size: args.min_size,
            older_than_days: args.older_than,
            include_protected: true,
        },
    );

    if !args.delete {
        if args.json {
            println!(
                "{}",
                serde_json::to_string_pretty(&report)
                    .context("failed to serialize the cleanup report")?
            );
        } else {
            print_cleanup(&report, args.limit);
        }
        if report.deletable_paths().is_empty() {
            eprintln!("no deletable cleanup candidates");
        } else {
            eprintln!(
                "preview only: re-run with --delete to move {} candidate(s) to the trash",
                report.deletable_paths().len()
            );
        }
        return Ok(());
    }

    if !args.json {
        print_cleanup(&report, args.limit);
    }
    let paths = report.deletable_paths();
    if paths.is_empty() {
        bail!("nothing to delete: no unprotected cleanup candidates");
    }

    let mode = if args.permanent {
        DeleteMode::Permanent
    } else {
        DeleteMode::Trash
    };
    let plan = DeletePlan::build(paths.iter().map(PathBuf::from), mode);
    if !args.json {
        print_delete_plan(&plan);
    }
    if plan.blocked > 0 {
        bail!(
            "refusing to delete: {} target(s) match the system-path blocklist",
            plan.blocked
        );
    }
    if !plan.executable {
        bail!("nothing to delete: every target is missing");
    }

    run_plan(&plan, args.yes, args.confirm, args.journal, args.json)
}

fn print_cleanup(report: &CleanupReport, limit: usize) {
    let profiles = report
        .profiles
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    println!(
        "Cleanup preview · {profiles} · {} candidate(s)",
        report.totals.candidates
    );
    println!(
        "Cleanable: {} · {} files · {} dirs",
        human_bytes(report.totals.cleanable_size),
        report.totals.files,
        report.totals.dirs
    );
    if report.totals.protected > 0 {
        println!(
            "Protected by the delete gates: {} ({} bytes)",
            report.totals.protected, report.totals.protected_size
        );
    }
    if report.candidates.is_empty() {
        println!("No cleanup candidates match the current filters.");
        return;
    }

    println!();
    for candidate in report.candidates.iter().take(limit) {
        let status = match &candidate.protected {
            Some(reason) => format!("BLOCKED ({reason})"),
            None => candidate.risk.label().to_string(),
        };
        println!(
            "  {:>10}  {:<10}  {:<28}  {}",
            human_bytes(candidate.size),
            status,
            candidate.rule_label,
            candidate.path
        );
    }
    if report.candidates.len() > limit {
        println!("  … {} more candidate(s)", report.candidates.len() - limit);
    }
}

async fn snapshot(args: SnapshotArgs) -> Result<()> {
    match args.action {
        SnapshotAction::Save(args) => snapshot_save(args).await,
        SnapshotAction::Diff(args) => snapshot_diff(args),
    }
}

async fn snapshot_save(args: SnapshotSaveArgs) -> Result<()> {
    let result = execute(&args.source).await?;
    let snapshot = Snapshot::from_index(
        &result.index,
        &args.source.paths,
        SnapshotOptions {
            include_files: !args.dirs_only,
        },
    );
    match &args.output {
        Some(path) => {
            let bytes = snapshot
                .write(path)
                .with_context(|| format!("failed to write {}", path.display()))?;
            eprintln!(
                "wrote snapshot ({} nodes, {} bytes) to {}",
                snapshot.totals.nodes,
                bytes,
                path.display()
            );
        }
        None => {
            println!(
                "{}",
                snapshot
                    .to_json()
                    .context("failed to serialize the snapshot")?
            );
        }
    }
    Ok(())
}

fn snapshot_diff(args: SnapshotDiffArgs) -> Result<()> {
    let before = Snapshot::read(&args.before)
        .with_context(|| format!("failed to read {}", args.before.display()))?;
    let after = Snapshot::read(&args.after)
        .with_context(|| format!("failed to read {}", args.after.display()))?;
    let diff = before.diff(&after);
    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&diff).context("failed to serialize the snapshot diff")?
        );
        return Ok(());
    }
    print_snapshot_diff(&diff, args.limit, args.min_delta);
    Ok(())
}

fn print_snapshot_diff(diff: &SnapshotDiff, limit: usize, min_delta: u64) {
    println!("Snapshot diff");
    println!(
        "Before: {} on disk · {} files · {} dirs",
        human_bytes(diff.before.size),
        diff.before.files,
        diff.before.dirs
    );
    println!(
        "After:  {} on disk · {} files · {} dirs",
        human_bytes(diff.after.size),
        diff.after.files,
        diff.after.dirs
    );
    println!(
        "Delta:  {} · {} files",
        signed_bytes(diff.delta_size),
        signed_count(diff.delta_files)
    );
    println!(
        "Changes: {} added ({}) · {} removed ({}) · {} grew ({}) · {} shrunk ({}) · {} replaced",
        diff.added,
        human_bytes(diff.added_size),
        diff.removed,
        human_bytes(diff.removed_size),
        diff.grew,
        human_bytes(diff.growth),
        diff.shrunk,
        human_bytes(diff.shrink),
        diff.replaced
    );

    let visible: Vec<_> = diff
        .entries
        .iter()
        .filter(|entry| entry.delta_size.unsigned_abs() >= min_delta)
        .collect();
    if visible.is_empty() {
        println!("No changed entries match the filter.");
        return;
    }

    println!();
    for entry in visible.iter().take(limit) {
        println!(
            "  {:>12}  {:<9}  {}",
            signed_bytes(entry.delta_size),
            entry.change.as_str(),
            entry.path
        );
    }
    if visible.len() > limit {
        println!("  … {} more change(s)", visible.len() - limit);
    }
}

fn signed_bytes(delta: i64) -> String {
    if delta >= 0 {
        format!("+{}", human_bytes(delta.unsigned_abs()))
    } else {
        format!("-{}", human_bytes(delta.unsigned_abs()))
    }
}

fn signed_count(delta: i64) -> String {
    if delta >= 0 {
        format!("+{delta}")
    } else {
        delta.to_string()
    }
}

fn print_delete_plan(plan: &DeletePlan) {
    println!(
        "Deletion plan ({}), {} target(s):",
        plan.mode.label(),
        plan.targets.len()
    );
    for target in &plan.targets {
        let status = match &target.blocked {
            Some(reason) => format!("BLOCKED ({reason})"),
            None if target.kind == "missing" => "missing".to_string(),
            None => format!("{} risk", target.risk.label()),
        };
        println!(
            "  {:>10}  {:<12}  {:<28}  {}",
            human_bytes(target.size),
            target.kind,
            status,
            target.path.display()
        );
        for warning in &target.warnings {
            println!("      ! {warning}");
        }
    }
    println!(
        "Total: {} · {} files · {} dirs",
        human_bytes(plan.total_size),
        plan.total_files,
        plan.total_dirs
    );
    if plan.requires_phrase {
        println!(
            "Phrase required for permanent deletion: \"{}\" (--confirm)",
            plan.phrase.as_deref().unwrap_or(PERMANENT_PHRASE)
        );
    }
}

fn print_delete_outcome(outcome: &diskravel_delete::DeleteOutcome) {
    for result in &outcome.results {
        let detail = result
            .message
            .as_ref()
            .map(|message| format!(" ({message})"))
            .unwrap_or_default();
        println!(
            "{:<10}  {:>10}  {}{}",
            match result.status {
                diskravel_delete::OutcomeStatus::Trashed => "trashed",
                diskravel_delete::OutcomeStatus::Deleted => "deleted",
                diskravel_delete::OutcomeStatus::WouldDelete => "would delete",
                diskravel_delete::OutcomeStatus::Blocked => "blocked",
                diskravel_delete::OutcomeStatus::Failed => "failed",
            },
            human_bytes(result.size),
            result.path.display(),
            detail
        );
    }
    let journal = outcome
        .journal_path
        .as_ref()
        .map(|path| format!(" · journal {}", path.display()))
        .unwrap_or_default();
    println!(
        "{}: {} freed, {} removed, {} failed{}",
        outcome.mode.label(),
        human_bytes(outcome.freed_bytes()),
        outcome.deleted(),
        outcome.failures(),
        journal
    );
}

fn confirm_delete(plan: &DeletePlan) -> Result<()> {
    if !std::io::stdin().is_terminal() {
        bail!("refusing to delete without confirmation; re-run with --yes");
    }
    eprint!(
        "{} {} target(s) and {}? [y/N] ",
        if plan.mode == DeleteMode::Permanent {
            "Permanently delete"
        } else {
            "Move to trash"
        },
        plan.targets.len(),
        human_bytes(plan.total_size)
    );
    let mut answer = String::new();
    std::io::stdin()
        .read_line(&mut answer)
        .context("failed to read the confirmation")?;
    if !matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
        bail!("deletion cancelled");
    }
    Ok(())
}

fn resolve_phrase(provided: Option<String>) -> Result<String> {
    if let Some(phrase) = provided {
        return Ok(phrase);
    }
    if !std::io::stdin().is_terminal() {
        bail!("permanent deletion of this size requires --confirm \"{PERMANENT_PHRASE}\"");
    }
    eprint!("Type \"{PERMANENT_PHRASE}\" to continue: ");
    let mut phrase = String::new();
    std::io::stdin()
        .read_line(&mut phrase)
        .context("failed to read the confirmation phrase")?;
    Ok(phrase.trim().to_string())
}

async fn scan(args: ScanArgs) -> Result<()> {
    let result = execute(&args.source).await?;
    if let Some(format) = args.format {
        let report = build_report(&result, &args.source.paths, args.top);
        print_report(&report, format.into())?;
    } else {
        human::print_scan(&result, args.top);
    }
    Ok(())
}

async fn top(args: TopArgs) -> Result<()> {
    let result = execute(&args.source).await?;
    if args.json {
        let report = build_report(&result, &args.source.paths, args.limit);
        println!(
            "{}",
            serde_json::to_string_pretty(&report.top_files)
                .context("failed to serialize the top file list")?
        );
    } else {
        human::print_top(&result.index, args.limit);
    }
    Ok(())
}

async fn export_report(args: ExportArgs) -> Result<()> {
    let result = execute(&args.source).await?;
    let format = match args.format {
        Some(format) => format.into(),
        None => args
            .output
            .as_deref()
            .and_then(Format::from_path)
            .unwrap_or(Format::Json),
    };
    let report = build_report(&result, &args.source.paths, args.top);
    let rendered = export(&report, format).context("failed to render the report")?;

    if args.dry_run {
        let destination = args
            .output
            .as_deref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "stdout".to_string());
        eprintln!(
            "dry run: {} report for {} path(s), {} bytes, would write to {}",
            format,
            args.source.paths.len(),
            rendered.len(),
            destination
        );
        return Ok(());
    }

    match &args.output {
        Some(path) => {
            std::fs::write(path, rendered.as_bytes())
                .with_context(|| format!("failed to write {}", path.display()))?;
            eprintln!(
                "wrote {} report ({} bytes) to {}",
                format,
                rendered.len(),
                path.display()
            );
        }
        None => {
            let mut stdout = std::io::stdout().lock();
            stdout
                .write_all(rendered.as_bytes())
                .context("failed to write the report to stdout")?;
            if !rendered.ends_with('\n') {
                writeln!(stdout).context("failed to write the report to stdout")?;
            }
        }
    }
    Ok(())
}

fn build_report(result: &ScanResult, paths: &[PathBuf], top: usize) -> Report {
    Report::from_index(
        &result.index,
        ReportOptions {
            source_paths: paths.to_vec(),
            elapsed: result.elapsed,
            cancelled: result.cancelled,
            top_files: top,
        },
    )
}

fn print_report(report: &Report, format: Format) -> Result<()> {
    let rendered = export(report, format).context("failed to render the report")?;
    let mut stdout = std::io::stdout().lock();
    stdout
        .write_all(rendered.as_bytes())
        .context("failed to write the report to stdout")?;
    if !rendered.ends_with('\n') {
        writeln!(stdout).context("failed to write the report to stdout")?;
    }
    Ok(())
}

async fn execute(source: &SourceArgs) -> Result<ScanResult> {
    let options = ScanOptions {
        follow_symlinks: source.follow_symlinks,
        cross_filesystems: source.cross_filesystems,
        max_depth: source.max_depth,
        include_hidden: !source.no_hidden,
        workers: source.workers.unwrap_or_default(),
        total_bytes: source.total_bytes,
        progress_interval: Duration::from_millis(100),
        ..ScanOptions::default()
    };

    let session = spawn_scan(source.paths.clone(), options);
    let cancel = session.cancel_token();
    tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            cancel.cancel();
        }
    });

    let show_progress = !source.quiet && std::io::stderr().is_terminal();
    let printer = show_progress.then(|| {
        let mut progress = session.progress();
        tokio::spawn(async move {
            loop {
                let snapshot = progress.snapshot();
                print_progress(&snapshot);
                if snapshot.finished || progress.changed().await.is_err() {
                    break;
                }
            }
            eprintln!();
        })
    });

    let result = session.wait().await;
    if let Some(printer) = printer {
        let _ = printer.await;
    }
    Ok(result)
}

fn print_progress(snapshot: &ProgressSnapshot) {
    let eta = snapshot
        .eta
        .map(|eta| format!(" eta={}s", eta.as_secs()))
        .unwrap_or_default();
    let path = snapshot
        .current_path
        .as_ref()
        .map(|path| {
            let text = path.display().to_string();
            if text.chars().count() > 70 {
                format!(
                    "…{}",
                    text.chars()
                        .rev()
                        .take(69)
                        .collect::<String>()
                        .chars()
                        .rev()
                        .collect::<String>()
                )
            } else {
                text
            }
        })
        .unwrap_or_default();
    eprint!(
        "\r\x1b[2K[{:>5.1}s] {} files  {}  {:.0} files/s{}  {}",
        snapshot.elapsed.as_secs_f64(),
        snapshot.files_scanned,
        human_bytes(snapshot.bytes_scanned),
        snapshot.files_per_second,
        eta,
        path
    );
    let _ = std::io::stderr().flush();
}
