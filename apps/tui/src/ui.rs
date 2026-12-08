//! Rendering for the Diskravel terminal interface.

use std::time::SystemTime;

use diskravel_delete::PERMANENT_PHRASE;
use diskravel_report::{human_bytes, render_treemap, TreemapItem};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Gauge, List, ListItem, ListState, Paragraph, Wrap};
use ratatui::Frame;

use crate::app::Browser;
use crate::App;

pub fn draw(frame: &mut Frame, app: &App) {
    match (&app.browser, &app.error) {
        (Some(browser), _) => draw_browser(frame, app, browser),
        (None, Some(error)) => draw_error(frame, error),
        (None, None) => draw_scanning(frame, app),
    }

    if let Some(pending) = &app.pending_delete {
        draw_delete(frame, pending);
    } else if app.show_help {
        draw_help(frame);
    }
}

fn draw_delete(frame: &mut Frame, pending: &crate::PendingDelete) {
    let popup = centered(frame.area(), 92, 27);
    frame.render_widget(Clear, popup);
    let plan = &pending.plan;

    let title = if pending.permanent {
        " Confirm permanent deletion "
    } else {
        " Confirm move to trash "
    };
    let mut lines = vec![
        Line::styled(
            if pending.permanent {
                "This cannot be undone — the OS trash is not used."
            } else {
                "Targets will move to the operating system trash."
            },
            Style::default()
                .fg(if pending.permanent {
                    Color::Red
                } else {
                    Color::Cyan
                })
                .add_modifier(Modifier::BOLD),
        ),
        Line::raw(""),
        Line::raw(format!(
            "{} target(s) · {} · {} files · {} dirs",
            plan.targets.len(),
            human_bytes(plan.total_size),
            plan.total_files,
            plan.total_dirs
        )),
        Line::raw(""),
    ];

    for target in plan.targets.iter().take(10) {
        let marker = if target.blocked.is_some() {
            "BLOCKED"
        } else {
            target.risk.label()
        };
        let color = if target.blocked.is_some() {
            Color::Red
        } else {
            Color::Gray
        };
        lines.push(Line::from(vec![
            Span::styled(
                format!("{:>10}  ", human_bytes(target.size)),
                Style::default().fg(Color::Yellow),
            ),
            Span::styled(format!("{marker:<9}  "), Style::default().fg(color)),
            Span::raw(target.path.display().to_string()),
        ]));
    }
    if plan.targets.len() > 10 {
        lines.push(Line::raw(format!("… and {} more", plan.targets.len() - 10)));
    }

    if plan.blocked > 0 {
        lines.push(Line::raw(""));
        lines.push(Line::styled(
            "⛔ A target matches the system-path blocklist. Press n to cancel.",
            Style::default().fg(Color::Red),
        ));
    }

    if plan.requires_phrase {
        lines.push(Line::raw(""));
        lines.push(Line::styled(
            format!("Type \"{PERMANENT_PHRASE}\" and press Enter:"),
            Style::default().fg(Color::Yellow),
        ));
        let typed = pending.input.as_deref().unwrap_or("");
        lines.push(Line::raw(format!("{typed}▏")));
    }

    if let Some(outcome) = &pending.outcome {
        lines.push(Line::raw(""));
        lines.push(Line::styled(
            format!(
                "Dry run: {} target(s), {} would be freed",
                outcome.results.len(),
                human_bytes(outcome.total_size)
            ),
            Style::default().fg(Color::Green),
        ));
    }

    lines.push(Line::raw(""));
    lines.push(Line::styled(
        if pending.input.is_some() {
            "Enter confirm · Backspace edit · Esc cancel"
        } else {
            "y confirm · x dry run · n / Esc cancel"
        },
        Style::default().fg(Color::DarkGray),
    ));

    let paragraph = Paragraph::new(lines)
        .block(Block::default().borders(Borders::ALL).title(title))
        .wrap(Wrap { trim: false });
    frame.render_widget(paragraph, popup);
}

fn draw_scanning(frame: &mut Frame, app: &App) {
    let area = frame.area();
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(5),
            Constraint::Length(3),
        ])
        .split(area);

    let title = Paragraph::new(Line::from(vec![
        Span::styled(
            " Diskravel ",
            Style::default()
                .fg(Color::Black)
                .bg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(" scanning…"),
    ]))
    .block(Block::default().borders(Borders::BOTTOM));
    frame.render_widget(title, chunks[0]);

    let progress = &app.progress;
    let ratio = progress.fraction.unwrap_or(0.0).clamp(0.0, 1.0);
    let spinner = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"]
        [(progress.elapsed.as_millis() / 100) as usize % 10];
    let gauge = Gauge::default()
        .block(Block::default().borders(Borders::ALL).title(" Progress "))
        .gauge_style(Style::default().fg(Color::Cyan))
        .ratio(ratio)
        .label(format!(
            "{spinner} {} files · {} · {:.0} files/s",
            progress.files_scanned,
            human_bytes(progress.bytes_scanned),
            progress.files_per_second
        ));
    frame.render_widget(gauge, chunks[1]);

    let current = progress
        .current_path
        .as_ref()
        .map(|path| path.display().to_string())
        .unwrap_or_else(|| "…".to_string());
    let details = format!(
        "elapsed {:.1}s · dirs {} · issues {}{}\n{}",
        progress.elapsed.as_secs_f64(),
        progress.dirs_scanned,
        progress.errors,
        progress
            .eta
            .map(|eta| format!(" · eta {}s", eta.as_secs()))
            .unwrap_or_default(),
        current
    );
    let footer = Paragraph::new(vec![
        Line::from(details),
        Line::from(vec![
            Span::styled("Esc", Style::default().fg(Color::Yellow)),
            Span::raw(" cancel scan   "),
            Span::styled("q", Style::default().fg(Color::Yellow)),
            Span::raw(" quit"),
        ]),
    ]);
    frame.render_widget(footer, chunks[2]);
}

fn draw_error(frame: &mut Frame, error: &str) {
    let area = frame.area();
    let paragraph = Paragraph::new(vec![
        Line::from(Span::styled(
            "Diskravel could not start the interface",
            Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
        )),
        Line::raw(""),
        Line::raw(error.to_string()),
        Line::raw(""),
        Line::raw("Press q to quit."),
    ])
    .block(Block::default().borders(Borders::ALL).title(" Error "))
    .wrap(Wrap { trim: false });
    frame.render_widget(paragraph, area);
}

fn draw_browser(frame: &mut Frame, app: &App, browser: &Browser) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(6),
            Constraint::Length(2),
        ])
        .split(frame.area());

    draw_header(frame, chunks[0], app, browser);

    let body = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(38),
            Constraint::Percentage(36),
            Constraint::Percentage(26),
        ])
        .split(chunks[1]);

    draw_list(frame, body[0], browser);
    draw_treemap(frame, body[1], app, browser);
    draw_metadata(frame, body[2], browser);

    draw_footer(frame, chunks[2], app, browser);
}

fn draw_header(frame: &mut Frame, area: Rect, app: &App, browser: &Browser) {
    let current = browser.current();
    let path = browser.current_path();
    let line1 = Line::from(vec![
        Span::styled(
            " Diskravel ",
            Style::default()
                .fg(Color::Black)
                .bg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(" "),
        Span::styled(path, Style::default().add_modifier(Modifier::BOLD)),
    ]);
    let line2 = Line::from(vec![
        Span::styled(
            current
                .map(|entry| human_bytes(entry.size))
                .unwrap_or_else(|| "0 B".to_string()),
            Style::default().fg(Color::Green),
        ),
        Span::raw(format!(
            " · {} files · {} dirs · sort: {}",
            current.map(|entry| entry.file_count).unwrap_or(0),
            current.map(|entry| entry.dir_count).unwrap_or(0),
            browser.sort.label()
        )),
        Span::raw(if app.ascii { " · ascii" } else { "" }),
        Span::styled(
            browser
                .filter
                .as_ref()
                .map(|filter| format!(" · filter: {filter}"))
                .unwrap_or_default(),
            Style::default().fg(Color::Yellow),
        ),
        Span::styled(
            if browser.marked.is_empty() {
                String::new()
            } else {
                format!(" · marked: {}", browser.marked.len())
            },
            Style::default().fg(Color::Magenta),
        ),
    ]);
    let header =
        Paragraph::new(vec![line1, line2]).block(Block::default().borders(Borders::BOTTOM));
    frame.render_widget(header, area);
}

fn draw_list(frame: &mut Frame, area: Rect, browser: &Browser) {
    let visible = browser.visible();
    let items: Vec<ListItem> = visible
        .iter()
        .map(|&id| {
            let entry = browser.index.entry(id).expect("visible entry");
            let marked = browser.is_marked(id);
            let marker = if marked {
                "●"
            } else if entry.is_dir() {
                "▸"
            } else if entry.is_symlink {
                "↗"
            } else {
                " "
            };
            let name_style = if entry.skipped {
                Style::default().fg(Color::DarkGray)
            } else if entry.is_dir() {
                Style::default().fg(Color::Cyan)
            } else {
                Style::default()
            };
            ListItem::new(Line::from(vec![
                Span::styled(
                    format!("{marker} "),
                    Style::default().fg(if marked {
                        Color::Magenta
                    } else {
                        Color::DarkGray
                    }),
                ),
                Span::styled(entry.name_lossy(), name_style),
                Span::styled(
                    format!("  {}", human_bytes(entry.size)),
                    Style::default().fg(Color::Green),
                ),
            ]))
        })
        .collect();

    let title = format!(" {} entries ", visible.len());
    let list = List::new(items)
        .block(Block::default().borders(Borders::ALL).title(title))
        .highlight_style(
            Style::default()
                .bg(Color::DarkGray)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("› ");
    let mut state = ListState::default().with_selected(Some(browser.cursor));
    frame.render_stateful_widget(list, area, &mut state);
}

fn draw_treemap(frame: &mut Frame, area: Rect, app: &App, browser: &Browser) {
    let block = Block::default().borders(Borders::ALL).title(" Size map ");
    let inner = block.inner(area);
    let owned = browser.treemap_items();
    let items: Vec<TreemapItem<'_>> = owned
        .iter()
        .map(|(label, size)| TreemapItem::new(label.as_str(), *size))
        .collect();
    let text = if items.is_empty() || inner.width == 0 || inner.height == 0 {
        "No sized entries in this directory".to_string()
    } else {
        render_treemap(
            &items,
            inner.width as usize,
            inner.height as usize,
            !app.ascii,
        )
    };
    let paragraph = Paragraph::new(text).block(block);
    frame.render_widget(paragraph, area);
}

fn draw_metadata(frame: &mut Frame, area: Rect, browser: &Browser) {
    let block = Block::default().borders(Borders::ALL).title(" Metadata ");
    let lines = metadata_lines(browser);
    let paragraph = Paragraph::new(lines)
        .block(block)
        .wrap(Wrap { trim: false });
    frame.render_widget(paragraph, area);
}

fn metadata_lines(browser: &Browser) -> Vec<Line<'static>> {
    let selected = browser.selected().unwrap_or(browser.node);
    let Some(entry) = browser.index.entry(selected) else {
        return vec![Line::raw("Entry is no longer available")];
    };
    let mut lines = Vec::new();
    lines.push(kv("Name", &entry.name_lossy(), Color::White));
    lines.push(kv(
        "Type",
        match entry.kind {
            diskravel_core::EntryKind::File => "file",
            diskravel_core::EntryKind::Directory => "directory",
            diskravel_core::EntryKind::Symlink => "symlink",
            diskravel_core::EntryKind::Other => "other",
        },
        Color::Cyan,
    ));
    lines.push(kv("Path", &browser.current_path(), Color::Gray));

    if browser.selected().is_some() {
        lines.push(kv(
            "Selected",
            &browser
                .index
                .path_of(selected)
                .map(|path| path.to_string_lossy().into_owned())
                .unwrap_or_default(),
            Color::Gray,
        ));
    }
    lines.push(Line::raw(""));
    lines.push(kv("Size", &human_bytes(entry.size), Color::Green));
    lines.push(kv(
        "Apparent",
        &human_bytes(entry.apparent_size),
        Color::Green,
    ));
    lines.push(kv("Files", &entry.file_count.to_string(), Color::White));
    lines.push(kv("Dirs", &entry.dir_count.to_string(), Color::White));
    lines.push(kv("Depth", &entry.depth.to_string(), Color::White));
    lines.push(kv(
        "Modified",
        &entry
            .modified
            .map(format_ago)
            .unwrap_or_else(|| "unknown".to_string()),
        Color::White,
    ));

    let mut flags = Vec::new();
    if entry.is_hidden {
        flags.push("hidden");
    }
    if entry.is_symlink {
        flags.push("symlink");
    }
    if entry.skipped {
        flags.push("skipped");
    }
    if entry.hard_link_duplicate {
        flags.push("hard-link duplicate");
    }
    if !flags.is_empty() {
        lines.push(kv("Flags", &flags.join(", "), Color::Yellow));
    }
    if browser.is_marked(selected) {
        lines.push(kv("Mark", "marked for deletion", Color::Magenta));
    }
    if let Some(issue) = &entry.issue {
        lines.push(Line::raw(""));
        lines.push(Line::from(Span::styled(
            "Issue",
            Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
        )));
        lines.push(Line::from(Span::styled(
            format!("{:?}: {}", issue.kind, issue.message),
            Style::default().fg(Color::Red),
        )));
    }
    lines
}

fn kv(key: &str, value: &str, color: Color) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!("{key}: "), Style::default().fg(Color::DarkGray)),
        Span::styled(value.to_string(), Style::default().fg(color)),
    ])
}

fn draw_footer(frame: &mut Frame, area: Rect, app: &App, browser: &Browser) {
    let status = if let Some(input) = &browser.input {
        format!("Search: {input}▏  (Enter apply · Esc cancel)")
    } else if !app.status.is_empty() {
        app.status.clone()
    } else {
        format!(
            "{} · {} selected",
            browser.current_path(),
            browser.cursor + 1
        )
    };
    let hints = if browser.input.is_some() {
        "type to filter · Backspace delete · Enter apply · Esc cancel"
    } else {
        "j/k move · Enter open · Backspace up · s sort · / search · Space mark · d trash · D delete · ? help · q quit"
    };
    let footer = Paragraph::new(vec![
        Line::from(Span::styled(status, Style::default().fg(Color::Yellow))),
        Line::from(Span::styled(hints, Style::default().fg(Color::DarkGray))),
    ]);
    frame.render_widget(footer, area);
}

fn draw_help(frame: &mut Frame) {
    let area = frame.area();
    let popup = centered(area, 62, 18);
    frame.render_widget(Clear, popup);
    let lines = vec![
        Line::styled(
            "Diskravel keys",
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ),
        Line::raw(""),
        Line::raw("j / ↓, k / ↑     move in the list"),
        Line::raw("g / G             first / last entry"),
        Line::raw("Enter, →, l       open directory"),
        Line::raw("Backspace, ←, h   go to parent"),
        Line::raw("s                 cycle sort: size, name, modified"),
        Line::raw("/                 filter the current directory"),
        Line::raw("Space             mark an entry"),
        Line::raw("d                 move selection / marks to the trash"),
        Line::raw("D                 delete permanently (extra confirmation)"),
        Line::raw("Esc               cancel search / close help / cancel delete"),
        Line::raw("q, Ctrl+C         quit"),
        Line::raw(""),
        Line::raw("Deletion always shows a plan, risk and a confirmation."),
    ];
    let paragraph = Paragraph::new(lines)
        .block(Block::default().borders(Borders::ALL).title(" Help "))
        .wrap(Wrap { trim: false });
    frame.render_widget(paragraph, popup);
}

fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width);
    let height = height.min(area.height);
    Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    }
}

fn format_ago(time: SystemTime) -> String {
    let elapsed = SystemTime::now()
        .duration_since(time)
        .unwrap_or_default()
        .as_secs();
    match elapsed {
        0..=59 => "just now".to_string(),
        60..=3599 => format!("{}m ago", elapsed / 60),
        3600..=86_399 => format!("{}h ago", elapsed / 3600),
        _ => format!("{}d ago", elapsed / 86_400),
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use diskravel_core::{EntryKind, EntryMeta, Index, IndexBuilder};
    use diskravel_scanner::ProgressSnapshot;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    use super::*;
    use crate::app::Browser;

    fn index() -> Index {
        let root = Path::new("/root");
        let mut builder = IndexBuilder::new();
        builder.add_root(root.to_path_buf(), EntryMeta::new(EntryKind::Directory));
        builder
            .add_entry(
                root,
                &root.join("big.bin"),
                EntryMeta::new(EntryKind::File).with_size(4096),
            )
            .unwrap();
        builder
            .add_entry(
                root,
                &root.join("media"),
                EntryMeta::new(EntryKind::Directory),
            )
            .unwrap();
        builder.finish()
    }

    fn app(browser: Option<Browser>) -> App {
        App {
            session: None,
            progress: ProgressSnapshot::default(),
            browser,
            error: None,
            ascii: false,
            show_help: false,
            status: String::new(),
            quit: false,
            pending_delete: None,
            rescan_path: None,
            scan_options: diskravel_scanner::ScanOptions::default(),
        }
    }

    fn render(app: &App) -> String {
        let backend = TestBackend::new(100, 30);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|frame| draw(frame, app)).unwrap();
        terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|cell| cell.symbol())
            .collect()
    }

    #[test]
    fn browsing_layout_renders_all_panes() {
        let browser = Browser::new(index()).unwrap();
        let text = render(&app(Some(browser)));
        assert!(text.contains("Diskravel"));
        assert!(text.contains("Size map"));
        assert!(text.contains("Metadata"));
        assert!(text.contains("big.bin"));
        assert!(text.contains("4.0 KiB"));
    }

    #[test]
    fn scanning_layout_renders_progress() {
        let mut app = app(None);
        app.progress.files_scanned = 42;
        app.progress.bytes_scanned = 2048;
        app.progress.current_path = Some("/tmp/project".into());
        let text = render(&app);
        assert!(text.contains("scanning"));
        assert!(text.contains("42 files"));
        assert!(text.contains("/tmp/project"));
    }

    #[test]
    fn help_overlay_renders_keys() {
        let mut app = app(Some(Browser::new(index()).unwrap()));
        app.show_help = true;
        let text = render(&app);
        assert!(text.contains("Diskravel keys"));
        assert!(text.contains("cycle sort"));
    }

    #[test]
    fn delete_overlay_renders_the_plan_and_gates() {
        use diskravel_delete::{DeleteMode, DeletePlan};

        let browser = Browser::new(index()).unwrap();
        let plan = DeletePlan::build([Path::new("/root/big.bin")], DeleteMode::Trash);
        let mut app = app(Some(browser));
        app.pending_delete = Some(crate::PendingDelete {
            plan,
            permanent: false,
            input: None,
            outcome: None,
        });
        let text = render(&app);
        assert!(text.contains("Confirm move to trash"));
        assert!(text.contains("big.bin"));
        assert!(text.contains("y confirm"));
    }

    #[test]
    fn error_screen_renders_message() {
        let mut app = app(None);
        app.error = Some("permission denied".to_string());
        let text = render(&app);
        assert!(text.contains("permission denied"));
        assert!(text.contains("Press q to quit"));
    }
}
