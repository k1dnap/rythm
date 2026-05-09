use std::path::{Path, PathBuf};

use tokio::fs;

use crate::error::RMusicError;

const SUPPORTED_EXTENSIONS: &[&str] = &["mp3", "flac", "wav"];

pub struct PlaylistManager;

impl PlaylistManager {
    pub async fn scan<P: AsRef<Path>>(path: P) -> Result<Vec<String>, RMusicError> {
        let path = path.as_ref();

        if path.is_file() {
            return Ok(vec![path.to_string_lossy().to_string()]);
        }

        let mut files = Vec::new();

        if path.is_dir() {
            Self::scan_dir(path, &mut files).await?;
        }

        files.sort();
        Ok(files.iter().map(|p| p.to_string_lossy().to_string()).collect())
    }

    async fn scan_dir(dir: &Path, files: &mut Vec<PathBuf>) -> Result<(), RMusicError> {
        let mut entries = fs::read_dir(dir).await?;

        while let Some(entry) = entries.next_entry().await? {
            let entry_path = entry.path();

            if entry_path.is_dir() {
                Box::pin(Self::scan_dir(&entry_path, files)).await?;
            } else if let Some(ext) = entry_path.extension().and_then(|e| e.to_str()) {
                if SUPPORTED_EXTENSIONS.contains(&ext.to_lowercase().as_str()) {
                    files.push(entry_path);
                }
            }
        }

        Ok(())
    }

    pub fn is_supported<P: AsRef<Path>>(path: P) -> bool {
        path.as_ref()
            .extension()
            .and_then(|e| e.to_str())
            .map(|ext| SUPPORTED_EXTENSIONS.contains(&ext.to_lowercase().as_str()))
            .unwrap_or(false)
    }
}
