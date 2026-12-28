# imgprintu

Synchronous Node.js native bindings (`napi-rs`) for the Rust perceptual image hashing and deduplication library (`phash`), combining classic **`pHash.org` 64-bit DCT perceptual hashing** across both the **whole image (`globalHash`)** and a **4×4 spatial grid (`blockHashes`)**.

- **Zero runtime npm dependencies** — ships a prebuilt Linux x64 native addon (`imgprintu-linux-x64-gnu`).
- **Plain, JSON-serializable objects** — 64-bit hashes are represented as 16-character lowercase zero-padded hexadecimal strings so fingerprints can be stored directly in JSON, SQLite, or Redis.
- **Bit-exact Rust parity** — wraps the core Rust crate directly.
- **Read-only deduplication** — never modifies or deletes files on disk.

## Requirements

- **Node.js:** `>= 20.0.0`
- **Prebuilt target:** Linux x64 (`x86_64-unknown-linux-gnu`)

## Installation

```bash
yarn add imgprintu
# or
npm install imgprintu
```

## Usage

### 1. Standalone 64-bit pHash & Hamming distance

```ts
import { readFileSync } from 'node:fs'
import { hammingDistance, phashFromBytes, phashFromPath } from 'imgprintu'

const h1 = phashFromPath('image_1.png') // e.g. "9a3f..." (16-char hex)
const h2 = phashFromBytes(readFileSync('image_2.png'))
const dist = hammingDistance(h1, h2) // 0..=64
```

### 2. Global + 4×4 spatial fingerprint & pairwise comparison

```ts
import {
  blockDistances,
  compareFingerprints,
  fingerprintFromPath,
  maxBlockDistance,
} from 'imgprintu'

const fp1 = fingerprintFromPath('image_1.png')
const fp2 = fingerprintFromPath('image_2.png')

// Plain JSON-serializable object: { globalHash: string, blockHashes: string[] }
const cached = JSON.stringify(fp1)

// Recommended threshold for localized edits (e.g. translated manga pages):
const result = compareFingerprints(fp1, fp2, {
  maxGlobalDistance: 3,
  maxBlockDistance: 5,
})

console.log(result)
// { isDuplicate: false, globalDistance: 6, maxBlockDistance: 24 }

console.log(blockDistances(fp1, fp2)) // 16 per-tile Hamming distances
console.log(maxBlockDistance(fp1, fp2)) // 24
```

### 3. Batch deduplication (read-only)

```ts
import {
  deduplicateBytes,
  deduplicateFingerprints,
  deduplicatePaths,
} from 'imgprintu'

const report = deduplicatePaths(
  ['image_1.png', 'image_1_q85.jpg', 'image_2.png'],
  { maxGlobalDistance: 3, maxBlockDistance: 5 },
)

console.log(report.duplicateGroups)
// [{ items: ['image_1.png', 'image_1_q85.jpg'], maxGlobalDistance: 0, maxBlockDistance: 2 }]
console.log(report.unique)
// ['image_2.png']
```

Also available:
- `deduplicateBytes(items, threshold?)` — accepts `{ id: string, bytes: Buffer | Uint8Array }[]`
- `deduplicateFingerprints(items, threshold?)` — accepts `{ id: string, fingerprint: ImageFingerprint }[]`
- `defaultThreshold()` — returns `{ maxGlobalDistance: 6, maxBlockDistance: 7 }`
- `strictThreshold()` — returns `{ maxGlobalDistance: 0, maxBlockDistance: 0 }`

## Development & Publishing (Maintainers)

From `foreign/nodejs/`:

```bash
yarn install
yarn build        # builds release Linux x64 .node binary + index.js + index.d.ts
yarn test         # runs node:test suite against repository fixtures
```

### Releasing to npm

1. Ensure the `NPM_TOKEN` secret (with publish permissions for `imgprintu` and `imgprintu-linux-x64-gnu`) is configured in GitHub repository settings.
2. Bump `"version"` in `foreign/nodejs/package.json` (`napi prepublish` automatically syncs `optionalDependencies` for `imgprintu-linux-x64-gnu` during release).
3. Push a version tag matching `v*` (e.g., `git tag v0.1.0 && git push origin v0.1.0`). The workflow at `.github/workflows/nodejs-release.yml` builds, tests, and publishes both packages with npm provenance.
