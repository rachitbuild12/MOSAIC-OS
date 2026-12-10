#![no_std]

extern crate alloc;

pub mod app_data;
pub mod block_io;
pub mod vfs;

use alloc::boxed::Box;
use alloc::vec::Vec;
use mosaic_abi::{BlockDevice, OsError, Vfs};
use spin::Mutex;

pub use vfs::{DirEntryInfo, PersistentVfs, SeekWhence};

/// Object-safe VFS operations for native applications.
pub trait DynVfs: Send {
    fn read_all(&self, path: &str, max_bytes: usize) -> Result<Vec<u8>, OsError>;
    fn write_file(&mut self, path: &str, data: &[u8]) -> Result<usize, OsError>;
    fn list_dir(&self, path: &str) -> Result<Vec<DirEntryInfo>, OsError>;
    fn ensure_dir(&self, path: &str) -> Result<(), OsError>;
    fn delete(&self, path: &str) -> Result<(), OsError>;
    fn flush(&self) -> Result<(), OsError>;
}

impl<D: BlockDevice + Send> DynVfs for PersistentVfs<D> {
    fn read_all(&self, path: &str, max_bytes: usize) -> Result<Vec<u8>, OsError> {
        PersistentVfs::read_all(self, path, max_bytes)
    }

    fn write_file(&mut self, path: &str, data: &[u8]) -> Result<usize, OsError> {
        <PersistentVfs<D> as Vfs>::write_file(self, path, data)
    }

    fn list_dir(&self, path: &str) -> Result<Vec<DirEntryInfo>, OsError> {
        PersistentVfs::list_dir(self, path)
    }

    fn ensure_dir(&self, path: &str) -> Result<(), OsError> {
        PersistentVfs::ensure_dir(self, path)
    }

    fn delete(&self, path: &str) -> Result<(), OsError> {
        PersistentVfs::delete(self, path)
    }

    fn flush(&self) -> Result<(), OsError> {
        PersistentVfs::flush(self)
    }
}

pub static GLOBAL_VFS: Mutex<Option<Box<dyn DynVfs>>> = Mutex::new(None);

pub fn install_global_vfs<D: BlockDevice + Send + 'static>(vfs: PersistentVfs<D>) {
    *GLOBAL_VFS.lock() = Some(Box::new(vfs));
}

pub fn with_vfs<R>(f: impl FnOnce(&mut dyn DynVfs) -> R) -> Result<R, OsError> {
    let mut guard = GLOBAL_VFS.lock();
    let vfs = guard.as_mut().ok_or(OsError::NotFound)?;
    Ok(f(vfs.as_mut()))
}
