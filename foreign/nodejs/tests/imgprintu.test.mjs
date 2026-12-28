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
  deduplicateBytesSync,
  deduplicateFingerprints,
  deduplicateFingerprintsSync,
  deduplicatePaths,
  deduplicatePathsSync,
  defaultThreshold,
  fingerprintFromBytes,
  fingerprintFromBytesSync,
  fingerprintFromPath,
  fingerprintFromPathSync,
  hammingDistance,
  maxBlockDistance,
  phashFromBytes,
  phashFromBytesSync,
  phashFromPath,
  phashFromPathSync,
  strictThreshold,
} from '../index.js'

const __dirname = path.dirname(fileURLToPath(import.meta.url))
const FIXTURES_DIR = path.resolve(__dirname, '../../../tests/fixtures')
const HEX16_RE = /^[0-9a-f]{16}$/

function fixturePath(name) {
  return path.join(FIXTURES_DIR, name)
}

function makeFp(globalHex, block0Hex) {
  const zero = '0000000000000000'
  const blockHashes = Array(16).fill(zero)
  blockHashes[0] = block0Hex
  return { globalHash: globalHex, blockHashes }
}

test('US-003 (AC-006, AC-007): *Sync pHash, hammingDistance, and error throwing', () => {
  const img1Path = fixturePath('image_1.png')
  const buf = fs.readFileSync(img1Path)
  const u8 = new Uint8Array(buf.buffer, buf.byteOffset, buf.byteLength)

  const fromPath = phashFromPathSync(img1Path)
  const fromBuf = phashFromBytesSync(buf)
  const fromU8 = phashFromBytesSync(u8)

  assert.match(fromPath, HEX16_RE)
  assert.equal(fromBuf, fromPath)
  assert.equal(fromU8, fromPath)

  const zero = '0000000000000000'
  const ones = 'ffffffffffffffff'
  const onesUpper = 'FFFFFFFFFFFFFFFF'
  assert.equal(hammingDistance(zero, zero), 0)
  assert.equal(hammingDistance(zero, ones), 64)
  assert.equal(hammingDistance(ones, onesUpper), 0)
  assert.equal(hammingDistance('00000000000000ac', '00000000000000ad'), 1)

  for (const bad of ['', 'abc', '000000000000000', '00000000000000000', '0x00000000000000', '000000000000000g']) {
    assert.throws(() => hammingDistance(bad, zero), Error)
    assert.throws(() => hammingDistance(zero, bad), Error)
  }

  assert.throws(() => phashFromPathSync('/nonexistent/missing_image.png'), Error)
  assert.throws(() => phashFromBytesSync(Buffer.alloc(0)), Error)
  assert.throws(() => phashFromBytesSync(Buffer.from('not an image')), Error)
})

test('US-003 (AC-006, AC-007): *Sync fingerprints, Rust fixture parity, thresholds, and O(1) helpers', () => {
  const img1Path = fixturePath('image_1.png')
  const img2Path = fixturePath('image_2.png')
  const img3Path = fixturePath('image_3.png')
  const img4Path = fixturePath('image_4.png')

  const buf1 = fs.readFileSync(img1Path)
  const fp1 = fingerprintFromPathSync(img1Path)
  const fp1Bytes = fingerprintFromBytesSync(buf1)
  const fp1U8 = fingerprintFromBytesSync(new Uint8Array(buf1))
  const fp2 = fingerprintFromPathSync(img2Path)
  const fp3 = fingerprintFromPathSync(img3Path)
  const fp4 = fingerprintFromPathSync(img4Path)

  assert.deepEqual(fp1Bytes, fp1)
  assert.deepEqual(fp1U8, fp1)
  assert.deepEqual(JSON.parse(JSON.stringify(fp1)), fp1)
  assert.equal(fp1.globalHash, phashFromPathSync(img1Path))
  assert.equal(fp1.blockHashes.length, 16)
  for (const h of fp1.blockHashes) {
    assert.match(h, HEX16_RE)
  }

  assert.deepEqual(blockDistances(fp1, fp2), [2, 6, 2, 6, 4, 4, 6, 4, 6, 6, 2, 24, 0, 2, 4, 16])
  assert.equal(maxBlockDistance(fp1, fp2), 24)
  assert.equal(hammingDistance(fp1.globalHash, fp2.globalHash), 6)

  assert.deepEqual(blockDistances(fp3, fp4), [0, 2, 0, 4, 0, 2, 2, 4, 4, 2, 4, 4, 4, 4, 2, 6])
  assert.equal(maxBlockDistance(fp3, fp4), 6)
  assert.equal(hammingDistance(fp3.globalHash, fp4.globalHash), 2)

  assert.deepEqual(defaultThreshold(), { maxGlobalDistance: 6, maxBlockDistance: 7 })
  assert.deepEqual(strictThreshold(), { maxGlobalDistance: 0, maxBlockDistance: 0 })

  assert.deepEqual(compareFingerprints(fp1, fp1), {
    isDuplicate: true,
    globalDistance: 0,
    maxBlockDistance: 0,
  })
  assert.deepEqual(compareFingerprints(fp1, fp2), {
    isDuplicate: false,
    globalDistance: 6,
    maxBlockDistance: 24,
  })
  assert.equal(
    compareFingerprints(fp3, fp4, { maxGlobalDistance: 3, maxBlockDistance: 5 }).isDuplicate,
    false,
  )
  assert.equal(
    compareFingerprints(fp3, fp4, { maxGlobalDistance: 2, maxBlockDistance: 6 }).isDuplicate,
    true,
  )

  const zero = '0000000000000000'
  assert.throws(() => compareFingerprints({ globalHash: zero, blockHashes: [] }, fp1), Error)
  assert.throws(() => compareFingerprints({ globalHash: 'bad', blockHashes: fp1.blockHashes }, fp1), Error)
  assert.throws(() => fingerprintFromPathSync('/nonexistent/image.png'), Error)
  assert.throws(() => fingerprintFromBytesSync(Buffer.from('invalid')), Error)
})

test('US-003 (AC-006, NFR-004): *Sync batch deduplication and read-only safety', () => {
  assert.deepEqual(deduplicateFingerprintsSync([]), { duplicateGroups: [], unique: [] })
  assert.deepEqual(deduplicateBytesSync([]), { duplicateGroups: [], unique: [] })
  assert.deepEqual(deduplicatePathsSync([]), { duplicateGroups: [], unique: [] })

  const items = [
    { id: 'img1_copy.png', fingerprint: makeFp('0000000000000000', '0000000000000000') },
    { id: 'img1.png', fingerprint: makeFp('0000000000000000', '0000000000000000') },
    { id: 'img1_q75.jpg', fingerprint: makeFp('0000000000000003', '0000000000000001') },
    { id: 'img2_vn.png', fingerprint: makeFp('0000000000000007', '000000000000ffff') },
  ]
  const expectedReport = {
    duplicateGroups: [
      {
        items: ['img1.png', 'img1_copy.png', 'img1_q75.jpg'],
        maxGlobalDistance: 2,
        maxBlockDistance: 1,
      },
    ],
    unique: ['img2_vn.png'],
  }
  assert.deepEqual(deduplicateFingerprintsSync(items), expectedReport)
  assert.deepEqual(deduplicateFingerprintsSync([...items].reverse()), expectedReport)

  const img1Buf = fs.readFileSync(fixturePath('image_1.png'))
  const img2Buf = fs.readFileSync(fixturePath('image_2.png'))
  assert.deepEqual(
    deduplicateBytesSync([
      { id: 'b_img1_copy', bytes: new Uint8Array(img1Buf) },
      { id: 'c_img2', bytes: img2Buf },
      { id: 'a_img1', bytes: img1Buf },
    ]),
    {
      duplicateGroups: [{ items: ['a_img1', 'b_img1_copy'], maxGlobalDistance: 0, maxBlockDistance: 0 }],
      unique: ['c_img2'],
    },
  )

  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'imgprintu-sync-test-'))
  try {
    const p1 = path.join(tmpDir, 'a_img1.png')
    const p2 = path.join(tmpDir, 'b_img1_copy.png')
    const p3 = path.join(tmpDir, 'c_img2.png')
    fs.copyFileSync(fixturePath('image_1.png'), p1)
    fs.copyFileSync(fixturePath('image_1.png'), p2)
    fs.copyFileSync(fixturePath('image_2.png'), p3)

    const before = [p1, p2, p3].map((p) => fs.readFileSync(p))
    const report = deduplicatePathsSync([p3, p2, p1], { maxGlobalDistance: 3, maxBlockDistance: 5 })
    assert.deepEqual(report, {
      duplicateGroups: [{ items: [p1, p2], maxGlobalDistance: 0, maxBlockDistance: 0 }],
      unique: [p3],
    })
    const after = [p1, p2, p3].map((p) => fs.readFileSync(p))
    for (let i = 0; i < before.length; i++) {
      assert.deepEqual(after[i], before[i])
    }
  } finally {
    fs.rmSync(tmpDir, { recursive: true, force: true })
  }

  assert.throws(() => deduplicateBytesSync([{ id: 'bad', bytes: Buffer.from('corrupt') }]), Error)
  assert.throws(() => deduplicatePathsSync(['/nonexistent/file_a.png']), Error)
})

test('US-001 (AC-001, NFR-002, NFR-004): all 7 async default functions match *Sync bit-for-bit', async () => {
  const img1Path = fixturePath('image_1.png')
  const img2Path = fixturePath('image_2.png')
  const img1Buf = fs.readFileSync(img1Path)
  const img2Buf = fs.readFileSync(img2Path)

  // phashFromPath & phashFromBytes
  const pPath = phashFromPath(img1Path)
  assert.ok(pPath instanceof Promise)
  assert.equal(await pPath, phashFromPathSync(img1Path))
  assert.equal(await phashFromBytes(img1Buf), phashFromBytesSync(img1Buf))
  assert.equal(await phashFromBytes(new Uint8Array(img1Buf)), phashFromBytesSync(img1Buf))

  // fingerprintFromPath & fingerprintFromBytes
  const fp1 = await fingerprintFromPath(img1Path)
  assert.deepEqual(fp1, fingerprintFromPathSync(img1Path))
  assert.deepEqual(await fingerprintFromBytes(img1Buf), fingerprintFromBytesSync(img1Buf))
  assert.deepEqual(await fingerprintFromBytes(new Uint8Array(img1Buf)), fp1)

  // deduplicateFingerprints (empty, single, grouped)
  assert.deepEqual(await deduplicateFingerprints([]), { duplicateGroups: [], unique: [] })
  const fpItems = [
    { id: 'img1_copy.png', fingerprint: makeFp('0000000000000000', '0000000000000000') },
    { id: 'img1.png', fingerprint: makeFp('0000000000000000', '0000000000000000') },
    { id: 'img1_q75.jpg', fingerprint: makeFp('0000000000000003', '0000000000000001') },
    { id: 'img2_vn.png', fingerprint: makeFp('0000000000000007', '000000000000ffff') },
  ]
  assert.deepEqual(await deduplicateFingerprints(fpItems), deduplicateFingerprintsSync(fpItems))
  assert.deepEqual(
    await deduplicateFingerprints(fpItems, { maxGlobalDistance: 0, maxBlockDistance: 0 }),
    deduplicateFingerprintsSync(fpItems, { maxGlobalDistance: 0, maxBlockDistance: 0 }),
  )

  // deduplicateBytes
  assert.deepEqual(await deduplicateBytes([]), { duplicateGroups: [], unique: [] })
  const byteItems = [
    { id: 'b_img1_copy', bytes: new Uint8Array(img1Buf) },
    { id: 'c_img2', bytes: img2Buf },
    { id: 'a_img1', bytes: img1Buf },
  ]
  assert.deepEqual(await deduplicateBytes(byteItems), deduplicateBytesSync(byteItems))

  // deduplicatePaths (and read-only disk safety)
  assert.deepEqual(await deduplicatePaths([]), { duplicateGroups: [], unique: [] })
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'imgprintu-async-test-'))
  try {
    const p1 = path.join(tmpDir, 'a_img1.png')
    const p2 = path.join(tmpDir, 'b_img1_copy.png')
    const p3 = path.join(tmpDir, 'c_img2.png')
    fs.copyFileSync(img1Path, p1)
    fs.copyFileSync(img1Path, p2)
    fs.copyFileSync(img2Path, p3)

    const before = [p1, p2, p3].map((p) => fs.readFileSync(p))
    const report = await deduplicatePaths([p3, p2, p1], { maxGlobalDistance: 3, maxBlockDistance: 5 })
    assert.deepEqual(report, deduplicatePathsSync([p1, p2, p3], { maxGlobalDistance: 3, maxBlockDistance: 5 }))

    const after = [p1, p2, p3].map((p) => fs.readFileSync(p))
    for (let i = 0; i < before.length; i++) {
      assert.deepEqual(after[i], before[i])
    }
  } finally {
    fs.rmSync(tmpDir, { recursive: true, force: true })
  }
})

test('US-001 (AC-002): concurrent Promise.all hashing runs off main thread without blocking event loop', async () => {
  const paths = ['image_1.png', 'image_2.png', 'image_3.png', 'image_4.png'].map(fixturePath)

  let ticks = 0
  let running = true
  const timer = setInterval(() => {
    ticks += 1
  }, 1)

  try {
    const results = await Promise.all(paths.map((p) => fingerprintFromPath(p)))
    running = false
    assert.equal(results.length, 4)
    for (let i = 0; i < paths.length; i++) {
      assert.deepEqual(results[i], fingerprintFromPathSync(paths[i]))
    }
    assert.ok(ticks > 0, `expected event-loop interval timer to tick during async hashing, got ticks=${ticks}`)
  } finally {
    if (running) running = false
    clearInterval(timer)
  }
})

test('US-001 (FR-004, NFR-003): mutating caller buffers after async invocation does not corrupt results', async () => {
  const img1Buf = fs.readFileSync(fixturePath('image_1.png'))
  const expectedHash = phashFromBytesSync(img1Buf)
  const expectedFp = fingerprintFromBytesSync(img1Buf)

  const bufForHash = Buffer.from(img1Buf)
  const hashPromise = phashFromBytes(bufForHash)
  bufForHash.fill(0)

  const u8ForFp = new Uint8Array(img1Buf)
  const fpPromise = fingerprintFromBytes(u8ForFp)
  u8ForFp.fill(0)

  const bufA = Buffer.from(img1Buf)
  const bufB = Buffer.from(img1Buf)
  const dedupPromise = deduplicateBytes([
    { id: 'a', bytes: bufA },
    { id: 'b', bytes: bufB },
  ])
  bufA.fill(0)
  bufB.fill(0)

  assert.equal(await hashPromise, expectedHash)
  assert.deepEqual(await fpPromise, expectedFp)
  assert.deepEqual(await dedupPromise, {
    duplicateGroups: [{ items: ['a', 'b'], maxGlobalDistance: 0, maxBlockDistance: 0 }],
    unique: [],
  })
})

test('US-001 (AC-003): invalid inputs cleanly reject Promises for all async functions', async () => {
  await assert.rejects(() => phashFromPath('/nonexistent/missing.png'), Error)
  await assert.rejects(() => phashFromBytes(Buffer.alloc(0)), Error)
  await assert.rejects(() => phashFromBytes(Buffer.from('corrupt')), Error)

  await assert.rejects(() => fingerprintFromPath('/nonexistent/missing.png'), Error)
  await assert.rejects(() => fingerprintFromBytes(Buffer.from('corrupt')), Error)

  await assert.rejects(() => deduplicatePaths(['/nonexistent/file_a.png']), Error)
  await assert.rejects(() => deduplicateBytes([{ id: 'bad', bytes: Buffer.from('corrupt') }]), Error)
  await assert.rejects(
    () =>
      deduplicateFingerprints([
        { id: 'bad', fingerprint: { globalHash: 'not-hex', blockHashes: Array(16).fill('0000000000000000') } },
      ]),
    Error,
  )
  await assert.rejects(
    () =>
      deduplicateFingerprints([
        { id: 'short', fingerprint: { globalHash: '0000000000000000', blockHashes: [] } },
      ]),
    Error,
  )
})

test('US-002 (AC-004, AC-005): optional AbortSignal cancels pre-aborted tasks and resolves when non-aborted', async () => {
  const img1Path = fixturePath('image_1.png')
  const img1Buf = fs.readFileSync(img1Path)
  const fpItems = [{ id: 'a', fingerprint: makeFp('0000000000000000', '0000000000000000') }]
  const byteItems = [{ id: 'a', bytes: img1Buf }]

  // Pre-aborted signal rejects cleanly on all 7 async functions
  const aborted = AbortSignal.abort()
  await assert.rejects(() => phashFromPath(img1Path, aborted), Error)
  await assert.rejects(() => phashFromBytes(img1Buf, aborted), Error)
  await assert.rejects(() => fingerprintFromPath(img1Path, aborted), Error)
  await assert.rejects(() => fingerprintFromBytes(img1Buf, aborted), Error)
  await assert.rejects(() => deduplicatePaths([img1Path], undefined, aborted), Error)
  await assert.rejects(() => deduplicatePaths([img1Path], null, aborted), Error)
  await assert.rejects(() => deduplicateBytes(byteItems, undefined, aborted), Error)
  await assert.rejects(() => deduplicateFingerprints(fpItems, undefined, aborted), Error)

  // Active (non-aborted) AbortController signal resolves normally
  const controller = new AbortController()
  assert.equal(await phashFromPath(img1Path, controller.signal), phashFromPathSync(img1Path))
  assert.equal(await phashFromBytes(img1Buf, controller.signal), phashFromBytesSync(img1Buf))
  assert.deepEqual(
    await fingerprintFromPath(img1Path, controller.signal),
    fingerprintFromPathSync(img1Path),
  )
  assert.deepEqual(
    await fingerprintFromBytes(img1Buf, controller.signal),
    fingerprintFromBytesSync(img1Buf),
  )
  assert.deepEqual(
    await deduplicatePaths([img1Path], undefined, controller.signal),
    deduplicatePathsSync([img1Path]),
  )
  assert.deepEqual(
    await deduplicateBytes(byteItems, undefined, controller.signal),
    deduplicateBytesSync(byteItems),
  )
  assert.deepEqual(
    await deduplicateFingerprints(fpItems, undefined, controller.signal),
    deduplicateFingerprintsSync(fpItems),
  )
})
