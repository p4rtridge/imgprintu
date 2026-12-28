use std::fs::{self, File};
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::codecs::webp::WebPEncoder;

use phash::{Comparison, DedupError, ImageFingerprint, Threshold, deduplicate_paths};

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("phash_integration_{label}_{pid}_{id}"));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn fixture_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

/// Generates 7 quality/format variants from a source image:
/// JPEG (q100, q85, q75), PNG (Best, Default, Fast), and lossless WebP.
fn generate_variants(source: &Path, out_dir: &Path, prefix: &str) -> Vec<PathBuf> {
    let img = image::open(source).expect("open source fixture");
    let rgb = img.to_rgb8();
    let mut outputs = Vec::with_capacity(7);

    for quality in [100u8, 85, 75] {
        let out_path = out_dir.join(format!("{prefix}_q{quality}_jpeg.jpg"));
        let writer = BufWriter::new(File::create(&out_path).unwrap());
        let encoder = JpegEncoder::new_with_quality(writer, quality);
        rgb.write_with_encoder(encoder).unwrap();
        outputs.push(out_path);
    }

    for (label, compression) in [
        (100u8, CompressionType::Best),
        (85u8, CompressionType::Default),
        (75u8, CompressionType::Fast),
    ] {
        let out_path = out_dir.join(format!("{prefix}_q{label}_png.png"));
        let writer = BufWriter::new(File::create(&out_path).unwrap());
        let encoder = PngEncoder::new_with_quality(writer, compression, FilterType::Adaptive);
        img.write_with_encoder(encoder).unwrap();
        outputs.push(out_path);
    }

    let webp_path = out_dir.join(format!("{prefix}_lossless_webp.webp"));
    let writer = BufWriter::new(File::create(&webp_path).unwrap());
    let encoder = WebPEncoder::new_lossless(writer);
    img.write_with_encoder(encoder).unwrap();
    outputs.push(webp_path);

    outputs
}

fn assert_variants_group_and_pairs_separate(
    img_a_name: &str,
    img_b_name: &str,
    threshold: Threshold,
) {
    let stem_a = Path::new(img_a_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .expect("valid UTF-8 fixture stem");
    let stem_b = Path::new(img_b_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .expect("valid UTF-8 fixture stem");

    let tmp = TempDir::new(&format!("variants_{stem_a}_{stem_b}"));
    let img_a = fixture_path(img_a_name);
    let img_b = fixture_path(img_b_name);

    let variants_a = generate_variants(&img_a, tmp.path(), stem_a);
    let variants_b = generate_variants(&img_b, tmp.path(), stem_b);

    let fp_a = ImageFingerprint::from_path(&img_a).unwrap();
    let fp_b = ImageFingerprint::from_path(&img_b).unwrap();

    let mut group_a_fps = vec![(img_a.clone(), fp_a)];
    for path in &variants_a {
        let fp = ImageFingerprint::from_path(path).unwrap();
        let cmp = fp_a.compare(&fp, threshold);
        assert!(
            matches!(cmp, Comparison::Duplicate { .. }),
            "expected Duplicate for {stem_a} variant {}, got {cmp:?}",
            path.display()
        );
        group_a_fps.push((path.clone(), fp));
    }

    let mut group_b_fps = vec![(img_b.clone(), fp_b)];
    for path in &variants_b {
        let fp = ImageFingerprint::from_path(path).unwrap();
        let cmp = fp_b.compare(&fp, threshold);
        assert!(
            matches!(cmp, Comparison::Duplicate { .. }),
            "expected Duplicate for {stem_b} variant {}, got {cmp:?}",
            path.display()
        );
        group_b_fps.push((path.clone(), fp));
    }

    // Every file in group A must be Distinct from every file in group B
    for (p1, f1) in &group_a_fps {
        for (p2, f2) in &group_b_fps {
            let cmp = f1.compare(f2, threshold);
            assert!(
                matches!(cmp, Comparison::Distinct { .. }),
                "expected Distinct between {} and {}, got {cmp:?} (block_dists={:?})",
                p1.display(),
                p2.display(),
                f1.block_distances(f2)
            );
        }
    }
}

#[test]
fn fingerprint_groups_all_quality_variants_and_separates_image_1_from_image_2() {
    assert_variants_group_and_pairs_separate("image_1.png", "image_2.png", Threshold::default());
}

#[test]
fn fingerprint_groups_all_quality_variants_and_separates_image_3_from_image_4() {
    assert_variants_group_and_pairs_separate("image_3.png", "image_4.png", Threshold::new(2, 4));
}

#[test]
fn fingerprint_groups_all_quality_variants_and_separates_image_5_from_image_6() {
    assert_variants_group_and_pairs_separate("image_5.png", "image_6.png", Threshold::new(2, 4));
}

#[test]
fn deduplicate_paths_mixed_fixtures_is_deterministic_and_read_only() {
    let tmp = TempDir::new("dedup_mixed");
    let img1_orig = tmp.path().join("image_1_orig.png");
    let img1_copy = tmp.path().join("image_1_copy.png");
    let img2_orig = tmp.path().join("image_2_orig.png");
    fs::copy(fixture_path("image_1.png"), &img1_orig).unwrap();
    fs::copy(fixture_path("image_1.png"), &img1_copy).unwrap();
    fs::copy(fixture_path("image_2.png"), &img2_orig).unwrap();

    let variants1 = generate_variants(&img1_orig, tmp.path(), "image_1");
    let variants2 = generate_variants(&img2_orig, tmp.path(), "image_2");

    let mut all_paths = vec![img1_orig.clone(), img1_copy.clone(), img2_orig.clone()];
    all_paths.extend(variants1.iter().cloned());
    all_paths.extend(variants2.iter().cloned());

    // Snapshot raw file contents before deduplication to verify read-only behavior (NFR-004)
    let before: Vec<(PathBuf, Vec<u8>)> = all_paths
        .iter()
        .map(|p| (p.clone(), fs::read(p).unwrap()))
        .collect();

    let threshold = Threshold::default();
    let report = deduplicate_paths(&all_paths, threshold).unwrap();

    let mut expected_img1_group = vec![img1_orig.clone(), img1_copy.clone()];
    expected_img1_group.extend(variants1.iter().cloned());
    expected_img1_group.sort();

    let mut expected_img2_group = vec![img2_orig.clone()];
    expected_img2_group.extend(variants2.iter().cloned());
    expected_img2_group.sort();

    assert_eq!(report.duplicate_groups.len(), 2);
    let actual_groups: Vec<&Vec<PathBuf>> =
        report.duplicate_groups.iter().map(|g| &g.items).collect();
    assert_eq!(
        actual_groups,
        vec![&expected_img1_group, &expected_img2_group]
    );
    assert!(report.unique.is_empty());

    // Order permutation invariance (AC-013)
    let mut reversed_paths = all_paths.clone();
    reversed_paths.reverse();
    let report_rev = deduplicate_paths(&reversed_paths, threshold).unwrap();
    assert_eq!(report, report_rev);

    // When image_2 has no variants in the batch, it appears in `unique`
    let mut img1_family_plus_solo_img2 =
        vec![img1_orig.clone(), img1_copy.clone(), img2_orig.clone()];
    img1_family_plus_solo_img2.extend(variants1.iter().cloned());
    let solo_report = deduplicate_paths(&img1_family_plus_solo_img2, threshold).unwrap();
    assert_eq!(solo_report.duplicate_groups.len(), 1);
    assert_eq!(solo_report.duplicate_groups[0].items, expected_img1_group);
    assert_eq!(solo_report.unique, vec![img2_orig.clone()]);

    // Read-only verification: every file still exists with byte-identical content
    let after: Vec<(PathBuf, Vec<u8>)> = all_paths
        .iter()
        .map(|p| (p.clone(), fs::read(p).unwrap()))
        .collect();
    assert_eq!(before, after);
}

#[test]
fn deduplicate_paths_reports_missing_and_corrupted_file_errors() {
    let tmp = TempDir::new("errors");
    let corrupt_path = tmp.path().join("corrupt.png");
    fs::write(&corrupt_path, b"not valid png content").unwrap();

    let err_corrupt = deduplicate_paths(&[&corrupt_path], Threshold::default()).unwrap_err();
    assert!(matches!(err_corrupt, DedupError::ImageDecode(_)));

    let missing_path = tmp.path().join("does_not_exist.png");
    let err_missing = deduplicate_paths(&[&missing_path], Threshold::default()).unwrap_err();
    assert!(matches!(err_missing, DedupError::Io { path: Some(_), .. }));
}
