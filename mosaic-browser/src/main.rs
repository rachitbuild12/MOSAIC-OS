use std::fs;
use std::path::PathBuf;

use mosaic_browser::browser::Browser;
use mosaic_browser::persistence::StateStore;
use mosaic_browser::vfs::Vfs;

fn main() {
    let base_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let vfs_dir = base_dir.join("vfs");
    let state_dir = base_dir.join("state");

    ensure_sample_bmp(&vfs_dir.join("logo.bmp"));

    let vfs = Vfs::new(&vfs_dir).expect("Failed to mount VFS directory");
    let store = StateStore::new(&state_dir).expect("Failed to open state directory");
    let browser = Browser::new(vfs, store, 960, 680);

    #[cfg(windows)]
    {
        if let Err(e) = mosaic_browser::platform::win32::run_window(browser, 960, 680) {
            eprintln!("Window error: {}", e);
        }
    }
}

fn ensure_sample_bmp(path: &std::path::Path) {
    if path.exists() {
        return;
    }
    // Generate a 32x32 24-bit uncompressed BMP emblem for mosaic://docs
    let w = 32usize;
    let h = 32usize;
    let row_stride = w * 3;
    let pixel_bytes = row_stride * h;
    let file_size = 54 + pixel_bytes;

    let mut bmp = Vec::with_capacity(file_size);
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&(file_size as u32).to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());
    bmp.extend_from_slice(&54u32.to_le_bytes());
    bmp.extend_from_slice(&40u32.to_le_bytes());
    bmp.extend_from_slice(&(w as i32).to_le_bytes());
    bmp.extend_from_slice(&(h as i32).to_le_bytes());
    bmp.extend_from_slice(&1u16.to_le_bytes());
    bmp.extend_from_slice(&24u16.to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());
    bmp.extend_from_slice(&(pixel_bytes as u32).to_le_bytes());
    bmp.extend_from_slice(&2835i32.to_le_bytes());
    bmp.extend_from_slice(&2835i32.to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());

    for y in 0..h {
        for x in 0..w {
            let border = x < 2 || y < 2 || x >= w - 2 || y >= h - 2;
            let checker = ((x / 8) + (y / 8)) % 2 == 0;
            let (r, g, b) = if border {
                (15u8, 76u8, 129u8)
            } else if checker {
                (37u8, 99u8, 235u8)
            } else {
                (147u8, 197u8, 253u8)
            };
            bmp.push(b);
            bmp.push(g);
            bmp.push(r);
        }
    }
    let _ = fs::write(path, bmp);
}
