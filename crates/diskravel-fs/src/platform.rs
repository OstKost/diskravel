//! Platform-specific filesystem adapters.
//!
//! Everything in this module has the same signature on Windows, macOS and
//! Linux. Unsupported concepts degrade gracefully instead of failing the scan:
//! for example extended attributes return `Unsupported` on Windows.

use std::ffi::{OsStr, OsString};
use std::fs::Metadata;
use std::io;
use std::path::{Path, PathBuf};

use diskravel_core::FileId;

/// Host platform reported by the adapter.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Platform {
    Windows,
    MacOs,
    Linux,
    Other(&'static str),
}

impl Platform {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Windows => "windows",
            Self::MacOs => "macos",
            Self::Linux => "linux",
            Self::Other(name) => name,
        }
    }
}

pub fn current() -> Platform {
    if cfg!(target_os = "windows") {
        Platform::Windows
    } else if cfg!(target_os = "macos") {
        Platform::MacOs
    } else if cfg!(target_os = "linux") {
        Platform::Linux
    } else {
        Platform::Other(std::env::consts::OS)
    }
}

/// Platform metadata that is not available in [`Metadata`] on every OS.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FileMetadataInfo {
    /// Stable identity for hard-link and directory-cycle detection.
    pub file_id: Option<FileId>,
    /// Number of hard links to the file.
    pub link_count: u32,
    /// Device/volume id used to keep a scan on the requested filesystem.
    pub device: Option<u64>,
}

impl Default for FileMetadataInfo {
    fn default() -> Self {
        Self {
            file_id: None,
            link_count: 1,
            device: None,
        }
    }
}

/// Reads the platform metadata needed by the scanner.
///
/// On Unix this is a pure read of `st_dev`, `st_ino` and `st_nlink`. On Windows
/// the stable `MetadataExt` accessors are not available yet, so one
/// `CreateFileW` + `GetFileInformationByHandle` call per entry is used. The
/// scanner calls this once per entry.
pub fn file_metadata_info(path: &Path, meta: &Metadata) -> FileMetadataInfo {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let _ = path;
        FileMetadataInfo {
            file_id: Some(FileId::new(meta.dev(), meta.ino())),
            link_count: meta.nlink().try_into().unwrap_or(u32::MAX),
            device: Some(meta.dev()),
        }
    }
    #[cfg(windows)]
    {
        let _ = meta;
        let Some(raw) = windows::file_information(path) else {
            return FileMetadataInfo::default();
        };
        FileMetadataInfo {
            file_id: Some(FileId::new(
                u64::from(raw.dwVolumeSerialNumber),
                (u64::from(raw.nFileIndexHigh) << 32) | u64::from(raw.nFileIndexLow),
            )),
            link_count: raw.nNumberOfLinks.max(1),
            device: Some(u64::from(raw.dwVolumeSerialNumber)),
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (path, meta);
        FileMetadataInfo::default()
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod windows {
    use std::os::windows::ffi::OsStrExt;

    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
        FILE_FLAG_BACKUP_SEMANTICS, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
        OPEN_EXISTING,
    };

    use super::io_path;
    use std::path::Path;

    pub(super) fn file_information(path: &Path) -> Option<BY_HANDLE_FILE_INFORMATION> {
        let io_path = io_path(path);
        let mut wide: Vec<u16> = io_path.as_os_str().encode_wide().collect();
        wide.push(0);

        // Zero desired access is enough for GetFileInformationByHandle. The
        // backup-semantics flag is required to open directories.
        let handle = unsafe {
            CreateFileW(
                wide.as_ptr(),
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                std::ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS,
                std::ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return None;
        }

        let mut information = BY_HANDLE_FILE_INFORMATION::default();
        let ok = unsafe { GetFileInformationByHandle(handle, &mut information) } != 0;
        unsafe {
            CloseHandle(handle);
        }
        ok.then_some(information)
    }
}

/// Dotfiles on Unix, `FILE_ATTRIBUTE_HIDDEN` on Windows.
pub fn is_hidden(meta: &Metadata, name: &OsStr) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let _ = meta;
        name.as_bytes().first() == Some(&b'.')
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_HIDDEN: u32 = 0x0000_0002;
        let _ = name;
        meta.file_attributes() & FILE_ATTRIBUTE_HIDDEN != 0
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (meta, name);
        false
    }
}

/// Windows reparse point (symlink, junction, mount point). Always `false` on
/// Unix, where symlinks are detected through [`Metadata::file_type`].
pub fn is_reparse_point(meta: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;
        meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    {
        let _ = meta;
        false
    }
}

/// Path used for IO.
///
/// On Windows this adds the `\\?\` extended-length prefix to absolute disk and
/// UNC paths, which lets the scanner handle paths longer than `MAX_PATH`
/// without changing the paths stored in the index. On Unix the path is
/// borrowed unchanged.
pub fn io_path(path: &Path) -> std::borrow::Cow<'_, Path> {
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};

        let Some(Component::Prefix(prefix)) = path.components().next() else {
            return std::borrow::Cow::Borrowed(path);
        };
        match prefix.kind() {
            // Already verbatim (\\?\...) or a device namespace path.
            Prefix::VerbatimDisk(_)
            | Prefix::VerbatimUNC(_, _)
            | Prefix::Verbatim(_)
            | Prefix::DeviceNS(_) => std::borrow::Cow::Borrowed(path),
            Prefix::UNC(server, share) => {
                let mut out = OsString::from(r"\\?\UNC\");
                out.push(server);
                out.push("\\");
                out.push(share);
                let rest: PathBuf = path.components().skip(1).collect();
                out.push(rest.as_os_str());
                std::borrow::Cow::Owned(PathBuf::from(out))
            }
            Prefix::Disk(_) if path.is_absolute() => {
                let mut out = OsString::from(r"\\?\");
                out.push(path.as_os_str());
                std::borrow::Cow::Owned(PathBuf::from(out))
            }
            Prefix::Disk(_) => std::borrow::Cow::Borrowed(path),
        }
    }
    #[cfg(not(windows))]
    {
        std::borrow::Cow::Borrowed(path)
    }
}

/// Converts an extended-length Windows path (`\\?\C:\...`,
/// `\\?\UNC\server\share\...`) back to its normal form.
///
/// `ReadDir` returns child paths prefixed with the path that was passed to
/// `read_dir`; because [`io_path`] uses the extended form, the scanner strips
/// it again before storing paths in the index. This keeps index paths stable
/// and independent of the long-path workaround. On Unix the input is returned
/// unchanged.
pub fn strip_verbatim(path: PathBuf) -> PathBuf {
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};

        let Some(Component::Prefix(prefix)) = path.components().next() else {
            return path;
        };
        match prefix.kind() {
            Prefix::VerbatimDisk(disk) => {
                let rest: PathBuf = path.components().skip(1).collect();
                let mut out = OsString::from(format!("{}:", disk as char));
                out.push(rest.as_os_str());
                PathBuf::from(out)
            }
            Prefix::VerbatimUNC(server, share) => {
                let rest: PathBuf = path.components().skip(1).collect();
                let mut out = OsString::from(r"\\");
                out.push(server);
                out.push("\\");
                out.push(share);
                out.push(rest.as_os_str());
                PathBuf::from(out)
            }
            _ => path,
        }
    }
    #[cfg(not(windows))]
    {
        path
    }
}

/// Lists POSIX extended attribute names without following symlinks.
#[cfg(unix)]
pub fn list_extended_attributes(path: &Path) -> io::Result<Vec<OsString>> {
    let io_path = io_path(path);
    Ok(xattr::list(io_path.as_ref())?.collect())
}

/// Windows uses alternate data streams rather than POSIX xattrs.
#[cfg(not(unix))]
pub fn list_extended_attributes(_path: &Path) -> io::Result<Vec<OsString>> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "extended attributes are not exposed as xattrs on this platform",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn reports_compile_time_platform() {
        let platform = current();
        if cfg!(target_os = "windows") {
            assert_eq!(platform, Platform::Windows);
        } else if cfg!(target_os = "macos") {
            assert_eq!(platform, Platform::MacOs);
        } else if cfg!(target_os = "linux") {
            assert_eq!(platform, Platform::Linux);
        }
        assert!(!platform.name().is_empty());
    }

    #[test]
    fn regular_file_has_identity_and_one_link() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("plain");
        fs::write(&file, b"x").unwrap();
        let meta = fs::symlink_metadata(&file).unwrap();
        let info = file_metadata_info(&file, &meta);
        assert!(info.file_id.is_some());
        assert!(info.device.is_some());
        assert_eq!(info.link_count, 1);
        assert!(!is_reparse_point(&meta));
    }

    #[test]
    fn dotfiles_are_hidden_on_unix() {
        #[cfg(unix)]
        {
            let temp = tempfile::tempdir().unwrap();
            let file = temp.path().join(".secret");
            fs::write(&file, b"x").unwrap();
            let meta = fs::symlink_metadata(&file).unwrap();
            assert!(is_hidden(&meta, OsStr::new(".secret")));
            assert!(!is_hidden(&meta, OsStr::new("visible")));
        }
    }

    #[test]
    fn strip_verbatim_round_trips_native_paths() {
        #[cfg(not(windows))]
        {
            let path = PathBuf::from("/tmp/diskravel");
            assert_eq!(strip_verbatim(path.clone()), path);
        }
        #[cfg(windows)]
        {
            assert_eq!(
                strip_verbatim(PathBuf::from(r"\\?\C:\temp\diskravel")),
                PathBuf::from(r"C:\temp\diskravel")
            );
            assert_eq!(
                strip_verbatim(PathBuf::from(r"\\?\UNC\server\share\file")),
                PathBuf::from(r"\\server\share\file")
            );
        }
    }

    #[test]
    fn io_path_keeps_native_paths() {
        #[cfg(not(windows))]
        {
            let path = Path::new("/tmp/diskravel");
            assert_eq!(io_path(path).as_ref(), path);
        }
        #[cfg(windows)]
        {
            let extended = io_path(Path::new(r"C:\temp\diskravel"));
            assert!(extended.to_string_lossy().starts_with(r"\\?\"));
        }
    }
}
