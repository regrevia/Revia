import { createHash } from 'node:crypto'
import { existsSync, readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

// Two guards ask one question: does the binary on disk answer for the source in
// this tree? `native-binary-staleness.js` asks it about the debug binaries the
// suite builds, and `release-binary-state.js` asks it about the shipped
// `native/target/release/revia`. They used to answer with two copies of the
// walk, two copies of the watched set, and two copies of the comparison, and the
// copies disagreed: the debug guard called an mtime equal to the binary's stale
// while the release guard called it fresh, so PR #47 repaired the equality case
// in one copy and left the other answering the opposite way. The watched set was
// duplicated in the same move, and neither copy watched `native/Cargo.lock`, so a
// tree whose lockfile was rewritten under the dependency graph read as fresh in
// both places while `cargo build --locked` — the command the hosted lane runs —
// would have produced a different binary.
//
// So the walk, the set and the comparison live here once, and each guard is a
// wrapper that adds only what its own question needs: a boolean to decide a
// rebuild, or a state and a sentence to decide a skip. What is allowed to differ
// is the answer to "who reports a directory I may not enter", because that is a
// fact about the caller's report and not about the binary: the debug guard is
// running a build and cannot turn a permission problem into a quiet reuse, so it
// keeps the error; the release guard writes `<skipped>` into a report and skips
// with a reason naming the directory, so it returns `unmeasured` instead.
//
// Equality is stale. A binary carrying the same timestamp as the newest build
// input cannot be shown to have been built from it, and the cost of the wrong
// answer — a suite that measured a binary naming source it does not hold — is
// larger than a compile in the debug case and a skipped claim in the release
// case.
//
// Bytes settle what timestamps cannot. A tree restored from an archive lands the
// source on the binary's own mtime, and one whose bytes were replaced under a
// restored older mtime lands them before it, so the timestamp predicate answers
// from a clock that a restore rewrote. `buildInputFingerprint` hashes the name
// and contents of every watched input, the build path writes that digest beside
// the binary it just produced, and `binaryBuildState` compares the recorded
// digest before it looks at any timestamp.
//
// An absent record is not a fallback, it is the absence of evidence, and this
// module answers for evidence: a binary carrying no record is `stale`, and the
// reason says so (`build-input-unrecorded`) rather than handing the decision back
// to a clock a restore rewrites. So the cost is one rebuild on a tree that was
// never recorded — a fresh clone, or a release artefact built elsewhere — and it
// is paid once, because the build writes the record. What the guard will not do
// is reuse a binary it cannot justify while reporting a reason that reads like a
// measurement. The record lives at `<binary>.build-inputs`, which is build output:
// no commit carries it, so it cannot dirty the tree or reach the provenance gate —
// and that is exactly why a clone arrives without one.

const WATCHED_EXTENSIONS = ['.rs', '.toml']
// A lockfile is not an extension: `native/Cargo.lock` decides which crate
// versions the build links, so a rewrite of it is a change of build input even
// when no `.rs` file moves.
const WATCHED_FILENAMES = ['Cargo.lock']
const SKIPPED_DIRECTORIES = new Set(['target'])

const isWatched = (name, extensions) =>
  WATCHED_FILENAMES.includes(name) || extensions.some((extension) => name.endsWith(extension))

// Every watched build input under `directory`, newest first by mtime. Directories
// that cannot be read are carried out rather than swallowed, so the caller
// decides what a fault means for its own report.
function walkBuildInputs(
  directory,
  { extensions, statSyncImpl, readdirSyncImpl },
) {
  let newest = null
  const unreadable = []
  const walk = (current) => {
    let entries
    try {
      entries = readdirSyncImpl(current, { withFileTypes: true })
    } catch (error) {
      unreadable.push({ path: current, error })
      return
    }
    for (const entry of entries) {
      if (SKIPPED_DIRECTORIES.has(entry.name)) continue
      const path = join(current, entry.name)
      if (entry.isDirectory()) {
        walk(path)
        continue
      }
      if (!isWatched(entry.name, extensions)) continue
      let stats
      try {
        stats = statSyncImpl(path)
      } catch (error) {
        unreadable.push({ path, error })
        continue
      }
      if (newest === null || stats.mtimeMs > newest.mtimeMs) {
        newest = { path, mtimeMs: stats.mtimeMs }
      }
    }
  }
  walk(directory)
  return { newest, unreadable }
}

// The newest watched build input under `directory`, as a path and an mtime, or
// `null` when the tree holds none. `onUnreadable` decides what a directory the
// process may not enter does here: `throw` for a caller about to compile,
// `skip` for one that reports what it could not read instead.
export function newestBuildInput(
  directory,
  {
    extensions = WATCHED_EXTENSIONS,
    statSyncImpl = statSync,
    readdirSyncImpl = readdirSync,
    onUnreadable = 'throw',
  } = {},
) {
  const { newest, unreadable } = walkBuildInputs(directory, {
    extensions,
    statSyncImpl,
    readdirSyncImpl,
  })
  if (unreadable.length > 0 && onUnreadable === 'throw') throw unreadable[0].error
  return newest
}

// Every watched build input under `directory`, sorted by path, with the digest of
// its bytes. This is the identity of the build's input set: two trees whose
// files carry different bytes have different fingerprints whatever their
// timestamps say, and that is what a restored source file cannot hide.
function listBuildInputs(directory, { extensions, statSyncImpl, readdirSyncImpl }) {
  const files = []
  const unreadable = []
  const walk = (current) => {
    let entries
    try {
      entries = readdirSyncImpl(current, { withFileTypes: true })
    } catch (error) {
      unreadable.push({ path: current, error })
      return
    }
    for (const entry of entries) {
      if (SKIPPED_DIRECTORIES.has(entry.name)) continue
      const path = join(current, entry.name)
      if (entry.isDirectory()) {
        walk(path)
        continue
      }
      if (!isWatched(entry.name, extensions)) continue
      files.push(path)
    }
  }
  walk(directory)
  files.sort()
  void statSyncImpl
  return { files, unreadable }
}

// The digest of the watched build inputs under `directory`: one line per path,
// its sha256, everything in path order so two trees that hold the same files
// produce the same digest.
export function buildInputFingerprint(
  directory,
  {
    extensions = WATCHED_EXTENSIONS,
    statSyncImpl = statSync,
    readdirSyncImpl = readdirSync,
    readFileSyncImpl = readFileSync,
  } = {},
) {
  const { files, unreadable } = listBuildInputs(directory, {
    extensions,
    statSyncImpl,
    readdirSyncImpl,
  })
  if (unreadable.length > 0) throw unreadable[0].error
  const hash = createHash('sha256')
  for (const path of files) {
    const name = path.slice(directory.length + 1)
    const bytes = createHash('sha256').update(readFileSyncImpl(path)).digest('hex')
    hash.update(`${name}\u0000${bytes}\n`)
  }
  return `sha256:${hash.digest('hex')}`
}

// Where a guard records what it built from. It sits beside the binary rather
// than inside it, because nothing in the build writes into a linked artefact,
// and `native/target` is build output that no commit carries.
export const fingerprintPath = (binaryPath) => `${binaryPath}.build-inputs`

// What the binary at `binaryPath` was last built from, or `null` when nothing
// recorded it. A record that cannot be read is `null` rather than a fault: an
// unreadable note about a build does not excuse measuring one.
export function readBuildInputFingerprint(binaryPath, { readFileSyncImpl = readFileSync } = {}) {
  const path = fingerprintPath(binaryPath)
  try {
    const recorded = readFileSyncImpl(path, 'utf8').trim()
    return recorded.length > 0 ? recorded : null
  } catch {
    return null
  }
}

// Record what the binary at `binaryPath` was built from. A caller that has just
// built is the only one that knows, so this is called after a build rather than
// guessed from timestamps.
export function recordBuildInputFingerprint(
  binaryPath,
  sourceRoot,
  { writeFileSyncImpl = writeFileSync, ...options } = {},
) {
  const fingerprint = buildInputFingerprint(sourceRoot, options)
  writeFileSyncImpl(fingerprintPath(binaryPath), `${fingerprint}\n`)
  return fingerprint
}

// `absent`  — there is no binary at `binaryPath`.
// `stale`   — the binary is not newer than the newest watched build input, so it
//             cannot be shown to answer for this source.
// `fresh`   — measure it.
//
// `onUnreadableSource` decides what a directory the process may not enter means:
// `throw` (the default) re-raises it for a caller that is about to build, and
// `unmeasured` reports `stale` with the directory named in `unmeasured` for a
// caller that records a skip.
export function binaryBuildState(
  binaryPath,
  sourceRoot,
  {
    extensions = WATCHED_EXTENSIONS,
    existsSyncImpl = existsSync,
    statSyncImpl = statSync,
    readdirSyncImpl = readdirSync,
    onUnreadableSource = 'throw',
    fingerprintImpl = readBuildInputFingerprint,
  } = {},
) {
  if (!existsSyncImpl(binaryPath)) return { state: 'absent', reason: 'absent' }
  // A recorded fingerprint is the answer when there is one, because it names the
  // bytes the binary was linked from while a timestamp names only an order. The
  // timestamp comparison below stays for the trees nothing recorded.
  const recorded = fingerprintImpl(binaryPath)
  if (recorded !== null) {
    if (buildInputFingerprint(sourceRoot, { extensions, statSyncImpl, readdirSyncImpl }) !== recorded) {
      return { state: 'stale', reason: 'build-input-changed' }
    }
    return { state: 'fresh', reason: 'build-input-matches' }
  }
  const { newest, unreadable } = walkBuildInputs(sourceRoot, {
    extensions,
    statSyncImpl,
    readdirSyncImpl,
  })
  if (unreadable.length > 0) {
    if (onUnreadableSource === 'throw') throw unreadable[0].error
    return { state: 'stale', reason: 'source-unreadable', unmeasured: unreadable[0].path }
  }
  if (newest === null) return { state: 'fresh', reason: 'no-watched-source' }
  const binaryMtimeMs = statSyncImpl(binaryPath).mtimeMs
  if (newest.mtimeMs > binaryMtimeMs) {
    return { state: 'stale', reason: 'source-newer', newer: newest.path }
  }
  if (newest.mtimeMs === binaryMtimeMs) {
    return { state: 'stale', reason: 'source-equal', newer: newest.path }
  }
  // Nothing recorded what this binary was linked from, so no timestamp can stand
  // in for it. `source-newer` and `source-equal` survive because the clock there
  // only ever adds a rebuild it can justify; this branch would be the one that
  // reads the same clock as evidence of a match. Row D of issue 56 — a source
  // restored strictly before the binary — is exactly this shape, and the two
  // repairs are mutually exclusive: rebuild, or write the record.
  return { state: 'stale', reason: 'build-input-unrecorded', newer: newest.path }
}
