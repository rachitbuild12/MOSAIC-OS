//! Persistent storage for Bookmarks and History in MOSAIC Browser.

use std::fs;
use std::path::{Path, PathBuf};

pub const MAX_BOOKMARKS: usize = 256;
pub const MAX_HISTORY: usize = 512;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bookmark {
    pub url: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryEntry {
    pub url: String,
    pub title: String,
}

#[derive(Debug, Clone)]
pub struct StateStore {
    bookmarks_path: PathBuf,
    history_path: PathBuf,
}

impl StateStore {
    pub fn new<P: AsRef<Path>>(state_dir: P) -> Result<Self, String> {
        let dir = state_dir.as_ref();
        fs::create_dir_all(dir).map_err(|e| format!("Failed to create state dir: {}", e))?;
        Ok(Self {
            bookmarks_path: dir.join("bookmarks.db"),
            history_path: dir.join("history.db"),
        })
    }

    pub fn load_bookmarks(&self) -> Vec<Bookmark> {
        load_pairs(&self.bookmarks_path, MAX_BOOKMARKS)
            .into_iter()
            .map(|(url, title)| Bookmark { url, title })
            .collect()
    }

    pub fn save_bookmarks(&self, bookmarks: &[Bookmark]) -> Result<(), String> {
        let pairs: Vec<(String, String)> = bookmarks
            .iter()
            .take(MAX_BOOKMARKS)
            .map(|b| (b.url.clone(), b.title.clone()))
            .collect();
        save_pairs(&self.bookmarks_path, &pairs)
    }

    pub fn load_history(&self) -> Vec<HistoryEntry> {
        load_pairs(&self.history_path, MAX_HISTORY)
            .into_iter()
            .map(|(url, title)| HistoryEntry { url, title })
            .collect()
    }

    pub fn save_history(&self, history: &[HistoryEntry]) -> Result<(), String> {
        let start = history.len().saturating_sub(MAX_HISTORY);
        let pairs: Vec<(String, String)> = history[start..]
            .iter()
            .map(|h| (h.url.clone(), h.title.clone()))
            .collect();
        save_pairs(&self.history_path, &pairs)
    }
}

fn sanitize_field(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '\t' | '\r' | '\n' => ' ',
            _ => c,
        })
        .collect()
}

fn load_pairs(path: &Path, limit: usize) -> Vec<(String, String)> {
    let Ok(content) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in content.lines() {
        if out.len() >= limit {
            break;
        }
        if let Some((url, title)) = line.split_once('\t') {
            let u = url.trim();
            if !u.is_empty() {
                out.push((u.to_string(), title.trim().to_string()));
            }
        }
    }
    out
}

fn save_pairs(path: &Path, pairs: &[(String, String)]) -> Result<(), String> {
    let mut out = String::new();
    for (url, title) in pairs {
        out.push_str(&sanitize_field(url));
        out.push('\t');
        out.push_str(&sanitize_field(title));
        out.push('\n');
    }
    fs::write(path, out).map_err(|e| format!("Failed to persist state: {}", e))
}
