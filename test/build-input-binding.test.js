import assert from 'node:assert/strict'
import { mkdir, mkdtemp, readFile, rm, utimes, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import test from 'node:test'

import {
  beginBuildInputTransaction,
  binaryBuildState,
  cancelBuildInputTransaction,
  fingerprintPath,
  readBuildInputRecord,
  recordBuildInputFingerprint,
} from './native-build-input.js'

async function fixture(context) {
  const root = await mkdtemp(join(tmpdir(), 'revia-record-binding-'))
  context.after(() => rm(root, { recursive: true, force: true }))
  const native = join(root, 'native')
  const source = join(native, 'revia-cli/src/main.rs')
  const binary = join(native, 'target/release/revia')
  await mkdir(join(native, 'revia-cli/src'), { recursive: true })
  await mkdir(join(native, 'target/release'), { recursive: true })
  await writeFile(source, 'source-A\n')
  await writeFile(binary, 'binary-A\n')
  // The missing-record case measures the record diagnostic, not whether two
  // filesystem writes happen to share a millisecond. Ext4/Node 22.16.0 exposed
  // that boundary in hosted CI: the guard correctly answered `source-equal`.
  // Preserve the intended older-source condition without changing its bytes.
  await utimes(source, new Date('2000-01-01T00:00:00.000Z'), new Date('2000-01-01T00:00:00.000Z'))
  return { binary, native, source }
}

test('a versioned record binds input and exact binary, and rejects replacement', async (context) => {
  const { binary, native } = await fixture(context)
  const transaction = beginBuildInputTransaction(binary, native)
  await writeFile(binary, 'binary-A-built\n')
  const fingerprint = recordBuildInputFingerprint(binary, native, { transaction })
  assert.deepEqual(binaryBuildState(binary, native), {
    state: 'fresh', reason: 'build-input-matches',
  })
  const record = readBuildInputRecord(binary)
  assert.equal(record.schema, 'revia.native-build-inputs@0.2.0')
  assert.equal(record.input_digest, fingerprint)
  assert.match(record.binary_digest, /^sha256:[0-9a-f]{64}$/u)
  assert.equal(record.watch_set.schema, 'revia.native-build-watch-set@0.1.0')
  assert.deepEqual(record.watch_set.extensions, ['.rs', '.toml'])
  assert.deepEqual(record.watch_set.files, ['Cargo.lock'])
  assert.deepEqual(record.watch_set.excluded_directories, ['target'])
  assert.match(record.watch_set_digest, /^sha256:[0-9a-f]{64}$/u)

  await writeFile(binary, 'binary-B\n')
  assert.deepEqual(binaryBuildState(binary, native), {
    state: 'stale', reason: 'binary-changed',
  })
})

test('a later recorder cannot bless older output or changed inputs', async (context) => {
  const { binary, native, source } = await fixture(context)
  const transaction = beginBuildInputTransaction(binary, native)
  await writeFile(binary, 'binary-A-built\n')
  recordBuildInputFingerprint(binary, native, { transaction })
  await writeFile(source, 'source-B\n')
  assert.throws(
    () => recordBuildInputFingerprint(binary, native),
    /build-transaction-required/u,
  )
  assert.deepEqual(binaryBuildState(binary, native), {
    state: 'stale', reason: 'build-input-changed',
  })

  const later = beginBuildInputTransaction(binary, native)
  await writeFile(source, 'source-C\n')
  assert.throws(
    () => recordBuildInputFingerprint(binary, native, { transaction: later }),
    /build-input-changed-during-build/u,
  )
  assert.deepEqual(binaryBuildState(binary, native), {
    state: 'stale', reason: 'build-input-changed',
  })
  cancelBuildInputTransaction(binary)
  const current = beginBuildInputTransaction(binary, native)
  await writeFile(binary, 'binary-C-built\n')
  recordBuildInputFingerprint(binary, native, { transaction: current })
  assert.deepEqual(binaryBuildState(binary, native), {
    state: 'fresh', reason: 'build-input-matches',
  })
})

test('a transaction without a newly produced output cannot bind an old binary', async (context) => {
  const { binary, native } = await fixture(context)
  const transaction = beginBuildInputTransaction(binary, native)
  assert.throws(
    () => recordBuildInputFingerprint(binary, native, { transaction }),
    /build-output-not-produced/u,
  )
  assert.deepEqual(binaryBuildState(binary, native), {
    state: 'stale', reason: 'build-input-unrecorded', newer: join(native, 'revia-cli/src/main.rs'),
  })
})

test('a pending transaction survives cleaning the release output directory', async (context) => {
  const { binary, native } = await fixture(context)
  const transaction = beginBuildInputTransaction(binary, native)
  await rm(join(native, 'target/release'), { recursive: true, force: true })
  await mkdir(join(native, 'target/release'), { recursive: true })
  await writeFile(binary, 'binary-rebuilt\n')
  recordBuildInputFingerprint(binary, native, { transaction })
  assert.deepEqual(binaryBuildState(binary, native), {
    state: 'fresh', reason: 'build-input-matches',
  })
})

test('legacy, malformed, or watch-set-forged records cannot authorize reuse', async (context) => {
  const { binary, native } = await fixture(context)
  assert.deepEqual(binaryBuildState(binary, native), {
    state: 'stale', reason: 'build-input-unrecorded', newer: join(native, 'revia-cli/src/main.rs'),
  })
  const transaction = beginBuildInputTransaction(binary, native)
  await writeFile(binary, 'binary-A-built\n')
  const fingerprint = recordBuildInputFingerprint(binary, native, { transaction })
  const path = fingerprintPath(binary)
  const valid = readBuildInputRecord(binary)

  await writeFile(path, `${fingerprint}\n`)
  assert.deepEqual(binaryBuildState(binary, native), {
    state: 'stale', reason: 'build-input-unbound',
  })
  await writeFile(path, '{broken\n')
  assert.deepEqual(binaryBuildState(binary, native), {
    state: 'stale', reason: 'build-input-record-invalid',
  })
  valid.watch_set.extensions = ['.txt']
  await writeFile(path, `${JSON.stringify(valid)}\n`)
  assert.deepEqual(binaryBuildState(binary, native), {
    state: 'stale', reason: 'build-watch-set-changed',
  })
})
