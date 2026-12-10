//! Pure-Rust MBR + FAT32 EFI System Partition image builder for MOSAIC OS.

use std::env;
use std::fs;
use std::path::Path;

const SECTOR_SIZE: usize = 512;
const TOTAL_SECTORS: usize = 131_072; // 64 MB
const PART_START: usize = 2048;
const PART_SECTORS: usize = TOTAL_SECTORS - PART_START;
const RSVD_SECTORS: usize = 32;
const NUM_FATS: usize = 2;
const FAT_SECTORS: usize = 1008;
const DATA_START_LBA: usize = PART_START + RSVD_SECTORS + NUM_FATS * FAT_SECTORS;

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 3 {
        eprintln!("Usage: mkdisk <path/to/mosaic-uefi.efi> <output/MOSAIC-OS.img>");
        std::process::exit(1);
    }

    let efi_bytes = fs::read(&args[1]).expect("Failed to read EFI binary");
    let out_path = Path::new(&args[2]);
    if let Some(p) = out_path.parent() {
        let _ = fs::create_dir_all(p);
    }

    let mut img = vec![0u8; TOTAL_SECTORS * SECTOR_SIZE];

    // 1. MBR at LBA 0
    {
        let mbr = &mut img[0..512];
        let p = 446;
        mbr[p] = 0x80; // bootable
        mbr[p + 1] = 0xFE;
        mbr[p + 2] = 0xFF;
        mbr[p + 3] = 0xFF;
        mbr[p + 4] = 0xEF; // EFI System Partition
        mbr[p + 5] = 0xFE;
        mbr[p + 6] = 0xFF;
        mbr[p + 7] = 0xFF;
        mbr[p + 8..p + 12].copy_from_slice(&(PART_START as u32).to_le_bytes());
        mbr[p + 12..p + 16].copy_from_slice(&(PART_SECTORS as u32).to_le_bytes());
        mbr[510] = 0x55;
        mbr[511] = 0xAA;
    }

    // 2. FAT32 BPB at PART_START
    {
        let mut bpb = [0u8; 512];
        bpb[0..3].copy_from_slice(&[0xEB, 0x58, 0x90]);
        bpb[3..11].copy_from_slice(b"MOSAICOS");
        bpb[11..13].copy_from_slice(&(SECTOR_SIZE as u16).to_le_bytes());
        bpb[13] = 1; // 1 sector per cluster (512B)
        bpb[14..16].copy_from_slice(&(RSVD_SECTORS as u16).to_le_bytes());
        bpb[16] = NUM_FATS as u8;
        bpb[21] = 0xF8; // fixed disk
        bpb[24..26].copy_from_slice(&63u16.to_le_bytes());
        bpb[26..28].copy_from_slice(&255u16.to_le_bytes());
        bpb[28..32].copy_from_slice(&(PART_START as u32).to_le_bytes());
        bpb[32..36].copy_from_slice(&(PART_SECTORS as u32).to_le_bytes());
        bpb[36..40].copy_from_slice(&(FAT_SECTORS as u32).to_le_bytes());
        bpb[44..48].copy_from_slice(&2u32.to_le_bytes()); // root cluster = 2
        bpb[48..50].copy_from_slice(&1u16.to_le_bytes()); // FSInfo = 1
        bpb[50..52].copy_from_slice(&6u16.to_le_bytes()); // Backup boot = 6
        bpb[64] = 0x80;
        bpb[66] = 0x29;
        bpb[67..71].copy_from_slice(&0x2026_1211u32.to_le_bytes());
        bpb[71..82].copy_from_slice(b"MOSAIC EFI ");
        bpb[82..90].copy_from_slice(b"FAT32   ");
        bpb[510] = 0x55;
        bpb[511] = 0xAA;

        let off = PART_START * SECTOR_SIZE;
        img[off..off + 512].copy_from_slice(&bpb);
        let bk_off = (PART_START + 6) * SECTOR_SIZE;
        img[bk_off..bk_off + 512].copy_from_slice(&bpb);
    }

    // 3. FSInfo at PART_START + 1
    {
        let off = (PART_START + 1) * SECTOR_SIZE;
        img[off..off + 4].copy_from_slice(&0x4161_5252u32.to_le_bytes());
        img[off + 484..off + 488].copy_from_slice(&0x6141_7272u32.to_le_bytes());
        img[off + 488..off + 492].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
        img[off + 492..off + 496].copy_from_slice(&6u32.to_le_bytes());
        img[off + 508..off + 512].copy_from_slice(&0xAA55_0000u32.to_le_bytes());
    }

    // 4. FAT tables & clusters
    let mut next_free_cluster: u32 = 3;
    set_fat(&mut img, 0, 0x0FFF_FFF8);
    set_fat(&mut img, 1, 0x0FFF_FFFF);
    set_fat(&mut img, 2, 0x0FFF_FFFF); // Root dir (cluster 2)

    // Create /EFI (cluster 3) and /EFI/BOOT (cluster 4)
    let efi_clus = alloc_chain(&mut img, &mut next_free_cluster, 1);
    let boot_clus = alloc_chain(&mut img, &mut next_free_cluster, 1);

    // Write root dir entry for EFI
    write_dir_entry(&mut img, 2, 0, b"EFI        ", 0x10, efi_clus, 0);

    // Populate /EFI directory (., .., BOOT)
    write_dir_entry(&mut img, efi_clus, 0, b".          ", 0x10, efi_clus, 0);
    write_dir_entry(&mut img, efi_clus, 1, b"..         ", 0x10, 0, 0);
    write_dir_entry(&mut img, efi_clus, 2, b"BOOT       ", 0x10, boot_clus, 0);

    // Write BOOTX64.EFI data
    let efi_clusters = ((efi_bytes.len() + SECTOR_SIZE - 1) / SECTOR_SIZE).max(1) as u32;
    let file_clus = alloc_chain(&mut img, &mut next_free_cluster, efi_clusters);
    write_chain_data(&mut img, file_clus, &efi_bytes);

    // Populate /EFI/BOOT directory (., .., BOOTX64.EFI)
    write_dir_entry(&mut img, boot_clus, 0, b".          ", 0x10, boot_clus, 0);
    write_dir_entry(&mut img, boot_clus, 1, b"..         ", 0x10, efi_clus, 0);
    write_dir_entry(
        &mut img,
        boot_clus,
        2,
        b"BOOTX64 EFI",
        0x20,
        file_clus,
        efi_bytes.len() as u32,
    );

    fs::write(out_path, &img).expect("Failed to write disk image");
    println!(
        "Created FAT32 EFI image: {} ({} bytes, BOOTX64.EFI = {} bytes)",
        out_path.display(),
        img.len(),
        efi_bytes.len()
    );
}

fn set_fat(img: &mut [u8], cluster: u32, val: u32) {
    let fat1_off = (PART_START + RSVD_SECTORS) * SECTOR_SIZE + (cluster as usize) * 4;
    let fat2_off = (PART_START + RSVD_SECTORS + FAT_SECTORS) * SECTOR_SIZE + (cluster as usize) * 4;
    let bytes = val.to_le_bytes();
    img[fat1_off..fat1_off + 4].copy_from_slice(&bytes);
    img[fat2_off..fat2_off + 4].copy_from_slice(&bytes);
}

fn alloc_chain(img: &mut [u8], next_free: &mut u32, count: u32) -> u32 {
    let start = *next_free;
    for i in 0..count {
        let cur = start + i;
        let next = if i + 1 < count { cur + 1 } else { 0x0FFF_FFFF };
        set_fat(img, cur, next);
    }
    *next_free += count;
    start
}

fn cluster_offset(cluster: u32) -> usize {
    let lba = DATA_START_LBA + (cluster as usize - 2);
    lba * SECTOR_SIZE
}

fn write_dir_entry(
    img: &mut [u8],
    dir_cluster: u32,
    slot: usize,
    name_8_3: &[u8; 11],
    attr: u8,
    first_cluster: u32,
    size: u32,
) {
    let off = cluster_offset(dir_cluster) + slot * 32;
    img[off..off + 11].copy_from_slice(name_8_3);
    img[off + 11] = attr;
    let hi = ((first_cluster >> 16) as u16).to_le_bytes();
    let lo = ((first_cluster & 0xFFFF) as u16).to_le_bytes();
    img[off + 20..off + 22].copy_from_slice(&hi);
    img[off + 26..off + 28].copy_from_slice(&lo);
    img[off + 28..off + 32].copy_from_slice(&size.to_le_bytes());
}

fn write_chain_data(img: &mut [u8], start_cluster: u32, data: &[u8]) {
    let mut off = 0usize;
    let mut clus = start_cluster;
    while off < data.len() {
        let dst = cluster_offset(clus);
        let chunk = (data.len() - off).min(SECTOR_SIZE);
        img[dst..dst + chunk].copy_from_slice(&data[off..off + chunk]);
        off += chunk;
        clus += 1;
    }
}
