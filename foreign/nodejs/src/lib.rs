mod convert;
mod tasks;

use std::path::PathBuf;

use napi::bindgen_prelude::{AbortSignal, AsyncTask, Error, Result, Uint8Array, Uint8ArraySlice};
use napi_derive::napi;

use crate::convert::{format_dedup_error, parse_hex_hash, to_rust_fingerprint, to_rust_threshold};
use crate::tasks::{
    DeduplicateBytesTask, DeduplicateFingerprintsTask, DeduplicatePathsTask,
    FingerprintFromBytesTask, FingerprintFromPathTask, PhashFromBytesTask, PhashFromPathTask,
};

#[napi(object)]
#[derive(Clone, Debug)]
pub struct ImageFingerprint {
    pub global_hash: String,
    pub block_hashes: Vec<String>,
}

#[napi(object)]
#[derive(Clone, Copy, Debug)]
pub struct Threshold {
    pub max_global_distance: u32,
    pub max_block_distance: u32,
}

#[napi(object)]
#[derive(Clone, Copy, Debug)]
pub struct Comparison {
    pub is_duplicate: bool,
    pub global_distance: u32,
    pub max_block_distance: u32,
}

#[napi(object)]
pub struct ByteItem {
    pub id: String,
    pub bytes: Uint8Array,
}

#[napi(object)]
#[derive(Clone, Debug)]
pub struct FingerprintItem {
    pub id: String,
    pub fingerprint: ImageFingerprint,
}

#[napi(object)]
#[derive(Clone, Debug)]
pub struct DuplicateGroup {
    pub items: Vec<String>,
    pub max_global_distance: u32,
    pub max_block_distance: u32,
}

#[napi(object)]
#[derive(Clone, Debug)]
pub struct DedupReport {
    pub duplicate_groups: Vec<DuplicateGroup>,
    pub unique: Vec<String>,
}

pub(crate) fn from_rust_fingerprint(fp: &phash::ImageFingerprint) -> ImageFingerprint {
    ImageFingerprint {
        global_hash: fp.global_hash().to_hex(),
        block_hashes: fp.block_hashes().iter().map(phash::PHash::to_hex).collect(),
    }
}

pub(crate) fn convert_fingerprint(fp: &ImageFingerprint) -> Result<phash::ImageFingerprint> {
    to_rust_fingerprint(&fp.global_hash, &fp.block_hashes).map_err(Error::from_reason)
}

fn convert_threshold(threshold: Option<Threshold>) -> phash::Threshold {
    to_rust_threshold(threshold.map(|t| (t.max_global_distance, t.max_block_distance)))
}

pub(crate) fn from_rust_report<Id: Into<String>>(report: phash::DedupReport<Id>) -> DedupReport {
    DedupReport {
        duplicate_groups: report
            .duplicate_groups
            .into_iter()
            .map(|g| DuplicateGroup {
                items: g.items.into_iter().map(Into::into).collect(),
                max_global_distance: g.max_global_distance,
                max_block_distance: g.max_block_distance,
            })
            .collect(),
        unique: report.unique.into_iter().map(Into::into).collect(),
    }
}

pub(crate) fn from_rust_path_report(report: phash::DedupReport<PathBuf>) -> DedupReport {
    DedupReport {
        duplicate_groups: report
            .duplicate_groups
            .into_iter()
            .map(|g| DuplicateGroup {
                items: g
                    .items
                    .into_iter()
                    .map(|p| p.to_string_lossy().into_owned())
                    .collect(),
                max_global_distance: g.max_global_distance,
                max_block_distance: g.max_block_distance,
            })
            .collect(),
        unique: report
            .unique
            .into_iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect(),
    }
}

// --- O(1) synchronous helpers ---

#[napi]
pub fn default_threshold() -> Threshold {
    let t = phash::Threshold::default();
    Threshold {
        max_global_distance: t.max_global_distance,
        max_block_distance: t.max_block_distance,
    }
}

#[napi]
pub fn strict_threshold() -> Threshold {
    let t = phash::Threshold::strict();
    Threshold {
        max_global_distance: t.max_global_distance,
        max_block_distance: t.max_block_distance,
    }
}

#[napi]
pub fn hamming_distance(a: String, b: String) -> Result<u32> {
    let ha = parse_hex_hash(&a).map_err(Error::from_reason)?;
    let hb = parse_hex_hash(&b).map_err(Error::from_reason)?;
    Ok(ha.hamming_distance(&hb))
}

#[napi]
pub fn block_distances(a: ImageFingerprint, b: ImageFingerprint) -> Result<Vec<u32>> {
    let fp_a = convert_fingerprint(&a)?;
    let fp_b = convert_fingerprint(&b)?;
    Ok(fp_a.block_distances(&fp_b).to_vec())
}

#[napi]
pub fn max_block_distance(a: ImageFingerprint, b: ImageFingerprint) -> Result<u32> {
    let fp_a = convert_fingerprint(&a)?;
    let fp_b = convert_fingerprint(&b)?;
    Ok(fp_a.max_block_distance(&fp_b))
}

#[napi]
pub fn compare_fingerprints(
    a: ImageFingerprint,
    b: ImageFingerprint,
    threshold: Option<Threshold>,
) -> Result<Comparison> {
    let fp_a = convert_fingerprint(&a)?;
    let fp_b = convert_fingerprint(&b)?;
    let cmp = fp_a.compare(&fp_b, convert_threshold(threshold));
    Ok(Comparison {
        is_duplicate: cmp.is_duplicate(),
        global_distance: cmp.global_distance(),
        max_block_distance: cmp.max_block_distance(),
    })
}

// --- Async default APIs (libuv thread pool, optional AbortSignal) ---

#[napi]
pub fn phash_from_path(path: String, signal: Option<AbortSignal>) -> AsyncTask<PhashFromPathTask> {
    AsyncTask::with_optional_signal(PhashFromPathTask { path }, signal)
}

#[napi]
pub fn phash_from_bytes(
    bytes: Uint8ArraySlice,
    signal: Option<AbortSignal>,
) -> AsyncTask<PhashFromBytesTask> {
    AsyncTask::with_optional_signal(
        PhashFromBytesTask {
            bytes: bytes.to_vec(),
        },
        signal,
    )
}

#[napi]
pub fn fingerprint_from_path(
    path: String,
    signal: Option<AbortSignal>,
) -> AsyncTask<FingerprintFromPathTask> {
    AsyncTask::with_optional_signal(FingerprintFromPathTask { path }, signal)
}

#[napi]
pub fn fingerprint_from_bytes(
    bytes: Uint8ArraySlice,
    signal: Option<AbortSignal>,
) -> AsyncTask<FingerprintFromBytesTask> {
    AsyncTask::with_optional_signal(
        FingerprintFromBytesTask {
            bytes: bytes.to_vec(),
        },
        signal,
    )
}

#[napi]
pub fn deduplicate_paths(
    paths: Vec<String>,
    threshold: Option<Threshold>,
    signal: Option<AbortSignal>,
) -> AsyncTask<DeduplicatePathsTask> {
    AsyncTask::with_optional_signal(
        DeduplicatePathsTask {
            paths,
            threshold: convert_threshold(threshold),
        },
        signal,
    )
}

#[napi]
pub fn deduplicate_bytes(
    items: Vec<ByteItem>,
    threshold: Option<Threshold>,
    signal: Option<AbortSignal>,
) -> AsyncTask<DeduplicateBytesTask> {
    let owned_items = items
        .into_iter()
        .map(|item| (item.id, item.bytes.as_ref().to_vec()))
        .collect();
    AsyncTask::with_optional_signal(
        DeduplicateBytesTask {
            items: owned_items,
            threshold: convert_threshold(threshold),
        },
        signal,
    )
}

#[napi]
pub fn deduplicate_fingerprints(
    items: Vec<FingerprintItem>,
    threshold: Option<Threshold>,
    signal: Option<AbortSignal>,
) -> AsyncTask<DeduplicateFingerprintsTask> {
    AsyncTask::with_optional_signal(
        DeduplicateFingerprintsTask {
            items,
            threshold: convert_threshold(threshold),
        },
        signal,
    )
}

// --- Synchronous counterparts (*Sync) ---

#[napi]
pub fn phash_from_path_sync(path: String) -> Result<String> {
    phash::PHash::from_path(&path)
        .map(|h| h.to_hex())
        .map_err(|err| Error::from_reason(format_dedup_error(err)))
}

#[napi]
pub fn phash_from_bytes_sync(bytes: Uint8ArraySlice) -> Result<String> {
    phash::PHash::from_bytes(&bytes)
        .map(|h| h.to_hex())
        .map_err(|err| Error::from_reason(format_dedup_error(err)))
}

#[napi]
pub fn fingerprint_from_path_sync(path: String) -> Result<ImageFingerprint> {
    phash::ImageFingerprint::from_path(&path)
        .map(|fp| from_rust_fingerprint(&fp))
        .map_err(|err| Error::from_reason(format_dedup_error(err)))
}

#[napi]
pub fn fingerprint_from_bytes_sync(bytes: Uint8ArraySlice) -> Result<ImageFingerprint> {
    phash::ImageFingerprint::from_bytes(&bytes)
        .map(|fp| from_rust_fingerprint(&fp))
        .map_err(|err| Error::from_reason(format_dedup_error(err)))
}

#[napi]
pub fn deduplicate_paths_sync(
    paths: Vec<String>,
    threshold: Option<Threshold>,
) -> Result<DedupReport> {
    let report = phash::deduplicate_paths(&paths, convert_threshold(threshold))
        .map_err(|err| Error::from_reason(format_dedup_error(err)))?;
    Ok(from_rust_path_report(report))
}

#[napi]
pub fn deduplicate_bytes_sync(
    items: Vec<ByteItem>,
    threshold: Option<Threshold>,
) -> Result<DedupReport> {
    let pairs: Vec<(String, &[u8])> = items
        .iter()
        .map(|item| (item.id.clone(), item.bytes.as_ref()))
        .collect();
    let report = phash::deduplicate_bytes(&pairs, convert_threshold(threshold))
        .map_err(|err| Error::from_reason(format_dedup_error(err)))?;
    Ok(from_rust_report(report))
}

#[napi]
pub fn deduplicate_fingerprints_sync(
    items: Vec<FingerprintItem>,
    threshold: Option<Threshold>,
) -> Result<DedupReport> {
    let mut rust_items = Vec::with_capacity(items.len());
    for item in items {
        let fingerprint = convert_fingerprint(&item.fingerprint)?;
        rust_items.push(phash::DedupItem {
            id: item.id,
            fingerprint,
        });
    }
    let report = phash::deduplicate_fingerprints(&rust_items, convert_threshold(threshold));
    Ok(from_rust_report(report))
}
