import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { mkdtemp, readFile, rm } from 'node:fs/promises'
import { homedir, tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import test from 'node:test'
import { fileURLToPath, pathToFileURL } from 'node:url'

const ROOT = fileURLToPath(new URL('../', import.meta.url))
const SCRIPT = fileURLToPath(new URL('../scripts/package-native-release.sh', import.meta.url))
const BINARY = resolve(ROOT, 'native/target/release/revia')
const VERSION = (await readFile(join(ROOT, 'VERSION'), 'utf8')).trim()

test('a local macOS package verifies, installs, archives, and runs without a checkout', {
  skip: process.platform !== 'darwin' || process.arch !== 'arm64'
    ? 'requires a macOS arm64 host and its measured native binary'
    : false,
  timeout: 120_000,
}, async (context) => {
  const temporary = await mkdtemp(join(tmpdir(), 'revia-native-package-'))
  context.after(() => rm(temporary, { force: true, recursive: true }))
  const output = join(temporary, 'candidate')
  const result = spawnSync(SCRIPT, ['--binary', BINARY, '--output', output], {
    cwd: temporary,
    encoding: 'utf8',
    timeout: 120_000,
    env: {
      ...process.env,
      HOME: temporary,
      XDG_CACHE_HOME: join(temporary, 'home-cache'),
    },
  })
  assert.equal(result.status, 0, result.stderr)
  const banner = spawnSync(BINARY, ['--version'], { encoding: 'utf8', timeout: 10_000 })
  assert.equal(banner.status, 0, banner.stderr)
  assert.equal(banner.stdout, `revia native ${VERSION}\n`)
  const evidence = JSON.parse(await readFile(join(output, 'evidence.json'), 'utf8'))
  assert.equal(evidence.schema, 'revia.local-release-probe@0.1.0')
  assert.equal(evidence.status, 'local-unreleased')
  assert.equal(evidence.target, 'darwin-arm64')
  assert.equal(evidence.published, false)
  assert.equal(evidence.package_verified, true)
  assert.equal(evidence.install_verified, true)
  assert.equal(evidence.archive_unpack_executed, true)
  assert.equal(evidence.archive_requires_checkout, false)
  assert.equal(evidence.launcher_verified, true)
  assert.equal(evidence.program_stdout, 'Hello, World!\n')
  assert.equal(evidence.exit_code, 0)
  assert.ok(['clean', 'uncommitted'].includes(evidence.source_tree_state))
  const archive = await readFile(join(output, `revia-${VERSION}-darwin-arm64.tar.gz`))
  assert.equal(
    evidence.archive_sha256,
    `sha256:${createHash('sha256').update(archive).digest('hex')}`,
  )
  const executable = await readFile(join(output, 'candidate', 'revia'))
  const checksum = await readFile(join(output, 'checksums.txt'), 'utf8')
  assert.equal(
    checksum,
    `${createHash('sha256').update(archive).digest('hex')}  revia-${VERSION}-darwin-arm64.tar.gz\n`
      + `${createHash('sha256').update(executable).digest('hex')}  revia-${VERSION}-darwin-arm64\n`,
  )
  const receipt = JSON.parse(spawnSync(join(output, 'unpacked/revia'), [
    'execute', join(output, 'hello.re'), `sha256:${'0'.repeat(64)}`,
  ], {
    cwd: temporary,
    encoding: 'utf8',
    timeout: 20_000,
    env: { ...process.env, HOME: temporary, XDG_CACHE_HOME: join(temporary, 'home-cache') },
  }).stdout)
  assert.equal(receipt.program_stdout, 'Hello, World!\n')
  assert.equal(receipt.outcome.code, 0)
  const launched = spawnSync(join(output, 'launcher/bin/revia'), [
    'execute', join(output, 'hello.re'), `sha256:${'0'.repeat(64)}`,
  ], {
    cwd: temporary,
    encoding: 'utf8',
    timeout: 20_000,
    env: {
      ...process.env,
      HOME: temporary,
      REVIA_RELEASE_BASE_URL: pathToFileURL(output).href,
      XDG_CACHE_HOME: join(output, 'launcher-cache'),
    },
  })
  assert.equal(launched.status, 0, launched.stderr)
  assert.equal(JSON.parse(launched.stdout).program_stdout, 'Hello, World!\n')
  const stdout = JSON.parse(result.stdout)
  assert.deepEqual(stdout, evidence)
  assert.equal(result.stdout.includes(temporary), false)
})

test('--build creates a missing release binary in a clean checkout before packaging', {
  skip: process.platform !== 'darwin' || process.arch !== 'arm64'
    ? 'requires macOS arm64, the native toolchain, and git worktree support'
    : false,
  timeout: 120_000,
}, async (context) => {
  const temporary = await mkdtemp(join(tmpdir(), 'revia-native-first-build-'))
  const checkout = join(temporary, 'checkout')
  const added = spawnSync('git', ['worktree', 'add', '--detach', checkout, 'HEAD'], {
    encoding: 'utf8', cwd: ROOT, timeout: 30_000,
  })
  assert.equal(added.status, 0, added.stderr)
  context.after(async () => {
    const removed = spawnSync('git', ['worktree', 'remove', '--force', checkout], {
      encoding: 'utf8', cwd: ROOT, timeout: 30_000,
    })
    assert.equal(removed.status, 0, removed.stderr)
    await rm(temporary, { recursive: true, force: true })
  })
  const script = join(checkout, 'scripts/package-native-release.sh')
  const result = spawnSync(script, [
    '--build', '--output', join(temporary, 'candidate'),
  ], {
    cwd: checkout, encoding: 'utf8', timeout: 120_000,
    env: {
      ...process.env,
      HOME: temporary,
      XDG_CACHE_HOME: join(temporary, 'cache'),
      // Artifact locations stay isolated, but the host toolchain remains a
      // prerequisite when this fixture builds the released executable.
      RUSTUP_HOME: process.env.RUSTUP_HOME ?? join(homedir(), '.rustup'),
      CARGO_HOME: process.env.CARGO_HOME ?? join(homedir(), '.cargo'),
    },
  })
  assert.equal(result.status, 0, result.stderr)
  const evidence = JSON.parse(await readFile(join(temporary, 'candidate', 'evidence.json'), 'utf8'))
  assert.equal(evidence.source_tree_state, 'clean')
  assert.equal(evidence.package_verified, true)
  assert.equal(evidence.install_verified, true)
  assert.equal(evidence.launcher_verified, true)
  assert.equal(evidence.program_stdout, 'Hello, World!\n')
})
