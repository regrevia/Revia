import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises'
import { utimesSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import test from 'node:test'

import { nativeBinaryState, recordNativeBuildInputs } from './native-binary-staleness.js'
import {
  newestWatchedSource,
  releaseBinaryPath,
  releaseBinarySkipReason,
  releaseBinaryState,
} from './release-binary-state.js'

// The four consumers of the release binary used to decide whether to measure it
// by asking `existsSync`, and Node reports a test that returned early exactly as
// it reports one that measured and agreed. This file covers the three answers
// the guard can now give, over a synthetic tree with synthetic mtimes, so the
// decision is testable without invoking cargo or depending on what this checkout
// happens to have built.

const second = 1000
const base = 1_700_000_000 * second

async function syntheticTree(t) {
  const root = await mkdtemp(join(tmpdir(), 'revia-release-state-'))
  t.after(() => rm(root, { recursive: true, force: true }))
  await mkdir(join(root, 'native', 'revia-cli', 'src'), { recursive: true })
  await mkdir(join(root, 'native', 'target', 'release'), { recursive: true })
  return root
}

test('a checkout without a release binary says so instead of passing', async (t) => {
  const root = await syntheticTree(t)
  await writeFile(join(root, 'native', 'revia-cli', 'src', 'main.rs'), 'fn main() {}\n')
  utimesSync(join(root, 'native', 'revia-cli', 'src', 'main.rs'), base / second, base / second)

  const result = releaseBinaryState(root)
  assert.equal(result.state, 'absent')
  assert.equal(result.binary, releaseBinaryPath(root))
  const reason = releaseBinarySkipReason(result)
  assert.equal(reason, `${result.binary} is not built in this checkout`)
})

test('a binary newer than every watched source is the only one measured', async (t) => {
  const root = await syntheticTree(t)
  const source = join(root, 'native', 'revia-cli', 'src', 'main.rs')
  const executable = process.platform === 'win32' ? 'revia.exe' : 'revia'
  const binary = join(root, 'native', 'target', 'release', executable)
  assert.equal(releaseBinaryPath(root), binary)
  await writeFile(source, 'fn main() {}\n')
  await writeFile(binary, 'binary\n')
  utimesSync(source, base / second, base / second)
  utimesSync(binary, (base + second) / second, (base + second) / second)
  recordNativeBuildInputs(binary, join(root, 'native'))

  assert.equal(releaseBinaryState(root).state, 'fresh')
})

test('a binary older than the newest watched source is stale, and names the file', async (t) => {
  const root = await syntheticTree(t)
  const source = join(root, 'native', 'revia-cli', 'src', 'main.rs')
  const manifest = join(root, 'native', 'revia-cli', 'Cargo.toml')
  const binary = releaseBinaryPath(root)
  await writeFile(source, 'fn main() {}\n')
  await writeFile(manifest, '[package]\nname = "revia-cli"\n')
  await writeFile(binary, 'binary\n')
  utimesSync(binary, base / second, base / second)
  utimesSync(source, (base + 2 * second) / second, (base + 2 * second) / second)
  utimesSync(manifest, (base + second) / second, (base + second) / second)

  const result = releaseBinaryState(root)
  assert.equal(result.state, 'stale')
  assert.equal(result.newer, source)
  const reason = releaseBinarySkipReason(result)
  assert.match(reason, /is older than .*main\.rs, so it answers for source it was not built from$/u)
})

test('build output never makes a fresh binary look stale', async (t) => {
  const root = await syntheticTree(t)
  const source = join(root, 'native', 'revia-cli', 'src', 'main.rs')
  const binary = releaseBinaryPath(root)
  const artifact = join(root, 'native', 'target', 'release', 'build', 'bundle.toml')
  await mkdir(join(root, 'native', 'target', 'release', 'build'), { recursive: true })
  await writeFile(source, 'fn main() {}\n')
  await writeFile(binary, 'binary\n')
  await writeFile(artifact, 'generated at build time\n')
  utimesSync(source, base / second, base / second)
  utimesSync(binary, (base + second) / second, (base + second) / second)
  utimesSync(artifact, (base + 60 * second) / second, (base + 60 * second) / second)
  recordNativeBuildInputs(binary, join(root, 'native'))

  assert.equal(newestWatchedSource(join(root, 'native')).path, source)
  assert.equal(releaseBinaryState(root).state, 'fresh')
})

test('a directory standing where the binary belongs is not a binary', async (t) => {
  const root = await syntheticTree(t)
  await mkdir(releaseBinaryPath(root), { recursive: true })

  const result = releaseBinaryState(root)
  assert.equal(result.state, 'absent')
  assert.equal(result.unreadable, 'not-a-file')
  assert.match(releaseBinarySkipReason(result), /is not a file$/u)
})

// A child `node --test` inherits the parent's test context and then speaks the
// internal v8 event protocol instead of the reporter asked for on its command
// line: `NODE_TEST_CONTEXT=child-v8` alone is enough, and the serialized events
// carry the same `skip` reason in a form no JUnit reader parses. The probe below
// is about what a reader of the report sees, so it runs as a plain node process.
function withoutTestContext() {
  const environment = { ...process.env }
  delete environment.NODE_TEST_CONTEXT
  delete environment.NODE_TEST_WORKER_ID
  delete environment.NODE_OPTIONS
  return environment
}

// The mechanism, not just the decision: a test that cannot measure must reach
// the report as skipped. Node keeps the case in `<!-- tests N -->`, so the
// tracked population count does not move when a checkout has no build output.
test('a skipped measurement reaches the JUnit report as skipped', async (t) => {
  const root = await syntheticTree(t)
  const probe = join(root, 'probe.test.js')
  const helper = new URL('./release-binary-state.js', import.meta.url).href
  await writeFile(
    probe,
    [
      "import test from 'node:test'",
      `import { releaseBinaryState, releaseBinarySkipReason } from ${JSON.stringify(helper)}`,
      "test('measures the release binary', (t) => {",
      `  const state = releaseBinaryState(${JSON.stringify(root)})`,
      `  if (state.state !== 'fresh') { t.skip(releaseBinarySkipReason(state)); return }`,
      "  t.fail('the binary is not there, so this must not run')",
      '})',
      '',
    ].join('\n'),
  )
  const result = spawnSync(
    process.execPath,
    ['--test', '--experimental-test-isolation=none', '--test-reporter=junit', probe],
    { cwd: root, encoding: 'utf8', env: withoutTestContext() },
  )
  assert.equal(result.status, 0, result.stderr)
  assert.match(result.stdout, /<skipped type="skipped" message="[^"]*is not built in this checkout"\/>/u)
  assert.match(result.stdout, /<!-- tests 1 -->/u)
  assert.match(result.stdout, /<!-- fail 0 -->/u)
})

// The two guards used to carry one predicate each, and PR #47 repaired the
// equality case in the debug copy only: a source file carrying the binary's own
// mtime was stale to one guard and fresh to the other, on the same tree. These
// cases ask both the same question and require the same answer, because two
// copies of one operator is what let the halves disagree.
function askBoth(root) {
  const binary = releaseBinaryPath(root)
  const debug = nativeBinaryState(binary, join(root, 'native'))
  const release = releaseBinaryState(root)
  return { debug, release, binary }
}

for (const [name, offsetMs, expected] of [
  ['newer source', 5_000, 'stale'],
  ['equal mtime', 0, 'stale'],
  ['older source', -5_000, 'fresh'],
]) {
  test(`both guards call a ${name} ${expected}`, async (t) => {
    const root = await syntheticTree(t)
    const source = join(root, 'native', 'revia-cli', 'src', 'main.rs')
    await writeFile(source, 'fn main() {}\n')
    utimesSync(source, (base + offsetMs) / second, (base + offsetMs) / second)
    const binary = releaseBinaryPath(root)
    await writeFile(binary, 'binary\n')
    utimesSync(binary, base / second, base / second)
    // The reuse arm records what the binary was linked from. Without a record a
    // binary older than no source is `build-input-unrecorded` in both guards —
    // issue 56's row D — and that answer is pinned by its own case below rather
    // than borrowed here, so this loop keeps measuring the comparison.
    if (expected === 'fresh') recordNativeBuildInputs(binary, join(root, 'native'))

    const { debug, release } = askBoth(root)
    assert.equal(debug.state, expected)
    assert.equal(release.state, expected)
  })
}

test('a rewritten newer lockfile is stale to both guards', async (t) => {
  const root = await syntheticTree(t)
  const source = join(root, 'native', 'revia-cli', 'src', 'main.rs')
  await writeFile(source, 'fn main() {}\n')
  utimesSync(source, (base - 10_000) / second, (base - 10_000) / second)
  const lockfile = join(root, 'native', 'Cargo.lock')
  await writeFile(lockfile, 'version = 4\n')
  utimesSync(lockfile, (base + 20_000) / second, (base + 20_000) / second)
  const binary = releaseBinaryPath(root)
  await writeFile(binary, 'binary\n')
  utimesSync(binary, base / second, base / second)

  // Before the two copies were merged this tree read `fresh` in both guards:
  // `Cargo.lock` was outside the watched set, and the hosted lane builds with
  // `--locked`, so the lockfile is exactly what the binary was built against.
  const { debug, release } = askBoth(root)
  assert.equal(debug.state, 'stale')
  assert.equal(release.state, 'stale')
  assert.equal(debug.reason, 'source-newer')
  assert.equal(release.newer, lockfile)
})

test('a record-less binary older than the source is stale to both guards', async (t) => {
  const root = await syntheticTree(t)
  const source = join(root, 'native', 'revia-cli', 'src', 'main.rs')
  await writeFile(source, 'fn main() {}\n')
  utimesSync(source, (base - 5_000) / second, (base - 5_000) / second)
  const binary = releaseBinaryPath(root)
  await writeFile(binary, 'binary\n')
  utimesSync(binary, base / second, base / second)

  // Issue 56's row D: source restored strictly before the binary, and nothing
  // beside the binary saying what it was linked from. Reading the order as a
  // match here is what a clone or a release artefact built elsewhere gets, and
  // it reports `fresh` for a binary no record justifies.
  const { debug, release } = askBoth(root)
  assert.equal(debug.state, 'stale')
  assert.equal(debug.reason, 'build-input-unrecorded')
  assert.equal(debug.newer, source)
  assert.equal(release.state, 'stale')
  assert.equal(release.reason, 'build-input-unrecorded')
  assert.equal(release.newer, source)

  // The report has to carry the cost, because the skip sentence is all a reader
  // of the suite sees: a clone that pays one rebuild and a tree that reuses a
  // binary it cannot justify must be distinguishable there.
  const reason = releaseBinarySkipReason(release)
  assert.match(reason, /carries no record of the inputs it was built from/u)
  assert.match(reason, /rebuild it to write one$/u)
})

test('a replaced release binary is stale even when watched inputs are unchanged', async (t) => {
  const root = await syntheticTree(t)
  const source = join(root, 'native', 'revia-cli', 'src', 'main.rs')
  const binary = releaseBinaryPath(root)
  await writeFile(source, 'fn main() {}\n')
  await writeFile(binary, 'binary-A\n')
  recordNativeBuildInputs(binary, join(root, 'native'))
  await writeFile(binary, 'binary-B\n')
  const result = releaseBinaryState(root)
  assert.equal(result.state, 'stale')
  assert.equal(result.reason, 'binary-changed')
  assert.match(releaseBinarySkipReason(result), /does not match the binary digest/u)
})
