import assert from 'node:assert/strict'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import test from 'node:test'
import { fileURLToPath } from 'node:url'

import {
  blockDistances,
  compareFingerprints,
  deduplicateBytes,
  deduplicateFingerprints,
  deduplicatePaths,
  defaultThreshold,
  fingerprintFromBytes,
  fingerprintFromPath,
  hammingDistance,
  maxBlockDistance,
  phashFromBytes,
  phashFromPath,
  strictThreshold,
} from '../index.js'

const __dirname = path.dirname(fileURLToPath(import.meta.url))
const FIXTURES_DIR = path.resolve(__dirname, '../../../tests/fixtures')
const HEX16_RE = /^[0-9a-f]{16}$/

function fixturePath(name) {
  return path.join(FIXTURES_DIR, name)
}

test('US-001 (AC-001): phashFromPath and phashFromBytes return identical 16-char lowercase hex', () => {
  const img1Path = fixturePath('image_1.png')
  const buf = fs.readFileSync(img1Path)
  const u8 = new Uint8Array(buf.buffer, buf.byteOffset, buf.byteLength)

  const fromPath = phashFromPath(img1Path)
  const fromBuf = phashFromBytes(buf)
  const fromU8 = phashFromBytes(u8)

  assert.match(fromPath, HEX16_RE)
  assert.equal(fromBuf, fromPath)
  assert.equal(fromU8, fromPath)
  assert.equal(phashFromPath(img1Path), fromPath)
})

test('US-001 (AC-002): hammingDistance computes exact bit differences (0..=64)', () => {
  const zero = '0000000000000000'
  const ones = 'ffffffffffffffff'
  const onesUpper = 'FFFFFFFFFFFFFFFF'
  const a = '00000000000000ac'
  const b = '00000000000000ad'

  assert.equal(hammingDistance(a, a), 0)
  assert.equal(hammingDistance(a, b), 1)
  assert.equal(hammingDistance(b, a), 1)
  assert.equal(hammingDistance(zero, ones), 64)
  assert.equal(hammingDistance(onesUpper, zero), 64)
  assert.equal(hammingDistance(ones, onesUpper), 0)
})

test('US-001 (AC-003): invalid hex, missing file, and corrupt/empty bytes throw JS Errors', () => {
  const valid = '0000000000000000'
  for (const bad of ['', 'abc', '000000000000000', '00000000000000000', '0x00000000000000', '000000000000000g']) {
    assert.throws(() => hammingDistance(bad, valid), Error)
    assert.throws(() => hammingDistance(valid, bad), Error)
  }

  assert.throws(() => phashFromPath('/nonexistent/missing_image.png'), Error)
  assert.throws(() => phashFromBytes(Buffer.alloc(0)), Error)
  assert.throws(() => phashFromBytes(Buffer.from('not an image')), Error)
  assert.throws(() => phashFromBytes(new Uint8Array([1, 2, 3, 4])), Error)
})

test('US-002 (AC-004, AC-006, AC-007): fingerprint plain object, JSON round-trip, and Rust fixture parity', () => {
  const img1Path = fixturePath('image_1.png')
  const img2Path = fixturePath('image_2.png')
  const img3Path = fixturePath('image_3.png')
  const img4Path = fixturePath('image_4.png')

  const buf1 = fs.readFileSync(img1Path)
  const fp1 = fingerprintFromPath(img1Path)
  const fp1Bytes = fingerprintFromBytes(buf1)
  const fp1U8 = fingerprintFromBytes(new Uint8Array(buf1))
  const fp2 = fingerprintFromPath(img2Path)
  const fp3 = fingerprintFromPath(img3Path)
  const fp4 = fingerprintFromPath(img4Path)

  // Plain JSON-serializable object shape
  assert.deepEqual(fp1Bytes, fp1)
  assert.deepEqual(fp1U8, fp1)
  assert.deepEqual(JSON.parse(JSON.stringify(fp1)), fp1)
  assert.equal(fp1.globalHash, phashFromPath(img1Path))
  assert.equal(fp1.blockHashes.length, 16)
  for (const h of fp1.blockHashes) {
    assert.match(h, HEX16_RE)
  }

  // Exact Rust parity on repository fixtures (see README.md threshold table)
  assert.deepEqual(
    blockDistances(fp1, fp2),
    [2, 6, 2, 6, 4, 4, 6, 4, 6, 6, 2, 24, 0, 2, 4, 16],
  )
  assert.equal(maxBlockDistance(fp1, fp2), 24)
  assert.equal(hammingDistance(fp1.globalHash, fp2.globalHash), 6)

  assert.deepEqual(
    blockDistances(fp3, fp4),
    [0, 2, 0, 4, 0, 2, 2, 4, 4, 2, 4, 4, 4, 4, 2, 6],
  )
  assert.equal(maxBlockDistance(fp3, fp4), 6)
  assert.equal(hammingDistance(fp3.globalHash, fp4.globalHash), 2)

  // Self comparison -> Duplicate (0, 0)
  assert.deepEqual(compareFingerprints(fp1, fp1), {
    isDuplicate: true,
    globalDistance: 0,
    maxBlockDistance: 0,
  })

  // image_1 vs image_2 -> Distinct under default and (3, 5)
  assert.deepEqual(compareFingerprints(fp1, fp2), {
    isDuplicate: false,
    globalDistance: 6,
    maxBlockDistance: 24,
  })
  assert.deepEqual(compareFingerprints(fp1, fp2, { maxGlobalDistance: 3, maxBlockDistance: 5 }), {
    isDuplicate: false,
    globalDistance: 6,
    maxBlockDistance: 24,
  })

  // image_3 vs image_4 -> Distinct under (3, 5), Duplicate under exact (2, 6)
  assert.equal(
    compareFingerprints(fp3, fp4, { maxGlobalDistance: 3, maxBlockDistance: 5 }).isDuplicate,
    false,
  )
  assert.equal(
    compareFingerprints(fp3, fp4, { maxGlobalDistance: 2, maxBlockDistance: 6 }).isDuplicate,
    true,
  )
})

test('US-002 (AC-005): threshold helpers, boundaries, and fingerprint input validation', () => {
  assert.deepEqual(defaultThreshold(), { maxGlobalDistance: 6, maxBlockDistance: 7 })
  assert.deepEqual(strictThreshold(), { maxGlobalDistance: 0, maxBlockDistance: 0 })

  const zero = '0000000000000000'
  const blocksA = Array(16).fill(zero)
  const blocksB = Array(16).fill(zero)
  blocksB[5] = '000000000000003f' // 6 bits differing on tile 5

  const fpA = { globalHash: zero, blockHashes: blocksA }
  const fpB = { globalHash: '0000000000000007', blockHashes: blocksB } // global dist 3

  // Exact boundary -> Duplicate
  assert.deepEqual(compareFingerprints(fpA, fpB, { maxGlobalDistance: 3, maxBlockDistance: 6 }), {
    isDuplicate: true,
    globalDistance: 3,
    maxBlockDistance: 6,
  })
  // Failing block threshold alone -> Distinct
  assert.equal(
    compareFingerprints(fpA, fpB, { maxGlobalDistance: 10, maxBlockDistance: 5 }).isDuplicate,
    false,
  )
  // Failing global threshold alone -> Distinct
  assert.equal(
    compareFingerprints(fpA, fpB, { maxGlobalDistance: 2, maxBlockDistance: 10 }).isDuplicate,
    false,
  )
  // Strict (0, 0) vs extreme (64, 64)
  assert.equal(compareFingerprints(fpA, fpB, strictThreshold()).isDuplicate, false)
  assert.equal(compareFingerprints(fpA, fpA, strictThreshold()).isDuplicate, true)
  assert.equal(
    compareFingerprints(fpA, fpB, { maxGlobalDistance: 64, maxBlockDistance: 64 }).isDuplicate,
    true,
  )

  // Malformed fingerprints throw JS Errors
  assert.throws(
    () => compareFingerprints({ globalHash: zero, blockHashes: [] }, fpA),
    Error,
  )
  assert.throws(
    () => compareFingerprints({ globalHash: zero, blockHashes: Array(15).fill(zero) }, fpA),
    Error,
  )
  assert.throws(
    () => compareFingerprints({ globalHash: 'bad', blockHashes: blocksA }, fpA),
    Error,
  )
  assert.throws(() => fingerprintFromPath('/nonexistent/image.png'), Error)
  assert.throws(() => fingerprintFromBytes(Buffer.from('invalid')), Error)
})

test('US-003 (AC-008, AC-009, AC-010, NFR-004): deduplicatePaths, deduplicateBytes, deduplicateFingerprints', () => {
  // Empty and single-item inputs (AC-010)
  assert.deepEqual(deduplicateFingerprints([]), { duplicateGroups: [], unique: [] })
  assert.deepEqual(deduplicateBytes([]), { duplicateGroups: [], unique: [] })
  assert.deepEqual(deduplicatePaths([]), { duplicateGroups: [], unique: [] })

  const zero = '0000000000000000'
  const makeFp = (globalHex, block0Hex) => {
    const blockHashes = Array(16).fill(zero)
    blockHashes[0] = block0Hex
    return { globalHash: globalHex, blockHashes }
  }

  assert.deepEqual(
    deduplicateFingerprints([{ id: 'only.png', fingerprint: makeFp(zero, zero) }]),
    { duplicateGroups: [], unique: ['only.png'] },
  )

  // Fingerprints: grouping, block separation, determinism & permutation invariance (AC-009)
  const items = [
    { id: 'img1_copy.png', fingerprint: makeFp('0000000000000000', '0000000000000000') },
    { id: 'img1.png', fingerprint: makeFp('0000000000000000', '0000000000000000') },
    { id: 'img1_q75.jpg', fingerprint: makeFp('0000000000000003', '0000000000000001') },
    { id: 'img2_vn.png', fingerprint: makeFp('0000000000000007', '000000000000ffff') },
  ]

  const report = deduplicateFingerprints(items)
  assert.deepEqual(report, {
    duplicateGroups: [
      {
        items: ['img1.png', 'img1_copy.png', 'img1_q75.jpg'],
        maxGlobalDistance: 2,
        maxBlockDistance: 1,
      },
    ],
    unique: ['img2_vn.png'],
  })

  // Reversed input produces identical deterministic report
  assert.deepEqual(deduplicateFingerprints([...items].reverse()), report)

  // deduplicateBytes with Buffer and Uint8Array
  const img1Buf = fs.readFileSync(fixturePath('image_1.png'))
  const img2Buf = fs.readFileSync(fixturePath('image_2.png'))
  const bytesReport = deduplicateBytes([
    { id: 'b_img1_copy', bytes: new Uint8Array(img1Buf) },
    { id: 'c_img2', bytes: img2Buf },
    { id: 'a_img1', bytes: img1Buf },
  ])
  assert.deepEqual(bytesReport, {
    duplicateGroups: [
      {
        items: ['a_img1', 'b_img1_copy'],
        maxGlobalDistance: 0,
        maxBlockDistance: 0,
      },
    ],
    unique: ['c_img2'],
  })

  // deduplicatePaths on temp files: deterministic and strictly read-only (AC-008, NFR-004)
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'imgprintu-test-'))
  try {
    const p1 = path.join(tmpDir, 'a_img1.png')
    const p2 = path.join(tmpDir, 'b_img1_copy.png')
    const p3 = path.join(tmpDir, 'c_img2.png')
    fs.copyFileSync(fixturePath('image_1.png'), p1)
    fs.copyFileSync(fixturePath('image_1.png'), p2)
    fs.copyFileSync(fixturePath('image_2.png'), p3)

    const before = [p1, p2, p3].map((p) => fs.readFileSync(p))
    const pathReport = deduplicatePaths([p3, p2, p1], {
      maxGlobalDistance: 3,
      maxBlockDistance: 5,
    })
    assert.deepEqual(pathReport, {
      duplicateGroups: [
        {
          items: [p1, p2],
          maxGlobalDistance: 0,
          maxBlockDistance: 0,
        },
      ],
      unique: [p3],
    })

    // Permutation invariance
    assert.deepEqual(
      deduplicatePaths([p1, p2, p3], { maxGlobalDistance: 3, maxBlockDistance: 5 }),
      pathReport,
    )

    // Read-only verification: all files unchanged byte-for-byte
    const after = [p1, p2, p3].map((p) => fs.readFileSync(p))
    for (let i = 0; i < before.length; i++) {
      assert.deepEqual(after[i], before[i])
    }
  } finally {
    fs.rmSync(tmpDir, { recursive: true, force: true })
  }

  // Error propagation in batch functions
  assert.throws(() => deduplicateBytes([{ id: 'bad', bytes: Buffer.from('corrupt') }]), Error)
  assert.throws(() => deduplicatePaths(['/nonexistent/file_a.png']), Error)
})
