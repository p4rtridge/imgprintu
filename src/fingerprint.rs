use std::fs;
use std::path::Path;

use image::DynamicImage;

use crate::phash::{hash_luminance_blocks_4x4, hash_luminance_plane, rgb_to_luminance};
use crate::{DedupError, PHash};

/// Default maximum global pHash Hamming distance considered a duplicate.
pub const DEFAULT_MAX_GLOBAL_DISTANCE: u32 = 6;

/// Default maximum per-block (4×4 grid) pHash Hamming distance considered a duplicate.
pub const DEFAULT_MAX_BLOCK_DISTANCE: u32 = 7;

/// Dual Hamming distance threshold for comparing [`ImageFingerprint`]s.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Threshold {
    pub max_global_distance: u32,
    pub max_block_distance: u32,
}

impl Threshold {
    /// Creates a threshold requiring both `global_distance <= max_global_distance` and
    /// `max_block_distance <= max_block_distance`.
    pub const fn new(max_global_distance: u32, max_block_distance: u32) -> Self {
        Self {
            max_global_distance,
            max_block_distance,
        }
    }

    /// Creates a strict `(0, 0)` threshold requiring identical global and block hashes.
    pub const fn strict() -> Self {
        Self::new(0, 0)
    }
}

impl Default for Threshold {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_GLOBAL_DISTANCE, DEFAULT_MAX_BLOCK_DISTANCE)
    }
}

/// Result of comparing two [`ImageFingerprint`]s against a [`Threshold`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Comparison {
    /// Both global and max per-block Hamming distances are within threshold.
    Duplicate {
        global_distance: u32,
        max_block_distance: u32,
    },
    /// Either global or max per-block Hamming distance exceeds threshold.
    Distinct {
        global_distance: u32,
        max_block_distance: u32,
    },
}

impl Comparison {
    /// Returns `true` if classified as [`Comparison::Duplicate`].
    pub fn is_duplicate(&self) -> bool {
        matches!(self, Self::Duplicate { .. })
    }

    /// Returns the whole-image global pHash Hamming distance (`0..=64`).
    pub fn global_distance(&self) -> u32 {
        match self {
            Self::Duplicate {
                global_distance, ..
            }
            | Self::Distinct {
                global_distance, ..
            } => *global_distance,
        }
    }

    /// Returns the maximum corresponding-tile Hamming distance across the 4×4 grid (`0..=64`).
    pub fn max_block_distance(&self) -> u32 {
        match self {
            Self::Duplicate {
                max_block_distance, ..
            }
            | Self::Distinct {
                max_block_distance, ..
            } => *max_block_distance,
        }
    }
}

/// Perceptual fingerprint combining a whole-image 64-bit `global_hash` and a 4×4 spatial grid of
/// 16 regional 64-bit `block_hashes` (in row-major order).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageFingerprint {
    global_hash: PHash,
    block_hashes: [PHash; 16],
}

impl ImageFingerprint {
    /// Constructs a fingerprint from precomputed global and 4×4 block hashes.
    pub fn from_parts(global_hash: PHash, block_hashes: [PHash; 16]) -> Self {
        Self {
            global_hash,
            block_hashes,
        }
    }

    /// Computes the global hash and 4×4 block hashes from a decoded image in a single luminance
    /// conversion pass.
    pub fn from_image(img: &DynamicImage) -> Result<Self, DedupError> {
        let width = img.width() as usize;
        let height = img.height() as usize;
        if width == 0 || height == 0 {
            return Err(DedupError::EmptyImage);
        }

        let luminance = rgb_to_luminance(img);
        let global_hash = hash_luminance_plane(&luminance, width, height);
        let block_hashes = hash_luminance_blocks_4x4(&luminance, width, height);

        Ok(Self {
            global_hash,
            block_hashes,
        })
    }

    /// Decodes image bytes in memory and computes the fingerprint.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, DedupError> {
        let img = image::load_from_memory(bytes)?;
        Self::from_image(&img)
    }

    /// Reads an image file from disk and computes its fingerprint.
    pub fn from_path(path: impl AsRef<Path>) -> Result<Self, DedupError> {
        let path = path.as_ref();
        let bytes = fs::read(path).map_err(|source| DedupError::Io {
            path: Some(path.to_path_buf()),
            source,
        })?;
        Self::from_bytes(&bytes)
    }

    /// Returns the whole-image 64-bit perceptual hash.
    pub fn global_hash(&self) -> PHash {
        self.global_hash
    }

    /// Returns the 16 regional 64-bit perceptual hashes (4×4 grid in row-major order).
    pub fn block_hashes(&self) -> &[PHash; 16] {
        &self.block_hashes
    }

    /// Computes the per-block Hamming distance for each of the 16 corresponding tiles.
    pub fn block_distances(&self, other: &Self) -> [u32; 16] {
        let mut distances = [0u32; 16];
        for i in 0..16 {
            distances[i] = self.block_hashes[i].hamming_distance(&other.block_hashes[i]);
        }
        distances
    }

    /// Computes the maximum corresponding-tile Hamming distance across all 16 tiles.
    pub fn max_block_distance(&self, other: &Self) -> u32 {
        self.block_distances(other).into_iter().max().unwrap_or(0)
    }

    /// Compares this fingerprint against another using `threshold`.
    pub fn compare(&self, other: &Self, threshold: Threshold) -> Comparison {
        let global_distance = self.global_hash.hamming_distance(&other.global_hash);
        let max_block_distance = self.max_block_distance(other);

        if global_distance <= threshold.max_global_distance
            && max_block_distance <= threshold.max_block_distance
        {
            Comparison::Duplicate {
                global_distance,
                max_block_distance,
            }
        } else {
            Comparison::Distinct {
                global_distance,
                max_block_distance,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use image::{DynamicImage, Rgb, RgbImage};

    use super::{
        Comparison, DEFAULT_MAX_BLOCK_DISTANCE, DEFAULT_MAX_GLOBAL_DISTANCE, ImageFingerprint,
        Threshold,
    };
    use crate::{DedupError, PHash};

    fn make_pattern(width: u32, height: u32) -> RgbImage {
        RgbImage::from_fn(width, height, |x, y| {
            let v = ((x * 7 + y * 13 + ((x ^ y) % 41) * 3) % 256) as u8;
            Rgb([v, v.wrapping_add(20), v.wrapping_sub(15)])
        })
    }

    #[test]
    fn threshold_defaults_and_strict() {
        assert_eq!(
            Threshold::default(),
            Threshold::new(DEFAULT_MAX_GLOBAL_DISTANCE, DEFAULT_MAX_BLOCK_DISTANCE)
        );
        assert_eq!(Threshold::strict(), Threshold::new(0, 0));
    }

    #[test]
    fn compare_checks_both_global_and_max_block_thresholds_including_boundaries() {
        let mut blocks_a = [PHash::from_raw(0); 16];
        let mut blocks_b = [PHash::from_raw(0); 16];
        blocks_a[5] = PHash::from_raw(0b0000_0000);
        blocks_b[5] = PHash::from_raw(0b0011_1111); // distance 6 on tile 5

        let fp_a = ImageFingerprint::from_parts(PHash::from_raw(0b0000), blocks_a);
        let fp_b = ImageFingerprint::from_parts(PHash::from_raw(0b0111), blocks_b); // global dist 3

        assert_eq!(fp_a.max_block_distance(&fp_b), 6);
        assert_eq!(fp_a.block_distances(&fp_b)[5], 6);

        // Exact boundary passes
        let exact = fp_a.compare(&fp_b, Threshold::new(3, 6));
        assert_eq!(
            exact,
            Comparison::Duplicate {
                global_distance: 3,
                max_block_distance: 6,
            }
        );
        assert!(exact.is_duplicate());
        assert_eq!(exact.global_distance(), 3);
        assert_eq!(exact.max_block_distance(), 6);

        // Failing block threshold alone -> Distinct
        let fail_block = fp_a.compare(&fp_b, Threshold::new(10, 5));
        assert_eq!(
            fail_block,
            Comparison::Distinct {
                global_distance: 3,
                max_block_distance: 6,
            }
        );
        assert!(!fail_block.is_duplicate());

        // Failing global threshold alone -> Distinct
        let fail_global = fp_a.compare(&fp_b, Threshold::new(2, 10));
        assert_eq!(
            fail_global,
            Comparison::Distinct {
                global_distance: 3,
                max_block_distance: 6,
            }
        );

        // Strict (0, 0) fails when any bit differs, passes on self
        assert!(!fp_a.compare(&fp_b, Threshold::strict()).is_duplicate());
        assert!(fp_a.compare(&fp_a, Threshold::strict()).is_duplicate());

        // Extreme (64, 64) always matches
        assert!(fp_a.compare(&fp_b, Threshold::new(64, 64)).is_duplicate());
    }

    #[test]
    fn from_image_computes_global_and_16_block_hashes_and_detects_local_edit() {
        let base_rgb = make_pattern(256, 256);
        let mut edited_rgb = base_rgb.clone();

        // Replace one 1/16 tile (row 1, col 2 -> x in 128..192, y in 64..128) with a starkly
        // different high-contrast diagonal pattern (simulating replaced speech-bubble text).
        for y in 64..128 {
            for x in 128..192 {
                let v = if ((x - 128) + (y - 64)) % 16 < 8 {
                    255
                } else {
                    0
                };
                edited_rgb.put_pixel(x, y, Rgb([v, v, v]));
            }
        }

        let base_img = DynamicImage::ImageRgb8(base_rgb);
        let edited_img = DynamicImage::ImageRgb8(edited_rgb);

        let fp_base = ImageFingerprint::from_image(&base_img).unwrap();
        let fp_edited = ImageFingerprint::from_image(&edited_img).unwrap();

        assert_eq!(fp_base.global_hash(), PHash::from_image(&base_img).unwrap());
        let block_dists = fp_base.block_distances(&fp_edited);
        // Unedited tiles must have distance 0; edited tile (index 1*4 + 2 = 6) must jump sharply.
        assert_eq!(block_dists[0], 0);
        assert_eq!(block_dists[15], 0);
        assert!(
            block_dists[6] > DEFAULT_MAX_BLOCK_DISTANCE,
            "expected edited tile 6 distance > {DEFAULT_MAX_BLOCK_DISTANCE}, got {}",
            block_dists[6]
        );
        assert!(
            !fp_base
                .compare(&fp_edited, Threshold::default())
                .is_duplicate()
        );
    }

    #[test]
    fn handles_tiny_images_and_errors_without_panicking() {
        for (w, h) in [(1, 1), (3, 3), (4, 4)] {
            let img = DynamicImage::ImageRgb8(make_pattern(w, h));
            let fp1 = ImageFingerprint::from_image(&img).unwrap();
            let fp2 = ImageFingerprint::from_image(&img).unwrap();
            assert_eq!(fp1, fp2);
        }

        assert!(matches!(
            ImageFingerprint::from_image(&DynamicImage::new_rgb8(0, 10)),
            Err(DedupError::EmptyImage)
        ));
        assert!(matches!(
            ImageFingerprint::from_bytes(b"invalid"),
            Err(DedupError::ImageDecode(_))
        ));
        assert!(matches!(
            ImageFingerprint::from_path("/nonexistent/image.png"),
            Err(DedupError::Io { path: Some(_), .. })
        ));
    }

    #[test]
    fn from_path_matches_from_bytes_on_fixture() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/image_1.png");
        let bytes = std::fs::read(&path).unwrap();

        let fp_path = ImageFingerprint::from_path(&path).unwrap();
        let fp_bytes = ImageFingerprint::from_bytes(&bytes).unwrap();
        assert_eq!(fp_path, fp_bytes);
        assert_eq!(fp_path.global_hash(), PHash::from_bytes(&bytes).unwrap());
    }
}
