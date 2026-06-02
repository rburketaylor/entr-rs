use std::path::PathBuf;

use crate::error::EntrError;

/// Represents a file being watched
#[derive(Debug, Clone)]
pub struct WatchFile {
    /// Full file path
    pub path: PathBuf,

    /// File descriptor (or inotify watch descriptor on Linux)
    pub fd: Option<i32>,

    /// Whether this is a directory
    pub is_dir: bool,

    /// Whether this is a symlink
    pub is_symlink: bool,

    /// Number of entries in directory (for dir comparison)
    pub file_count: usize,

    /// File mode (st_mode from stat)
    #[cfg(unix)]
    pub mode: u32,

    /// Inode number (st_ino from stat)
    #[cfg(unix)]
    pub ino: u64,
}

impl WatchFile {
    /// Create a new WatchFile from path and metadata
    pub fn new(path: PathBuf, metadata: &std::fs::Metadata) -> Self {
        Self {
            path,
            fd: None,
            is_dir: metadata.is_dir(),
            is_symlink: metadata.file_type().is_symlink(),
            file_count: 0,
            #[cfg(unix)]
            mode: {
                use std::os::unix::fs::MetadataExt;
                metadata.mode()
            },
            #[cfg(unix)]
            ino: {
                use std::os::unix::fs::MetadataExt;
                metadata.ino()
            },
        }
    }

    /// Update metadata fields
    pub fn update_metadata(&mut self, metadata: &std::fs::Metadata) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            self.mode = metadata.mode();
            self.ino = metadata.ino();
        }
    }

    /// Get the filename as a string
    pub fn filename(&self) -> &str {
        self.path.file_name().and_then(|n| n.to_str()).unwrap_or("")
    }
}

/// Collection of watched files
#[derive(Debug)]
pub struct WatchList {
    files: Vec<WatchFile>,
    max_files: usize,
}

impl WatchList {
    /// Create a new WatchList with the given capacity
    pub fn new(max_files: usize) -> Self {
        Self {
            files: Vec::with_capacity(max_files.min(1024)),
            max_files,
        }
    }

    /// Add a file to the watch list
    pub fn add(&mut self, file: WatchFile) -> Result<(), EntrError> {
        if self.files.len() + 1 > self.max_files {
            return Err(EntrError::TooManyFiles {
                limit: self.max_files,
            });
        }
        self.files.push(file);
        Ok(())
    }

    /// Get a slice of all watched files
    pub fn files(&self) -> &[WatchFile] {
        &self.files
    }

    /// Get a mutable slice of all watched files
    pub fn files_mut(&mut self) -> &mut [WatchFile] {
        &mut self.files
    }

    /// Get the number of watched files
    pub fn len(&self) -> usize {
        self.files.len()
    }

    /// Check if the watch list is empty
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// Find a file by path
    pub fn find_by_path(&self, path: &std::path::Path) -> Option<&WatchFile> {
        self.files.iter().find(|f| f.path == path)
    }

    /// Find a file by path (mutable)
    pub fn find_by_path_mut(&mut self, path: &std::path::Path) -> Option<&mut WatchFile> {
        self.files.iter_mut().find(|f| f.path == path)
    }

    /// Get the first file (used as default leading edge)
    pub fn first(&self) -> Option<&WatchFile> {
        self.files.first()
    }

    /// Check if a directory is already in the watch list
    pub fn contains_dir(&self, path: &std::path::Path) -> bool {
        self.files.iter().any(|f| f.is_dir && f.path == path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;
    use tempfile::tempdir;

    #[test]
    fn test_watch_file_new() {
        let dir = tempdir().unwrap();
        let file_path = dir.path().join("test.txt");
        File::create(&file_path).unwrap();

        let metadata = std::fs::metadata(&file_path).unwrap();
        let watch_file = WatchFile::new(file_path.clone(), &metadata);

        assert_eq!(watch_file.path, file_path);
        assert!(!watch_file.is_dir);
        assert!(!watch_file.is_symlink);
        assert_eq!(watch_file.file_count, 0);
    }

    #[test]
    fn test_watch_list_add() {
        let dir = tempdir().unwrap();
        let mut watch_list = WatchList::new(10);

        let file_path = dir.path().join("test.txt");
        File::create(&file_path).unwrap();
        let metadata = std::fs::metadata(&file_path).unwrap();
        let watch_file = WatchFile::new(file_path, &metadata);

        assert!(watch_list.add(watch_file).is_ok());
        assert_eq!(watch_list.len(), 1);
    }

    #[test]
    fn test_watch_list_too_many_files() {
        let dir = tempdir().unwrap();
        let mut watch_list = WatchList::new(2);

        for i in 0..3 {
            let file_path = dir.path().join(format!("test{}.txt", i));
            File::create(&file_path).unwrap();
            let metadata = std::fs::metadata(&file_path).unwrap();
            let watch_file = WatchFile::new(file_path, &metadata);

            if i < 2 {
                assert!(watch_list.add(watch_file).is_ok());
            } else {
                assert!(watch_list.add(watch_file).is_err());
            }
        }
    }
}
