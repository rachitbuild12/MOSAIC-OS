//! Bounded native 24-bit / 32-bit uncompressed BMP decoder for MOSAIC OS.

pub const MAX_BMP_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_IMAGE_DIM: usize = 1024;

#[derive(Debug, Clone)]
pub struct DecodedImage {
    pub width: usize,
    pub height: usize,
    /// ARGB pixels, top-to-bottom, left-to-right.
    pub pixels: Vec<u32>,
}

pub fn decode_bmp(data: &[u8]) -> Result<DecodedImage, String> {
    if data.len() > MAX_BMP_BYTES {
        return Err("BMP exceeds maximum allowed size".to_string());
    }
    if data.len() < 54 || &data[0..2] != b"BM" {
        return Err("Invalid BMP header".to_string());
    }

    let pixel_offset = u32::from_le_bytes([data[10], data[11], data[12], data[13]]) as usize;
    let dib_size = u32::from_le_bytes([data[14], data[15], data[16], data[17]]);
    if dib_size < 40 {
        return Err("Unsupported BMP DIB header".to_string());
    }

    let raw_w = i32::from_le_bytes([data[18], data[19], data[20], data[21]]);
    let raw_h = i32::from_le_bytes([data[22], data[23], data[24], data[25]]);
    let planes = u16::from_le_bytes([data[26], data[27]]);
    let bpp = u16::from_le_bytes([data[28], data[29]]);
    let compression = u32::from_le_bytes([data[30], data[31], data[32], data[33]]);

    if planes != 1 || compression != 0 || (bpp != 24 && bpp != 32) {
        return Err("Only uncompressed 24-bit or 32-bit BMP is supported".to_string());
    }
    if raw_w <= 0 || raw_h == 0 {
        return Err("Invalid BMP dimensions".to_string());
    }

    let width = raw_w as usize;
    let top_down = raw_h < 0;
    let height = raw_h.unsigned_abs() as usize;

    if width > MAX_IMAGE_DIM || height > MAX_IMAGE_DIM {
        return Err("BMP dimensions exceed safety limit".to_string());
    }

    let bytes_per_pixel = (bpp / 8) as usize;
    let row_stride = (width * bytes_per_pixel + 3) & !3;
    let required = pixel_offset
        .checked_add(row_stride.checked_mul(height).ok_or("BMP size overflow")?)
        .ok_or("BMP offset overflow")?;

    if data.len() < required {
        return Err("Truncated BMP pixel data".to_string());
    }

    let mut pixels = vec![0u32; width * height];
    for row in 0..height {
        let src_row = if top_down { row } else { height - 1 - row };
        let row_start = pixel_offset + src_row * row_stride;
        for col in 0..width {
            let p = row_start + col * bytes_per_pixel;
            let b = data[p] as u32;
            let g = data[p + 1] as u32;
            let r = data[p + 2] as u32;
            let a = if bytes_per_pixel == 4 {
                data[p + 3] as u32
            } else {
                0xFF
            };
            pixels[row * width + col] = (a << 24) | (r << 16) | (g << 8) | b;
        }
    }

    Ok(DecodedImage {
        width,
        height,
        pixels,
    })
}
