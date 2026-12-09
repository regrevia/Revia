import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { lstat, mkdir, mkdtemp, readFile, readlink, realpath, rm, rmdir, symlink, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { setTimeout as delay } from 'node:timers/promises'
import test from 'node:test'
import { fileURLToPath, pathToFileURL } from 'node:url'

const ROOT = fileURLToPath(new URL('../', import.meta.url))
const PACKAGER = join(ROOT, 'scripts', 'package-native-release.sh')
const GENERATOR = join(ROOT, 'scripts', 'render-homebrew-formula.js')
const available = process.platform === 'darwin' && process.arch === 'arm64'
  && spawnSync('brew', ['--version'], { timeout: 10_000 }).status === 0
  && spawnSync('ruby', ['--version'], { timeout: 10_000 }).status === 0

function run(command, args, options = {}) {
  return spawnSync(command, args, {
    encoding: 'utf8',
    maxBuffer: 16 * 1024 * 1024,
    timeout: 120_000,
    ...options,
  })
}

async function acquireSharedCellarLock() {
  // Different Node suite processes have different test tap names, but Homebrew
  // uses one global keg for a formula version. Serializing this fixture does
  // not conceal stale taps: concurrent installation through separate names
  // still fails precisely because it is unsafe to share this one cellar.
  const lock = join(tmpdir(), 'revia-candidate-shared-cellar.lock')
  const ownerPath = join(lock, 'owner')
  const deadline = Date.now() + 165_000
  for (;;) {
    try {
      await mkdir(lock)
      await writeFile(ownerPath, String(process.pid))
      return lock
    } catch (error) {
      if (error.code !== 'EEXIST') throw error
      assert.ok(Date.now() < deadline, 'another candidate test still owns the shared Homebrew cellar')
      const owner = await readFile(ownerPath, 'utf8').catch((readError) => {
        assert.equal(readError.code, 'ENOENT')
        return ''
      })
      if (/^\d+$/u.test(owner)) {
        try {
          process.kill(Number(owner), 0)
        } catch (killError) {
          assert.equal(killError.code, 'ESRCH')
          // The previous owner exited without a finally cleanup. Only this
          // lock directory, never an installed tap or keg, is reclaimed.
          await rm(lock, { recursive: true, force: true })
        }
      }
      await delay(50)
    }
  }
}

test('a local Homebrew formula installs and tests a tracked temporary native keg', {
  skip: available ? false : 'requires macOS arm64, Homebrew, Ruby, and the measured native binary',
  timeout: 180_000,
}, async (context) => {
  const sharedCellarLock = await acquireSharedCellarLock()
  context.after(async () => {
    await rm(sharedCellarLock, { recursive: true, force: true })
  })
  const temporary = await mkdtemp(join(tmpdir(), 'revia-homebrew-'))
  context.after(() => rm(temporary, { force: true, recursive: true }))
  const candidate = join(temporary, 'candidate')
  const packaged = run(PACKAGER, [
    '--binary', join(ROOT, 'native', 'target', 'release', 'revia'),
    '--output', candidate,
  ], { cwd: temporary })
  assert.equal(packaged.status, 0, packaged.stderr)
  const version = (await readFile(join(ROOT, 'VERSION'), 'utf8')).trim()
  const archive = join(candidate, `revia-${version}-darwin-arm64.tar.gz`)
  const tapUser = `revia-ci-${process.pid}`
  const tapRepository = 'candidate'
  const tapName = `${tapUser}/${tapRepository}`
  const tapRoot = join(temporary, 'tap')
  const formula = join(tapRoot, 'Formula', 'revia.rb')
  const rendered = run(process.execPath, [
    GENERATOR, '--archive', archive, '--output', formula,
    '--url', pathToFileURL(archive).href,
  ], { cwd: temporary })
  assert.equal(rendered.status, 0, rendered.stderr)
  const candidateReceipt = JSON.parse(rendered.stdout)
  assert.equal(candidateReceipt.published, false)
  assert.equal(candidateReceipt.version, version)
  const source = await readFile(formula, 'utf8')
  assert.ok(source.includes('bin.install "revia"'))
  assert.ok(source.includes('receipt["program_stdout"]'))
  const interpolated = join(temporary, 'interpolated.rb')
  assert.equal(run(process.execPath, [
    GENERATOR, '--archive', archive, '--output', interpolated,
    '--url', 'file:///tmp/#{1+1}/asset.tar.gz',
  ], { cwd: temporary }).status, 0)
  const literal = run('ruby', [
    '-e',
    'line = File.readlines(ARGV[0]).find { |l| l.start_with?("  url ") }; print eval(line.strip.delete_prefix("url "))',
    interpolated,
  ], { cwd: temporary })
  assert.equal(literal.status, 0, literal.stderr)
  assert.equal(literal.stdout, 'file:///tmp/#{1+1}/asset.tar.gz')
  assert.equal(run('ruby', ['-c', formula], { cwd: temporary }).status, 0)
  const style = run('brew', ['style', formula], { cwd: temporary })
  assert.equal(style.status, 0, style.stderr + style.stdout)

  const environment = {
    ...Object.fromEntries(Object.entries(process.env).filter(([key]) => !key.startsWith('GIT_CONFIG_'))),
    HOME: temporary,
    GIT_CONFIG_COUNT: '0',
    HOMEBREW_CACHE: join(temporary, 'cache'),
    HOMEBREW_LOGS: join(temporary, 'logs'),
    HOMEBREW_NO_AUTOREMOVE: '1',
    HOMEBREW_NO_AUTO_UPDATE: '1',
    HOMEBREW_TEMP: join(temporary, 'tmp'),
  }
  for (const directory of ['cache', 'logs', 'tmp']) {
    await mkdir(join(temporary, directory), { recursive: true })
  }
  const prefix = run('brew', ['--prefix'], { env: environment }).stdout.trim()
  const cellar = run('brew', ['--cellar'], { env: environment }).stdout.trim()
  const keg = join(cellar, 'revia', version)
  await assert.rejects(lstat(keg), { code: 'ENOENT' })
  context.after(async () => {
    try {
      const resolved = await realpath(keg)
      if (resolved === join(cellar, 'revia', version)) {
        await rm(resolved, { force: true, recursive: true })
        await rmdir(join(cellar, 'revia')).catch((error) => {
          if (!['ENOENT', 'ENOTEMPTY'].includes(error.code)) throw error
        })
      }
    } catch (error) {
      if (error.code !== 'ENOENT') throw error
    }
  })
  const tapLink = join(prefix, 'Library', 'Taps', tapUser, `homebrew-${tapRepository}`)
  await mkdir(join(temporary, 'tap', 'Formula'), { recursive: true })
  await mkdir(join(prefix, 'Library', 'Taps', tapUser), { recursive: true })
  await symlink(tapRoot, tapLink, 'dir')
  context.after(async () => {
    const metadata = await lstat(tapLink)
    if (metadata.isSymbolicLink() && await readlink(tapLink) === tapRoot) {
      await rm(tapLink)
      await rmdir(join(prefix, 'Library', 'Taps', tapUser)).catch((error) => {
        if (!['ENOENT', 'ENOTEMPTY'].includes(error.code)) throw error
      })
    }
  })
  const installed = run('brew', ['install', '--build-from-source', '--skip-link', `${tapName}/revia`], {
    cwd: temporary,
    env: environment,
  })
  assert.equal(installed.status, 0, installed.stderr + installed.stdout)
  const executable = join(keg, 'bin', 'revia')
  const executed = run(executable, [
    'execute', join(candidate, 'hello.re'), `sha256:${'0'.repeat(64)}`,
  ], { cwd: temporary, env: environment })
  assert.equal(executed.status, 0, executed.stderr)
  assert.equal(JSON.parse(executed.stdout).program_stdout, 'Hello, World!\n')
  const prefixBinary = join(prefix, 'bin', 'revia')
  await assert.rejects(lstat(prefixBinary), { code: 'ENOENT' })
  const linked = run('brew', ['link', 'revia'], { cwd: temporary, env: environment })
  assert.equal(linked.status, 0, linked.stderr + linked.stdout)
  try {
    const tested = run('brew', ['test', `${tapName}/revia`], { cwd: temporary, env: environment })
    assert.equal(tested.status, 0, tested.stderr + tested.stdout)
  } finally {
    const unlinked = run('brew', ['unlink', 'revia'], { cwd: temporary, env: environment })
    assert.equal(unlinked.status, 0, unlinked.stderr + unlinked.stdout)
  }
})
