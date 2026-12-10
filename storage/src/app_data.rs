use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mosaic_abi::{BlockDevice, OsError, Vfs};

use crate::vfs::{PersistentVfs, SeekWhence};

const MAX_APP_FILE_BYTES: usize = 64 * 1024;

pub fn ensure_system_dirs<D: BlockDevice>(vfs: &PersistentVfs<D>) -> Result<(), OsError> {
    for dir in ["/docs", "/sheets", "/browser", "/settings", "/appdata"] {
        vfs.ensure_dir(dir)?;
    }
    Ok(())
}

pub fn save_writer_doc<D: BlockDevice>(
    vfs: &mut PersistentVfs<D>,
    filename: &str,
    content: &str,
) -> Result<(), OsError> {
    let path = format!("/docs/{}", filename);
    vfs.write_file(&path, content.as_bytes()).map(|_| ())
}

pub fn load_writer_doc<D: BlockDevice>(
    vfs: &PersistentVfs<D>,
    filename: &str,
) -> Result<String, OsError> {
    let path = format!("/docs/{}", filename);
    let bytes = vfs.read_all(&path, MAX_APP_FILE_BYTES)?;
    String::from_utf8(bytes).map_err(|_| OsError::InvalidArgument)
}

pub fn save_sheets_doc<D: BlockDevice>(
    vfs: &mut PersistentVfs<D>,
    filename: &str,
    csv: &str,
) -> Result<(), OsError> {
    let path = format!("/sheets/{}", filename);
    vfs.write_file(&path, csv.as_bytes()).map(|_| ())
}

pub fn load_sheets_doc<D: BlockDevice>(
    vfs: &PersistentVfs<D>,
    filename: &str,
) -> Result<String, OsError> {
    let path = format!("/sheets/{}", filename);
    let bytes = vfs.read_all(&path, MAX_APP_FILE_BYTES)?;
    String::from_utf8(bytes).map_err(|_| OsError::InvalidArgument)
}

pub fn save_browser_bookmarks<D: BlockDevice>(
    vfs: &mut PersistentVfs<D>,
    bookmarks: &str,
) -> Result<(), OsError> {
    vfs.write_file("/browser/bookmarks.txt", bookmarks.as_bytes())
        .map(|_| ())
}

pub fn load_browser_bookmarks<D: BlockDevice>(vfs: &PersistentVfs<D>) -> Result<String, OsError> {
    let bytes = vfs.read_all("/browser/bookmarks.txt", MAX_APP_FILE_BYTES)?;
    String::from_utf8(bytes).map_err(|_| OsError::InvalidArgument)
}

pub fn append_browser_history<D: BlockDevice>(
    vfs: &PersistentVfs<D>,
    url: &str,
) -> Result<(), OsError> {
    let line = format!("{}\n", url);
    let create = vfs.stat("/browser/history.txt").is_err();
    vfs.write_seek("/browser/history.txt", SeekWhence::End(0), line.as_bytes(), create)
        .map(|_| ())
}

pub fn load_browser_history<D: BlockDevice>(vfs: &PersistentVfs<D>) -> Result<String, OsError> {
    let bytes = vfs.read_all("/browser/history.txt", MAX_APP_FILE_BYTES)?;
    String::from_utf8(bytes).map_err(|_| OsError::InvalidArgument)
}

pub fn save_user_settings<D: BlockDevice>(
    vfs: &mut PersistentVfs<D>,
    settings_cfg: &str,
) -> Result<(), OsError> {
    vfs.write_file("/settings/user.cfg", settings_cfg.as_bytes())
        .map(|_| ())
}

pub fn load_user_settings<D: BlockDevice>(vfs: &PersistentVfs<D>) -> Result<String, OsError> {
    let bytes = vfs.read_all("/settings/user.cfg", MAX_APP_FILE_BYTES)?;
    String::from_utf8(bytes).map_err(|_| OsError::InvalidArgument)
}

pub fn save_app_data<D: BlockDevice>(
    vfs: &mut PersistentVfs<D>,
    name: &str,
    data: &[u8],
) -> Result<(), OsError> {
    let path = format!("/appdata/{}", name);
    vfs.write_file(&path, data).map(|_| ())
}

pub fn load_app_data<D: BlockDevice>(
    vfs: &PersistentVfs<D>,
    name: &str,
) -> Result<Vec<u8>, OsError> {
    let path = format!("/appdata/{}", name);
    vfs.read_all(&path, MAX_APP_FILE_BYTES)
}
