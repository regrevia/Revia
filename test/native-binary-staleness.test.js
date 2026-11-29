import assert from 'node:assert/strict'
import { mkdirSync, mkdtempSync, rmSync, utimesSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { tmpdir } from 'node:os'
import test from 'node:test'

import {
  isNativeBinaryStale,
  nativeBinaryState,
  newestWatchedSource,
  recordNativeBuildInputs,
} from './native-binary-staleness.js'

// The guard's boundary is the equality case: a source file restored from an
// archive can carry the binary's own mtime, and `newest > binary.mtimeMs` read
// that as fresh. These cases pin the relations the decision has to separate
// without spawning a compiler.
//
// Ten cases, and the shape is worth stating because a count without one reads as
// coverage: three pin the comparison itself — source newer, source sharing the
// binary's mtime, binary newer — and what a recorded tree does with them. The
// other seven are the changed-input decision, the absent binary, build output,
// the extension filter and the lockfile, which are questions about the watched
// set rather than about the comparison.
//
// The changed-input cases are the honest part. A source file restored from an
// archive keeps its bytes and takes an mtime older than the binary's, so a guard
// reading only times reuses a binary that names source it does not hold. The
// fingerprint `recordNativeBuildInputs` writes beside the binary closes that for
// a tree that recorded. A tree that did not — a fresh clone, or a binary built
// before this layer existed — has no bytes to compare, and the pair below pins
// that it answers `stale`/`build-input-unrecorded` rather than reading a
// timestamp as a match, and that writing the record is what turns it back into a
// reuse. Issue 56 flipped the assertion that used to pin the reuse.

const BASE_MTIME_MS = 1_700_000_000_000

function makeTree() {
  const root = mkdtempSync(join(tmpdir(), 'revia-native-staleness-'))
  return {
    root,
    cleanup: () => rmSync(root, { recursive: true, force: true }),
  }
}

function writeFileAt(path, mtimeMs, contents = 'fn main() {}\n') {
  mkdirSync(join(path, '..'), { recursive: true })
  writeFileSync(path, contents)
  const seconds = mtimeMs / 1000
  utimesSync(path, seconds, seconds)
}

test('a source file newer than the binary makes it stale', () => {
  const { root, cleanup } = makeTree()
  try {
    const source = join(root, 'native', 'revia-core', 'src', 'lib.rs')
    const binary = join(root, 'native', 'target', 'debug', 'revia')
    writeFileAt(source, BASE_MTIME_MS)
    writeFileAt(binary, BASE_MTIME_MS - 1_000, 'binary\n')
    assert.equal(isNativeBinaryStale(binary, join(root, 'native')), true)
  } finally {
    cleanup()
  }
})

test('a source file sharing the binary mtime makes it stale', () => {
  const { root, cleanup } = makeTree()
  try {
    const source = join(root, 'native', 'revia-core', 'src', 'lib.rs')
    const binary = join(root, 'native', 'target', 'debug', 'revia')
    writeFileAt(source, BASE_MTIME_MS)
    writeFileAt(binary, BASE_MTIME_MS, 'binary\n')
    assert.equal(isNativeBinaryStale(binary, join(root, 'native')), true)
  } finally {
    cleanup()
  }
})

test('a binary newer than the watched source is reused', () => {
  const { root, cleanup } = makeTree()
  try {
    const native = join(root, 'native')
    const source = join(native, 'revia-core', 'src', 'lib.rs')
    const binary = join(native, 'target', 'debug', 'revia')
    writeFileAt(source, BASE_MTIME_MS)
    writeFileAt(binary, BASE_MTIME_MS + 1_000, 'binary\n')
    recordNativeBuildInputs(binary, native)
    assert.equal(isNativeBinaryStale(binary, native), false)
    assert.equal(nativeBinaryState(binary, native).reason, 'build-input-matches')
  } finally {
    cleanup()
  }
})

test('an absent binary is stale', () => {
  const { root, cleanup } = makeTree()
  try {
    const source = join(root, 'native', 'revia-core', 'src', 'lib.rs')
    writeFileAt(source, BASE_MTIME_MS)
    const binary = join(root, 'native', 'target', 'debug', 'revia')
    assert.equal(isNativeBinaryStale(binary, join(root, 'native')), true)
  } finally {
    cleanup()
  }
})

test('build output does not count as watched source', () => {
  const { root, cleanup } = makeTree()
  try {
    const source = join(root, 'native', 'revia-core', 'src', 'lib.rs')
    const binary = join(root, 'native', 'target', 'debug', 'revia')
    writeFileAt(source, BASE_MTIME_MS)
    writeFileAt(binary, BASE_MTIME_MS + 1_000, 'binary\n')
    recordNativeBuildInputs(binary, join(root, 'native'))
    writeFileAt(join(root, 'native', 'target', 'debug', 'generated.rs'), BASE_MTIME_MS + 5_000)
    assert.equal(isNativeBinaryStale(binary, join(root, 'native')), false)
  } finally {
    cleanup()
  }
})

test('the newest watched source ignores other extensions', () => {
  const { root, cleanup } = makeTree()
  try {
    const source = join(root, 'native', 'revia-core', 'src', 'lib.rs')
    writeFileAt(source, BASE_MTIME_MS)
    writeFileAt(join(root, 'native', 'README.md'), BASE_MTIME_MS + 5_000, 'docs\n')
    assert.equal(newestWatchedSource(join(root, 'native')), BASE_MTIME_MS)
  } finally {
    cleanup()
  }
})

test('source bytes that changed under a restored older mtime are stale', () => {
  const { root, cleanup } = makeTree()
  try {
    const native = join(root, 'native')
    const source = join(native, 'revia-core', 'src', 'lib.rs')
    const binary = join(native, 'target', 'debug', 'revia')
    writeFileAt(source, BASE_MTIME_MS, 'fn main() { let a = 66; }\n')
    writeFileAt(binary, BASE_MTIME_MS + 10_000, 'binary\n')
    recordNativeBuildInputs(binary, native)
    // The bytes change and the mtime goes back: what a restore out of an archive
    // does, and what the timestamp comparison cannot see.
    writeFileAt(source, BASE_MTIME_MS, 'fn main() { let a = 65; }\n')
    assert.equal(newestWatchedSource(native), BASE_MTIME_MS)
    assert.equal(isNativeBinaryStale(binary, native), true)
    assert.equal(nativeBinaryState(binary, native).reason, 'build-input-changed')
  } finally {
    cleanup()
  }
})

test('without a recorded fingerprint a restored older mtime is stale', () => {
  const { root, cleanup } = makeTree()
  try {
    const native = join(root, 'native')
    const source = join(native, 'revia-core', 'src', 'lib.rs')
    const binary = join(native, 'target', 'debug', 'revia')
    writeFileAt(source, BASE_MTIME_MS, 'fn main() { let a = 65; }\n')
    writeFileAt(binary, BASE_MTIME_MS + 10_000, 'binary\n')
    // Nothing recorded what this binary was built from, so the older mtime is
    // not evidence that it did not change: a restore rewrites exactly that
    // clock. The guard used to answer `fresh`/`binary-newer` here, which read a
    // clock as a match; it now names the missing record instead, and the cost is
    // one rebuild on a tree that was never recorded.
    assert.equal(isNativeBinaryStale(binary, native), true)
    assert.equal(nativeBinaryState(binary, native).reason, 'build-input-unrecorded')
    // The repair that keeps this a reuse is writing the record, not rebuilding:
    // once the build says what it linked from, the answer stops depending on a
    // timestamp.
    recordNativeBuildInputs(binary, native)
    assert.equal(isNativeBinaryStale(binary, native), false)
    assert.equal(nativeBinaryState(binary, native).reason, 'build-input-matches')
  } finally {
    cleanup()
  }
})

test('a restored older mtime over a recorded binary stays stale', () => {
  const { root, cleanup } = makeTree()
  try {
    const native = join(root, 'native')
    const source = join(native, 'revia-core', 'src', 'lib.rs')
    const binary = join(native, 'target', 'debug', 'revia')
    writeFileAt(source, BASE_MTIME_MS, 'fn main() { let a = 66; }\n')
    writeFileAt(binary, BASE_MTIME_MS + 10_000, 'binary\n')
    recordNativeBuildInputs(binary, native)
    // The same restore as the case above, on the tree that did record: the two
    // shapes cannot answer differently, or a clone reuses a binary the recorded
    // tree would rebuild.
    writeFileAt(source, BASE_MTIME_MS, 'fn main() { let a = 65; }\n')
    assert.equal(isNativeBinaryStale(binary, native), true)
    assert.equal(nativeBinaryState(binary, native).reason, 'build-input-changed')
  } finally {
    cleanup()
  }
})

test('a rewritten lockfile is a changed build input', () => {
  const { root, cleanup } = makeTree()
  try {
    const native = join(root, 'native')
    const source = join(native, 'revia-cli', 'src', 'main.rs')
    const binary = join(native, 'target', 'debug', 'revia')
    writeFileAt(source, BASE_MTIME_MS)
    writeFileAt(join(native, 'Cargo.lock'), BASE_MTIME_MS, 'version = 4\n')
    writeFileAt(binary, BASE_MTIME_MS + 10_000, 'binary\n')
    // A lockfile rewrite pins a different crate graph, so the binary that linked
    // the old one does not answer for this source however little the `.rs` moved.
    writeFileAt(join(native, 'Cargo.lock'), BASE_MTIME_MS + 20_000, 'version = 4\n# bumped\n')
    assert.equal(nativeBinaryState(binary, native).reason, 'source-newer')
    assert.equal(isNativeBinaryStale(binary, native), true)
  } finally {
    cleanup()
  }
})
