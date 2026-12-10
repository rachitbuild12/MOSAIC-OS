//! Sandboxed Virtual Filesystem (VFS) for MOSAIC OS.

use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::core::kernel::{disk_info, record_alloc, record_free};

pub const MAX_READ_BYTES: usize = 512 * 1024;
pub const MAX_SEARCH_RESULTS: usize = 64;

#[derive(Debug, Clone)]
pub struct VfsEntry {
    pub name: String,
    pub vfs_path: String,
    pub is_dir: bool,
    pub size_bytes: u64,
    pub modified_secs: u64,
    pub readonly: bool,
}

#[derive(Debug, Clone)]
pub struct VfsStorageStats {
    pub vfs_used_bytes: u64,
    pub file_count: usize,
    pub dir_count: usize,
    pub disk_total_bytes: u64,
    pub disk_free_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct Vfs {
    root: PathBuf,
}

impl Vfs {
    pub fn new<P: AsRef<Path>>(root_dir: P) -> Result<Self, String> {
        fs::create_dir_all(root_dir.as_ref())
            .map_err(|e| format!("Failed to create VFS root: {}", e))?;
        let root = fs::canonicalize(root_dir.as_ref())
            .map_err(|e| format!("Failed to canonicalize VFS root: {}", e))?;
        Ok(Self { root })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Normalizes a VFS path relative to "/" and prevents escaping the VFS root.
    pub fn normalize_vfs_path(&self, cwd: &str, input: &str) -> Result<String, String> {
        let raw = input.trim();
        if raw.contains('\0') || raw.contains('\\') || raw.contains(':') {
            return Err("Invalid characters in VFS path".to_string());
        }

        let combined = if raw.is_empty() {
            cwd.to_string()
        } else if raw.starts_with('/') {
            raw.to_string()
        } else if cwd == "/" {
            format!("/{}", raw)
        } else {
            format!("{}/{}", cwd.trim_end_matches('/'), raw)
        };

        let mut parts: Vec<&str> = Vec::new();
        for seg in combined.split('/') {
            match seg {
                "" | "." => {}
                ".." => {
                    if parts.pop().is_none() {
                        // Clamp at VFS root "/"
                    }
                }
                normal => {
                    if normal.contains('\0') {
                        return Err("Invalid path segment".to_string());
                    }
                    parts.push(normal);
                }
            }
        }

        if parts.is_empty() {
            Ok("/".to_string())
        } else {
            Ok(format!("/{}", parts.join("/")))
        }
    }

    fn to_host_path(&self, vfs_path: &str) -> Result<PathBuf, String> {
        let norm = self.normalize_vfs_path("/", vfs_path)?;
        let rel = norm.trim_start_matches('/');
        if rel.is_empty() {
            return Ok(self.root.clone());
        }
        let rel_path = Path::new(rel);
        for c in rel_path.components() {
            if !matches!(c, Component::Normal(_)) {
                return Err("Disallowed path component".to_string());
            }
        }
        Ok(self.root.join(rel_path))
    }

    pub fn is_dir(&self, vfs_path: &str) -> bool {
        self.to_host_path(vfs_path)
            .map(|p| p.is_dir())
            .unwrap_or(false)
    }

    pub fn list_dir(&self, vfs_path: &str) -> Result<Vec<VfsEntry>, String> {
        let norm = self.normalize_vfs_path("/", vfs_path)?;
        let host = self.to_host_path(&norm)?;
        if !host.is_dir() {
            return Err(format!("Not a directory: {}", norm));
        }

        let mut entries = Vec::new();
        let rd = fs::read_dir(&host).map_err(|e| format!("Failed to read dir: {}", e))?;
        for item in rd.flatten() {
            let name = item.file_name().to_string_lossy().into_owned();
            let meta = match item.metadata() {
                Ok(m) => m,
                Err(_) => continue,
            };
            let child_vfs = if norm == "/" {
                format!("/{}", name)
            } else {
                format!("{}/{}", norm, name)
            };
            let modified_secs = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            entries.push(VfsEntry {
                name,
                vfs_path: child_vfs,
                is_dir: meta.is_dir(),
                size_bytes: if meta.is_dir() { 0 } else { meta.len() },
                modified_secs,
                readonly: meta.permissions().readonly(),
            });
        }
        entries.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.cmp(&b.name)));
        Ok(entries)
    }

    pub fn metadata(&self, vfs_path: &str) -> Result<VfsEntry, String> {
        let norm = self.normalize_vfs_path("/", vfs_path)?;
        let host = self.to_host_path(&norm)?;
        let meta = fs::metadata(&host).map_err(|e| format!("Metadata error: {}", e))?;
        let name = if norm == "/" {
            "/".to_string()
        } else {
            host.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| norm.clone())
        };
        let modified_secs = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        Ok(VfsEntry {
            name,
            vfs_path: norm,
            is_dir: meta.is_dir(),
            size_bytes: if meta.is_dir() { 0 } else { meta.len() },
            modified_secs,
            readonly: meta.permissions().readonly(),
        })
    }

    pub fn read_file(&self, vfs_path: &str) -> Result<String, String> {
        let norm = self.normalize_vfs_path("/", vfs_path)?;
        let host = self.to_host_path(&norm)?;
        if !host.is_file() {
            return Err(format!("File not found: {}", norm));
        }
        let file = fs::File::open(&host).map_err(|e| format!("Open error: {}", e))?;
        let mut buf = Vec::new();
        file.take((MAX_READ_BYTES + 1) as u64)
            .read_to_end(&mut buf)
            .map_err(|e| format!("Read error: {}", e))?;
        if buf.len() > MAX_READ_BYTES {
            return Err("File exceeds bounded read limit (512 KB)".to_string());
        }
        record_alloc(buf.len());
        let text = String::from_utf8_lossy(&buf).into_owned();
        record_free(buf.len());
        Ok(text)
    }

    pub fn create_file(&self, vfs_path: &str, content: &str) -> Result<(), String> {
        let norm = self.normalize_vfs_path("/", vfs_path)?;
        let host = self.to_host_path(&norm)?;
        if host.exists() {
            return Err(format!("Already exists: {}", norm));
        }
        if let Some(parent) = host.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("Create parent error: {}", e))?;
        }
        record_alloc(content.len());
        let res = fs::write(&host, content).map_err(|e| format!("Create file error: {}", e));
        record_free(content.len());
        res
    }

    pub fn create_dir(&self, vfs_path: &str) -> Result<(), String> {
        let norm = self.normalize_vfs_path("/", vfs_path)?;
        let host = self.to_host_path(&norm)?;
        if host.exists() {
            return Err(format!("Already exists: {}", norm));
        }
        fs::create_dir_all(&host).map_err(|e| format!("Create directory error: {}", e))
    }

    pub fn rename(&self, from_vfs: &str, to_vfs: &str) -> Result<(), String> {
        let from_norm = self.normalize_vfs_path("/", from_vfs)?;
        let to_norm = self.normalize_vfs_path("/", to_vfs)?;
        if from_norm == "/" || to_norm == "/" {
            return Err("Cannot rename VFS root".to_string());
        }
        let from_host = self.to_host_path(&from_norm)?;
        let to_host = self.to_host_path(&to_norm)?;
        if !from_host.exists() {
            return Err(format!("Source not found: {}", from_norm));
        }
        if to_host.exists() {
            return Err(format!("Destination already exists: {}", to_norm));
        }
        fs::rename(&from_host, &to_host).map_err(|e| format!("Rename error: {}", e))
    }

    pub fn delete(&self, vfs_path: &str) -> Result<(), String> {
        let norm = self.normalize_vfs_path("/", vfs_path)?;
        if norm == "/" {
            return Err("Cannot delete VFS root".to_string());
        }
        let host = self.to_host_path(&norm)?;
        if !host.exists() {
            return Err(format!("Not found: {}", norm));
        }
        if host.is_dir() {
            fs::remove_dir_all(&host).map_err(|e| format!("Delete dir error: {}", e))
        } else {
            fs::remove_file(&host).map_err(|e| format!("Delete file error: {}", e))
        }
    }

    pub fn search(&self, query: &str) -> Vec<VfsEntry> {
        let q = query.trim().to_ascii_lowercase();
        if q.is_empty() {
            return Vec::new();
        }
        let mut results = Vec::new();
        self.search_recursive("/", &q, 0, &mut results);
        results
    }

    fn search_recursive(
        &self,
        dir: &str,
        q: &str,
        depth: usize,
        out: &mut Vec<VfsEntry>,
    ) {
        if depth > 16 || out.len() >= MAX_SEARCH_RESULTS {
            return;
        }
        let Ok(entries) = self.list_dir(dir) else {
            return;
        };
        for entry in entries {
            if out.len() >= MAX_SEARCH_RESULTS {
                break;
            }
            if entry.name.to_ascii_lowercase().contains(q) {
                out.push(entry.clone());
            }
            if entry.is_dir {
                self.search_recursive(&entry.vfs_path, q, depth + 1, out);
            }
        }
    }

    pub fn storage_stats(&self) -> VfsStorageStats {
        let mut used = 0u64;
        let mut files = 0usize;
        let mut dirs = 0usize;
        self.walk_stats(&self.root, 0, &mut used, &mut files, &mut dirs);
        let disk = disk_info(&self.root);
        VfsStorageStats {
            vfs_used_bytes: used,
            file_count: files,
            dir_count: dirs,
            disk_total_bytes: disk.total_bytes,
            disk_free_bytes: disk.free_bytes,
        }
    }

    fn walk_stats(
        &self,
        dir: &Path,
        depth: usize,
        used: &mut u64,
        files: &mut usize,
        dirs: &mut usize,
    ) {
        if depth > 16 {
            return;
        }
        let Ok(rd) = fs::read_dir(dir) else {
            return;
        };
        for item in rd.flatten() {
            if let Ok(meta) = item.metadata() {
                if meta.is_dir() {
                    *dirs += 1;
                    self.walk_stats(&item.path(), depth + 1, used, files, dirs);
                } else {
                    *files += 1;
                    *used += meta.len();
                }
            }
        }
    }
}
