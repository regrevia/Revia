import {
  beginBuildInputTransaction,
  binaryBuildState,
  newestBuildInput,
  recordBuildInputFingerprint,
} from './native-build-input.js'

// The debug binaries under `native/target/debug/` are reused rather than always
// rebuilt, so the suite has to decide whether the one on disk answers for the
// source it is about to measure. That decision — the watched set, the walk and
// the comparison — lives in `native-build-input.js`, because the release guard
// asks the same question about the shipped binary and used to answer it with a
// second copy that had drifted: this one called an mtime equal to the binary's
// stale while that one called it fresh, so PR #47 repaired the equality case
// once and left the other copy answering the opposite way.
//
// What this file adds is the debug guard's own reading of the shared answer: a
// boolean, because the caller is about to compile and a directory it may not
// enter is a fault to raise rather than a case to report around. The reason is
// carried out beside the boolean so a rebuild can say why it happened instead of
// arriving as a compile with no account of itself.

// The newest watched build input under `directory`, as an mtime in milliseconds,
// or `0` when the tree holds none.
export function newestWatchedSource(directory, options = {}) {
  const newest = newestBuildInput(directory, options)
  return newest === null ? 0 : newest.mtimeMs
}

// Whether `binaryPath` has to be rebuilt before it may be measured, and why.
// `reason` is one of `absent`, `build-input-changed`, `build-input-matches`,
// `build-input-unrecorded`, `source-newer`, `source-equal`, `source-unreadable`,
// `no-watched-source`; the equality, changed-input and unrecorded reasons all
// mean rebuild, and only `build-input-matches` and `no-watched-source` mean the
// binary may be measured.
export function nativeBinaryState(binaryPath, sourceRoot, options = {}) {
  return binaryBuildState(binaryPath, sourceRoot, options)
}

// The same decision as a boolean. A tree that cannot be read is a fault here:
// this guard runs immediately before a build, and reusing a binary because a
// directory was closed would measure something nobody can name.
export function isNativeBinaryStale(binaryPath, sourceRoot, options = {}) {
  return nativeBinaryState(binaryPath, sourceRoot, options).state !== 'fresh'
}

// What the binary at `binaryPath` was built from, recorded after a build. A
// source file restored from an archive can land an mtime older than the binary
// that answers for it, so the recorded inputs — bytes, not times — are what
// catches that class; the timestamp comparison remains for trees nothing
// recorded.
export function recordNativeBuildInputs(binaryPath, sourceRoot, options = {}) {
  // Synthetic fixtures may begin and finalize an unchanged tree in one call.
  // Real compiler drivers begin before invoking Cargo and finalize afterward.
  const transaction = beginBuildInputTransaction(binaryPath, sourceRoot, options)
  return recordBuildInputFingerprint(binaryPath, sourceRoot, {
    ...options,
    allowUnchangedBinary: true,
    transaction,
  })
}
