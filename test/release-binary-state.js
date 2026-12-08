// Four test files measure the shipped binary `native/target/release/revia` for
// claims the documentation makes about it: exit 66 for an unreadable input, the
// usage banner on exit 64, exit 65 for a rejected source, the wildcard-binding
// rejection, `revia digest` being the sha256 of the bytes, the module count and
// graph revision of `project-surface-check`, and the starter shape of
// `project-init`. Each of them used to ask one question — is the file there —
// and return when it was not, with the honest comment "a checkout that has not
// built the release binary has nothing to measure".
//
// The comment is honest; the report was not. Node reports a test that returned
// early exactly as it reports one that measured and agreed, so seven unmeasured
// claims were counted as passes. Worse, the guard could not see a binary older
// than the source it claims to describe, which is the failure
// `native-lexer-parser.test.js` already refuses for the debug binary: measured
// at `6109b10`, editing `read_byte_input` from 66 to 65 left the release
// consumers green until the rebuild, and only the rebuild turned them red.
// `.github/workflows/validate.yml` used to make the first case the normal one
// rather than an accident: the Node job ran no `cargo` step and `native/target`
// is ignored, so on every hosted run all seven sites returned early and the
// green Node lane said nothing about any of them in either direction. The job
// now builds `--workspace --release --offline` before the suite, which
// `test/tracked-test-runner.test.js` pins, so `absent` is a local checkout that
// has not built rather than the shape of every hosted run.
//
// So the question is asked the way the debug guard asks it, and the answer is
// published where the population can see it. `absent` and `stale` both mean do
// not measure; they are reported with `context.skip()` rather than by returning,
// which writes `<skipped>` into the JUnit report with the reason naming the
// file, and leaves the case count untouched because Node still counts a skipped
// subtest in `<!-- tests N -->`. That keeps `npm test` green in a checkout that
// legitimately has no build output while stopping the run from implying it
// measured everything.
//
// The watched set is not repeated here: `native-build-input.js` holds one copy
// of it — every `.rs` and `.toml` under `native/` plus `native/Cargo.lock`,
// skipping `target` so build output cannot make the source look newer than the
// binary it produced — and both guards decide on that one set. A lockfile
// rewrite changes which crate versions the build links, so a tree that pinned a
// different graph was reading as fresh in both copies until they were merged.

import { readdirSync, statSync } from 'node:fs'
import { join } from 'node:path'

import { binaryBuildState, newestBuildInput } from './native-build-input.js'

const RELEASE_PARTS = ['native', 'target', 'release']
const RELEASE_EXECUTABLE = process.platform === 'win32' ? 'revia.exe' : 'revia'

export function releaseBinaryPath(repositoryRoot) {
  return join(repositoryRoot, ...RELEASE_PARTS, RELEASE_EXECUTABLE)
}

// The newest watched build input, as a path and an mtime, or `null` when the
// tree holds none. A directory that cannot be read is skipped rather than
// treated as absent source: this decides whether to measure, and refusing to
// answer would turn a permission problem into a silent pass, which is the fault
// this file exists to remove. The walk and the watched set are the shared ones.
export function newestWatchedSource(directory, options = {}) {
  return newestBuildInput(directory, { onUnreadable: 'skip', ...options })
}

// `absent` — there is no binary to measure.
// `stale`  — the binary cannot be shown to answer for the source on disk, so it
//            answers for source it was not built from.
// `fresh`  — measure it.
//
// The comparison is `binaryBuildState`'s, the same one the debug guard uses, so
// the two guards cannot disagree about a tree the way they did about an equal
// mtime. What stays local is this guard's report: a binary that is a directory is
// `absent` with `unreadable: 'not-a-file'`, and a source tree it may not enter is
// `stale` with the directory named, because both are skips to write down rather
// than faults to raise.
export function releaseBinaryState(
  repositoryRoot,
  { statSyncImpl = statSync, readdirSyncImpl = readdirSync } = {},
) {
  const binary = releaseBinaryPath(repositoryRoot)
  let stats
  try {
    stats = statSyncImpl(binary)
  } catch (error) {
    if (error?.code === 'ENOENT') return { state: 'absent', reason: 'absent', binary }
    return { state: 'absent', reason: 'binary-unreadable', binary, unreadable: error?.code ?? 'unknown' }
  }
  if (!stats.isFile()) return { state: 'absent', reason: 'binary-not-a-file', binary, unreadable: 'not-a-file' }
  const decided = binaryBuildState(binary, join(repositoryRoot, 'native'), {
    statSyncImpl,
    readdirSyncImpl,
    onUnreadableSource: 'unmeasured',
  })
  if (decided.state === 'absent') return { state: 'absent', reason: 'absent', binary }
  if (decided.state === 'stale') {
    return {
      state: 'stale',
      reason: decided.reason,
      binary,
      ...(decided.newer === undefined ? {} : { newer: decided.newer }),
      ...(decided.unmeasured === undefined ? {} : { unreadable: 'unreadable-source', unmeasured: decided.unmeasured }),
    }
  }
  return { state: 'fresh', reason: decided.reason, binary }
}

// One sentence for `context.skip()`, naming the file so a reader of the report
// knows what was not measured instead of guessing.
export function releaseBinarySkipReason(result) {
  if (result.state === 'stale' && result.unmeasured !== undefined) {
    return `${result.binary} cannot be shown to answer for the source in ${result.unmeasured}, which could not be read`
  }
  if (result.state === 'stale' && result.reason === 'source-equal') {
    return `${result.binary} carries the same timestamp as ${result.newer}, so it answers for source it was not built from`
  }
  if (result.state === 'stale' && result.reason === 'binary-changed') {
    return `${result.binary} does not match the binary digest in its build record; rebuild the replaced executable`
  }
  if (result.state === 'stale' && result.reason === 'build-watch-set-changed') {
    return `${result.binary} has a build record for a different watched-input definition`
  }
  if (result.state === 'stale' && result.reason === 'build-input-unbound') {
    return `${result.binary} has a legacy input record without its exact binary digest; rebuild with a pre-build transaction`
  }
  if (result.state === 'stale' && result.reason === 'build-input-record-invalid') {
    return `${result.binary} has a malformed build-input record; rebuild it`
  }
  if (result.state === 'stale' && result.reason === 'build-input-changed') {
    return `${result.binary} was built from different inputs than ${result.newer}, so it answers for source it was not built from`
  }
  if (result.state === 'stale' && result.reason === 'build-input-unrecorded') {
    return `${result.binary} carries no record of the inputs it was built from, so it cannot be shown to answer for ${result.newer}; rebuild it to write one`
  }
  if (result.state === 'stale') {
    return `${result.binary} is older than ${result.newer}, so it answers for source it was not built from`
  }
  if (result.unreadable === 'not-a-file') {
    return `${result.binary} is not a file`
  }
  if (result.unreadable !== undefined) {
    return `${result.binary} could not be read (${result.unreadable})`
  }
  return `${result.binary} is not built in this checkout`
}
