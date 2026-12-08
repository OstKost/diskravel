//! Cross-platform filesystem adapters for Diskravel.
//!
//! The scanner only talks to this crate, never to `std::fs` platform
//! extensions directly. Each adapter exposes the same information:
//!
//! * entry kind (including symlinks and Windows reparse points);
//! * logical size and modification time;
//! * a stable [`FileId`] for hard-link and cycle detection;
//! * hidden/reparse flags;
//! * the device/volume id used to keep a scan on one filesystem.
//!
//! IO errors are returned as-is. Callers decide whether an error is fatal;
//! the scanner treats every entry-level error as a non-fatal issue.

pub mod platform;

use std::ffi::OsString;
use std::fs::{self, Metadata};
use std::io;
use std::path::Path;
use std::time::SystemTime;

pub use diskravel_core::FileId;
pub use platform::Platform;

/// Kind of a filesystem entry as seen by the scanner.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FsEntryKind {
    File,
    Directory,
    /// Symlink, junction or reparse point that was not followed.
    Symlink,
    Other,
}

impl FsEntryKind {
    pub const fn is_dir(self) -> bool {
        matches!(self, Self::Directory)
    }

    pub const fn is_file(self) -> bool {
        matches!(self, Self::File)
    }
}

/// Platform-neutral metadata for one directory entry.
#[derive(Clone, Debug)]
pub struct FsEntryInfo {
    pub kind: FsEntryKind,
    pub len: u64,
    pub modified: Option<SystemTime>,
    pub file_id: Option<FileId>,
    pub link_count: u32,
    pub is_hidden: bool,
    /// The directory entry itself is a symlink/reparse point (even when
    /// `follow_symlinks` made `kind` describe the target).
    pub is_symlink: bool,
    /// Windows reparse point (symlink, junction, mount point).
    pub is_reparse_point: bool,
    /// Device/volume id used for filesystem-boundary checks.
    pub device: Option<u64>,
}

impl FsEntryInfo {
    pub const fn is_dir(&self) -> bool {
        self.kind.is_dir()
    }

    pub const fn is_file(&self) -> bool {
        self.kind.is_file()
    }
}

/// Inspects a path with the requested symlink policy.
///
/// * `follow_symlinks == false`: a symlink/junction is returned as
///   [`FsEntryKind::Symlink`] with `len == 0`; it is never treated as its
///   target.
/// * `follow_symlinks == true`: the target is inspected. A broken link returns
///   an IO error instead of being silently ignored.
pub fn inspect(path: &Path, follow_symlinks: bool) -> io::Result<FsEntryInfo> {
    let io_path = platform::io_path(path);
    let link_meta = fs::symlink_metadata(io_path.as_ref())?;
    let is_reparse = platform::is_reparse_point(&link_meta);
    let is_symlink = link_meta.file_type().is_symlink() || is_reparse;

    if is_symlink {
        if follow_symlinks {
            let target_meta = fs::metadata(io_path.as_ref())?;
            Ok(build_info(path, &target_meta, true, is_reparse))
        } else {
            let mut info = build_info(path, &link_meta, true, is_reparse);
            info.kind = FsEntryKind::Symlink;
            info.len = 0;
            Ok(info)
        }
    } else {
        Ok(build_info(path, &link_meta, false, is_reparse))
    }
}

/// Opens a directory for iteration, using extended-length paths on Windows.
pub fn read_dir(path: &Path) -> io::Result<fs::ReadDir> {
    let io_path = platform::io_path(path);
    fs::read_dir(io_path.as_ref())
}

/// `symlink_metadata` with extended-length path support on Windows.
pub fn symlink_metadata(path: &Path) -> io::Result<Metadata> {
    let io_path = platform::io_path(path);
    fs::symlink_metadata(io_path.as_ref())
}

/// `metadata` (following symlinks) with extended-length path support.
pub fn metadata(path: &Path) -> io::Result<Metadata> {
    let io_path = platform::io_path(path);
    fs::metadata(io_path.as_ref())
}

/// Lists extended attributes of a path without following symlinks.
///
/// Supported on macOS and Linux. Windows has alternate data streams rather
/// than POSIX xattrs, so this returns [`io::ErrorKind::Unsupported`] there.
pub fn list_extended_attributes(path: &Path) -> io::Result<Vec<OsString>> {
    platform::list_extended_attributes(path)
}

fn build_info(path: &Path, meta: &Metadata, is_symlink: bool, is_reparse: bool) -> FsEntryInfo {
    let file_type = meta.file_type();
    let kind = if file_type.is_dir() {
        FsEntryKind::Directory
    } else if file_type.is_file() {
        FsEntryKind::File
    } else {
        FsEntryKind::Other
    };
    let name = path.file_name().unwrap_or(path.as_os_str());
    let platform_info = platform::file_metadata_info(path, meta);
    FsEntryInfo {
        kind,
        len: if kind.is_file() { meta.len() } else { 0 },
        modified: meta.modified().ok(),
        file_id: platform_info.file_id,
        link_count: platform_info.link_count,
        is_hidden: platform::is_hidden(meta, name),
        is_symlink,
        is_reparse_point: is_reparse,
        device: platform_info.device,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn inspects_regular_file_and_directory() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("hello.txt");
        let mut handle = fs::File::create(&file).unwrap();
        handle.write_all(b"hello").unwrap();
        drop(handle);

        let file_info = inspect(&file, false).unwrap();
        assert_eq!(file_info.kind, FsEntryKind::File);
        assert_eq!(file_info.len, 5);
        assert!(file_info.file_id.is_some());
        assert!(!file_info.is_symlink);

        let dir_info = inspect(temp.path(), false).unwrap();
        assert_eq!(dir_info.kind, FsEntryKind::Directory);
        assert_eq!(dir_info.len, 0);
    }

    #[test]
    fn hidden_detection_matches_platform() {
        let temp = tempfile::tempdir().unwrap();
        let visible = temp.path().join("visible");
        fs::write(&visible, b"x").unwrap();
        assert!(!inspect(&visible, false).unwrap().is_hidden);

        #[cfg(unix)]
        {
            // Unix: a leading dot marks a file as hidden.
            let hidden = temp.path().join(".hidden");
            fs::write(&hidden, b"x").unwrap();
            assert!(inspect(&hidden, false).unwrap().is_hidden);
        }

        #[cfg(windows)]
        {
            // Windows: the FILE_ATTRIBUTE_HIDDEN attribute marks a file.
            let hidden = temp.path().join("hidden");
            fs::write(&hidden, b"x").unwrap();
            let status = std::process::Command::new("attrib")
                .arg("+h")
                .arg(&hidden)
                .status()
                .unwrap();
            assert!(status.success(), "attrib +h failed");
            assert!(inspect(&hidden, false).unwrap().is_hidden);
        }
    }

    #[cfg(unix)]
    #[test]
    fn symlink_is_not_followed_by_default() {
        use std::os::unix::fs::symlink;
        let temp = tempfile::tempdir().unwrap();
        let target = temp.path().join("target");
        let link = temp.path().join("link");
        fs::write(&target, b"1234567890").unwrap();
        symlink(&target, &link).unwrap();

        let info = inspect(&link, false).unwrap();
        assert_eq!(info.kind, FsEntryKind::Symlink);
        assert_eq!(info.len, 0);
        assert!(info.is_symlink);

        let info = inspect(&link, true).unwrap();
        assert_eq!(info.kind, FsEntryKind::File);
        assert_eq!(info.len, 10);
        assert!(info.is_symlink);
    }

    #[cfg(unix)]
    #[test]
    fn broken_symlink_only_errors_when_followed() {
        use std::os::unix::fs::symlink;
        let temp = tempfile::tempdir().unwrap();
        let link = temp.path().join("broken");
        symlink(temp.path().join("missing"), &link).unwrap();
        assert_eq!(inspect(&link, false).unwrap().kind, FsEntryKind::Symlink);
        assert!(inspect(&link, true).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn hard_link_count_and_identity_are_available() {
        let temp = tempfile::tempdir().unwrap();
        let first = temp.path().join("first");
        let second = temp.path().join("second");
        fs::write(&first, b"data").unwrap();
        fs::hard_link(&first, &second).unwrap();

        let a = inspect(&first, false).unwrap();
        let b = inspect(&second, false).unwrap();
        assert_eq!(a.link_count, 2);
        assert_eq!(a.file_id, b.file_id);
    }

    #[cfg(unix)]
    #[test]
    fn lists_extended_attributes() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("xattr");
        fs::write(&file, b"x").unwrap();
        let name = if cfg!(target_os = "macos") {
            "com.diskravel.test"
        } else {
            "user.diskravel.test"
        };
        match xattr::set(&file, name, b"value") {
            Ok(()) => {
                let attrs = list_extended_attributes(&file).unwrap();
                assert!(attrs.iter().any(|attr| attr == name));
            }
            Err(error) if error.kind() == io::ErrorKind::Unsupported => {}
            Err(error) => panic!("failed to set xattr: {error}"),
        }
    }

    #[test]
    fn io_path_is_stable_on_native_platforms() {
        let path = Path::new("/tmp/example");
        assert_eq!(platform::io_path(path).as_ref(), path);
    }
}
