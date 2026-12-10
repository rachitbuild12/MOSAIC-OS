use std::fs::OpenOptions;
use std::path::PathBuf;

fn main() {
    let out_path = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("target/mosaic-disk.img"));

    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent).expect("create target dir");
    }

    let size_bytes: u64 = 16 * 1024 * 1024; // 16 MiB raw disk image
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(&out_path)
        .expect("open disk image");
    file.set_len(size_bytes).expect("set disk size");

    let opts = fatfs::FormatVolumeOptions::new().volume_label(*b"MOSAICOS   ");
    fatfs::format_volume(&file, opts).expect("format FAT volume");
    println!(
        "[MKDISK] Formatted 16 MiB FAT disk image at {}",
        out_path.display()
    );
}
