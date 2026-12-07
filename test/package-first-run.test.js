import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { copyFile, mkdir, mkdtemp, readFile, rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import test from 'node:test'
import { fileURLToPath, pathToFileURL } from 'node:url'

const ROOT = fileURLToPath(new URL('../', import.meta.url))
const PACKAGER = fileURLToPath(new URL('../scripts/package-native-release.sh', import.meta.url))
const NPM = process.platform === 'win32' ? 'npm.cmd' : 'npm'

function run(command, args, options) {
  return spawnSync(command, args, {
    encoding: 'utf8',
    maxBuffer: 16 * 1024 * 1024,
    timeout: 120_000,
    ...options,
  })
}

test('an installed npm tarball runs both public CLIs outside the checkout', {
  timeout: 120_000,
}, async (context) => {
  const temporary = await mkdtemp(join(tmpdir(), 'revia-package-first-run-'))
  context.after(() => rm(temporary, { force: true, recursive: true }))
  const packed = run(NPM, ['pack', '--json', '--pack-destination', temporary], {
    cwd: ROOT,
  })
  assert.equal(packed.status, 0, packed.stderr)
  const [receipt] = JSON.parse(packed.stdout)
  assert.equal(receipt.name, 'revia-language')
  assert.equal(receipt.version, (await readFile(join(ROOT, 'VERSION'), 'utf8')).trim())
  const paths = new Set(receipt.files.map(({ path }) => path))
  for (const path of [
    'src/cli/re.js', 'bin/revia', 'bin/revia.ps1', 'runtime/checksums.txt',
    'examples/hello.re', 'VERSION', 'LICENSE', 'NOTICE.md',
  ]) {
    assert.ok(paths.has(path), `missing package path: ${path}`)
  }
  assert.ok([...paths].every((path) => !path.startsWith('scratch/') && !path.startsWith('native/target/')))
  // Documentation-only media is not part of the CLI's first-run payload.
  assert.ok([...paths].every((path) => !path.startsWith('docs/assets/')))

  const install = join(temporary, 'install')
  await mkdir(install)
  const installed = run(NPM, [
    'install', '--offline', '--ignore-scripts', '--no-audit', '--no-fund',
    '--package-lock=false', join(temporary, receipt.filename),
  ], { cwd: install })
  assert.equal(installed.status, 0, installed.stderr)
  const packageRoot = join(install, 'node_modules', 'revia-language')
  const bin = join(install, 'node_modules', '.bin')
  const reference = join(bin, process.platform === 'win32' ? 're.CMD' : 're')
  const hello = join(packageRoot, 'examples', 'hello.re')
  const checked = run(reference, ['check', '--format', 'json', hello], { cwd: temporary })
  assert.equal(checked.status, 0, checked.stderr)
  assert.equal(JSON.parse(checked.stdout).ok, true)

  if (process.platform !== 'darwin' || process.arch !== 'arm64') return
  const candidate = join(temporary, 'candidate')
  const packaged = run(PACKAGER, [
    '--binary', join(ROOT, 'native', 'target', 'release', 'revia'),
    '--output', candidate,
  ], { cwd: temporary })
  assert.equal(packaged.status, 0, packaged.stderr)
  // Local candidate fixture only: the installed package keeps its release
  // layout, while this test substitutes the measured local checksum table.
  await copyFile(
    join(candidate, 'checksums.txt'),
    join(packageRoot, 'runtime', 'checksums.txt'),
  )
  const launched = run(join(bin, 'revia'), [
    'execute', hello, `sha256:${'0'.repeat(64)}`,
  ], {
    cwd: temporary,
    env: {
      ...process.env,
      HOME: temporary,
      REVIA_RELEASE_BASE_URL: pathToFileURL(candidate).href,
      XDG_CACHE_HOME: join(temporary, 'cache'),
    },
  })
  assert.equal(launched.status, 0, launched.stderr)
  assert.equal(JSON.parse(launched.stdout).program_stdout, 'Hello, World!\n')
})
