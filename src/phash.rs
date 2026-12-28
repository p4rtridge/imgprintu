use std::f64::consts::PI;
use std::fmt;
use std::fs;
use std::path::Path;
use std::sync::OnceLock;

use image::DynamicImage;

use crate::DedupError;

const DCT_SIZE: usize = 32;
const LOW_FREQ_START: usize = 1;
const LOW_FREQ_LEN: usize = 8;
const MEAN_FILTER_RADIUS: isize = 3;
const ZERO_VARIANCE_EPSILON: f64 = 1e-9;

/// A classic 64-bit DCT perceptual image hash (`pHash.org` `ph_dct_imagehash`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PHash(u64);

impl PHash {
    /// Wraps a raw 64-bit hash value.
    pub fn from_raw(value: u64) -> Self {
        Self(value)
    }

    /// Returns the underlying 64-bit hash value.
    pub fn raw(&self) -> u64 {
        self.0
    }

    /// Computes the classic 64-bit DCT perceptual hash from a decoded image.
    ///
    /// Pipeline (matching `pHash.org`'s `ph_dct_imagehash`):
    /// 1. Convert RGB pixels to luminance (`Y = 0.299*R + 0.587*G + 0.114*B`).
    /// 2. Smooth with a 7×7 spatial mean filter (edge-clamped).
    /// 3. Resize the smoothed luminance plane to 32×32 via bilinear interpolation.
    /// 4. Compute the 2D Type-II DCT (`C * img * C^T`).
    /// 5. Extract the 8×8 low-frequency sub-block at `(1..=8, 1..=8)` (excluding the DC term).
    /// 6. Threshold each coefficient against the median to form a 64-bit hash.
    pub fn from_image(img: &DynamicImage) -> Result<Self, DedupError> {
        let width = img.width() as usize;
        let height = img.height() as usize;
        if width == 0 || height == 0 {
            return Err(DedupError::EmptyImage);
        }

        let luminance = rgb_to_luminance(img);
        Ok(hash_luminance_plane(&luminance, width, height))
    }

    /// Decodes image bytes in memory and computes the 64-bit DCT perceptual hash.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, DedupError> {
        let img = image::load_from_memory(bytes)?;
        Self::from_image(&img)
    }

    /// Reads an image file from disk and computes its 64-bit DCT perceptual hash.
    pub fn from_path(path: impl AsRef<Path>) -> Result<Self, DedupError> {
        let path = path.as_ref();
        let bytes = fs::read(path).map_err(|source| DedupError::Io {
            path: Some(path.to_path_buf()),
            source,
        })?;
        Self::from_bytes(&bytes)
    }

    /// Computes the Hamming distance (`0..=64`) between two perceptual hashes.
    pub fn hamming_distance(&self, other: &Self) -> u32 {
        (self.0 ^ other.0).count_ones()
    }

    /// Formats the 64-bit hash as a 16-character zero-padded lowercase hexadecimal string.
    pub fn to_hex(&self) -> String {
        format!("{:016x}", self.0)
    }
}

fn dct_matrix() -> &'static [[f64; DCT_SIZE]; DCT_SIZE] {
    static MATRIX: OnceLock<[[f64; DCT_SIZE]; DCT_SIZE]> = OnceLock::new();
    MATRIX.get_or_init(|| {
        let mut c = [[0.0f64; DCT_SIZE]; DCT_SIZE];
        let n = DCT_SIZE as f64;
        let c0 = 1.0 / n.sqrt();
        let c1 = (2.0 / n).sqrt();

        c[0].fill(c0);
        for (y, row) in c.iter_mut().enumerate().skip(1) {
            let factor = (PI / (2.0 * n)) * y as f64;
            for (x, cell) in row.iter_mut().enumerate() {
                *cell = c1 * (factor * (2 * x + 1) as f64).cos();
            }
        }
        c
    })
}

pub(crate) fn rgb_to_luminance(img: &DynamicImage) -> Vec<f64> {
    let rgb = img.to_rgb8();
    rgb.pixels()
        .map(|p| 0.299 * f64::from(p[0]) + 0.587 * f64::from(p[1]) + 0.114 * f64::from(p[2]))
        .collect()
}

pub(crate) fn hash_luminance_plane(luminance: &[f64], width: usize, height: usize) -> PHash {
    let smoothed = mean_filter_7x7(luminance, width, height);
    let resized = resize_bilinear_32x32(&smoothed, width, height);
    let low_freq = dct_low_freq_8x8(&resized);

    let mut sorted = low_freq;
    sorted.sort_by(f64::total_cmp);

    if sorted[63] - sorted[0] <= ZERO_VARIANCE_EPSILON {
        return PHash(0);
    }

    let median = 0.5 * (sorted[31] + sorted[32]);
    let mut hash = 0u64;
    for coeff in low_freq {
        hash = (hash << 1) | u64::from(coeff > median);
    }

    PHash(hash)
}

pub(crate) fn grid_range(index: usize, grid_size: usize, dim: usize) -> (usize, usize) {
    let start = (index * dim) / grid_size;
    let end = ((index + 1) * dim) / grid_size;
    if end <= start {
        let clamped = start.min(dim - 1);
        (clamped, clamped + 1)
    } else {
        (start, end)
    }
}

fn extract_luminance_tile(
    luminance: &[f64],
    full_width: usize,
    x_range: (usize, usize),
    y_range: (usize, usize),
) -> (Vec<f64>, usize, usize) {
    let (x0, x1) = x_range;
    let (y0, y1) = y_range;
    let tile_w = x1 - x0;
    let tile_h = y1 - y0;
    let mut tile = Vec::with_capacity(tile_w * tile_h);
    for y in y0..y1 {
        let row_start = y * full_width + x0;
        tile.extend_from_slice(&luminance[row_start..row_start + tile_w]);
    }
    (tile, tile_w, tile_h)
}

pub(crate) fn hash_luminance_blocks_4x4(
    luminance: &[f64],
    width: usize,
    height: usize,
) -> [PHash; 16] {
    const GRID: usize = 4;
    let mut blocks = [PHash(0); GRID * GRID];
    for row in 0..GRID {
        let y_range = grid_range(row, GRID, height);
        for col in 0..GRID {
            let x_range = grid_range(col, GRID, width);
            let (tile, tile_w, tile_h) = extract_luminance_tile(luminance, width, x_range, y_range);
            blocks[row * GRID + col] = hash_luminance_plane(&tile, tile_w, tile_h);
        }
    }
    blocks
}

fn mean_filter_7x7(src: &[f64], width: usize, height: usize) -> Vec<f64> {
    let w_max = (width - 1) as isize;
    let h_max = (height - 1) as isize;
    let inv_kernel = 1.0 / (2 * MEAN_FILTER_RADIUS + 1) as f64;

    // Horizontal pass
    let mut horiz = vec![0.0f64; width * height];
    for y in 0..height {
        let row_offset = y * width;
        for x in 0..width {
            let xi = x as isize;
            let mut sum = 0.0;
            for dx in -MEAN_FILTER_RADIUS..=MEAN_FILTER_RADIUS {
                let sx = (xi + dx).clamp(0, w_max) as usize;
                sum += src[row_offset + sx];
            }
            horiz[row_offset + x] = sum * inv_kernel;
        }
    }

    // Vertical pass
    let mut out = vec![0.0f64; width * height];
    for y in 0..height {
        let yi = y as isize;
        let row_offset = y * width;
        for x in 0..width {
            let mut sum = 0.0;
            for dy in -MEAN_FILTER_RADIUS..=MEAN_FILTER_RADIUS {
                let sy = (yi + dy).clamp(0, h_max) as usize;
                sum += horiz[sy * width + x];
            }
            out[row_offset + x] = sum * inv_kernel;
        }
    }

    out
}

fn resize_bilinear_32x32(src: &[f64], width: usize, height: usize) -> [[f64; DCT_SIZE]; DCT_SIZE] {
    let mut dst = [[0.0f64; DCT_SIZE]; DCT_SIZE];
    let max_x = (width - 1) as f64;
    let max_y = (height - 1) as f64;
    let scale_x = width as f64 / DCT_SIZE as f64;
    let scale_y = height as f64 / DCT_SIZE as f64;

    for (dy, dst_row) in dst.iter_mut().enumerate() {
        let sy = ((dy as f64 + 0.5) * scale_y - 0.5).clamp(0.0, max_y);
        let y0 = sy.floor() as usize;
        let y1 = (y0 + 1).min(height - 1);
        let wy = sy - y0 as f64;

        let row0 = y0 * width;
        let row1 = y1 * width;

        for (dx, dst_cell) in dst_row.iter_mut().enumerate() {
            let sx = ((dx as f64 + 0.5) * scale_x - 0.5).clamp(0.0, max_x);
            let x0 = sx.floor() as usize;
            let x1 = (x0 + 1).min(width - 1);
            let wx = sx - x0 as f64;

            let top = src[row0 + x0] * (1.0 - wx) + src[row0 + x1] * wx;
            let bottom = src[row1 + x0] * (1.0 - wx) + src[row1 + x1] * wx;
            *dst_cell = top * (1.0 - wy) + bottom * wy;
        }
    }

    dst
}

fn dct_low_freq_8x8(img: &[[f64; DCT_SIZE]; DCT_SIZE]) -> [f64; LOW_FREQ_LEN * LOW_FREQ_LEN] {
    let c = dct_matrix();

    // Separable 2D DCT: tmp = img * C^T for target columns v in 1..=8
    let mut tmp = [[0.0f64; LOW_FREQ_LEN]; DCT_SIZE];
    for (r, tmp_row) in tmp.iter_mut().enumerate() {
        for (v_idx, slot) in tmp_row.iter_mut().enumerate() {
            let v = LOW_FREQ_START + v_idx;
            let mut sum = 0.0;
            for x in 0..DCT_SIZE {
                sum += img[r][x] * c[v][x];
            }
            *slot = sum;
        }
    }

    // Second pass: out = C * tmp for target rows u in 1..=8
    let mut out = [0.0f64; LOW_FREQ_LEN * LOW_FREQ_LEN];
    for u_idx in 0..LOW_FREQ_LEN {
        let u = LOW_FREQ_START + u_idx;
        for v_idx in 0..LOW_FREQ_LEN {
            let mut sum = 0.0;
            for r in 0..DCT_SIZE {
                sum += c[u][r] * tmp[r][v_idx];
            }
            out[u_idx * LOW_FREQ_LEN + v_idx] = sum;
        }
    }

    out
}

impl fmt::Display for PHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use image::{DynamicImage, ImageFormat, Luma, Rgb, RgbImage, Rgba, RgbaImage};

    use super::PHash;
    use crate::DedupError;

    fn make_structured_image(width: u32, height: u32, brightness_offset: i16) -> RgbImage {
        RgbImage::from_fn(width, height, |x, y| {
            let xf = x as f64 / width as f64;
            let yf = y as f64 / height as f64;
            let base = (40.0
                + 90.0 * xf
                + 70.0 * (yf * std::f64::consts::TAU).sin().abs()
                + if x < width / 2 && y < height / 2 {
                    45.0
                } else if x >= width / 2 && y >= height / 3 {
                    20.0
                } else {
                    0.0
                }) as i16;
            let v = (base + brightness_offset).clamp(0, 255) as u8;
            Rgb([v, v.saturating_sub(10), v.saturating_add(5)])
        })
    }

    #[test]
    fn hamming_distance_basics() {
        let a = PHash::from_raw(0b1010_1100);
        let b = PHash::from_raw(0b1010_1101);
        let zero = PHash::from_raw(0);
        let ones = PHash::from_raw(u64::MAX);

        assert_eq!(a.hamming_distance(&a), 0);
        assert_eq!(a.hamming_distance(&b), 1);
        assert_eq!(b.hamming_distance(&a), 1);
        assert_eq!(zero.hamming_distance(&ones), 64);
        assert_eq!(ones.hamming_distance(&zero), 64);
    }

    #[test]
    fn hex_formatting_is_16_lowercase_zero_padded() {
        let h = PHash::from_raw(0x00ab_0001);
        assert_eq!(h.to_hex(), "0000000000ab0001");
        assert_eq!(h.to_string(), "0000000000ab0001");
        assert_eq!(h.to_hex().len(), 16);
    }

    #[test]
    fn uniform_solid_color_image_produces_zero_deterministically() {
        let img = DynamicImage::ImageRgb8(RgbImage::from_pixel(64, 64, Rgb([128, 128, 128])));
        let h1 = PHash::from_image(&img).unwrap();
        let h2 = PHash::from_image(&img).unwrap();
        assert_eq!(h1, PHash::from_raw(0));
        assert_eq!(h1, h2);
    }

    #[test]
    fn tiny_images_hash_without_panicking() {
        for (w, h) in [(1, 1), (3, 3), (7, 7)] {
            let img = DynamicImage::ImageRgb8(RgbImage::from_fn(w, h, |x, y| {
                let v = ((x * 50 + y * 30) % 256) as u8;
                Rgb([v, v, v])
            }));
            let h1 = PHash::from_image(&img).unwrap();
            let h2 = PHash::from_image(&img).unwrap();
            assert_eq!(h1, h2);
        }
    }

    #[test]
    fn empty_dimension_images_return_empty_image_error() {
        let zero_w = DynamicImage::new_rgb8(0, 10);
        let zero_h = DynamicImage::new_rgb8(10, 0);
        assert!(matches!(
            PHash::from_image(&zero_w),
            Err(DedupError::EmptyImage)
        ));
        assert!(matches!(
            PHash::from_image(&zero_h),
            Err(DedupError::EmptyImage)
        ));
    }

    #[test]
    fn corrupted_or_empty_bytes_return_decode_error() {
        assert!(matches!(
            PHash::from_bytes(b""),
            Err(DedupError::ImageDecode(_))
        ));
        assert!(matches!(
            PHash::from_bytes(b"definitely not valid image bytes"),
            Err(DedupError::ImageDecode(_))
        ));
    }

    #[test]
    fn missing_file_returns_io_error() {
        let err = PHash::from_path("/nonexistent/missing_image.png").unwrap_err();
        assert!(matches!(err, DedupError::Io { path: Some(_), .. }));
    }

    #[test]
    fn brightness_shift_is_close_and_structural_change_is_far() {
        let base = DynamicImage::ImageRgb8(make_structured_image(128, 128, 0));
        let brighter = DynamicImage::ImageRgb8(make_structured_image(128, 128, 25));
        let rotated = base.rotate90();

        let h_base = PHash::from_image(&base).unwrap();
        let h_bright = PHash::from_image(&brighter).unwrap();
        let h_rot = PHash::from_image(&rotated).unwrap();

        assert!(
            h_base.hamming_distance(&h_bright) <= 2,
            "brightness-shifted distance too high: {}",
            h_base.hamming_distance(&h_bright)
        );
        assert!(
            h_base.hamming_distance(&h_rot) > 10,
            "rotated image distance too low: {}",
            h_base.hamming_distance(&h_rot)
        );
    }

    #[test]
    fn supports_rgba_grayscale_and_encoded_bytes() {
        let rgb = make_structured_image(64, 64, 0);
        let dyn_rgb = DynamicImage::ImageRgb8(rgb.clone());

        let mut png_bytes = Vec::new();
        dyn_rgb
            .write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png)
            .unwrap();

        let h_img = PHash::from_image(&dyn_rgb).unwrap();
        let h_bytes = PHash::from_bytes(&png_bytes).unwrap();
        assert_eq!(h_img, h_bytes);

        let rgba = DynamicImage::ImageRgba8(RgbaImage::from_fn(64, 64, |x, y| {
            let p = rgb.get_pixel(x, y);
            Rgba([p[0], p[1], p[2], 200])
        }));
        assert_eq!(PHash::from_image(&rgba).unwrap(), h_img);

        let gray = DynamicImage::ImageLuma8(image::GrayImage::from_fn(64, 64, |x, y| {
            Luma([((x + y * 2) % 256) as u8])
        }));
        assert!(PHash::from_image(&gray).is_ok());
    }

    #[test]
    fn grid_range_covers_normal_and_tiny_dimensions_safely() {
        // Exact partition for dim = 100 across 4 cells
        let ranges: Vec<(usize, usize)> = (0..4).map(|i| super::grid_range(i, 4, 100)).collect();
        assert_eq!(ranges, vec![(0, 25), (25, 50), (50, 75), (75, 100)]);

        // Non-multiple dimension (1050) covers [0..1050) without gaps or overlaps
        let ranges_1050: Vec<(usize, usize)> =
            (0..4).map(|i| super::grid_range(i, 4, 1050)).collect();
        assert_eq!(ranges_1050.first().unwrap().0, 0);
        assert_eq!(ranges_1050.last().unwrap().1, 1050);
        for w in ranges_1050.windows(2) {
            assert_eq!(w[0].1, w[1].0);
        }

        // Tiny dimensions (< 4) clamp to valid non-empty ranges inside 0..dim
        for dim in [1usize, 2, 3] {
            for i in 0..4 {
                let (s, e) = super::grid_range(i, 4, dim);
                assert!(s < e && e <= dim, "dim={dim}, i={i}, got ({s}, {e})");
            }
        }
    }

    #[test]
    fn extract_tile_and_hash_blocks_match_cropped_images() {
        let rgb = make_structured_image(64, 64, 0);
        let dyn_img = DynamicImage::ImageRgb8(rgb);
        let lum = super::rgb_to_luminance(&dyn_img);

        assert_eq!(
            super::hash_luminance_plane(&lum, 64, 64),
            PHash::from_image(&dyn_img).unwrap()
        );

        let blocks = super::hash_luminance_blocks_4x4(&lum, 64, 64);
        for row in 0..4 {
            for col in 0..4 {
                let cropped = dyn_img.crop_imm(col * 16, row * 16, 16, 16);
                let expected = PHash::from_image(&cropped).unwrap();
                assert_eq!(blocks[(row * 4 + col) as usize], expected);
            }
        }

        // Tiny 1x1 and 3x3 luminance planes also produce 16 hashes without panicking
        let tiny1 = vec![42.0];
        let b1 = super::hash_luminance_blocks_4x4(&tiny1, 1, 1);
        assert_eq!(b1, [PHash::from_raw(0); 16]);
    }
}
