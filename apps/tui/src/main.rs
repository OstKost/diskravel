//! `diskravel-tui` — interactive terminal interface.
//!
//! ```text
//! diskravel-tui ~/Projects
//! diskravel-tui ~/Projects --plain --top 20   # CI / SSH friendly
//! ```

mod app;
mod ui;

use std::io::IsTerminal;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use clap::Parser;
use diskravel_delete::{
    execute, DeleteMode, DeleteOutcome, DeletePlan, DeleteRequest, PERMANENT_PHRASE,
};
use diskravel_report::human_bytes;
use diskravel_scanner::{spawn_scan, ProgressSnapshot, ScanOptions, ScanResult, ScanSession};
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use app::Browser;

#[derive(Parser, Debug)]
#[command(
    name = "diskravel-tui",
    version,
    about = "Interactive terminal disk usage analyzer"
)]
struct Args {
    /// Directory (or file) to scan
    #[arg(value_name = "PATH", default_value = ".")]
    path: PathBuf,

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

    /// Use ASCII box drawing instead of Unicode
    #[arg(long)]
    ascii: bool,

    /// Print a non-interactive summary instead of starting the TUI
    #[arg(long, alias = "no-tui")]
    plain: bool,

    /// Number of largest files in the plain summary
    #[arg(short = 'n', long, value_name = "N", default_value_t = 20)]
    top: usize,
}

/// A deletion waiting for a keypress in the confirmation overlay.
pub struct PendingDelete {
    pub plan: DeletePlan,
    pub permanent: bool,
    /// Phrase typed so far, for large permanent deletions.
    pub input: Option<String>,
    pub outcome: Option<DeleteOutcome>,
}

/// State shared by the event loop and the renderer.
pub struct App {
    session: Option<ScanSession>,
    pub progress: ProgressSnapshot,
    pub browser: Option<Browser>,
    pub error: Option<String>,
    pub ascii: bool,
    pub show_help: bool,
    pub status: String,
    pub quit: bool,
    pub pending_delete: Option<PendingDelete>,
    pub rescan_path: Option<PathBuf>,
    pub scan_options: ScanOptions,
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();
    if let Err(error) = std::fs::metadata(&args.path) {
        bail!("cannot read {}: {error}", args.path.display());
    }

    let interactive = std::io::stdout().is_terminal() && std::io::stdin().is_terminal();
    if args.plain || !interactive {
        if !args.plain {
            eprintln!("stdout is not a terminal; using the non-interactive summary");
        }
        return plain(&args).await;
    }

    let mut terminal = ratatui::try_init().context("failed to initialise the terminal")?;
    let outcome = run(&mut terminal, args).await;
    ratatui::restore();
    outcome
}

async fn run(terminal: &mut ratatui::DefaultTerminal, args: Args) -> Result<()> {
    let session = spawn_scan([args.path.clone()], scan_options(&args));
    let mut app = App {
        session: Some(session),
        progress: ProgressSnapshot::default(),
        browser: None,
        error: None,
        ascii: args.ascii,
        show_help: false,
        status: String::new(),
        quit: false,
        pending_delete: None,
        rescan_path: None,
        scan_options: scan_options(&args),
    };

    loop {
        if let Some(path) = app.rescan_path.take() {
            let options = app.scan_options.clone();
            app.session = Some(spawn_scan([path], options));
            app.browser = None;
            app.error = None;
            app.progress = ProgressSnapshot::default();
            app.status = "refreshing after deletion…".to_string();
        }

        if let Some(session) = &app.session {
            app.progress = session.snapshot();
        }

        terminal.draw(|frame| ui::draw(frame, &app))?;

        if app.quit {
            break;
        }

        if app.browser.is_none() && app.error.is_none() && app.progress.finished {
            if let Some(session) = app.session.take() {
                app.progress = session.snapshot();
                let result = session.wait().await;
                let cancelled = result.cancelled;
                app.browser = Browser::new(result.index);
                if app.browser.is_none() {
                    app.error = Some("the scan produced no entries".to_string());
                } else {
                    app.status = if cancelled {
                        "scan cancelled — showing partial results".to_string()
                    } else {
                        "scan complete".to_string()
                    };
                }
                continue;
            }
        }

        if event::poll(Duration::from_millis(50))? {
            if let Event::Key(key) = event::read()? {
                if key.kind == KeyEventKind::Press {
                    handle_key(&mut app, key);
                }
            }
        }
    }

    Ok(())
}

fn handle_key(app: &mut App, key: KeyEvent) {
    if app.pending_delete.is_some() {
        handle_delete_key(app, key);
        return;
    }

    if app.show_help {
        app.show_help = false;
        return;
    }

    if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
        if let Some(session) = &app.session {
            session.cancel();
        }
        app.quit = true;
        return;
    }

    if app.browser.is_none() {
        match key.code {
            KeyCode::Esc => {
                if let Some(session) = &app.session {
                    session.cancel();
                }
                app.status = "cancelling…".to_string();
            }
            KeyCode::Char('q') => {
                if let Some(session) = &app.session {
                    session.cancel();
                }
                app.quit = true;
            }
            _ => {}
        }
        return;
    }

    handle_browser_key(app, key);
}

fn handle_browser_key(app: &mut App, key: KeyEvent) {
    let Some(browser) = app.browser.as_mut() else {
        return;
    };

    if browser.input.is_some() {
        match key.code {
            KeyCode::Esc => browser.cancel_search(),
            KeyCode::Enter => {
                browser.apply_search();
                app.status = match &browser.filter {
                    Some(filter) => format!("filter: {filter}"),
                    None => "filter cleared".to_string(),
                };
            }
            KeyCode::Backspace => browser.input_backspace(),
            KeyCode::Char(ch) => browser.input_push(ch),
            _ => {}
        }
        return;
    }

    match key.code {
        KeyCode::Char('q') => app.quit = true,
        KeyCode::Char('?') => app.show_help = true,
        KeyCode::Char('j') | KeyCode::Down => browser.move_down(),
        KeyCode::Char('k') | KeyCode::Up => browser.move_up(),
        KeyCode::Char('g') | KeyCode::Home => browser.move_home(),
        KeyCode::Char('G') | KeyCode::End => browser.move_end(),
        KeyCode::Enter | KeyCode::Right | KeyCode::Char('l') => {
            if browser.enter() {
                app.status = browser.current_path();
            } else {
                app.status = "not a directory".to_string();
            }
        }
        KeyCode::Backspace | KeyCode::Left | KeyCode::Char('h') => {
            if browser.back() {
                app.status = browser.current_path();
            } else {
                app.status = "already at the scan root".to_string();
            }
        }
        KeyCode::Char('s') => {
            browser.cycle_sort();
            app.status = format!("sort: {}", browser.sort.label());
        }
        KeyCode::Char('/') => browser.start_search(),
        KeyCode::Char(' ') => {
            browser.toggle_mark();
            app.status = format!("{} marked", browser.marked.len());
        }
        KeyCode::Char('d') => start_delete(app, false),
        KeyCode::Char('D') => start_delete(app, true),
        KeyCode::Esc if browser.filter.take().is_some() => {
            browser.cursor = 0;
            app.status = "filter cleared".to_string();
        }
        _ => {}
    }
}

fn start_delete(app: &mut App, permanent: bool) {
    let Some(browser) = app.browser.as_ref() else {
        return;
    };
    let paths = browser.target_paths();
    if paths.is_empty() {
        app.status = "nothing selected to delete".to_string();
        return;
    }
    let mode = if permanent {
        DeleteMode::Permanent
    } else {
        DeleteMode::Trash
    };
    let plan = DeletePlan::build(paths, mode);
    app.pending_delete = Some(PendingDelete {
        plan,
        permanent,
        input: None,
        outcome: None,
    });
}

fn handle_delete_key(app: &mut App, key: KeyEvent) {
    let Some(mut pending) = app.pending_delete.take() else {
        return;
    };

    // The phrase prompt owns every printable key while it is active.
    if pending.input.is_some() {
        match key.code {
            KeyCode::Esc => {
                app.status = "deletion cancelled".to_string();
            }
            KeyCode::Enter => {
                let typed = pending.input.clone().unwrap_or_default();
                if typed == PERMANENT_PHRASE {
                    execute_pending(app, pending, Some(typed));
                } else {
                    app.status = format!("type \"{PERMANENT_PHRASE}\" exactly");
                    app.pending_delete = Some(pending);
                }
            }
            KeyCode::Backspace => {
                if let Some(input) = &mut pending.input {
                    input.pop();
                }
                app.pending_delete = Some(pending);
            }
            KeyCode::Char(ch) => {
                if let Some(input) = &mut pending.input {
                    input.push(ch);
                }
                app.pending_delete = Some(pending);
            }
            _ => app.pending_delete = Some(pending),
        }
        return;
    }

    match key.code {
        KeyCode::Esc | KeyCode::Char('n') => {
            app.status = "deletion cancelled".to_string();
        }
        KeyCode::Char('x') => {
            match execute(
                &pending.plan,
                &DeleteRequest {
                    dry_run: true,
                    ..DeleteRequest::default()
                },
            ) {
                Ok(outcome) => {
                    app.status = format!(
                        "dry run: {} target(s), {} would be freed",
                        outcome.results.len(),
                        human_bytes(outcome.total_size)
                    );
                    pending.outcome = Some(outcome);
                }
                Err(error) => app.status = format!("dry run refused: {error}"),
            }
            app.pending_delete = Some(pending);
        }
        KeyCode::Char('y') | KeyCode::Enter => {
            if pending.plan.blocked > 0 {
                app.status =
                    "refusing: a target matches the system-path blocklist (press n)".to_string();
                app.pending_delete = Some(pending);
                return;
            }
            if pending.plan.requires_phrase {
                pending.input = Some(String::new());
                app.status = format!("type \"{PERMANENT_PHRASE}\" and press Enter");
                app.pending_delete = Some(pending);
                return;
            }
            execute_pending(app, pending, None);
        }
        _ => app.pending_delete = Some(pending),
    }
}

fn execute_pending(app: &mut App, pending: PendingDelete, confirmation: Option<String>) {
    let root = app.browser.as_ref().and_then(|browser| browser.root_path());
    match execute(
        &pending.plan,
        &DeleteRequest {
            dry_run: false,
            confirmation,
            journal: None,
        },
    ) {
        Ok(outcome) => {
            let failures = outcome.failures();
            app.status = format!(
                "{}: {} freed, {} removed, {} failed{}",
                outcome.mode.label(),
                human_bytes(outcome.freed_bytes()),
                outcome.deleted(),
                failures,
                outcome
                    .journal_error
                    .as_ref()
                    .map(|error| format!(" · journal: {error}"))
                    .unwrap_or_default()
            );
            if failures == 0 {
                app.rescan_path = root;
            } else {
                app.pending_delete = Some(PendingDelete {
                    outcome: Some(outcome),
                    ..pending
                });
            }
        }
        Err(error) => {
            app.status = format!("deletion refused: {error}");
            app.pending_delete = Some(pending);
        }
    }
}

fn scan_options(args: &Args) -> ScanOptions {
    ScanOptions {
        follow_symlinks: args.follow_symlinks,
        cross_filesystems: args.cross_filesystems,
        max_depth: args.max_depth,
        include_hidden: !args.no_hidden,
        workers: args.workers.unwrap_or_default(),
        progress_interval: Duration::from_millis(80),
        ..ScanOptions::default()
    }
}

async fn plain(args: &Args) -> Result<()> {
    eprintln!("scanning {} …", args.path.display());
    let session = spawn_scan([args.path.clone()], scan_options(args));
    let result = session.wait().await;
    print_summary(&result, args.top);
    Ok(())
}

fn print_summary(result: &ScanResult, top: usize) {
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
        "Files: {}  Dirs: {}  Max depth: {}  Issues: {}",
        result.index.total_files(),
        result.index.total_dirs(),
        result.index.max_depth(),
        result.index.issue_count()
    );

    if top == 0 {
        return;
    }
    let mut files: Vec<(u64, String)> = result
        .index
        .iter()
        .filter(|(_, entry)| entry.kind.is_file() && entry.size > 0)
        .map(|(id, entry)| {
            (
                entry.size,
                result
                    .index
                    .path_of(id)
                    .map(|path| path.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            )
        })
        .collect();
    files.sort_unstable_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    files.truncate(top);

    println!("\nTop {} files:", files.len());
    for (rank, (size, path)) in files.iter().enumerate() {
        println!("{:>6}  {:>12}  {}", rank + 1, human_bytes(*size), path);
    }
}
