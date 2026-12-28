# imgprintu

Non-blocking async (plus `*Sync`) Node.js native bindings (`napi-rs`) for the Rust perceptual image hashing and deduplication library (`phash`), combining classic **`pHash.org` 64-bit DCT perceptual hashing** across both the **whole image (`globalHash`)** and a **4×4 spatial grid (`blockHashes`)**.

- **Non-blocking by default** — heavy I/O, image decoding, and batch deduplication run on Node.js's libuv thread pool and return Promises with optional `AbortSignal` support; synchronous `*Sync` counterparts are also provided (matching `node:fs`).
- **Zero runtime npm dependencies** — ships a prebuilt Linux x64 native addon (`imgprintu-linux-x64-gnu`).
- **Plain, JSON-serializable objects** — 64-bit hashes are represented as 16-character lowercase zero-padded hexadecimal strings so fingerprints can be stored directly in JSON, SQLite, or Redis.
- **Bit-exact Rust parity** — wraps the core Rust crate directly.
- **Read-only deduplication** — never modifies or deletes files on disk.

## Requirements

- **Node.js:** `>= 24.15.0`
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
import { readFile } from 'node:fs/promises'
import { hammingDistance, phashFromBytes, phashFromPath } from 'imgprintu'

const h1 = await phashFromPath('image_1.png') // e.g. "9a3f..." (16-char hex)
const h2 = await phashFromBytes(await readFile('image_2.png'))
const dist = hammingDistance(h1, h2) // 0..=64 (O(1) sync)
```

### 2. Global + 4×4 spatial fingerprint & pairwise comparison

```ts
import {
  blockDistances,
  compareFingerprints,
  fingerprintFromPath,
  maxBlockDistance,
} from 'imgprintu'

// Runs concurrently on the libuv thread pool without blocking the event loop
const [fp1, fp2] = await Promise.all([
  fingerprintFromPath('image_1.png'),
  fingerprintFromPath('image_2.png'),
])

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

### 3. Batch deduplication (read-only) & `AbortSignal`

```ts
import {
  deduplicateBytes,
  deduplicateFingerprints,
  deduplicatePaths,
} from 'imgprintu'

const controller = new AbortController()
const report = await deduplicatePaths(
  ['image_1.png', 'image_1_q85.jpg', 'image_2.png'],
  { maxGlobalDistance: 3, maxBlockDistance: 5 },
  controller.signal, // optional AbortSignal to cancel queued work
)

console.log(report.duplicateGroups)
// [{ items: ['image_1.png', 'image_1_q85.jpg'], maxGlobalDistance: 0, maxBlockDistance: 2 }]
console.log(report.unique)
// ['image_2.png']
```

### 4. Full API summary

**Async defaults (Promise, libuv thread pool, optional trailing `signal?: AbortSignal`):**
- `phashFromPath(path, signal?)` / `phashFromBytes(bytes, signal?)`
- `fingerprintFromPath(path, signal?)` / `fingerprintFromBytes(bytes, signal?)`
- `deduplicatePaths(paths, threshold?, signal?)`
- `deduplicateBytes(items, threshold?, signal?)` — accepts `{ id: string, bytes: Buffer | Uint8Array }[]`
- `deduplicateFingerprints(items, threshold?, signal?)` — accepts `{ id: string, fingerprint: ImageFingerprint }[]`

**Synchronous counterparts (`*Sync`, for CLIs or dedicated `worker_threads`):**
- `phashFromPathSync(path)` / `phashFromBytesSync(bytes)`
- `fingerprintFromPathSync(path)` / `fingerprintFromBytesSync(bytes)`
- `deduplicatePathsSync(paths, threshold?)`
- `deduplicateBytesSync(items, threshold?)`
- `deduplicateFingerprintsSync(items, threshold?)`

**O(1) synchronous helpers:**
- `hammingDistance(a, b)`
- `blockDistances(a, b)` / `maxBlockDistance(a, b)`
- `compareFingerprints(a, b, threshold?)`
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
