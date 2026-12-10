use alloc::string::String;
use alloc::vec::Vec;
use hadris_fat::sync::FatFs;
use hadris_fs::sync::FileSystem;
use hadris_fs::{
    DirCursor, ErrorKind as FsErrorKind, FileType, MountOptions, Name, NodeId, OpenMode,
    RenameMode, Resolve, SetAttr,
};
use mosaic_abi::{BlockDevice, NodeKind, OsError, Vfs};
use spin::Mutex;

use crate::block_io::{BlockDeviceError, HadrisBlockAdapter};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirEntryInfo {
    pub name: String,
    pub kind: NodeKind,
    pub size: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeekWhence {
    Start(u64),
    Current(i64),
    End(i64),
}

fn map_fs_err(err: hadris_fs::Error<BlockDeviceError>) -> OsError {
    match err.kind() {
        FsErrorKind::NotFound => OsError::NotFound,
        FsErrorKind::AlreadyExists => OsError::AlreadyExists,
        FsErrorKind::InvalidInput | FsErrorKind::IsADirectory | FsErrorKind::NotADirectory => {
            OsError::InvalidArgument
        }
        FsErrorKind::NoSpace => OsError::OutOfMemory,
        _ => OsError::HardwareFault,
    }
}

fn split_parent_leaf(path: &str) -> Result<(Vec<&str>, &str), OsError> {
    if path.is_empty() || path.contains('\0') || path.contains('\\') || !path.starts_with('/') {
        return Err(OsError::InvalidArgument);
    }
    let trimmed = path.trim_matches('/');
    if trimmed.is_empty() {
        return Err(OsError::InvalidArgument);
    }
    let mut parts = Vec::new();
    for seg in trimmed.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." {
            return Err(OsError::InvalidArgument);
        }
        parts.push(seg);
    }
    let leaf = parts.pop().ok_or(OsError::InvalidArgument)?;
    Ok((parts, leaf))
}

fn validate_dir_path(path: &str) -> Result<Vec<&str>, OsError> {
    if path.is_empty() || path.contains('\0') || path.contains('\\') || !path.starts_with('/') {
        return Err(OsError::InvalidArgument);
    }
    let trimmed = path.trim_matches('/');
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let mut parts = Vec::new();
    for seg in trimmed.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." {
            return Err(OsError::InvalidArgument);
        }
        parts.push(seg);
    }
    Ok(parts)
}

/// Persistent FAT12/FAT16/FAT32 Virtual Filesystem backed by `hadris-fat` and `mosaic_abi::BlockDevice`.
pub struct PersistentVfs<D: BlockDevice> {
    fs: Mutex<FatFs<HadrisBlockAdapter<D>>>,
}

impl<D: BlockDevice> PersistentVfs<D> {
    pub fn mount(device: D) -> Result<Self, OsError> {
        let adapter = HadrisBlockAdapter::new(device);
        let fs = FatFs::mount(adapter, MountOptions::new()).map_err(|_| OsError::HardwareFault)?;
        Ok(Self {
            fs: Mutex::new(fs),
        })
    }

    fn resolve_dir(&self, segments: &[&str]) -> Result<NodeId, OsError> {
        let mut fs = self.fs.lock();
        let mut cur = fs.root();
        let mut pinned: Vec<NodeId> = Vec::new();
        for seg in segments {
            let name = Name::new(seg.as_bytes());
            name.check().map_err(|_| OsError::InvalidArgument)?;
            match fs.lookup(cur, name) {
                Ok(next) => {
                    pinned.push(next);
                    cur = next;
                }
                Err(e) => {
                    for id in pinned {
                        fs.forget(id, 1);
                    }
                    return Err(map_fs_err(e));
                }
            }
        }
        if pinned.len() > 1 {
            for id in &pinned[..pinned.len() - 1] {
                fs.forget(*id, 1);
            }
        }
        Ok(cur)
    }

    fn forget_if_not_root(&self, node: NodeId) {
        let mut fs = self.fs.lock();
        if node != fs.root() {
            fs.forget(node, 1);
        }
    }

    pub fn create_dir(&self, path: &str) -> Result<(), OsError> {
        let (parents, leaf) = split_parent_leaf(path)?;
        let parent_id = self.resolve_dir(&parents)?;
        let name = Name::new(leaf.as_bytes());
        name.check().map_err(|_| OsError::InvalidArgument)?;
        let res = {
            let mut fs = self.fs.lock();
            fs.mkdir(parent_id, name, &SetAttr::default()).map(|id| {
                fs.forget(id, 1);
            })
        };
        self.forget_if_not_root(parent_id);
        res.map_err(map_fs_err)
    }

    pub fn ensure_dir(&self, path: &str) -> Result<(), OsError> {
        match self.create_dir(path) {
            Ok(()) | Err(OsError::AlreadyExists) => Ok(()),
            Err(e) => Err(e),
        }
    }

    pub fn create_file(&self, path: &str) -> Result<(), OsError> {
        let (parents, leaf) = split_parent_leaf(path)?;
        let parent_id = self.resolve_dir(&parents)?;
        let name = Name::new(leaf.as_bytes());
        name.check().map_err(|_| OsError::InvalidArgument)?;
        let res = {
            let mut fs = self.fs.lock();
            fs.create(parent_id, name, &SetAttr::default()).map(|id| {
                fs.forget(id, 1);
            })
        };
        self.forget_if_not_root(parent_id);
        res.map_err(map_fs_err)
    }

    pub fn read_seek(
        &self,
        path: &str,
        whence: SeekWhence,
        out: &mut [u8],
    ) -> Result<usize, OsError> {
        let (parents, leaf) = split_parent_leaf(path)?;
        let parent_id = self.resolve_dir(&parents)?;
        let name = Name::new(leaf.as_bytes());
        name.check().map_err(|_| OsError::InvalidArgument)?;

        let res = (|| -> Result<usize, OsError> {
            let mut fs = self.fs.lock();
            let node = fs.lookup(parent_id, name).map_err(map_fs_err)?;
            let meta = fs.stat(node).map_err(map_fs_err)?;
            let offset: u64 = match whence {
                SeekWhence::Start(o) => o,
                SeekWhence::Current(d) => d.max(0) as u64,
                SeekWhence::End(d) => ((meta.len() as i64) + d).max(0) as u64,
            };
            fs.open(node, OpenMode::Read).map_err(map_fs_err)?;
            let n = fs.read(node, offset, out).map_err(map_fs_err);
            let _ = fs.close(node);
            fs.forget(node, 1);
            n
        })();

        self.forget_if_not_root(parent_id);
        res
    }

    pub fn write_seek(
        &self,
        path: &str,
        whence: SeekWhence,
        data: &[u8],
        create_if_missing: bool,
    ) -> Result<usize, OsError> {
        let (parents, leaf) = split_parent_leaf(path)?;
        let parent_id = self.resolve_dir(&parents)?;
        let name = Name::new(leaf.as_bytes());
        name.check().map_err(|_| OsError::InvalidArgument)?;

        let res = (|| -> Result<usize, OsError> {
            let mut fs = self.fs.lock();
            let node = match fs.lookup(parent_id, name) {
                Ok(n) => n,
                Err(e) if create_if_missing && e.kind() == FsErrorKind::NotFound => {
                    fs.create(parent_id, name, &SetAttr::default())
                        .map_err(map_fs_err)?
                }
                Err(e) => return Err(map_fs_err(e)),
            };
            let meta = fs.stat(node).map_err(map_fs_err)?;
            let offset: u64 = match whence {
                SeekWhence::Start(o) => o,
                SeekWhence::Current(d) => d.max(0) as u64,
                SeekWhence::End(d) => ((meta.len() as i64) + d).max(0) as u64,
            };
            fs.open(node, OpenMode::Write).map_err(map_fs_err)?;
            let n = fs.write(node, offset, data).map_err(map_fs_err);
            let close_res = fs.close(node).map_err(map_fs_err);
            let sync_res = fs.fsync(node).map_err(map_fs_err);
            fs.forget(node, 1);
            let written = n?;
            close_res?;
            sync_res?;
            Ok(written)
        })();

        self.forget_if_not_root(parent_id);
        res
    }

    pub fn delete(&self, path: &str) -> Result<(), OsError> {
        let (parents, leaf) = split_parent_leaf(path)?;
        let parent_id = self.resolve_dir(&parents)?;
        let name = Name::new(leaf.as_bytes());
        name.check().map_err(|_| OsError::InvalidArgument)?;

        let res = (|| -> Result<(), OsError> {
            let mut fs = self.fs.lock();
            let node = fs.lookup(parent_id, name).map_err(map_fs_err)?;
            let meta = fs.stat(node).map_err(map_fs_err)?;
            fs.forget(node, 1);
            if meta.file_type() == FileType::Dir {
                fs.rmdir(parent_id, name).map_err(map_fs_err)
            } else {
                fs.unlink(parent_id, name).map_err(map_fs_err)
            }
        })();

        self.forget_if_not_root(parent_id);
        res
    }

    pub fn rename(&self, old_path: &str, new_path: &str) -> Result<(), OsError> {
        let (old_parents, old_leaf) = split_parent_leaf(old_path)?;
        let (new_parents, new_leaf) = split_parent_leaf(new_path)?;
        let old_parent_id = self.resolve_dir(&old_parents)?;
        let new_parent_id = self.resolve_dir(&new_parents)?;
        let old_name = Name::new(old_leaf.as_bytes());
        old_name.check().map_err(|_| OsError::InvalidArgument)?;
        let new_name = Name::new(new_leaf.as_bytes());
        new_name.check().map_err(|_| OsError::InvalidArgument)?;

        let res = {
            let mut fs = self.fs.lock();
            fs.rename(
                old_parent_id,
                old_name,
                new_parent_id,
                new_name,
                RenameMode::Replace,
            )
            .map_err(map_fs_err)
        };
        self.forget_if_not_root(old_parent_id);
        self.forget_if_not_root(new_parent_id);
        res
    }

    pub fn list_dir(&self, path: &str) -> Result<Vec<DirEntryInfo>, OsError> {
        let segs = validate_dir_path(path)?;
        let dir_id = self.resolve_dir(&segs)?;
        let res = (|| -> Result<Vec<DirEntryInfo>, OsError> {
            let mut fs = self.fs.lock();
            let mut cursor = DirCursor::START;
            let mut out = Vec::new();
            while let Some(entry) = fs.readdir(dir_id, cursor).map_err(map_fs_err)? {
                let kind = if entry.file_type() == FileType::Dir {
                    NodeKind::Directory
                } else {
                    NodeKind::File
                };
                let name = String::from(
                    core::str::from_utf8(entry.name().as_bytes()).unwrap_or("?"),
                );
                let size = entry.metadata().len();
                out.push(DirEntryInfo { name, kind, size });
                cursor = entry.next_cursor();
            }
            Ok(out)
        })();
        self.forget_if_not_root(dir_id);
        res
    }

    pub fn read_all(&self, path: &str, max_bytes: usize) -> Result<Vec<u8>, OsError> {
        let (_, size) = self.stat(path)?;
        if size > max_bytes {
            return Err(OsError::OutOfMemory);
        }
        let mut buf = alloc::vec![0u8; size];
        let n = self.read_seek(path, SeekWhence::Start(0), &mut buf)?;
        buf.truncate(n);
        Ok(buf)
    }

    pub fn flush(&self) -> Result<(), OsError> {
        self.fs.lock().sync().map_err(map_fs_err)
    }
}

impl<D: BlockDevice> Vfs for PersistentVfs<D> {
    fn read_file(&self, path: &str, out: &mut [u8]) -> Result<usize, OsError> {
        self.read_seek(path, SeekWhence::Start(0), out)
    }

    fn write_file(&mut self, path: &str, data: &[u8]) -> Result<usize, OsError> {
        let (parents, leaf) = split_parent_leaf(path)?;
        let parent_id = self.resolve_dir(&parents)?;
        let name = Name::new(leaf.as_bytes());
        name.check().map_err(|_| OsError::InvalidArgument)?;

        let res = (|| -> Result<usize, OsError> {
            let mut fs = self.fs.lock();
            let node = match fs.lookup(parent_id, name) {
                Ok(n) => n,
                Err(e) if e.kind() == FsErrorKind::NotFound => {
                    fs.create(parent_id, name, &SetAttr::default())
                        .map_err(map_fs_err)?
                }
                Err(e) => return Err(map_fs_err(e)),
            };
            fs.open(node, OpenMode::Write).map_err(map_fs_err)?;
            let _ = fs.truncate(node, 0);
            let n = fs.write(node, 0, data).map_err(map_fs_err);
            let close_res = fs.close(node).map_err(map_fs_err);
            let sync_res = fs.fsync(node).map_err(map_fs_err);
            fs.forget(node, 1);
            let written = n?;
            close_res?;
            sync_res?;
            Ok(written)
        })();

        self.forget_if_not_root(parent_id);
        res
    }

    fn stat(&self, path: &str) -> Result<(NodeKind, usize), OsError> {
        if path.is_empty() || path.contains('\0') || path.contains('\\') || !path.starts_with('/') {
            return Err(OsError::InvalidArgument);
        }
        for seg in path.split('/') {
            if seg == ".." || seg == "." {
                return Err(OsError::InvalidArgument);
            }
        }
        if path.trim_matches('/').is_empty() {
            return Ok((NodeKind::Directory, 0));
        }
        let mut fs = self.fs.lock();
        let node = fs
            .resolve(path.as_bytes(), Resolve::Follow)
            .map_err(map_fs_err)?;
        let meta = fs.stat(node).map_err(map_fs_err);
        if node != fs.root() {
            fs.forget(node, 1);
        }
        let meta = meta?;
        let kind = if meta.file_type() == FileType::Dir {
            NodeKind::Directory
        } else {
            NodeKind::File
        };
        Ok((kind, meta.len() as usize))
    }
}
