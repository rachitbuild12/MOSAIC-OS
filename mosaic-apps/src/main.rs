use std::path::PathBuf;

use mosaic_apps::core::settings::SettingsStore;
use mosaic_apps::core::vfs::Vfs;
use mosaic_apps::shell::DesktopShell;

fn main() {
    let base_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let vfs = Vfs::new(base_dir.join("vfs_root")).expect("Failed to mount VFS");
    let store = SettingsStore::new(base_dir.join("state")).expect("Failed to open settings store");
    let shell = DesktopShell::new(vfs, store);

    #[cfg(windows)]
    {
        if let Err(e) = mosaic_apps::platform::win32::run_window(shell, 1020, 680) {
            eprintln!("Window error: {}", e);
        }
    }
}
