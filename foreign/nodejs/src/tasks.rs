use std::path::PathBuf;

use napi::bindgen_prelude::{Env, Error, Result, Task};
use napi_derive::napi;

use crate::convert::format_dedup_error;
use crate::{
    DedupReport, FingerprintItem, ImageFingerprint, convert_fingerprint, from_rust_fingerprint,
    from_rust_path_report, from_rust_report,
};

pub struct PhashFromPathTask {
    pub path: String,
}

#[napi]
impl Task for PhashFromPathTask {
    type Output = phash::PHash;
    type JsValue = String;

    fn compute(&mut self) -> Result<Self::Output> {
        phash::PHash::from_path(&self.path)
            .map_err(|err| Error::from_reason(format_dedup_error(err)))
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(output.to_hex())
    }
}

pub struct PhashFromBytesTask {
    pub bytes: Vec<u8>,
}

#[napi]
impl Task for PhashFromBytesTask {
    type Output = phash::PHash;
    type JsValue = String;

    fn compute(&mut self) -> Result<Self::Output> {
        phash::PHash::from_bytes(&self.bytes)
            .map_err(|err| Error::from_reason(format_dedup_error(err)))
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(output.to_hex())
    }
}

pub struct FingerprintFromPathTask {
    pub path: String,
}

#[napi]
impl Task for FingerprintFromPathTask {
    type Output = phash::ImageFingerprint;
    type JsValue = ImageFingerprint;

    fn compute(&mut self) -> Result<Self::Output> {
        phash::ImageFingerprint::from_path(&self.path)
            .map_err(|err| Error::from_reason(format_dedup_error(err)))
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(from_rust_fingerprint(&output))
    }
}

pub struct FingerprintFromBytesTask {
    pub bytes: Vec<u8>,
}

#[napi]
impl Task for FingerprintFromBytesTask {
    type Output = phash::ImageFingerprint;
    type JsValue = ImageFingerprint;

    fn compute(&mut self) -> Result<Self::Output> {
        phash::ImageFingerprint::from_bytes(&self.bytes)
            .map_err(|err| Error::from_reason(format_dedup_error(err)))
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(from_rust_fingerprint(&output))
    }
}

pub struct DeduplicatePathsTask {
    pub paths: Vec<String>,
    pub threshold: phash::Threshold,
}

#[napi]
impl Task for DeduplicatePathsTask {
    type Output = phash::DedupReport<PathBuf>;
    type JsValue = DedupReport;

    fn compute(&mut self) -> Result<Self::Output> {
        phash::deduplicate_paths(&self.paths, self.threshold)
            .map_err(|err| Error::from_reason(format_dedup_error(err)))
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(from_rust_path_report(output))
    }
}

pub struct DeduplicateBytesTask {
    pub items: Vec<(String, Vec<u8>)>,
    pub threshold: phash::Threshold,
}

#[napi]
impl Task for DeduplicateBytesTask {
    type Output = phash::DedupReport<String>;
    type JsValue = DedupReport;

    fn compute(&mut self) -> Result<Self::Output> {
        phash::deduplicate_bytes(&self.items, self.threshold)
            .map_err(|err| Error::from_reason(format_dedup_error(err)))
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(from_rust_report(output))
    }
}

pub struct DeduplicateFingerprintsTask {
    pub items: Vec<FingerprintItem>,
    pub threshold: phash::Threshold,
}

#[napi]
impl Task for DeduplicateFingerprintsTask {
    type Output = phash::DedupReport<String>;
    type JsValue = DedupReport;

    fn compute(&mut self) -> Result<Self::Output> {
        let mut rust_items = Vec::with_capacity(self.items.len());
        for item in &self.items {
            let fingerprint = convert_fingerprint(&item.fingerprint)?;
            rust_items.push(phash::DedupItem {
                id: item.id.clone(),
                fingerprint,
            });
        }
        Ok(phash::deduplicate_fingerprints(&rust_items, self.threshold))
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(from_rust_report(output))
    }
}
