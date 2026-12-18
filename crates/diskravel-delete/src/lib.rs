//! Gated, auditable deletion for Diskravel (tasks 08 and 09).
//!
//! Deletion is the riskiest operation in a disk analyzer, so this crate is
//! built around four gates borrowed from `safety/gates.md`:
//!
//! 1. **path validation** — system directories and the user's home are blocked;
//! 2. **confirmation** — every plan needs an explicit confirmation;
//! 3. **phrase gate** — permanent deletion of more than 10 GiB requires the
//!    exact phrase [`PERMANENT_PHRASE`];
//! 4. **dry run** — [`DeletePlan`] can be inspected before anything is touched.
//!
//! Trash is the default mode. A plan is always built from fresh
//! [`std::fs::symlink_metadata`] calls, and symlinks are never followed: the
//! link itself is removed while its target is left alone. Every non-dry-run
//! execution appends a JSON line to a journal.
//!
//! ```no_run
//! use diskravel_delete::{DeletePlan, DeleteMode};
//!
//! let plan = DeletePlan::build(["/home/me/Downloads/old.iso"], DeleteMode::Trash);
//! println!("{} would be freed", plan.total_size);
//! # let _ = plan;
//! ```

use std::borrow::Cow;
use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize, Serializer};

/// Files above this threshold are highlighted in previews (100 MiB).
pub const LARGE_BYTES: u64 = 100 * 1024 * 1024;
/// Permanent deletions at or above this size need a typed phrase (10 GiB).
pub const PHRASE_BYTES: u64 = 10 * 1024 * 1024 * 1024;
/// Exact phrase required by the permanent-delete gate.
pub const PERMANENT_PHRASE: &str = "delete permanently";

/// How the selected paths should be removed.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DeleteMode {
    /// Move to the operating system trash (default).
    #[default]
    Trash,
    /// Remove irreversibly.
    Permanent,
}

impl DeleteMode {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Trash => "trash",
            Self::Permanent => "permanent",
        }
    }
}

/// Risk attached to one target.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Risk {
    Low,
    Medium,
    High,
    Critical,
}

impl Risk {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Critical => "critical",
        }
    }
}

/// One path inspected for deletion.
#[derive(Clone, Debug, Serialize)]
pub struct Target {
    #[serde(serialize_with = "serialize_display_path")]
    pub path: PathBuf,
    /// One of `file`, `directory`, `symlink`, `other` or `missing`.
    pub kind: String,
    /// Bytes occupied by files in the subtree (hard links may be counted twice).
    pub size: u64,
    pub files: u64,
    pub dirs: u64,
    pub risk: Risk,
    /// Set when a safety gate refuses to delete this path.
    pub blocked: Option<String>,
    /// Non-fatal problems found while measuring (permissions and the like).
    pub warnings: Vec<String>,
}

/// A preview of what a deletion would do.
#[derive(Clone, Debug, Serialize)]
pub struct DeletePlan {
    pub mode: DeleteMode,
    pub targets: Vec<Target>,
    pub total_size: u64,
    pub total_files: u64,
    pub total_dirs: u64,
    /// At least one safe target exists.
    pub executable: bool,
    /// A human must confirm before executing (always true for executable plans).
    pub requires_confirmation: bool,
    /// A typed phrase is required (permanent mode, large volume).
    pub requires_phrase: bool,
    /// The phrase the user has to type, when [`DeletePlan::requires_phrase`].
    pub phrase: Option<String>,
    /// Number of targets refused by the path-validation gate.
    pub blocked: usize,
}

impl DeletePlan {
    /// Inspects `paths` without touching them.
    ///
    /// Paths are made absolute, duplicates and nested targets are collapsed,
    /// and every target is measured from fresh metadata.
    pub fn build(paths: impl IntoIterator<Item = impl AsRef<Path>>, mode: DeleteMode) -> Self {
        let mut targets: Vec<Target> = Vec::new();
        for path in paths {
            let absolute = normalize(path.as_ref());
            if targets
                .iter()
                .any(|target| absolute.starts_with(&target.path))
            {
                continue;
            }
            targets.retain(|target| !target.path.starts_with(&absolute));
            targets.push(inspect(&absolute));
        }
        targets.sort_by(|a, b| a.path.cmp(&b.path));

        let total_size = targets.iter().map(|target| target.size).sum();
        let total_files = targets.iter().map(|target| target.files).sum();
        let total_dirs = targets.iter().map(|target| target.dirs).sum();
        let blocked = targets
            .iter()
            .filter(|target| target.blocked.is_some())
            .count();
        let executable = blocked == 0 && targets.iter().any(Target::exists);
        let phrase = Self::phrase_for(mode, total_size);

        Self {
            mode,
            targets,
            total_size,
            total_files,
            total_dirs,
            executable,
            requires_confirmation: executable,
            requires_phrase: phrase.is_some(),
            phrase,
            blocked,
        }
    }

    /// Phrase required by the permanent-delete gate for `total_size`.
    pub fn phrase_for(mode: DeleteMode, total_size: u64) -> Option<String> {
        (mode == DeleteMode::Permanent && total_size >= PHRASE_BYTES)
            .then(|| PERMANENT_PHRASE.to_string())
    }

    /// Checks the user-provided confirmation against the plan's gates.
    pub fn validate_confirmation(&self, confirmation: Option<&str>) -> Result<(), DeleteError> {
        if self.blocked > 0 {
            return Err(DeleteError::Blocked(self.blocked));
        }
        if !self.executable {
            return Err(DeleteError::NothingToDelete);
        }
        if self.requires_phrase && confirmation != Some(PERMANENT_PHRASE) {
            return Err(DeleteError::PhraseRequired);
        }
        Ok(())
    }
}

impl Target {
    fn exists(&self) -> bool {
        self.kind != "missing"
    }
}

/// Options for [`execute`].
#[derive(Clone, Debug, Default)]
pub struct DeleteRequest {
    /// Preview only; nothing is moved or removed.
    pub dry_run: bool,
    /// Typed phrase, required for large permanent deletions.
    pub confirmation: Option<String>,
    /// Journal file. `None` uses [`default_journal_path`] for real deletions.
    pub journal: Option<PathBuf>,
}

/// Per-target result status.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OutcomeStatus {
    Trashed,
    Deleted,
    WouldDelete,
    Blocked,
    Failed,
}

/// Result for one target.
#[derive(Clone, Debug, Serialize)]
pub struct TargetOutcome {
    #[serde(serialize_with = "serialize_display_path")]
    pub path: PathBuf,
    pub status: OutcomeStatus,
    pub size: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// Result of executing (or previewing) a plan.
#[derive(Clone, Debug, Serialize)]
pub struct DeleteOutcome {
    pub mode: DeleteMode,
    pub dry_run: bool,
    pub total_size: u64,
    pub results: Vec<TargetOutcome>,
    #[serde(serialize_with = "serialize_optional_display_path")]
    pub journal_path: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub journal_error: Option<String>,
}

impl DeleteOutcome {
    pub fn deleted(&self) -> usize {
        self.results
            .iter()
            .filter(|result| {
                matches!(
                    result.status,
                    OutcomeStatus::Trashed | OutcomeStatus::Deleted
                )
            })
            .count()
    }

    pub fn failures(&self) -> usize {
        self.results
            .iter()
            .filter(|result| {
                matches!(
                    result.status,
                    OutcomeStatus::Failed | OutcomeStatus::Blocked
                )
            })
            .count()
    }

    pub fn freed_bytes(&self) -> u64 {
        self.results
            .iter()
            .filter(|result| {
                matches!(
                    result.status,
                    OutcomeStatus::Trashed | OutcomeStatus::Deleted
                )
            })
            .map(|result| result.size)
            .sum()
    }
}

/// Errors that stop a deletion before any filesystem change.
#[derive(Debug)]
pub enum DeleteError {
    /// One or more targets matched the system-path blocklist.
    Blocked(usize),
    /// The typed phrase did not match [`PERMANENT_PHRASE`].
    PhraseRequired,
    /// Every target is missing, so there is nothing to do.
    NothingToDelete,
}

impl fmt::Display for DeleteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Blocked(count) => write!(
                f,
                "{count} target(s) match the system-path blocklist; refusing to delete"
            ),
            Self::PhraseRequired => write!(
                f,
                "permanent deletion of this size requires the phrase \"{PERMANENT_PHRASE}\""
            ),
            Self::NothingToDelete => write!(f, "no existing target to delete"),
        }
    }
}

impl std::error::Error for DeleteError {}

/// Executes a plan after re-checking every safety gate.
///
/// The function refuses the whole plan when any target is blocked. Individual
/// I/O failures are recorded in [`DeleteOutcome::results`] instead of aborting
/// the remaining targets. A journal entry is appended for real deletions.
pub fn execute(plan: &DeletePlan, request: &DeleteRequest) -> Result<DeleteOutcome, DeleteError> {
    if !request.dry_run {
        plan.validate_confirmation(request.confirmation.as_deref())?;
    }

    let mut results = Vec::with_capacity(plan.targets.len());
    for target in &plan.targets {
        let outcome = if let Some(reason) = &target.blocked {
            failed(target, OutcomeStatus::Blocked, reason.clone())
        } else if !target.exists() {
            failed(
                target,
                OutcomeStatus::Failed,
                "path does not exist".to_string(),
            )
        } else if let Some(reason) = protected_reason(&target.path) {
            failed(target, OutcomeStatus::Blocked, reason)
        } else if request.dry_run {
            TargetOutcome {
                path: target.path.clone(),
                status: OutcomeStatus::WouldDelete,
                size: target.size,
                message: None,
            }
        } else {
            perform(target, plan.mode)
        };
        results.push(outcome);
    }

    let mut journal_path = None;
    let mut journal_error = None;
    if !request.dry_run {
        let path = request.journal.clone().or_else(default_journal_path);
        if let Some(path) = path {
            match append_journal(&path, plan, &results) {
                Ok(()) => journal_path = Some(path),
                Err(error) => journal_error = Some(format!("{}: {error}", path.display())),
            }
        }
    }

    Ok(DeleteOutcome {
        mode: plan.mode,
        dry_run: request.dry_run,
        total_size: plan.total_size,
        results,
        journal_path,
        journal_error,
    })
}

fn failed(target: &Target, status: OutcomeStatus, message: String) -> TargetOutcome {
    TargetOutcome {
        path: target.path.clone(),
        status,
        size: target.size,
        message: Some(message),
    }
}

fn perform(target: &Target, mode: DeleteMode) -> TargetOutcome {
    let result = match mode {
        DeleteMode::Trash => trash::delete(&target.path).map_err(|error| error.to_string()),
        DeleteMode::Permanent => {
            remove_permanently(&target.path).map_err(|error| error.to_string())
        }
    };

    match result {
        Ok(()) => TargetOutcome {
            path: target.path.clone(),
            status: match mode {
                DeleteMode::Trash => OutcomeStatus::Trashed,
                DeleteMode::Permanent => OutcomeStatus::Deleted,
            },
            size: target.size,
            message: None,
        },
        Err(message) => failed(target, OutcomeStatus::Failed, message),
    }
}

fn remove_permanently(path: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        fs::remove_file(path)
    } else {
        fs::remove_dir_all(path)
    }
}

/// Default journal location: `<data-local>/diskravel/delete-journal.jsonl`.
pub fn default_journal_path() -> Option<PathBuf> {
    dirs::data_local_dir().map(|dir| dir.join("diskravel").join("delete-journal.jsonl"))
}

fn display_path(path: &Path) -> Cow<'_, str> {
    match path.to_str() {
        Some(path) => Cow::Borrowed(path),
        None => Cow::Owned(format!("{path:?}")),
    }
}

fn serialize_display_path<S: Serializer>(path: &Path, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&display_path(path))
}

fn serialize_optional_display_path<S: Serializer>(
    path: &Option<PathBuf>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    path.as_deref().map(display_path).serialize(serializer)
}

fn append_journal(path: &Path, plan: &DeletePlan, results: &[TargetOutcome]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let record = serde_json::json!({
        "timestamp_unix": unix_seconds(),
        "mode": plan.mode,
        "total_size": plan.total_size,
        "targets": plan.targets.iter().map(|target| display_path(&target.path)).collect::<Vec<_>>(),
        "results": results,
    });
    let mut options = fs::OpenOptions::new();
    options.create(true).append(true);
    // The journal records user paths; keep it private to the current user.
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    serde_json::to_writer(&mut file, &record)?;
    file.write_all(b"\n")
}

fn unix_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or_default()
}

fn inspect(path: &Path) -> Target {
    let mut warnings = Vec::new();
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) => {
            return Target {
                path: path.to_path_buf(),
                kind: "missing".to_string(),
                size: 0,
                files: 0,
                dirs: 0,
                risk: Risk::Low,
                blocked: protected_reason(path),
                warnings: vec![format!("cannot inspect: {error}")],
            };
        }
    };

    let file_type = metadata.file_type();
    let (kind, size, files, dirs) = if file_type.is_symlink() {
        ("symlink".to_string(), 0, 0, 0)
    } else if file_type.is_dir() {
        let (size, files, dirs) = measure_dir(path, &mut warnings);
        ("directory".to_string(), size, files, dirs + 1)
    } else if file_type.is_file() {
        ("file".to_string(), metadata.len(), 1, 0)
    } else {
        ("other".to_string(), 0, 0, 0)
    };

    let blocked = protected_reason(path);
    let risk = if blocked.is_some() {
        Risk::Critical
    } else if size >= PHRASE_BYTES || is_shallow(path) {
        Risk::High
    } else if size >= LARGE_BYTES {
        Risk::Medium
    } else {
        Risk::Low
    };

    Target {
        path: path.to_path_buf(),
        kind,
        size,
        files,
        dirs,
        risk,
        blocked,
        warnings,
    }
}

fn measure_dir(root: &Path, warnings: &mut Vec<String>) -> (u64, u64, u64) {
    let mut stack = vec![root.to_path_buf()];
    let mut files = 0;
    let mut dirs = 0;
    let mut size = 0;

    while let Some(dir) = stack.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(error) => {
                warnings.push(format!("cannot read {}: {error}", dir.display()));
                continue;
            }
        };
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    warnings.push(format!(
                        "cannot read an entry in {}: {error}",
                        dir.display()
                    ));
                    continue;
                }
            };
            let path = entry.path();
            let metadata = match fs::symlink_metadata(&path) {
                Ok(metadata) => metadata,
                Err(error) => {
                    warnings.push(format!("cannot inspect {}: {error}", path.display()));
                    continue;
                }
            };
            let file_type = metadata.file_type();
            if file_type.is_symlink() {
                continue;
            }
            if file_type.is_dir() {
                dirs += 1;
                stack.push(path);
            } else if file_type.is_file() {
                files += 1;
                size += metadata.len();
            }
        }
    }

    (size, files, dirs)
}

fn is_shallow(path: &Path) -> bool {
    path.components()
        .filter(|component| matches!(component, Component::Normal(_)))
        .count()
        <= 1
}

/// Returns a reason when `path` is protected by the system-path gate.
///
/// The gate works in two passes:
///
/// 1. the lexically normalised absolute path is compared with the blocklist;
/// 2. the target's **parent** is canonicalised so a symlinked ancestor cannot
///    smuggle a protected path past the lexical check (`~/sys -> /usr` makes
///    `~/sys/bin` resolve to `/usr/bin`).
///
/// The final component is intentionally left unresolved: deleting a symlink
/// removes only the link, while its target is untouched.
pub fn protected_reason(path: &Path) -> Option<String> {
    let path = normalize(path);
    if let Some(reason) = lexical_protected_reason(&path) {
        return Some(reason);
    }
    if let Some(resolved) = resolve_parent(&path) {
        if resolved != path {
            return lexical_protected_reason(&resolved);
        }
    }
    None
}

fn lexical_protected_reason(path: &Path) -> Option<String> {
    for (root, reason) in protected_roots() {
        let exact = same_path(path, &root);
        let inside = !is_root(&root) && is_inside(path, &root);
        if exact || inside {
            return Some(reason.to_string());
        }
    }
    if let Some(home) = dirs::home_dir() {
        if same_path(&normalize(&home), path) {
            return Some("the user's home directory itself".to_string());
        }
    }
    None
}

/// Canonicalises the parent directory and re-attaches the final component.
///
/// Returns `None` when the parent does not exist or cannot be inspected; the
/// lexical pass has already run in that case.
fn resolve_parent(path: &Path) -> Option<PathBuf> {
    let parent = path.parent()?;
    let name = path.file_name()?;
    let canonical = fs::canonicalize(parent).ok()?;
    Some(strip_verbatim(canonical).join(name))
}

/// `fs::canonicalize` returns a verbatim `\\?\` path on Windows; strip it so
/// the result compares with the blocklist entries.
#[cfg(windows)]
fn strip_verbatim(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\") {
        if let Some(unc) = rest.strip_prefix(r"UNC\") {
            return PathBuf::from(format!(r"\\{unc}"));
        }
        return PathBuf::from(rest);
    }
    path
}

#[cfg(not(windows))]
fn strip_verbatim(path: PathBuf) -> PathBuf {
    path
}

fn is_root(path: &Path) -> bool {
    path.parent().is_none()
}

/// Paths are case-sensitive on Unix and case-insensitive on Windows.
#[cfg(not(windows))]
fn same_path(left: &Path, right: &Path) -> bool {
    left == right
}

#[cfg(not(windows))]
fn is_inside(path: &Path, root: &Path) -> bool {
    path.starts_with(root)
}

#[cfg(windows)]
fn same_path(left: &Path, right: &Path) -> bool {
    windows_key(left) == windows_key(right)
}

#[cfg(windows)]
fn is_inside(path: &Path, root: &Path) -> bool {
    let path = windows_key(path);
    let root = windows_key(root);
    let root = root.trim_end_matches('\\');
    path.starts_with(&format!("{root}\\"))
}

#[cfg(windows)]
fn windows_key(path: &Path) -> String {
    path.to_string_lossy().to_lowercase().replace('/', "\\")
}

#[cfg(unix)]
fn protected_roots() -> Vec<(PathBuf, &'static str)> {
    [
        ("/", "the filesystem root"),
        ("/System", "a macOS system directory"),
        ("/Library/Apple", "a macOS system directory"),
        ("/usr", "a Unix system directory"),
        ("/bin", "a Unix system directory"),
        ("/sbin", "a Unix system directory"),
        ("/etc", "a Unix system directory"),
        ("/private/etc", "a Unix system directory"),
        ("/private/var/db", "a Unix system directory"),
        ("/proc", "a kernel pseudo-filesystem"),
        ("/sys", "a kernel pseudo-filesystem"),
        ("/dev", "a device pseudo-filesystem"),
        ("/boot", "a boot directory"),
    ]
    .into_iter()
    .map(|(path, reason)| (PathBuf::from(path), reason))
    .collect()
}

#[cfg(windows)]
fn protected_roots() -> Vec<(PathBuf, &'static str)> {
    let mut roots = vec![
        (PathBuf::from(r"C:\Windows"), "the Windows system directory"),
        (
            PathBuf::from(r"C:\Program Files"),
            "a Windows program directory",
        ),
        (
            PathBuf::from(r"C:\Program Files (x86)"),
            "a Windows program directory",
        ),
        (
            PathBuf::from(r"C:\ProgramData"),
            "a Windows system directory",
        ),
    ];
    for letter in 'A'..='Z' {
        roots.push((PathBuf::from(format!("{letter}:\\")), "a filesystem root"));
    }
    if let Some(system_root) = std::env::var_os("SystemRoot") {
        roots.push((PathBuf::from(system_root), "the Windows system directory"));
    }
    roots
}

#[cfg(not(any(unix, windows)))]
fn protected_roots() -> Vec<(PathBuf, &'static str)> {
    vec![(PathBuf::from("/"), "the filesystem root")]
}

/// Lexically absolutes a path and resolves `.` and `..` without touching disk.
fn normalize(path: &Path) -> PathBuf {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(path)
    };

    let mut normalized = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
            Component::RootDir => normalized.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            Component::Normal(part) => normalized.push(part),
        }
    }
    normalized
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::TempDir;

    use super::*;

    fn fixture() -> TempDir {
        let temp = tempfile::tempdir().unwrap();
        fs::create_dir_all(temp.path().join("sub")).unwrap();
        fs::write(temp.path().join("big.bin"), vec![0u8; 4096]).unwrap();
        fs::write(temp.path().join("sub/small.txt"), vec![0u8; 16]).unwrap();
        temp
    }

    #[test]
    fn plan_measures_files_and_directories() {
        let temp = fixture();
        let plan = DeletePlan::build([temp.path()], DeleteMode::Trash);
        assert_eq!(plan.targets.len(), 1);
        assert_eq!(plan.total_files, 2);
        assert_eq!(plan.total_size, 4112);
        assert_eq!(plan.total_dirs, 2);
        assert!(plan.executable);
        assert!(!plan.requires_phrase);
    }

    #[cfg(unix)]
    #[test]
    fn native_paths_with_invalid_utf8_serialize_in_plans_and_journals() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;

        let temp = fixture();
        let journal = temp.path().join("journal.jsonl");
        let mut plan = DeletePlan::build([temp.path().join("big.bin")], DeleteMode::Trash);
        let native_path = temp.path().join(OsStr::from_bytes(b"entry\xFF"));
        plan.targets[0].path = native_path.clone();
        let result = failed(&plan.targets[0], OutcomeStatus::Failed, "test".into());

        let preview = serde_json::to_value(&plan).unwrap();
        append_journal(&journal, &plan, &[result]).unwrap();
        let record: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(journal).unwrap()).unwrap();
        let display = preview["targets"][0]["path"].as_str().unwrap();

        assert!(display.contains("\\xFF"));
        assert_eq!(record["targets"][0], display);
        assert_eq!(record["results"][0]["path"], display);
        assert_eq!(plan.targets[0].path, native_path);
    }

    #[test]
    fn nested_targets_are_collapsed() {
        let temp = fixture();
        let plan = DeletePlan::build(
            [temp.path(), &temp.path().join("sub")],
            DeleteMode::Permanent,
        );
        assert_eq!(plan.targets.len(), 1);
        assert_eq!(plan.targets[0].path, normalize(temp.path()));
    }

    #[cfg(unix)]
    #[test]
    fn system_paths_are_blocked() {
        assert!(protected_reason(Path::new("/")).is_some());
        assert!(protected_reason(Path::new("/usr")).is_some());
        assert!(protected_reason(Path::new("/usr/local/bin/tool")).is_some());
        assert!(protected_reason(Path::new("/etc/hosts")).is_some());
        assert!(protected_reason(Path::new("/proc/1")).is_some());
    }

    #[cfg(windows)]
    #[test]
    fn system_paths_are_blocked() {
        assert!(protected_reason(Path::new(r"C:\")).is_some());
        assert!(protected_reason(Path::new(r"C:\Windows")).is_some());
        assert!(protected_reason(Path::new(r"c:\windows\System32")).is_some());
        assert!(protected_reason(Path::new(r"C:\Program Files\App")).is_some());
    }

    #[test]
    fn temporary_paths_are_not_blocked() {
        let temp = fixture();
        assert!(protected_reason(temp.path()).is_none());
    }

    #[test]
    fn dry_run_never_touches_the_filesystem() {
        let temp = fixture();
        let plan = DeletePlan::build([temp.path()], DeleteMode::Permanent);
        let outcome = execute(
            &plan,
            &DeleteRequest {
                dry_run: true,
                ..DeleteRequest::default()
            },
        )
        .unwrap();
        assert!(temp.path().exists());
        assert_eq!(outcome.results[0].status, OutcomeStatus::WouldDelete);
        assert_eq!(outcome.freed_bytes(), 0);
    }

    #[test]
    fn permanent_delete_removes_and_journals() {
        let temp = fixture();
        let journal = temp.path().join("journal.jsonl");
        let target = temp.path().join("big.bin");
        let plan = DeletePlan::build([&target], DeleteMode::Permanent);
        let outcome = execute(
            &plan,
            &DeleteRequest {
                journal: Some(journal.clone()),
                ..DeleteRequest::default()
            },
        )
        .unwrap();
        assert!(!target.exists());
        assert_eq!(outcome.deleted(), 1);
        assert_eq!(outcome.freed_bytes(), 4096);
        let line = fs::read_to_string(journal).unwrap();
        assert!(line.contains("\"mode\":\"permanent\""));
        assert!(line.contains("big.bin"));
    }

    #[cfg(unix)]
    #[test]
    fn blocked_plan_refuses_to_execute() {
        let plan = DeletePlan::build([Path::new("/usr")], DeleteMode::Trash);
        assert_eq!(plan.blocked, 1);
        let error = execute(&plan, &DeleteRequest::default()).unwrap_err();
        assert!(matches!(error, DeleteError::Blocked(1)));
    }

    #[cfg(windows)]
    #[test]
    fn blocked_plan_refuses_to_execute() {
        let plan = DeletePlan::build([Path::new(r"C:\Windows")], DeleteMode::Trash);
        assert_eq!(plan.blocked, 1);
        let error = execute(&plan, &DeleteRequest::default()).unwrap_err();
        assert!(matches!(error, DeleteError::Blocked(1)));
    }

    #[test]
    fn phrase_gate_uses_the_size_threshold() {
        assert_eq!(
            DeletePlan::phrase_for(DeleteMode::Permanent, PHRASE_BYTES),
            Some(PERMANENT_PHRASE.to_string())
        );
        assert_eq!(
            DeletePlan::phrase_for(DeleteMode::Trash, PHRASE_BYTES * 2),
            None
        );
        assert_eq!(
            DeletePlan::phrase_for(DeleteMode::Permanent, PHRASE_BYTES - 1),
            None
        );
    }

    #[test]
    fn missing_targets_are_reported_not_deleted() {
        let temp = fixture();
        let missing = temp.path().join("gone.bin");
        let plan = DeletePlan::build([&missing], DeleteMode::Permanent);
        assert!(!plan.executable);
        let outcome = execute(
            &plan,
            &DeleteRequest {
                dry_run: true,
                ..DeleteRequest::default()
            },
        )
        .unwrap();
        assert_eq!(outcome.results[0].status, OutcomeStatus::Failed);
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_are_removed_without_following() {
        use std::os::unix::fs::symlink;

        let temp = fixture();
        let link = temp.path().join("link");
        symlink(temp.path().join("big.bin"), &link).unwrap();
        let plan = DeletePlan::build([&link], DeleteMode::Permanent);
        assert_eq!(plan.total_size, 0);
        execute(
            &plan,
            &DeleteRequest {
                journal: Some(temp.path().join("journal.jsonl")),
                ..DeleteRequest::default()
            },
        )
        .unwrap();
        assert!(!link.exists());
        assert!(temp.path().join("big.bin").exists());
    }

    #[cfg(unix)]
    #[test]
    fn journal_is_private_to_the_user() {
        use std::os::unix::fs::PermissionsExt;

        let temp = fixture();
        let journal = temp.path().join("journal.jsonl");
        let target = temp.path().join("big.bin");
        let plan = DeletePlan::build([&target], DeleteMode::Permanent);
        execute(
            &plan,
            &DeleteRequest {
                journal: Some(journal.clone()),
                ..DeleteRequest::default()
            },
        )
        .unwrap();
        let mode = fs::metadata(&journal).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_parent_cannot_bypass_the_blocklist() {
        use std::os::unix::fs::symlink;

        let temp = fixture();
        let link = temp.path().join("sys");
        symlink("/usr", &link).unwrap();

        // `..\sys\bin` resolves to a protected directory through the link.
        assert!(protected_reason(&link.join("bin")).is_some());
        // The link itself stays deletable: only the link is removed.
        assert!(protected_reason(&link).is_none());
    }

    #[test]
    fn parent_traversal_is_normalised_before_the_gate() {
        let temp = fixture();
        let escaped = temp.path().join("sub").join("..").join("big.bin");
        assert_eq!(protected_reason(&escaped), None);
        // The normalised path no longer contains `..` and points at the file.
        assert_eq!(normalize(&escaped), normalize(&temp.path().join("big.bin")));
    }
}
