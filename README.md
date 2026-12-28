# phash

A pure-Rust perceptual image deduplication library combining classic **`pHash.org` 64-bit DCT perceptual hashing** across both the **whole image (`global_hash`)** and a **4×4 spatial grid (`block_hashes: [PHash; 16]`)**.

- **Zero extra hashing dependencies** (uses only `image = "0.25"` for decoding PNG, JPEG, and WebP).
- **Groups re-encoded quality & format variants** (JPEG q100/85/75, PNG compression levels, lossless WebP) as duplicates.
- **Distinguishes localized edits** (such as different language translations of the same manga page) where global pHash alone is too coarse.
- **Read-only batch deduplication**: reports duplicate groups and unique items deterministically without modifying or deleting files.

## How it works

Each image is converted to perceptual grayscale luminance once (`Y = 0.299R + 0.587G + 0.114B`), then hashed by the classic `pHash.org` DCT pipeline:

1. **7×7 separable mean blur** (edge-clamped) to suppress compression noise and aliasing.
2. **Bilinear resize to 32×32** for resolution independence.
3. **2D Type-II DCT** (`C * img * C^T`) extracting the **8×8 low-frequency sub-block `(1..=8, 1..=8)`** (skipping the DC term `(0, 0)` for brightness invariance).
4. **Median thresholding** into a **64-bit `PHash`** (`bit = 1` if `coeff > median`, else `0`).

`ImageFingerprint` runs this pipeline on:
- The **whole image** → `global_hash: PHash`
- Each cell of a **4×4 spatial grid** (16 tiles in row-major order) → `block_hashes: [PHash; 16]`

Two fingerprints are classified as **`Duplicate`** if and only if **both** conditions hold:

```text
global_distance <= threshold.max_global_distance
  AND
max_block_distance <= threshold.max_block_distance
```

where `max_block_distance` is the largest Hamming distance (`0..=64`) among the 16 corresponding tile pairs. If even a single tile exceeds `max_block_distance` (for example, a speech bubble whose dialogue text changed), the pair is classified as **`Distinct`**.

## How to use

### 1. Compare two images

```rust
use phash::{Comparison, ImageFingerprint, Threshold};

fn main() -> Result<(), phash::DedupError> {
    let fp1 = ImageFingerprint::from_path("tests/fixtures/image_1.png")?;
    let fp2 = ImageFingerprint::from_path("tests/fixtures/image_2.png")?;

    // Recommended for manga / localized-edit sensitivity:
    let threshold = Threshold::new(3, 5);

    match fp1.compare(&fp2, threshold) {
        Comparison::Duplicate {
            global_distance,
            max_block_distance,
        } => println!("Duplicate (global={global_distance}, max_block={max_block_distance})"),
        Comparison::Distinct {
            global_distance,
            max_block_distance,
        } => println!("Distinct (global={global_distance}, max_block={max_block_distance})"),
    }

    // Optional: inspect per-tile distances across the 4x4 grid
    let block_dists: [u32; 16] = fp1.block_distances(&fp2);
    println!("4x4 block distances: {block_dists:?}");
    Ok(())
}
```

### 2. Batch deduplication (read-only)

```rust
use phash::{Threshold, deduplicate_paths};

fn main() -> Result<(), phash::DedupError> {
    let paths = [
        "image_1.png",
        "image_1_q85_jpeg.jpg",
        "image_1_lossless_webp.webp",
        "image_2.png",
    ];

    let report = deduplicate_paths(&paths, Threshold::new(3, 5))?;

    for group in &report.duplicate_groups {
        println!(
            "Duplicate group (max_global={}, max_block={}): {:?}",
            group.max_global_distance, group.max_block_distance, group.items
        );
    }
    println!("Unique images: {:?}", report.unique);
    Ok(())
}
```

Also available:
- `deduplicate_bytes(&[(id, bytes)], threshold)` — deduplicate labeled in-memory images.
- `deduplicate_fingerprints(&[DedupItem { id, fingerprint }], threshold)` — deduplicate precomputed/cached fingerprints without re-decoding images.
- `PHash::from_path` / `PHash::from_bytes` / `PHash::from_image` — compute a standalone 64-bit global pHash and compare via `hamming_distance(&other)` or format with `to_hex()`.

### 3. Running tests and linter

Use `--release` when running the full integration suite (it includes a 55-megapixel fixture `image_5.png` and generates 7 re-encoded variants per image):

```bash
cargo test --release
just lint          # cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## Which threshold should you use?

`Threshold::new(max_global_distance, max_block_distance)` controls how strict duplicate detection is:

| Preset / Value | `max_global` | `max_block` | When to use |
|---|---:|---:|---|
| `Threshold::strict()` | `0` | `0` | Exact perceptual matches only (lossless re-encodes like PNG/WebP). Will reject lossy JPEG variants that shift 1–2 bits in a tile. |
| **`Threshold::new(3, 5)`** *(Recommended)* | **`3`** | **`5`** | **Best for deduplicating re-encoded quality/format variants (JPEG q100–q75, PNG, WebP) while separating subtle localized edits** such as translated manga pages (same artwork, different text). |
| `Threshold::default()` | `10` | `10` | General-purpose near-duplicate detection with wider tolerance for heavier lossy compression or minor edits. Separates most distinct images and larger text changes, but may merge very subtle localized edits (like `image_3` vs. `image_4` below). |

**Rule of thumb:**
- Start with **`Threshold::new(3, 5)`** if images with shared backgrounds/artwork but small local edits (e.g., translated text, watermarks, UI changes) must stay **separate**.
- Raise toward **`Threshold::default()` (`10, 10`)** if you need to catch aggressively compressed thumbnails (e.g., JPEG quality `< 60`) and do not have near-identical localized variants.

## Threshold test results

Measured against the 6 repository fixtures (`tests/fixtures/image_1.png`–`image_6.png`) and **42 generated variants** (7 per image: JPEG q100/q85/q75, PNG Best/Default/Fast, and lossless WebP).

### 1. Same image vs. its 7 quality/format variants (should match as `Duplicate`)

| Source fixture | Resolution | JPEG q100 `(g, b)` | JPEG q85 `(g, b)` | JPEG q75 `(g, b)` | PNG Best/Default/Fast `(g, b)` | WebP lossless `(g, b)` | Worst variant `(g, b)` |
|---|---|---:|---:|---:|---:|---:|---:|
| `image_1.png` | 1050×1483 | `(0, 0)` | `(0, 2)` | `(0, 2)` | `(0, 0)` | `(0, 0)` | **`(0, 2)`** |
| `image_2.png` | 1274×1800 | `(0, 2)` | `(0, 2)` | `(0, 2)` | `(0, 0)` | `(0, 0)` | **`(0, 2)`** |
| `image_3.png` | 1274×1800 | `(0, 2)` | `(0, 2)` | `(0, 2)` | `(0, 0)` | `(0, 0)` | **`(0, 2)`** |
| `image_4.png` | 1050×1483 | `(0, 0)` | `(0, 0)` | `(0, 0)` | `(0, 0)` | `(0, 0)` | **`(0, 0)`** |
| `image_5.png` | 8841×6195 | `(0, 0)` | `(0, 2)` | `(0, 2)` | `(0, 0)` | `(0, 0)` | **`(0, 2)`** |
| `image_6.png` | 2701×1800 | `(0, 0)` | `(0, 0)` | `(0, 2)` | `(0, 0)` | `(0, 0)` | **`(0, 2)`** |

*(Notation: `(g, b)` = `(global_distance, max_block_distance)`. Across all 42 variants, `global_distance` was always `0` and `max_block_distance` never exceeded `2`.)*

### 2. Different image pairs (should separate as `Distinct`)

| Pair | Measured `(global, max_block)` | Per-block 4×4 Hamming distances |
|---|---:|---|
| `image_1.png` vs `image_2.png` | `(6, 24)` | `[2, 6, 2, 6, 4, 4, 6, 4, 6, 6, 2, 24, 0, 2, 4, 16]` |
| `image_3.png` vs `image_4.png` | `(2, 6)` | `[0, 2, 0, 4, 0, 2, 2, 4, 4, 2, 4, 4, 4, 4, 2, 6]` |
| `image_5.png` vs `image_6.png` | `(14, 44)` | `[20, 24, 26, 30, 30, 32, 24, 28, 32, 38, 44, 38, 36, 32, 34, 0]` |

### 3. Pass/fail matrix by threshold

| Threshold | All 42 quality variants grouped? | `image_1` vs `image_2` separated? | `image_3` vs `image_4` separated? | `image_5` vs `image_6` separated? |
|---|---|---|---|---|
| `Threshold::strict()` (`0, 0`) | No (misses JPEG `max_block=2`) | Yes | Yes | Yes |
| **`Threshold::new(3, 5)`** | **Yes (42/42)** | **Yes (`6>3`, `24>5`)** | **Yes (`6>5`)** | **Yes (`14>3`, `44>5`)** |
| `Threshold::default()` (`10, 10`) | Yes (42/42) | Yes (`24>10`) | No (`2<=10`, `6<=10`) | Yes (`14>10`, `44>10`) |

## Node.js (npm)

Non-blocking async (plus `*Sync`) Node.js native bindings (`napi-rs`, targeting Linux x64) are published under the **`imgprintu`** package in [`foreign/nodejs`](foreign/nodejs/README.md).

```bash
yarn add imgprintu
```

See [foreign/nodejs/README.md](foreign/nodejs/README.md) for the JavaScript/TypeScript API, build commands, and release workflow.
