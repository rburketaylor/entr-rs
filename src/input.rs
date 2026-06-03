use std::fs;
use std::io::BufRead;
use std::path::Path;
use std::thread;
use std::time::Duration;

use crate::config::Config;
use crate::data::{WatchFile, WatchList};
use crate::error::EntrError;

/// Process input from STDIN, returning list of files to watch
pub fn process_input(reader: impl BufRead, config: &Config) -> Result<WatchList, EntrError> {
    let open_max = get_open_max()?;
    let mut watch_list = WatchList::new(open_max);

    for line in reader.lines() {
        let line = line.map_err(EntrError::IoError)?;
        let path = line.trim();

        if path.is_empty() {
            continue;
        }

        let metadata = if config.follow_symlinks {
            fs::metadata(path)
        } else {
            fs::symlink_metadata(path)
        };

        let metadata = match metadata {
            Ok(m) => m,
            Err(e) => {
                eprintln!("entr: unable to stat '{}': {}", path, e);
                continue;
            }
        };

        let path = Path::new(path).to_path_buf();

        if metadata.is_file() || metadata.file_type().is_symlink() {
            let file = WatchFile::new(path.clone(), &metadata);

            // Also watch parent directory if -d flag is set
            if config.dirwatch > 0 {
                if let Some(parent) = path.parent() {
                    if !watch_list.contains_dir(parent) {
                        if let Ok(parent_meta) = fs::metadata(parent) {
                            let mut parent_file =
                                WatchFile::new(parent.to_path_buf(), &parent_meta);
                            parent_file.is_dir = true;
                            parent_file.file_count = list_dir(parent, config.dirwatch);
                            watch_list.add(parent_file)?;
                        }
                    }
                }
            }

            watch_list.add(file)?;
        } else if metadata.is_dir() {
            let mut file = WatchFile::new(path, &metadata);
            file.file_count = list_dir(&file.path, config.dirwatch);
            watch_list.add(file)?;
        }
    }

    if watch_list.is_empty() {
        return Err(EntrError::NoFiles);
    }

    Ok(watch_list)
}

/// Count entries in a directory
pub fn list_dir(dir: &Path, dirwatch_level: u8) -> usize {
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return 0,
    };

    entries
        .filter_map(|e| e.ok())
        .filter(|e| {
            if dirwatch_level >= 2 {
                true // Include hidden files
            } else {
                !e.file_name().to_string_lossy().starts_with('.')
            }
        })
        .count()
}

/// Wait for directory contents to stabilize
pub fn compare_dir_contents(dir: &Path, expected_count: usize, dirwatch_level: u8) -> bool {
    let delay = Duration::from_millis(100);

    // Wait up to 0.5 seconds for directory to stabilize
    for _ in 0..5 {
        if list_dir(dir, dirwatch_level) == expected_count {
            return false; // Stable
        }
        thread::sleep(delay);
    }

    true // Still changing
}

/// Get maximum number of open files
fn get_open_max() -> Result<usize, EntrError> {
    #[cfg(target_os = "linux")]
    {
        // Try to read inotify limit
        let limit = fs::read_to_string("/proc/sys/fs/inotify/max_user_watches")
            .ok()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(65536);

        Ok(limit)
    }

    #[cfg(target_os = "macos")]
    {
        // Use sysconf on macOS
        Ok(unsafe { libc::sysconf(libc::_SC_OPEN_MAX) as usize })
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        Ok(unsafe { libc::sysconf(libc::_SC_OPEN_MAX) as usize })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;
    use std::io::BufReader;
    use tempfile::tempdir;

    #[test]
    fn test_process_input_single_file() {
        let dir = tempdir().unwrap();
        let file_path = dir.path().join("test.txt");
        File::create(&file_path).unwrap();

        let config = Config::default();
        let input = format!("{}\n", file_path.display());
        let reader = BufReader::new(input.as_bytes());

        let watch_list = process_input(reader, &config).unwrap();
        assert_eq!(watch_list.len(), 1);
        assert_eq!(watch_list.files()[0].path, file_path);
    }

    #[test]
    fn test_process_input_multiple_files() {
        let dir = tempdir().unwrap();
        let mut paths = Vec::new();

        for i in 0..3 {
            let file_path = dir.path().join(format!("test{}.txt", i));
            File::create(&file_path).unwrap();
            paths.push(file_path);
        }

        let config = Config::default();
        let input = paths
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join("\n")
            + "\n";
        let reader = BufReader::new(input.as_bytes());

        let watch_list = process_input(reader, &config).unwrap();
        assert_eq!(watch_list.len(), 3);
    }

    #[test]
    fn test_process_input_empty() {
        let config = Config::default();
        let input = "";
        let reader = BufReader::new(input.as_bytes());

        let result = process_input(reader, &config);
        assert!(result.is_err());
    }

    #[test]
    fn test_list_dir() {
        let dir = tempdir().unwrap();
        File::create(dir.path().join("file1.txt")).unwrap();
        File::create(dir.path().join("file2.txt")).unwrap();
        File::create(dir.path().join(".hidden")).unwrap();

        // Without dirwatch, hidden files are excluded
        assert_eq!(list_dir(dir.path(), 1), 2);

        // With dirwatch level 2, hidden files are included
        assert_eq!(list_dir(dir.path(), 2), 3);
    }
}
