//! Perceptual image deduplication library built on classic **`pHash.org` 64-bit DCT perceptual
//! hashing** across both the whole image (`global_hash`) and a **4×4 spatial grid**
//! (`block_hashes: [PHash; 16]`).
//!
//! Comparing both global and per-block Hamming distances groups re-encoded quality and format
//! variants (JPEG, PNG, WebP) as duplicates while distinguishing images with localized content
//! changes (such as different language translations of the same manga page).
//!
//! # Example
//! ```no_run
//! use phash::{Threshold, deduplicate_paths};
//!
//! let paths = ["image_1.png", "image_1_q85_jpeg.jpg", "image_2.png"];
//! let report = deduplicate_paths(&paths, Threshold::default())?;
//! println!("duplicate groups: {}", report.duplicate_groups.len());
//! println!("unique images: {}", report.unique.len());
//! # Ok::<(), phash::DedupError>(())
//! ```

mod dedup;
mod error;
mod fingerprint;
mod phash;

pub use dedup::{
    DedupItem, DedupReport, DuplicateGroup, deduplicate_bytes, deduplicate_fingerprints,
    deduplicate_paths,
};
pub use error::DedupError;
pub use fingerprint::{
    Comparison, DEFAULT_MAX_BLOCK_DISTANCE, DEFAULT_MAX_GLOBAL_DISTANCE, ImageFingerprint,
    Threshold,
};
pub use phash::PHash;
