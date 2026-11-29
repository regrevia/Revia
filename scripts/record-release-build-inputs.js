#!/usr/bin/env node

import { existsSync } from 'node:fs'
import { join, resolve } from 'node:path'
import process from 'node:process'
import { fileURLToPath } from 'node:url'

import { fingerprintPath, recordBuildInputFingerprint } from '../test/native-build-input.js'

// The release build is the one path that produces the binary the staleness
// guards were written for, and it wrote no record until this script existed:
// `cargo build --workspace --release` leaves `native/target/release/revia`
// behind and nothing beside it, so every guard that asked what the binary was
// built from could only measure timestamps, and a source file restored from an
// archive with an older mtime was indistinguishable from a build that had
// already absorbed it. Issue 56 records the decision this repairs.
//
// The fingerprint format lives in one place, `test/native-build-input.js`,
// which the debug build path already writes through: a second implementation
// here would be free to disagree with the guard that reads it, which is the
// fault this script exists to close rather than to copy.
//
// Usage: node scripts/record-release-build-inputs.js [--root <repository>]

const DEFAULT_ROOT = fileURLToPath(new URL('../', import.meta.url))
const RELEASE_DIRECTORY = ['native', 'target', 'release']
// `cargo` names the artifact after the host, so the Windows lane records
// `revia.exe` and the same step means the same thing in both jobs.
const RELEASE_NAMES = ['revia', 'revia.exe']
const EXIT_INPUT_UNREADABLE = 66
const EXIT_USAGE = 64

function parseRoot(argv) {
  let root = DEFAULT_ROOT
  for (let index = 0; index < argv.length; index += 1) {
    const argument = argv[index]
    if (argument === '--root') {
      const value = argv[index + 1]
      if (value === undefined || value.startsWith('--')) return { error: '--root needs a directory' }
      root = value
      index += 1
      continue
    }
    return { error: `unknown argument ${argument}` }
  }
  return { root: resolve(root) }
}

const parsed = parseRoot(process.argv.slice(2))
if (parsed.error !== undefined) {
  process.stderr.write(`record-release-build-inputs: ${parsed.error}\n`)
  process.exitCode = EXIT_USAGE
} else {
  const releaseDirectory = join(parsed.root, ...RELEASE_DIRECTORY)
  const binary = RELEASE_NAMES.map((name) => join(releaseDirectory, name)).find((candidate) =>
    existsSync(candidate),
  )
  // A missing binary is not a fault in this step: `cargo` decides what it
  // builds, and a host without a release artifact has nothing to describe. The
  // exit code says so rather than reporting a record that does not exist.
  if (binary === undefined) {
    process.stderr.write(
      `record-release-build-inputs: no release binary under ${releaseDirectory}; run the release build first\n`,
    )
    process.exitCode = EXIT_INPUT_UNREADABLE
  } else {
    const fingerprint = recordBuildInputFingerprint(binary, join(parsed.root, 'native'))
    process.stdout.write(`revia build: recorded ${fingerprintPath(binary)} ${fingerprint}\n`)
  }
}
