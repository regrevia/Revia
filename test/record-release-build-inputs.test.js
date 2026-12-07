import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { utimesSync, writeFileSync } from 'node:fs'
import { mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import test from 'node:test'
import { fileURLToPath } from 'node:url'

import { fingerprintPath } from './native-build-input.js'

// The record step wrote the same line whether it repaired a stale record or
// found the one it would have written already there, so a lane that recorded a
// binary could not say from its own log whether the run changed anything. This
// file covers the three words the write now prints and the read-only mode that
// answers the same comparison without touching the tree, over a synthetic
// checkout so neither depends on what this one happens to have built.

const SCRIPT = fileURLToPath(new URL('../scripts/record-release-build-inputs.js', import.meta.url))

async function syntheticTree(t) {
  const root = await mkdtemp(join(tmpdir(), 'revia-record-inputs-'))
  t.after(() => rm(root, { recursive: true, force: true }))
  await mkdir(join(root, 'native', 'revia-cli', 'src'), { recursive: true })
  await mkdir(join(root, 'native', 'target', 'release'), { recursive: true })
  await writeFile(join(root, 'native', 'revia-cli', 'src', 'main.rs'), 'fn main() {}\n')
  await writeFile(join(root, 'native', 'target', 'release', 'revia'), 'binary\n')
  return root
}

function run(args) {
  const result = spawnSync(process.execPath, [SCRIPT, ...args], {
    encoding: 'utf8', timeout: 15_000,
  })
  return { code: result.status, stderr: result.stderr, stdout: result.stdout }
}

const binary = (root) => join(root, 'native', 'target', 'release', 'revia')
const record = (root) => fingerprintPath(binary(root))
let buildCounter = 0
const recordBuild = (root) => {
  assert.equal(run(['--root', root, '--begin']).code, 0)
  buildCounter += 1
  writeFileSync(binary(root), `binary-build-${buildCounter}\n`)
  return run(['--root', root])
}

test('a write with no record in front of it says it created one', async (t) => {
  const root = await syntheticTree(t)
  const result = recordBuild(root)
  assert.equal(result.code, 0)
  assert.match(result.stdout, /^revia build: created .*revia\.build-inputs sha256:[0-9a-f]{64}\n$/u)
  const written = JSON.parse(await readFile(record(root), 'utf8'))
  assert.equal(written.schema, 'revia.native-build-inputs@0.2.0')
  assert.match(written.input_digest, /^sha256:[0-9a-f]{64}$/u)
  assert.match(written.binary_digest, /^sha256:[0-9a-f]{64}$/u)
  assert.equal(written.watch_set.schema, 'revia.native-build-watch-set@0.1.0')
})

test('a write that finds the record it would have written says unchanged', async (t) => {
  const root = await syntheticTree(t)
  assert.equal(recordBuild(root).code, 0)
  const first = await readFile(record(root), 'utf8')
  const second = run(['--root', root])
  assert.equal(second.code, 0)
  // The word is the news, and the bytes are not: a mode that reported
  // `unchanged` after rewriting the file would describe an attempt rather than
  // a tree it left alone, which is the fault this vocabulary exists to name.
  assert.match(second.stdout, /^revia build: unchanged /u)
  assert.equal(await readFile(record(root), 'utf8'), first)
})

test('a write over a record for other sources says it replaced one', async (t) => {
  const root = await syntheticTree(t)
  assert.equal(recordBuild(root).code, 0)
  const first = await readFile(record(root), 'utf8')
  await writeFile(join(root, 'native', 'revia-cli', 'src', 'main.rs'), 'fn main() { }\n')
  const result = recordBuild(root)
  assert.equal(result.code, 0)
  assert.match(result.stdout, /^revia build: replaced /u)
  assert.notEqual(await readFile(record(root), 'utf8'), first)
})

test('--check agrees with a record the tree answers for and writes nothing', async (t) => {
  const root = await syntheticTree(t)
  assert.equal(recordBuild(root).code, 0)
  const recorded = await readFile(record(root), 'utf8')
  const result = run(['--root', root, '--check'])
  assert.equal(result.code, 0)
  assert.match(result.stdout, /^revia build: unchanged /u)
  assert.equal(await readFile(record(root), 'utf8'), recorded)
})

test('--check reports drift without repairing it', async (t) => {
  const root = await syntheticTree(t)
  assert.equal(recordBuild(root).code, 0)
  const recorded = await readFile(record(root), 'utf8')
  await writeFile(join(root, 'native', 'revia-cli', 'src', 'main.rs'), 'fn main() { }\n')
  const result = run(['--root', root, '--check'])
  // Not the usage code and not the unreadable-input code: a lane reading the
  // exit status can tell a mistyped argument, a step that never ran, and a
  // record that no longer answers for its sources apart.
  assert.equal(result.code, 1)
  assert.equal(result.stdout, '')
  // Both digests, because the operator's next question is which one moved.
  assert.match(result.stderr, /build-input-changed/u)
  assert.match(result.stderr, new RegExp(`recorded ${JSON.parse(recorded).input_digest}`, 'u'))
  assert.match(result.stderr, /computed sha256:[0-9a-f]{64}/u)
  assert.equal(await readFile(record(root), 'utf8'), recorded)
})

test('--check on a tree with no record asks for the write instead of inventing one', async (t) => {
  const root = await syntheticTree(t)
  const result = run(['--root', root, '--check'])
  assert.equal(result.code, 66)
  assert.match(result.stderr, /no record at .*revia\.build-inputs; run --begin before the build/u)
  await assert.rejects(readFile(record(root), 'utf8'), { code: 'ENOENT' })
})

test('a checkout without a release binary keeps its own answer in both modes', async (t) => {
  const root = await syntheticTree(t)
  await rm(binary(root))
  for (const extra of [[], ['--check']]) {
    const result = run(['--root', root, ...extra])
    assert.equal(result.code, 66)
    assert.match(result.stderr, /no release binary under .*run the release build first/u)
  }
})

test('a later recorder cannot bind a replaced binary or changed sources after the fact', async (t) => {
  const root = await syntheticTree(t)
  assert.equal(recordBuild(root).code, 0)
  const recorded = await readFile(record(root), 'utf8')
  const originalBinary = await readFile(binary(root))
  await writeFile(binary(root), 'replacement-binary\n')
  const replaced = run(['--root', root])
  assert.equal(replaced.code, 66)
  assert.match(replaced.stderr, /build-transaction-unrecorded/u)
  assert.equal(await readFile(record(root), 'utf8'), recorded)
  const checkedBinary = run(['--root', root, '--check'])
  assert.equal(checkedBinary.code, 1)
  assert.match(checkedBinary.stderr, /binary-changed/u)

  await writeFile(binary(root), originalBinary)
  await writeFile(join(root, 'native', 'revia-cli', 'src', 'main.rs'), 'fn main() { let changed = true; }\n')
  const late = run(['--root', root])
  assert.equal(late.code, 66)
  assert.match(late.stderr, /build-transaction-unrecorded/u)
  assert.equal(await readFile(record(root), 'utf8'), recorded)
})

test('begin followed by no build cannot bind an older binary to the same bytes', async (t) => {
  const root = await syntheticTree(t)
  assert.equal(run(['--root', root, '--begin']).code, 0)
  utimesSync(binary(root), 4_000_000_000, 4_000_000_000)
  const result = run(['--root', root])
  assert.equal(result.code, 66)
  assert.match(result.stderr, /build-output-not-produced/u)
  await assert.rejects(readFile(record(root), 'utf8'), { code: 'ENOENT' })
})

test('--rebuild permits an identical-byte compiler result without treating mtime as evidence', async (t) => {
  const root = await syntheticTree(t)
  assert.equal(recordBuild(root).code, 0)
  const original = await readFile(binary(root))
  const previous = JSON.parse(await readFile(record(root), 'utf8'))
  const rebuilt = run(['--root', root, '--rebuild'])
  assert.equal(rebuilt.code, 0, rebuilt.stderr)
  assert.match(rebuilt.stdout, /transaction-created/u)
  await writeFile(binary(root), original)
  assert.equal(run(['--root', root]).code, 0)
  const next = JSON.parse(await readFile(record(root), 'utf8'))
  assert.equal(next.input_digest, previous.input_digest)
  assert.equal(next.binary_digest, previous.binary_digest)
  assert.equal(run(['--root', root, '--check']).code, 0)
})

test('a rebuild that did not recreate output cannot bless an older record and late binary', async (t) => {
  const root = await syntheticTree(t)
  assert.equal(recordBuild(root).code, 0)
  assert.equal(run(['--root', root, '--rebuild']).code, 0)
  await assert.rejects(readFile(record(root), 'utf8'), { code: 'ENOENT' })
  await writeFile(binary(root), 'unrelated-late-binary\n')
  const finished = run(['--root', root])
  assert.equal(finished.code, 0, finished.stderr)
  assert.equal(run(['--root', root, '--check']).code, 0)
})

test('an alternate executable cannot redirect the host build transaction', async (t) => {
  const root = await syntheticTree(t)
  const target = process.platform === 'win32' ? `${binary(root)}.exe` : binary(root)
  const alternate = process.platform === 'win32' ? binary(root) : `${binary(root)}.exe`
  await writeFile(alternate, 'unrelated-alternate\n')
  assert.equal(run(['--root', root, '--rebuild']).code, 0)
  await writeFile(target, 'host-build-output\n')
  const finished = run(['--root', root])
  assert.equal(finished.code, 0, finished.stderr)
  assert.equal(await readFile(alternate, 'utf8'), 'unrelated-alternate\n')
  assert.equal((await readFile(fingerprintPath(target), 'utf8')).length > 0, true)
  await assert.rejects(readFile(fingerprintPath(alternate), 'utf8'), { code: 'ENOENT' })
  assert.equal(run(['--root', root, '--check']).code, 0)
  // The alternate remains present for a later --begin/finalize pair too.
  await rm(target)
  assert.equal(run(['--root', root, '--begin']).code, 0)
  await writeFile(target, 'second-host-output\n')
  assert.equal(run(['--root', root]).code, 0)
  assert.equal(await readFile(alternate, 'utf8'), 'unrelated-alternate\n')
})

test('--begin captures inputs before the first binary exists', async (t) => {
  const root = await syntheticTree(t)
  await rm(binary(root))
  const begun = run(['--root', root, '--begin'])
  assert.equal(begun.code, 0, begun.stderr)
  assert.match(begun.stdout, /transaction-created/u)
  await writeFile(binary(root), 'binary\n')
  const finished = run(['--root', root])
  assert.equal(finished.code, 0, finished.stderr)
  assert.match(finished.stdout, /^revia build: created /u)
  assert.equal(run(['--root', root, '--check']).code, 0)
})

test('an argument this step does not know is refused with the usage code', async () => {
  const result = run(['--write'])
  assert.equal(result.code, 64)
  assert.match(result.stderr, /unknown argument --write/u)
})
