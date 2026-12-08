use std::fs;
use std::path::{Path, PathBuf};

/// Simple struct to hold scan results
#[derive(Debug)]
pub struct FileEntry {
    pub path: PathBuf,
    pub size: u64,
}

/// Simple recursive function to walk a directory and collect file entries
pub fn scan_path(path: &Path) -> Result<Vec<FileEntry>, Box<dyn std::error::Error>> {
    let mut files = Vec::new();
    
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        let path = entry.path();
        
        if path.is_file() {
            if let Ok(metadata) = fs::metadata(&path) {
                files.push(FileEntry {
                    path: path.clone(),
                    size: metadata.len(),
                });
            }
        } else if path.is_dir() && path != path.parent().unwrap().canonicalize()?.parent().unwrap().to_path_buf() {
            // Recursively scan subdirectories
            let child_files = scan_path(&path)?;
            files.extend(child_files);
        }
    }
    
    Ok(files)
}
