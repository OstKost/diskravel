//! Output formats for [`Report`].

use std::fmt;
use std::str::FromStr;

use crate::model::{human_bytes, Report};
use crate::treemap::{render as render_treemap, TreemapItem};

/// Supported report formats.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Format {
    Json,
    Csv,
    Markdown,
    Html,
}

impl Format {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Json => "json",
            Self::Csv => "csv",
            Self::Markdown => "markdown",
            Self::Html => "html",
        }
    }

    pub const fn extension(self) -> &'static str {
        match self {
            Self::Json => "json",
            Self::Csv => "csv",
            Self::Markdown => "md",
            Self::Html => "html",
        }
    }

    /// Guesses a format from a file name extension.
    pub fn from_path(path: &std::path::Path) -> Option<Self> {
        let extension = path.extension()?.to_string_lossy();
        match extension.to_ascii_lowercase().as_str() {
            "json" => Some(Self::Json),
            "csv" => Some(Self::Csv),
            "md" | "markdown" => Some(Self::Markdown),
            "html" | "htm" => Some(Self::Html),
            _ => None,
        }
    }
}

impl FromStr for Format {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.to_ascii_lowercase().as_str() {
            "json" => Ok(Self::Json),
            "csv" => Ok(Self::Csv),
            "md" | "markdown" => Ok(Self::Markdown),
            "html" | "htm" => Ok(Self::Html),
            other => Err(format!(
                "unknown format `{other}`; expected json, csv, markdown or html"
            )),
        }
    }
}

impl fmt::Display for Format {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Errors produced while serializing a report.
#[derive(Debug)]
pub enum ExportError {
    Json(serde_json::Error),
    Csv(csv::Error),
    Io(std::io::Error),
    Utf8(std::string::FromUtf8Error),
}

impl fmt::Display for ExportError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(error) => write!(formatter, "failed to serialize JSON: {error}"),
            Self::Csv(error) => write!(formatter, "failed to serialize CSV: {error}"),
            Self::Io(error) => write!(formatter, "failed to write CSV: {error}"),
            Self::Utf8(error) => write!(formatter, "report is not valid UTF-8: {error}"),
        }
    }
}

impl std::error::Error for ExportError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Json(error) => Some(error),
            Self::Csv(error) => Some(error),
            Self::Io(error) => Some(error),
            Self::Utf8(error) => Some(error),
        }
    }
}

impl From<serde_json::Error> for ExportError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}

impl From<csv::Error> for ExportError {
    fn from(error: csv::Error) -> Self {
        Self::Csv(error)
    }
}

impl From<std::io::Error> for ExportError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<std::string::FromUtf8Error> for ExportError {
    fn from(error: std::string::FromUtf8Error) -> Self {
        Self::Utf8(error)
    }
}

/// Serializes `report` into the requested format.
pub fn export(report: &Report, format: Format) -> Result<String, ExportError> {
    match format {
        Format::Json => Ok(serde_json::to_string_pretty(report)?),
        Format::Csv => to_csv(report),
        Format::Markdown => Ok(to_markdown(report)),
        Format::Html => Ok(to_html(report)),
    }
}

fn to_csv(report: &Report) -> Result<String, ExportError> {
    let mut writer = csv::WriterBuilder::new().from_writer(Vec::new());
    writer.write_record([
        "path",
        "name",
        "kind",
        "size",
        "size_human",
        "apparent_size",
        "files",
        "dirs",
        "depth",
        "modified_unix",
        "hidden",
        "symlink",
        "skipped",
        "hard_link_duplicate",
        "issue_kind",
        "issue",
    ])?;

    for node in report.walk() {
        let (issue_kind, issue) = node
            .issue
            .as_ref()
            .map(|issue| (issue.kind.as_str(), issue.message.as_str()))
            .unwrap_or(("", ""));
        writer.write_record([
            node.path.as_str(),
            node.name.as_str(),
            node.kind.as_str(),
            &node.size.to_string(),
            &human_bytes(node.size),
            &node.apparent_size.to_string(),
            &node.files.to_string(),
            &node.dirs.to_string(),
            &node.depth.to_string(),
            &node
                .modified_unix
                .map(|value| value.to_string())
                .unwrap_or_default(),
            &node.hidden.to_string(),
            &node.symlink.to_string(),
            &node.skipped.to_string(),
            &node.hard_link_duplicate.to_string(),
            issue_kind,
            issue,
        ])?;
    }

    let bytes = writer.into_inner().map_err(|error| error.into_error())?;
    Ok(String::from_utf8(bytes)?)
}

fn to_markdown(report: &Report) -> String {
    let mut output = String::new();
    output.push_str("# Diskravel report\n\n");

    if !report.source_paths.is_empty() {
        output.push_str(&format!(
            "**Source:** {}\n\n",
            report
                .source_paths
                .iter()
                .map(|path| format!("`{path}`"))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    output.push_str(&format!(
        "**Status:** {} · **Elapsed:** {:.2} s · **Generated (unix):** {}\n\n",
        if report.cancelled {
            "cancelled (partial)"
        } else {
            "complete"
        },
        report.elapsed_ms as f64 / 1000.0,
        report.generated_at_unix
    ));

    output.push_str("## Totals\n\n");
    output.push_str("| Metric | Value |\n|---|---:|\n");
    output.push_str(&format!(
        "| Disk usage | {} |\n| Apparent size | {} |\n| Files | {} |\n| Directories | {} |\n| Max depth | {} |\n| Issues | {} |\n| Skipped entries | {} |\n\n",
        human_bytes(report.totals.size),
        human_bytes(report.totals.apparent_size),
        report.totals.files,
        report.totals.dirs,
        report.totals.max_depth,
        report.totals.issues,
        report.totals.skipped,
    ));

    if !report.roots.is_empty() {
        output.push_str("## Roots\n\n| Root | Size | Files |\n|---|---:|---:|\n");
        for root in &report.roots {
            output.push_str(&format!(
                "| {} | {} | {} |\n",
                cell(&root.path),
                human_bytes(root.size),
                root.files
            ));
        }
        output.push('\n');
    }

    if !report.top_files.is_empty() {
        output.push_str("## Top files\n\n| # | Size | Path |\n|---:|---:|---|\n");
        for (index, file) in report.top_files.iter().enumerate() {
            output.push_str(&format!(
                "| {} | {} | {} |\n",
                index + 1,
                human_bytes(file.size),
                cell(&file.path)
            ));
        }
        output.push('\n');
    }

    output.push_str("## Size map\n\n");
    output.push_str("```text\n");
    output.push_str(&treemap_block(report, 88, 24));
    output.push_str("\n```\n");

    if !report.issues.is_empty() {
        output.push_str("\n## Issues\n\n| Path | Kind | Message |\n|---|---|---|\n");
        for issue in report.issues.iter().take(50) {
            output.push_str(&format!(
                "| {} | {} | {} |\n",
                cell(&issue.path),
                cell(&issue.kind),
                cell(&issue.message)
            ));
        }
        if report.issues.len() > 50 {
            output.push_str(&format!(
                "\n_Showing 50 of {} stored issue messages._\n",
                report.issues.len()
            ));
        }
    }

    output
}

fn to_html(report: &Report) -> String {
    let mut output = String::new();
    output.push_str(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>Diskravel report</title>\n<style>\nbody{font-family:system-ui,sans-serif;margin:2rem;max-width:70rem;color:#1f2933;background:#fbfcfd}\ntable{border-collapse:collapse;margin:1rem 0;width:100%}\nth,td{border:1px solid #cbd2d9;padding:.35rem .6rem;text-align:left}\nth{background:#eef2f6}\ntd.num{text-align:right;font-variant-numeric:tabular-nums}\npre{background:#102a43;color:#f0f4f8;padding:1rem;overflow:auto;line-height:1.05}\n.dim{color:#627d98}\n</style>\n</head>\n<body>\n<h1>Diskravel report</h1>\n",
    );
    output.push_str(&format!(
        "<p class=\"dim\">Status: {} · Elapsed: {:.2} s · Generated (unix): {}</p>\n",
        if report.cancelled {
            "cancelled (partial)"
        } else {
            "complete"
        },
        report.elapsed_ms as f64 / 1000.0,
        report.generated_at_unix
    ));

    if !report.source_paths.is_empty() {
        output.push_str("<p><strong>Source:</strong> ");
        output.push_str(
            &report
                .source_paths
                .iter()
                .map(|path| format!("<code>{}</code>", escape(path)))
                .collect::<Vec<_>>()
                .join(", "),
        );
        output.push_str("</p>\n");
    }

    output.push_str("<h2>Totals</h2>\n<table>\n<tr><th>Metric</th><th>Value</th></tr>\n");
    for (label, value) in [
        ("Disk usage", human_bytes(report.totals.size)),
        ("Apparent size", human_bytes(report.totals.apparent_size)),
        ("Files", report.totals.files.to_string()),
        ("Directories", report.totals.dirs.to_string()),
        ("Max depth", report.totals.max_depth.to_string()),
        ("Issues", report.totals.issues.to_string()),
        ("Skipped entries", report.totals.skipped.to_string()),
    ] {
        output.push_str(&format!(
            "<tr><td>{}</td><td class=\"num\">{}</td></tr>\n",
            escape(label),
            escape(&value)
        ));
    }
    output.push_str("</table>\n");

    if !report.top_files.is_empty() {
        output.push_str(
            "<h2>Top files</h2>\n<table>\n<tr><th>#</th><th>Size</th><th>Path</th></tr>\n",
        );
        for (index, file) in report.top_files.iter().enumerate() {
            output.push_str(&format!(
                "<tr><td class=\"num\">{}</td><td class=\"num\">{}</td><td><code>{}</code></td></tr>\n",
                index + 1,
                human_bytes(file.size),
                escape(&file.path)
            ));
        }
        output.push_str("</table>\n");
    }

    output.push_str("<h2>Size map</h2>\n<pre>");
    output.push_str(&escape(&treemap_block(report, 88, 26)));
    output.push_str("</pre>\n");

    if !report.issues.is_empty() {
        output.push_str(
            "<h2>Issues</h2>\n<table>\n<tr><th>Path</th><th>Kind</th><th>Message</th></tr>\n",
        );
        for issue in report.issues.iter().take(50) {
            output.push_str(&format!(
                "<tr><td><code>{}</code></td><td>{}</td><td>{}</td></tr>\n",
                escape(&issue.path),
                escape(&issue.kind),
                escape(&issue.message)
            ));
        }
        output.push_str("</table>\n");
    }

    output.push_str("</body>\n</html>\n");
    output
}

fn treemap_block(report: &Report, width: usize, height: usize) -> String {
    let owned = report.treemap_items();
    let items: Vec<TreemapItem<'_>> = owned
        .iter()
        .map(|(label, size)| TreemapItem::new(label.as_str(), *size))
        .collect();
    render_treemap(&items, width, height, true)
}

fn cell(value: &str) -> String {
    value.replace('|', "\\|").replace(['\r', '\n'], " ")
}

fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ReportNode, ReportOptions, Totals};

    fn sample_report() -> Report {
        Report {
            tool: "diskravel",
            version: "1.0.0",
            generated_at_unix: 1_700_000_000,
            source_paths: vec!["/tmp/with \"quotes\", comma".to_string()],
            elapsed_ms: 1234,
            cancelled: false,
            totals: Totals {
                size: 1024,
                apparent_size: 1024,
                files: 1,
                dirs: 1,
                max_depth: 1,
                issues: 1,
                skipped: 0,
            },
            issues: vec![crate::model::IssueRecord {
                path: "/tmp/nope".to_string(),
                kind: "permission_denied".to_string(),
                message: "denied <access> & more".to_string(),
            }],
            top_files: vec![crate::model::FileRecord {
                path: "/tmp/a,b.txt".to_string(),
                size: 1024,
                apparent_size: 1024,
                modified_unix: Some(1_700_000_000),
            }],
            roots: vec![ReportNode {
                name: "/tmp/root".to_string(),
                path: "/tmp/root".to_string(),
                kind: crate::model::Kind::Directory,
                size: 1024,
                apparent_size: 1024,
                files: 1,
                dirs: 0,
                depth: 0,
                modified_unix: None,
                hidden: false,
                symlink: false,
                skipped: false,
                hard_link_duplicate: false,
                issue: None,
                children: vec![],
            }],
        }
    }

    #[test]
    fn json_contains_full_tree_and_totals() {
        let output = export(&sample_report(), Format::Json).unwrap();
        let value: serde_json::Value = serde_json::from_str(&output).unwrap();
        assert_eq!(value["totals"]["size"], 1024);
        assert_eq!(value["roots"][0]["path"], "/tmp/root");
        assert_eq!(value["issues"][0]["kind"], "permission_denied");
    }

    #[test]
    fn csv_quotes_commas_and_has_header() {
        let output = export(&sample_report(), Format::Csv).unwrap();
        let mut lines = output.lines();
        assert!(lines.next().unwrap().starts_with("path,name,kind"));
        let body: Vec<&str> = lines.collect();
        assert_eq!(body.len(), 1);
        assert!(body[0].starts_with("/tmp/root,"));
        assert!(body[0].contains(",1024,1.0 KiB,"));
    }

    #[test]
    fn markdown_has_sections_and_escapes_pipes() {
        let output = export(&sample_report(), Format::Markdown).unwrap();
        assert!(output.contains("## Totals"));
        assert!(output.contains("## Top files"));
        assert!(output.contains("## Size map"));
        assert!(output.contains("```text"));
        assert!(output.contains("denied <access> & more"));
    }

    #[test]
    fn html_is_escaped() {
        let output = export(&sample_report(), Format::Html).unwrap();
        assert!(output.starts_with("<!doctype html>"));
        assert!(output.contains("&lt;access&gt;"));
        assert!(!output.contains("<access>"));
    }

    #[test]
    fn formats_parse_from_common_names() {
        assert_eq!("JSON".parse::<Format>().unwrap(), Format::Json);
        assert_eq!("md".parse::<Format>().unwrap(), Format::Markdown);
        assert_eq!("html".parse::<Format>().unwrap(), Format::Html);
        assert!("yaml".parse::<Format>().is_err());
    }

    #[test]
    fn default_report_options_are_sane() {
        let options = ReportOptions::default();
        assert_eq!(options.top_files, 20);
        assert!(format!("{options:?}").contains("ReportOptions"));
    }
}
