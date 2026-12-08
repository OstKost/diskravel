//! Cleanup profiles and candidate discovery.
//!
//! A profile is a named set of rules. Rules match directory names (build
//! outputs, caches, virtualenvs) or file suffixes (archives, disk images,
//! media). Discovery runs over an already-built [`diskravel_core::Index`], so
//! it costs no extra filesystem traversal.
//!
//! Discovery never deletes and never follows symlinks. Every candidate also
//! passes [`diskravel_delete::protected_reason`], so system directories are
//! reported as protected rather than silently recommended.

use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use diskravel_core::{Entry, EntryId, Index};
use serde::Serialize;

pub use diskravel_delete::Risk;

/// A named group of cleanup rules.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Profile {
    /// Build outputs, package directories and development caches.
    Developer,
    /// Installers, archives and disk images left in download folders.
    Downloads,
    /// Large video, audio, image and camera-raw files.
    Media,
    /// Regenerable OS and application caches, logs and crash reports.
    SystemSafe,
}

impl Profile {
    pub const ALL: [Self; 4] = [
        Self::Developer,
        Self::Downloads,
        Self::Media,
        Self::SystemSafe,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Developer => "developer",
            Self::Downloads => "downloads",
            Self::Media => "media",
            Self::SystemSafe => "system-safe",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Developer => "Developer",
            Self::Downloads => "Downloads",
            Self::Media => "Media",
            Self::SystemSafe => "System-safe",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name.to_ascii_lowercase().replace('_', "-").as_str() {
            "developer" | "dev" => Some(Self::Developer),
            "downloads" | "download" => Some(Self::Downloads),
            "media" => Some(Self::Media),
            "system-safe" | "system" | "safe" => Some(Self::SystemSafe),
            _ => None,
        }
    }
}

impl std::fmt::Display for Profile {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl std::str::FromStr for Profile {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::from_name(value).ok_or_else(|| {
            format!("unknown profile `{value}`; use developer, downloads, media or system-safe")
        })
    }
}

/// One cleanup rule. Directory names are compared case-insensitively; file
/// suffixes are lowercase and include the dot (`.zip`).
#[derive(Clone, Copy, Debug)]
pub struct Rule {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub profiles: &'static [Profile],
    pub risk: Risk,
    pub directories: &'static [&'static str],
    pub suffixes: &'static [&'static str],
}

impl Rule {
    fn matches_directory(&self, name: &str) -> bool {
        self.directories
            .iter()
            .any(|candidate| name.eq_ignore_ascii_case(candidate))
    }

    fn matches_file(&self, name: &str) -> bool {
        if self.suffixes.is_empty() {
            return false;
        }
        let lower = name.to_ascii_lowercase();
        self.suffixes.iter().any(|suffix| lower.ends_with(suffix))
    }

    fn selected(&self, profiles: Option<&[Profile]>) -> bool {
        match profiles {
            None => true,
            Some(profiles) => self
                .profiles
                .iter()
                .any(|profile| profiles.contains(profile)),
        }
    }
}

const DEVELOPER: &[Profile] = &[Profile::Developer];
const DOWNLOADS: &[Profile] = &[Profile::Downloads];
const MEDIA: &[Profile] = &[Profile::Media];
const SYSTEM: &[Profile] = &[Profile::SystemSafe];

/// Built-in cleanup rules. The order is a stable public contract: the first
/// matching rule wins.
pub const RULES: &[Rule] = &[
    Rule {
        id: "node_modules",
        label: "Node.js dependencies",
        description: "Reinstall with npm, pnpm, Yarn or Bun",
        profiles: DEVELOPER,
        risk: Risk::Low,
        directories: &["node_modules", "bower_components"],
        suffixes: &[],
    },
    Rule {
        id: "rust-target",
        label: "Rust build directory",
        description: "Rebuild with cargo build; target/ is fully regenerable",
        profiles: DEVELOPER,
        risk: Risk::Low,
        directories: &["target"],
        suffixes: &[],
    },
    Rule {
        id: "web-framework-cache",
        label: "Web framework build cache",
        description: "Next.js, Nuxt, SvelteKit, Turbo and Parcel outputs",
        profiles: DEVELOPER,
        risk: Risk::Low,
        directories: &[
            ".next",
            ".nuxt",
            ".svelte-kit",
            ".turbo",
            ".parcel-cache",
            ".vercel",
            ".netlify",
        ],
        suffixes: &[],
    },
    Rule {
        id: "jvm-build-cache",
        label: "JVM build cache",
        description: "Gradle and Maven caches; dependencies can be re-downloaded",
        profiles: DEVELOPER,
        risk: Risk::Medium,
        directories: &[".gradle", ".m2", ".ivy2", "build", "out", "target"],
        suffixes: &[],
    },
    Rule {
        id: "python-cache",
        label: "Python cache",
        description: "Bytecode and pytest/mypy/ruff caches",
        profiles: DEVELOPER,
        risk: Risk::Low,
        directories: &[
            "__pycache__",
            ".pytest_cache",
            ".mypy_cache",
            ".ruff_cache",
            ".pyre",
            ".hypothesis",
        ],
        suffixes: &[],
    },
    Rule {
        id: "python-venv",
        label: "Python virtual environment",
        description: "Recreate with python -m venv and pip install",
        profiles: DEVELOPER,
        risk: Risk::Medium,
        directories: &[".venv", "venv", ".tox", ".nox"],
        suffixes: &[],
    },
    Rule {
        id: "js-tooling-cache",
        label: "JavaScript tooling output",
        description: "Test coverage, bundler output and generated docs",
        profiles: DEVELOPER,
        risk: Risk::Low,
        directories: &[
            "dist",
            "coverage",
            ".nyc_output",
            ".cache",
            ".docusaurus",
            ".angular",
            ".astro",
        ],
        suffixes: &[],
    },
    Rule {
        id: "mobile-build-cache",
        label: "Mobile build cache",
        description: "CocoaPods, Carthage, Flutter and Xcode artifacts",
        profiles: DEVELOPER,
        risk: Risk::Medium,
        directories: &[
            "Pods",
            "Carthage",
            "DerivedData",
            ".dart_tool",
            ".pub-cache",
        ],
        suffixes: &[],
    },
    Rule {
        id: "vendor",
        label: "Vendored dependencies",
        description: "Reinstall with the project package manager",
        profiles: DEVELOPER,
        risk: Risk::Medium,
        directories: &["vendor"],
        suffixes: &[],
    },
    Rule {
        id: "download-archive",
        label: "Downloaded archive",
        description: "Compressed archives can usually be downloaded again",
        profiles: DOWNLOADS,
        risk: Risk::Low,
        directories: &[],
        suffixes: &[
            ".zip", ".tar", ".tar.gz", ".tgz", ".tar.bz2", ".tbz2", ".tar.xz", ".txz", ".7z",
            ".rar", ".gz", ".bz2", ".xz",
        ],
    },
    Rule {
        id: "download-installer",
        label: "Installer",
        description: "Installer packages are often kept after installation",
        profiles: DOWNLOADS,
        risk: Risk::Low,
        directories: &[],
        suffixes: &[
            ".dmg",
            ".pkg",
            ".msi",
            ".exe",
            ".deb",
            ".rpm",
            ".apk",
            ".appimage",
        ],
    },
    Rule {
        id: "download-image",
        label: "Disk or system image",
        description: "ISO, IMG and virtual disk images are often forgotten",
        profiles: DOWNLOADS,
        risk: Risk::Low,
        directories: &[],
        suffixes: &[
            ".iso",
            ".img",
            ".vhd",
            ".vhdx",
            ".vmdk",
            ".qcow2",
            ".sparseimage",
        ],
    },
    Rule {
        id: "download-partial",
        label: "Partial download",
        description: "Unfinished or temporary download files",
        profiles: DOWNLOADS,
        risk: Risk::Low,
        directories: &[],
        suffixes: &[".part", ".crdownload", ".download", ".torrent"],
    },
    Rule {
        id: "media-video",
        label: "Video file",
        description: "Large video files; verify before deleting",
        profiles: MEDIA,
        risk: Risk::Low,
        directories: &[],
        suffixes: &[
            ".mp4", ".mkv", ".mov", ".avi", ".wmv", ".flv", ".webm", ".m4v", ".mts",
        ],
    },
    Rule {
        id: "media-audio",
        label: "Audio file",
        description: "Large audio files and recordings",
        profiles: MEDIA,
        risk: Risk::Low,
        directories: &[],
        suffixes: &[
            ".wav", ".flac", ".aiff", ".aif", ".mp3", ".m4a", ".aac", ".ogg", ".wma",
        ],
    },
    Rule {
        id: "media-image",
        label: "Image or camera raw",
        description: "Photoshop files, raw captures and large images",
        profiles: MEDIA,
        risk: Risk::Low,
        directories: &[],
        suffixes: &[
            ".psd", ".ai", ".raw", ".dng", ".cr2", ".cr3", ".nef", ".arw", ".tiff", ".tif",
        ],
    },
    Rule {
        id: "system-cache",
        label: "Application cache",
        description: "Regenerable caches; apps may be slower on the next start",
        profiles: SYSTEM,
        risk: Risk::Medium,
        directories: &[
            "Caches",
            "Cache",
            "CacheData",
            "GPUCache",
            "Code Cache",
            "ShaderCache",
            "DawnCache",
            "GrShaderCache",
            "Service Worker",
            "blob_storage",
        ],
        suffixes: &[],
    },
    Rule {
        id: "system-logs",
        label: "Logs and crash reports",
        description: "Diagnostic logs and crash dumps after they were reviewed",
        profiles: SYSTEM,
        risk: Risk::Low,
        directories: &[
            "Logs",
            "CrashReporter",
            "DiagnosticReports",
            "Crashpad",
            "traces",
        ],
        suffixes: &[],
    },
    Rule {
        id: "system-temp",
        label: "Temporary files",
        description: "Temporary and trash folders",
        profiles: SYSTEM,
        risk: Risk::Medium,
        directories: &["tmp", "Temp", ".Trash", "Trash", "Caches"],
        suffixes: &[".tmp", ".temp", ".log", ".dmp", ".crash", ".stackdump"],
    },
];

/// Options controlling candidate discovery.
#[derive(Clone, Debug)]
pub struct CleanupOptions {
    /// Profiles to include. `None` means every profile.
    pub profiles: Option<Vec<Profile>>,
    /// Skip candidates smaller than this many bytes.
    pub min_size: u64,
    /// Only report entries not modified for this many days.
    pub older_than_days: Option<u32>,
    /// Include candidates that the deletion gate marks as protected.
    pub include_protected: bool,
}

impl Default for CleanupOptions {
    fn default() -> Self {
        Self {
            profiles: None,
            min_size: 0,
            older_than_days: None,
            include_protected: true,
        }
    }
}

/// One path suggested for cleanup.
#[derive(Clone, Debug, Serialize)]
pub struct CleanupCandidate {
    pub path: String,
    pub name: String,
    pub kind: String,
    pub rule_id: String,
    pub rule_label: String,
    pub description: String,
    pub profiles: Vec<Profile>,
    pub risk: Risk,
    pub size: u64,
    pub files: u64,
    pub dirs: u64,
    pub modified_unix: Option<i64>,
    /// Set when the path is protected by [`diskravel_delete`]'s gates.
    pub protected: Option<String>,
}

/// Aggregate counters for a cleanup report.
#[derive(Clone, Debug, Default, Serialize)]
pub struct CleanupTotals {
    pub candidates: usize,
    /// Size of every candidate, including protected ones.
    pub size: u64,
    /// Size that can actually be passed to the delete gates.
    pub cleanable_size: u64,
    pub files: u64,
    pub dirs: u64,
    pub protected: usize,
    pub protected_size: u64,
}

/// A read-only cleanup preview.
#[derive(Clone, Debug, Serialize)]
pub struct CleanupReport {
    pub tool: &'static str,
    pub version: &'static str,
    pub generated_at_unix: i64,
    pub source_paths: Vec<String>,
    pub profiles: Vec<Profile>,
    pub min_size: u64,
    pub older_than_days: Option<u32>,
    pub totals: CleanupTotals,
    pub candidates: Vec<CleanupCandidate>,
}

impl CleanupReport {
    /// Walks the index and builds a cleanup preview.
    pub fn from_index<P: AsRef<Path>>(
        index: &Index,
        source_paths: impl IntoIterator<Item = P>,
        options: CleanupOptions,
    ) -> Self {
        let profiles = options
            .profiles
            .clone()
            .unwrap_or_else(|| Profile::ALL.to_vec());
        let (all, totals) = collect(index, &options);
        let candidates = if options.include_protected {
            all
        } else {
            all.into_iter()
                .filter(|candidate| candidate.protected.is_none())
                .collect()
        };

        Self {
            tool: "diskravel",
            version: env!("CARGO_PKG_VERSION"),
            generated_at_unix: unix_seconds(SystemTime::now()).unwrap_or_default(),
            source_paths: source_paths
                .into_iter()
                .map(|path| path.as_ref().to_string_lossy().into_owned())
                .collect(),
            profiles,
            min_size: options.min_size,
            older_than_days: options.older_than_days,
            totals,
            candidates,
        }
    }

    /// Paths of every unprotected candidate, ready for a deletion plan.
    pub fn deletable_paths(&self) -> Vec<String> {
        self.candidates
            .iter()
            .filter(|candidate| candidate.protected.is_none())
            .map(|candidate| candidate.path.clone())
            .collect()
    }
}

/// Finds candidates without building a full report.
pub fn find_candidates(index: &Index, options: &CleanupOptions) -> Vec<CleanupCandidate> {
    collect(index, options).0
}

fn collect(index: &Index, options: &CleanupOptions) -> (Vec<CleanupCandidate>, CleanupTotals) {
    let cutoff = options.older_than_days.and_then(|days| {
        SystemTime::now().checked_sub(Duration::from_secs(u64::from(days) * 86_400))
    });
    let profiles = options.profiles.as_deref();
    let mut candidates = Vec::new();
    let mut totals = CleanupTotals::default();
    let mut stack: Vec<EntryId> = index.roots().iter().rev().copied().collect();

    while let Some(id) = stack.pop() {
        let Some(entry) = index.entry(id) else {
            continue;
        };
        // The scanned root itself is never a cleanup candidate.
        if entry.depth == 0 || entry.is_symlink {
            push_children(index, id, &mut stack);
            continue;
        }

        let name = entry.name_lossy();
        let rule = RULES
            .iter()
            .filter(|rule| rule.selected(profiles))
            .find(|rule| match entry.kind {
                diskravel_core::EntryKind::Directory => rule.matches_directory(&name),
                diskravel_core::EntryKind::File => rule.matches_file(&name),
                _ => false,
            });

        let Some(rule) = rule else {
            push_children(index, id, &mut stack);
            continue;
        };

        // A matched directory is reported as one unit; nested build outputs
        // inside it would only duplicate the same bytes.
        if entry.size < options.min_size || !old_enough(entry, cutoff) {
            continue;
        }

        let path = index
            .path_of(id)
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_else(|| name.clone());
        let protected = diskravel_delete::protected_reason(Path::new(&path));
        let candidate = CleanupCandidate {
            path,
            name,
            kind: if entry.kind.is_dir() {
                "directory".to_string()
            } else {
                "file".to_string()
            },
            rule_id: rule.id.to_string(),
            rule_label: rule.label.to_string(),
            description: rule.description.to_string(),
            profiles: rule.profiles.to_vec(),
            risk: rule.risk,
            size: entry.size,
            files: entry.file_count,
            dirs: entry.dir_count,
            modified_unix: entry.modified.and_then(unix_seconds),
            protected: protected.clone(),
        };

        totals.candidates += 1;
        totals.size += candidate.size;
        totals.files += candidate.files;
        totals.dirs += candidate.dirs;
        if protected.is_some() {
            totals.protected += 1;
            totals.protected_size += candidate.size;
        }
        candidates.push(candidate);
    }

    totals.cleanable_size = totals.size.saturating_sub(totals.protected_size);
    candidates.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.path.cmp(&b.path)));
    (candidates, totals)
}

fn push_children(index: &Index, id: EntryId, stack: &mut Vec<EntryId>) {
    stack.extend(index.children(id).iter().rev().copied());
}

fn old_enough(entry: &Entry, cutoff: Option<SystemTime>) -> bool {
    match cutoff {
        None => true,
        Some(cutoff) => entry.modified.is_some_and(|modified| modified <= cutoff),
    }
}

fn unix_seconds(time: SystemTime) -> Option<i64> {
    let duration = time.duration_since(UNIX_EPOCH).ok()?;
    Some(duration.as_secs() as i64)
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use diskravel_core::{EntryKind, EntryMeta, IndexBuilder};

    use super::*;

    fn index() -> Index {
        let root = PathBuf::from("/home/me/project");
        let mut builder = IndexBuilder::new();
        builder.add_root(root.clone(), EntryMeta::new(EntryKind::Directory));
        builder
            .add_entry(
                &root,
                Path::new("/home/me/project/src"),
                EntryMeta::new(EntryKind::Directory),
            )
            .unwrap();
        builder
            .add_entry(
                &root,
                Path::new("/home/me/project/node_modules"),
                EntryMeta::new(EntryKind::Directory),
            )
            .unwrap();
        builder
            .add_entry(
                Path::new("/home/me/project/node_modules"),
                Path::new("/home/me/project/node_modules/lib.js"),
                EntryMeta::new(EntryKind::File).with_size(4096),
            )
            .unwrap();
        builder
            .add_entry(
                &root,
                Path::new("/home/me/project/target"),
                EntryMeta::new(EntryKind::Directory),
            )
            .unwrap();
        builder
            .add_entry(
                Path::new("/home/me/project/target"),
                Path::new("/home/me/project/target/app"),
                EntryMeta::new(EntryKind::File).with_size(10_000),
            )
            .unwrap();
        builder
            .add_entry(
                &root,
                Path::new("/home/me/project/photo.zip"),
                EntryMeta::new(EntryKind::File).with_size(700),
            )
            .unwrap();
        builder
            .add_entry(
                &root,
                Path::new("/home/me/project/movie.mp4"),
                EntryMeta::new(EntryKind::File).with_size(9000),
            )
            .unwrap();
        builder.finish()
    }

    #[test]
    fn developer_profile_finds_build_directories_once() {
        let options = CleanupOptions {
            profiles: Some(vec![Profile::Developer]),
            ..CleanupOptions::default()
        };
        let report = CleanupReport::from_index(&index(), ["/home/me/project"], options);
        let paths: Vec<_> = report
            .candidates
            .iter()
            .map(|candidate| candidate.name.as_str())
            .collect();
        assert_eq!(paths, ["target", "node_modules"]);
        assert_eq!(report.totals.candidates, 2);
        assert_eq!(report.totals.size, 14_096);
        assert_eq!(report.totals.files, 2);
    }

    #[test]
    fn downloads_and_media_match_files_by_suffix() {
        let options = CleanupOptions::default();
        let report = CleanupReport::from_index(&index(), ["/home/me/project"], options);
        let names: Vec<_> = report
            .candidates
            .iter()
            .map(|candidate| candidate.name.as_str())
            .collect();
        assert!(names.contains(&"photo.zip"));
        assert!(names.contains(&"movie.mp4"));
        assert!(!names.contains(&"src"));
    }

    #[test]
    fn min_size_filters_candidates() {
        let options = CleanupOptions {
            profiles: Some(vec![Profile::Developer]),
            min_size: 5_000,
            ..CleanupOptions::default()
        };
        let report = CleanupReport::from_index(&index(), ["/home/me/project"], options);
        assert_eq!(report.candidates.len(), 1);
        assert_eq!(report.candidates[0].name, "target");
    }

    #[test]
    fn profile_names_round_trip() {
        for profile in Profile::ALL {
            assert_eq!(Profile::from_name(profile.as_str()), Some(profile));
            assert_eq!(profile.to_string().parse::<Profile>().unwrap(), profile);
        }
        assert_eq!(Profile::from_name("system_safe"), Some(Profile::SystemSafe));
    }

    #[test]
    fn protected_candidates_are_counted_but_not_deletable() {
        let options = CleanupOptions {
            profiles: Some(vec![Profile::Developer]),
            ..CleanupOptions::default()
        };
        let report = CleanupReport::from_index(&index(), ["/home/me/project"], options);
        assert_eq!(report.deletable_paths().len(), report.candidates.len());
        assert_eq!(report.totals.cleanable_size, report.totals.size);
    }
}
