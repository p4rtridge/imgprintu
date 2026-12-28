use phash::{DedupError, ImageFingerprint, PHash, Threshold};

const HEX_HASH_LEN: usize = 16;
const BLOCK_HASH_COUNT: usize = 16;

pub(crate) fn parse_hex_hash(hex: &str) -> Result<PHash, String> {
    if hex.len() != HEX_HASH_LEN || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!(
            "invalid perceptual hash '{hex}': expected exactly {HEX_HASH_LEN} ASCII hexadecimal characters"
        ));
    }

    let raw = u64::from_str_radix(hex, 16)
        .map_err(|err| format!("invalid perceptual hash '{hex}': {err}"))?;
    Ok(PHash::from_raw(raw))
}

pub(crate) fn to_rust_fingerprint(
    global_hash: &str,
    block_hashes: &[String],
) -> Result<ImageFingerprint, String> {
    if block_hashes.len() != BLOCK_HASH_COUNT {
        return Err(format!(
            "invalid blockHashes length {}: expected exactly {BLOCK_HASH_COUNT} hashes",
            block_hashes.len()
        ));
    }

    let global = parse_hex_hash(global_hash).map_err(|err| format!("invalid globalHash: {err}"))?;

    let mut blocks = [PHash::from_raw(0); BLOCK_HASH_COUNT];
    for (idx, hex) in block_hashes.iter().enumerate() {
        blocks[idx] =
            parse_hex_hash(hex).map_err(|err| format!("invalid blockHashes[{idx}]: {err}"))?;
    }

    Ok(ImageFingerprint::from_parts(global, blocks))
}

pub(crate) fn to_rust_threshold(threshold: Option<(u32, u32)>) -> Threshold {
    match threshold {
        Some((max_global_distance, max_block_distance)) => {
            Threshold::new(max_global_distance, max_block_distance)
        }
        None => Threshold::default(),
    }
}

pub(crate) fn format_dedup_error(err: DedupError) -> String {
    err.to_string()
}

#[cfg(test)]
mod tests {
    use std::io;
    use std::path::PathBuf;

    use phash::{
        DEFAULT_MAX_BLOCK_DISTANCE, DEFAULT_MAX_GLOBAL_DISTANCE, DedupError, PHash, Threshold,
    };

    use super::{format_dedup_error, parse_hex_hash, to_rust_fingerprint, to_rust_threshold};

    #[test]
    fn parse_hex_hash_accepts_16_char_lowercase_and_uppercase_hex() {
        assert_eq!(
            parse_hex_hash("0000000000000000").unwrap(),
            PHash::from_raw(0)
        );
        assert_eq!(
            parse_hex_hash("0000000000ab0001").unwrap(),
            PHash::from_raw(0x00ab_0001)
        );
        assert_eq!(
            parse_hex_hash("0000000000AB0001").unwrap(),
            PHash::from_raw(0x00ab_0001)
        );
        assert_eq!(
            parse_hex_hash("ffffffffffffffff").unwrap(),
            PHash::from_raw(u64::MAX)
        );
        assert_eq!(
            parse_hex_hash("FFFFFFFFFFFFFFFF").unwrap(),
            PHash::from_raw(u64::MAX)
        );
    }

    #[test]
    fn parse_hex_hash_rejects_wrong_length_prefix_signs_and_non_hex() {
        for invalid in [
            "",
            "0",
            "0000000000ab000",   // 15 chars
            "0000000000ab00012", // 17 chars
            "0x00000000ab0001",  // 0x prefix
            "+000000000ab0001",  // sign
            "-000000000ab0001",  // sign
            " 000000000ab0001",  // leading space
            "0000000000ab000g",  // non-hex char
        ] {
            let err = parse_hex_hash(invalid).unwrap_err();
            assert!(
                !err.is_empty(),
                "expected non-empty error for invalid input {invalid:?}"
            );
        }
    }

    #[test]
    fn to_rust_fingerprint_converts_valid_global_and_16_blocks() {
        let global = "00000000000000ab";
        let blocks: Vec<String> = (0u64..16).map(|i| format!("{i:016x}")).collect();

        let fp = to_rust_fingerprint(global, &blocks).unwrap();
        assert_eq!(fp.global_hash(), PHash::from_raw(0xab));
        for (i, bh) in fp.block_hashes().iter().enumerate() {
            assert_eq!(*bh, PHash::from_raw(i as u64));
        }
    }

    #[test]
    fn to_rust_fingerprint_rejects_wrong_block_count_and_invalid_hashes() {
        let valid_hash = "0000000000000000".to_string();

        // Wrong block_hashes length: 0, 15, 17
        for count in [0usize, 15, 17] {
            let blocks = vec![valid_hash.clone(); count];
            let err = to_rust_fingerprint(&valid_hash, &blocks).unwrap_err();
            assert!(
                err.contains("16"),
                "expected error mentioning 16 blocks for count={count}, got: {err}"
            );
        }

        // Invalid globalHash
        let valid_blocks = vec![valid_hash.clone(); 16];
        let err_global = to_rust_fingerprint("not-valid", &valid_blocks).unwrap_err();
        assert!(
            err_global.contains("globalHash"),
            "expected error mentioning globalHash, got: {err_global}"
        );

        // Invalid blockHashes[7]
        let mut bad_blocks = vec![valid_hash.clone(); 16];
        bad_blocks[7] = "zzzzzzzzzzzzzzzz".to_string();
        let err_block = to_rust_fingerprint(&valid_hash, &bad_blocks).unwrap_err();
        assert!(
            err_block.contains("blockHashes[7]"),
            "expected error mentioning blockHashes[7], got: {err_block}"
        );
    }

    #[test]
    fn to_rust_threshold_handles_default_and_custom_values() {
        assert_eq!(
            to_rust_threshold(None),
            Threshold::new(DEFAULT_MAX_GLOBAL_DISTANCE, DEFAULT_MAX_BLOCK_DISTANCE)
        );
        assert_eq!(to_rust_threshold(Some((0, 0))), Threshold::strict());
        assert_eq!(to_rust_threshold(Some((3, 5))), Threshold::new(3, 5));
        assert_eq!(to_rust_threshold(Some((64, 64))), Threshold::new(64, 64));
    }

    #[test]
    fn format_dedup_error_preserves_context_for_all_variants() {
        let io_err = DedupError::Io {
            path: Some(PathBuf::from("/tmp/missing.png")),
            source: io::Error::new(io::ErrorKind::NotFound, "not found"),
        };
        let io_msg = format_dedup_error(io_err);
        assert!(io_msg.contains("/tmp/missing.png"), "got: {io_msg}");
        assert!(io_msg.contains("not found"), "got: {io_msg}");

        let decode_err = phash::PHash::from_bytes(b"corrupt").unwrap_err();
        let decode_msg = format_dedup_error(decode_err);
        assert!(
            decode_msg.to_lowercase().contains("decode"),
            "got: {decode_msg}"
        );

        let empty_msg = format_dedup_error(DedupError::EmptyImage);
        assert!(
            empty_msg.to_lowercase().contains("empty") || empty_msg.contains("zero"),
            "got: {empty_msg}"
        );
    }
}
