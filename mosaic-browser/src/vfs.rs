//! Sandboxed Virtual Filesystem (VFS) for MOSAIC Browser Engine.
//! Strictly rejects unsupported schemes and path traversal outside the VFS root.

use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

pub const MAX_VFS_FILE_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct Vfs {
    root: PathBuf,
}

impl Vfs {
    pub fn new<P: AsRef<Path>>(root_dir: P) -> Result<Self, String> {
        let canonical = fs::canonicalize(root_dir.as_ref())
            .map_err(|e| format!("Failed to initialize VFS root: {}", e))?;
        Ok(Self { root: canonical })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn resolve_uri(&self, raw_uri: &str) -> Result<PathBuf, String> {
        let uri = raw_uri.trim();
        if uri.is_empty() || uri.contains('\0') {
            return Err("Invalid empty or null-byte URI".to_string());
        }

        let rel = if let Some(rest) = uri.strip_prefix("mosaic://") {
            rest
        } else if let Some(rest) = uri.strip_prefix("vfs:/") {
            rest.trim_start_matches('/')
        } else if uri.contains("://") || uri.starts_with("javascript:") || uri.starts_with("data:") {
            let scheme = uri.split(':').next().unwrap_or("unknown");
            return Err(format!(
                "Rejected unsupported scheme '{}': only local mosaic:// and vfs:/ documents are allowed",
                scheme
            ));
        } else {
            return Err("Rejected URI: must use mosaic:// or vfs:/ scheme".to_string());
        };

        let rel = rel.trim_matches('/');
        let rel = if rel.is_empty() { "home" } else { rel };

        if rel.contains('\\') || rel.contains(':') {
            return Err("Rejected invalid path characters".to_string());
        }

        let rel_path = Path::new(rel);
        for comp in rel_path.components() {
            match comp {
                Component::Normal(_) => {}
                _ => return Err("Rejected path traversal or non-relative component".to_string()),
            }
        }

        let candidate = self.root.join(rel_path);
        let resolved = if candidate.is_file() {
            candidate
        } else if rel_path.extension().is_none() {
            let with_html = self.root.join(format!("{}.html", rel));
            if with_html.is_file() {
                with_html
            } else {
                return Err(format!("Document not found in VFS: {}", uri));
            }
        } else {
            return Err(format!("Document not found in VFS: {}", uri));
        };

        let canonical = fs::canonicalize(&resolved)
            .map_err(|_| format!("Document not accessible in VFS: {}", uri))?;
        if !canonical.starts_with(&self.root) {
            return Err("Security violation: path escapes VFS root".to_string());
        }

        Ok(canonical)
    }

    pub fn read_bytes(&self, uri: &str) -> Result<Vec<u8>, String> {
        let path = self.resolve_uri(uri)?;
        let file = fs::File::open(&path).map_err(|e| format!("VFS read error: {}", e))?;
        let mut buf = Vec::new();
        file.take((MAX_VFS_FILE_BYTES + 1) as u64)
            .read_to_end(&mut buf)
            .map_err(|e| format!("VFS read error: {}", e))?;
        if buf.len() > MAX_VFS_FILE_BYTES {
            return Err("VFS file exceeds maximum allowed size".to_string());
        }
        Ok(buf)
    }

    pub fn read_html(&self, uri: &str) -> Result<String, String> {
        let bytes = self.read_bytes(uri)?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }
}
