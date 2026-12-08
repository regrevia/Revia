#!/usr/bin/env node

import { existsSync, mkdirSync, rmSync } from 'node:fs'
import { join, resolve } from 'node:path'
import process from 'node:process'
import { fileURLToPath } from 'node:url'

import {
  beginBuildInputTransaction,
  binaryBuildState,
  buildInputFingerprint,
  buildTransactionPath,
  cancelBuildInputTransaction,
  finishBuildInputTransaction,
  fingerprintPath,
  readBuildInputRecord,
  readPendingBuildInputTransaction,
} from '../test/native-build-input.js'

// A release record is a build-transaction result, not an observation made at
// an arbitrary later time. `--begin` snapshots the watched inputs before
// Cargo; the default mode finalizes that exact snapshot with the resulting
// binary digest. `--check` never writes and checks both digests. Matching
// content establishes a binding, not producer attestation.
//
// Usage:
//   node scripts/record-release-build-inputs.js [--root DIR] --begin
//   node scripts/record-release-build-inputs.js [--root DIR] --rebuild
//   cargo build --workspace --release --offline --manifest-path native/Cargo.toml
//   node scripts/record-release-build-inputs.js [--root DIR]
//   node scripts/record-release-build-inputs.js [--root DIR] --check

const DEFAULT_ROOT = fileURLToPath(new URL('../', import.meta.url))
const RELEASE_DIRECTORY = ['native', 'target', 'release']
const RELEASE_NAMES = ['revia', 'revia.exe']
const EXIT_INPUT_UNREADABLE = 66
const EXIT_USAGE = 64
const EXIT_RECORD_DRIFT = 1

function parseRoot(argv) {
  let root = DEFAULT_ROOT
  let mode = 'finish'
  for (let index = 0; index < argv.length; index += 1) {
    const argument = argv[index]
    if (argument === '--root') {
      const value = argv[index + 1]
      if (value === undefined || value.startsWith('--')) return { error: '--root needs a directory' }
      root = value
      index += 1
      continue
    }
    const nextMode = {
      '--begin': 'begin',
      '--rebuild': 'rebuild',
      '--cancel': 'cancel',
      '--check': 'check',
    }[argument]
    if (nextMode === undefined) return { error: `unknown argument ${argument}` }
    if (mode !== 'finish') return { error: 'choose exactly one of --begin, --rebuild, --check, or --cancel' }
    mode = nextMode
  }
  return { mode, root: resolve(root) }
}

const parsed = parseRoot(process.argv.slice(2))
if (parsed.error !== undefined) {
  process.stderr.write(`record-release-build-inputs: ${parsed.error}\n`)
  process.exitCode = EXIT_USAGE
} else {
  try {
    run(parsed)
  } catch (error) {
    process.stderr.write(`record-release-build-inputs: ${error?.code ?? error.message}\n`)
    process.exitCode = EXIT_INPUT_UNREADABLE
  }
}

function run({ root, mode }) {
  const releaseDirectory = join(root, ...RELEASE_DIRECTORY)
  const preferred = process.platform === 'win32' ? RELEASE_NAMES[1] : RELEASE_NAMES[0]
  // The transaction identity follows the host's Cargo target, never which
  // alternate executable happens to be present in the release directory.
  const binary = join(releaseDirectory, preferred)
  const native = join(root, 'native')

  if (mode === 'begin' || mode === 'rebuild') {
    const replacedPending = mode === 'rebuild' && existsSync(buildTransactionPath(binary))
    if (mode === 'rebuild') {
      // An explicit rebuild says the compiler will recreate the output. The
      // detached file is gone before begin, so identical compiler bytes are a
      // new result, not a late signature over the previous output.
      cancelBuildInputTransaction(binary)
      rmSync(binary, { force: true })
      rmSync(fingerprintPath(binary), { force: true })
    }
    mkdirSync(releaseDirectory, { recursive: true })
    const existed = existsSync(buildTransactionPath(binary))
    const transaction = beginBuildInputTransaction(binary, native)
    process.stdout.write(
      `revia build: ${replacedPending
        ? 'transaction-replaced'
        : existed ? 'transaction-unchanged' : 'transaction-created'} `
        + `${buildTransactionPath(binary)} ${transaction.input_digest}\n`,
    )
    return
  }
  if (mode === 'cancel') {
    cancelBuildInputTransaction(binary)
    process.stdout.write(`revia build: transaction-cancelled ${buildTransactionPath(binary)}\n`)
    return
  }
  if (!existsSync(binary)) {
    process.stderr.write(
      `record-release-build-inputs: no release binary under ${releaseDirectory}; run the release build first\n`,
    )
    process.exitCode = EXIT_INPUT_UNREADABLE
    return
  }

  const record = readBuildInputRecord(binary)
  if (mode === 'check') {
    if (record === null) {
      const pending = readPendingBuildInputTransaction(binary)
      if (pending !== null) {
        process.stderr.write(
          `record-release-build-inputs: build-transaction-pending at ${pending.path}; `
            + 'finish the pending builder then finalize without --check, '
            + 'use --rebuild to replace its snapshot, or --cancel to discard it; '
            + `snapshot ${pending.input_digest}\n`,
        )
        process.exitCode = EXIT_INPUT_UNREADABLE
        return
      }
      process.stderr.write(
        `record-release-build-inputs: no record at ${fingerprintPath(binary)}; `
          + 'run --begin before the build, then run without --check afterward\n',
      )
      process.exitCode = EXIT_INPUT_UNREADABLE
      return
    }
    const state = binaryBuildState(binary, native)
    if (state.state !== 'fresh') {
      process.stderr.write(
        `record-release-build-inputs: ${state.reason} at ${binary}\n`
          + `  recorded ${record.input_digest ?? 'unbound'} / ${record.binary_digest ?? 'unbound'}\n`
          + `  computed ${buildInputFingerprint(native)}\n`,
      )
      process.exitCode = EXIT_RECORD_DRIFT
      return
    }
    process.stdout.write(
      `revia build: unchanged ${fingerprintPath(binary)} ${record.input_digest}\n`,
    )
    return
  }

  // A current record needs no write and therefore needs no new build claim.
  // Anything else must come from the pre-build transaction, never a later
  // observation of unrelated source bytes.
  if (record !== null && binaryBuildState(binary, native).state === 'fresh') {
    cancelBuildInputTransaction(binary)
    process.stdout.write(
      `revia build: unchanged ${fingerprintPath(binary)} ${record.input_digest}\n`,
    )
    return
  }
  const existed = existsSync(fingerprintPath(binary))
  const fingerprint = finishBuildInputTransaction(binary, native)
  process.stdout.write(
    `revia build: ${existed ? 'replaced' : 'created'} ${fingerprintPath(binary)} ${fingerprint}\n`,
  )
}
