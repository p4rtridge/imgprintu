use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::{DedupError, ImageFingerprint, Threshold};

/// A labeled image fingerprint supplied to the perceptual deduplicator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DedupItem<Id> {
    pub id: Id,
    pub fingerprint: ImageFingerprint,
}

/// A group of two or more perceptually duplicate items.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateGroup<Id> {
    pub items: Vec<Id>,
    pub max_global_distance: u32,
    pub max_block_distance: u32,
}

/// Read-only perceptual deduplication report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DedupReport<Id> {
    pub duplicate_groups: Vec<DuplicateGroup<Id>>,
    pub unique: Vec<Id>,
}

struct UnionFind {
    parent: Vec<usize>,
    rank: Vec<u8>,
}

impl UnionFind {
    fn new(len: usize) -> Self {
        Self {
            parent: (0..len).collect(),
            rank: vec![0; len],
        }
    }

    fn find(&mut self, x: usize) -> usize {
        if self.parent[x] != x {
            let root = self.find(self.parent[x]);
            self.parent[x] = root;
        }
        self.parent[x]
    }

    fn union(&mut self, a: usize, b: usize) {
        let ra = self.find(a);
        let rb = self.find(b);
        if ra == rb {
            return;
        }
        match self.rank[ra].cmp(&self.rank[rb]) {
            std::cmp::Ordering::Less => self.parent[ra] = rb,
            std::cmp::Ordering::Greater => self.parent[rb] = ra,
            std::cmp::Ordering::Equal => {
                self.parent[rb] = ra;
                self.rank[ra] += 1;
            }
        }
    }
}

/// Groups precomputed fingerprints into connected components where pairs satisfy `threshold`
/// (both `global_distance <= max_global_distance` and `max_block_distance <= max_block_distance`).
///
/// Output ordering is deterministic and invariant to the order of `items`:
/// - Each duplicate group's `items` are sorted ascending.
/// - `duplicate_groups` are sorted by their `items`.
/// - `unique` is sorted ascending.
pub fn deduplicate_fingerprints<Id: Clone + Ord>(
    items: &[DedupItem<Id>],
    threshold: Threshold,
) -> DedupReport<Id> {
    let n = items.len();
    let mut uf = UnionFind::new(n);

    for i in 0..n {
        for j in (i + 1)..n {
            if items[i]
                .fingerprint
                .compare(&items[j].fingerprint, threshold)
                .is_duplicate()
            {
                uf.union(i, j);
            }
        }
    }

    let mut components: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for idx in 0..n {
        let root = uf.find(idx);
        components.entry(root).or_default().push(idx);
    }

    let mut duplicate_groups = Vec::new();
    let mut unique = Vec::new();

    for member_indices in components.into_values() {
        if member_indices.len() >= 2 {
            let mut max_global_distance = 0u32;
            let mut max_block_distance = 0u32;

            for a in 0..member_indices.len() {
                for b in (a + 1)..member_indices.len() {
                    let fp_a = &items[member_indices[a]].fingerprint;
                    let fp_b = &items[member_indices[b]].fingerprint;
                    let g_dist = fp_a.global_hash().hamming_distance(&fp_b.global_hash());
                    let b_dist = fp_a.max_block_distance(fp_b);
                    if g_dist > max_global_distance {
                        max_global_distance = g_dist;
                    }
                    if b_dist > max_block_distance {
                        max_block_distance = b_dist;
                    }
                }
            }

            let mut group_items: Vec<Id> = member_indices
                .iter()
                .map(|&idx| items[idx].id.clone())
                .collect();
            group_items.sort();

            duplicate_groups.push(DuplicateGroup {
                items: group_items,
                max_global_distance,
                max_block_distance,
            });
        } else {
            unique.push(items[member_indices[0]].id.clone());
        }
    }

    duplicate_groups.sort_by(|a, b| a.items.cmp(&b.items));
    unique.sort();

    DedupReport {
        duplicate_groups,
        unique,
    }
}

/// Fingerprints labeled in-memory encoded images and runs perceptual deduplication.
pub fn deduplicate_bytes<Id: Clone + Ord, B: AsRef<[u8]>>(
    items: &[(Id, B)],
    threshold: Threshold,
) -> Result<DedupReport<Id>, DedupError> {
    let mut fingerprinted = Vec::with_capacity(items.len());
    for (id, bytes) in items {
        let fingerprint = ImageFingerprint::from_bytes(bytes.as_ref())?;
        fingerprinted.push(DedupItem {
            id: id.clone(),
            fingerprint,
        });
    }
    Ok(deduplicate_fingerprints(&fingerprinted, threshold))
}

/// Fingerprints image files on disk (read-only) and runs perceptual deduplication.
pub fn deduplicate_paths<P: AsRef<Path>>(
    paths: &[P],
    threshold: Threshold,
) -> Result<DedupReport<PathBuf>, DedupError> {
    let mut fingerprinted = Vec::with_capacity(paths.len());
    for path in paths {
        let path_buf = path.as_ref().to_path_buf();
        let fingerprint = ImageFingerprint::from_path(&path_buf)?;
        fingerprinted.push(DedupItem {
            id: path_buf,
            fingerprint,
        });
    }
    Ok(deduplicate_fingerprints(&fingerprinted, threshold))
}

#[cfg(test)]
mod tests {
    use super::{
        DedupItem, DedupReport, DuplicateGroup, deduplicate_bytes, deduplicate_fingerprints,
        deduplicate_paths,
    };
    use crate::{DedupError, ImageFingerprint, PHash, Threshold};

    fn item(id: &str, global: u64, block0: u64) -> DedupItem<String> {
        let mut blocks = [PHash::from_raw(0); 16];
        blocks[0] = PHash::from_raw(block0);
        DedupItem {
            id: id.to_string(),
            fingerprint: ImageFingerprint::from_parts(PHash::from_raw(global), blocks),
        }
    }

    #[test]
    fn empty_and_single_item_inputs() {
        let empty: Vec<DedupItem<String>> = vec![];
        assert_eq!(
            deduplicate_fingerprints(&empty, Threshold::default()),
            DedupReport {
                duplicate_groups: vec![],
                unique: vec![],
            }
        );

        let single = vec![item("only.png", 0x1234, 0x5678)];
        assert_eq!(
            deduplicate_fingerprints(&single, Threshold::default()),
            DedupReport {
                duplicate_groups: vec![],
                unique: vec!["only.png".to_string()],
            }
        );
    }

    #[test]
    fn groups_identical_and_near_duplicates_while_separating_block_mismatches() {
        let items = vec![
            item("img1_copy.png", 0b0000, 0b0000),
            item("img1.png", 0b0000, 0b0000),
            item("img1_q75.jpg", 0b0011, 0b0001), // global 2, block 1 -> duplicate
            // Same global structure (dist 3) but local tile differs by 16 bits -> distinct!
            item("img2_vn.png", 0b0111, 0xFFFF),
        ];

        let report = deduplicate_fingerprints(&items, Threshold::default());
        assert_eq!(
            report.duplicate_groups,
            vec![DuplicateGroup {
                items: vec![
                    "img1.png".to_string(),
                    "img1_copy.png".to_string(),
                    "img1_q75.jpg".to_string(),
                ],
                max_global_distance: 2,
                max_block_distance: 1,
            }]
        );
        assert_eq!(report.unique, vec!["img2_vn.png".to_string()]);
    }

    #[test]
    fn dual_threshold_boundaries_strict_exact_and_64() {
        let items = vec![
            item("a.png", 0b0000, 0b0000),
            item("b.jpg", 0b0111, 0b0011_1111), // global 3, block 6
            item("c.png", u64::MAX, u64::MAX),
        ];

        // Strict (0, 0): none match
        let r_strict = deduplicate_fingerprints(&items, Threshold::strict());
        assert!(r_strict.duplicate_groups.is_empty());
        assert_eq!(r_strict.unique.len(), 3);

        // Failing block threshold (3, 5) or global threshold (2, 6): not grouped
        assert!(
            deduplicate_fingerprints(&items, Threshold::new(3, 5))
                .duplicate_groups
                .is_empty()
        );
        assert!(
            deduplicate_fingerprints(&items, Threshold::new(2, 6))
                .duplicate_groups
                .is_empty()
        );

        // Exact boundary (3, 6): a and b grouped
        let r_exact = deduplicate_fingerprints(&items, Threshold::new(3, 6));
        assert_eq!(
            r_exact.duplicate_groups,
            vec![DuplicateGroup {
                items: vec!["a.png".to_string(), "b.jpg".to_string()],
                max_global_distance: 3,
                max_block_distance: 6,
            }]
        );
        assert_eq!(r_exact.unique, vec!["c.png".to_string()]);

        // Extreme (64, 64): all grouped together
        let r_all = deduplicate_fingerprints(&items, Threshold::new(64, 64));
        assert_eq!(
            r_all.duplicate_groups,
            vec![DuplicateGroup {
                items: vec![
                    "a.png".to_string(),
                    "b.jpg".to_string(),
                    "c.png".to_string()
                ],
                max_global_distance: 64,
                max_block_distance: 64,
            }]
        );
        assert!(r_all.unique.is_empty());
    }

    #[test]
    fn input_order_permutations_produce_identical_reports() {
        let base = vec![
            item("z_copy.png", 0b0000, 0b0000),
            item("a_orig.png", 0b0000, 0b0000),
            item("m_var.jpg", 0b0011, 0b0001),
            item("x_other.png", 0xFFFF_0000_0000_0000, 0xFFFF),
            item("b_other_var.jpg", 0xFFFF_0000_0000_0001, 0xFFFE),
            item("solo.png", 0x0000_FFFF_0000_0000, 0x00FF_00FF),
        ];

        let mut reversed = base.clone();
        reversed.reverse();

        let mut rotated = base.clone();
        rotated.rotate_left(3);

        let r1 = deduplicate_fingerprints(&base, Threshold::default());
        let r2 = deduplicate_fingerprints(&reversed, Threshold::default());
        let r3 = deduplicate_fingerprints(&rotated, Threshold::default());

        assert_eq!(r1, r2);
        assert_eq!(r1, r3);
    }

    #[test]
    fn deduplicate_bytes_and_paths_propagate_errors() {
        let bad_bytes = vec![("bad", b"not-an-image".as_slice())];
        assert!(matches!(
            deduplicate_bytes(&bad_bytes, Threshold::default()),
            Err(DedupError::ImageDecode(_))
        ));

        let bad_paths = vec!["/nonexistent/file_a.png"];
        assert!(matches!(
            deduplicate_paths(&bad_paths, Threshold::default()),
            Err(DedupError::Io { path: Some(_), .. })
        ));
    }
}
