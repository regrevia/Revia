import assert from 'node:assert/strict'
import { execFileSync, spawnSync } from 'node:child_process'
import { mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { copyFile, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { existsSync } from 'node:fs'
import { dirname, join, resolve, sep } from 'node:path'
import { tmpdir } from 'node:os'
import test from 'node:test'

import { parseExecutableGrammar } from '../src/toolchain/executable-grammar.js'
import { tokenizeCompactSource } from '../src/toolchain/compact-lexer.js'
import { parseProgram } from '../src/toolchain/parser.js'
import { nativeBinaryState } from './native-binary-staleness.js'
import {
  beginBuildInputTransaction,
  cancelBuildInputTransaction,
  recordBuildInputFingerprint,
} from './native-build-input.js'

const ROOT = resolve(new URL('..', import.meta.url).pathname)
const NATIVE_ROOT = join(ROOT, 'native')
const NATIVE_BINARY = join(NATIVE_ROOT, 'target', 'debug', 'revia')
const NATIVE_CONFORMANCE_BINARY = join(NATIVE_ROOT, 'target', 'debug', 'revia-conformance')

// Incremental compilation is on by default for a debug build, so every one of
// these builds reads whatever dep-graph the last one left in `target/`. rustc
// 1.96.0 (ac68faa20, aarch64-apple-darwin) fails to decode that graph when the
// cache crossed a toolchain or flag change and panics with `Invalid DepKind
// 396` inside `SerializedDepGraph::decode` — an ICE in the compiler, exit 101,
// with no diagnostic about this repository's code. It reached the suite as
// `101 !== 0` on the build assertion, which reads as a product defect and is
// not one: the same tree builds clean from a cold cache, which is why the
// hosted lanes never saw it. The build this file needs is a verdict about the
// source, so it asks for one the compiler cache cannot decide, and
// `CARGO_INCREMENTAL=0` also keeps the three builds in this file from sharing
// a cache they would otherwise race on.
function buildNativeWorkspace(options = {}) {
  return spawnSync('cargo', ['build', '--workspace', '--offline'], {
    cwd: NATIVE_ROOT,
    encoding: 'utf8',
    env: { ...process.env, CARGO_INCREMENTAL: '0' },
    ...options,
  })
}

const EXECUTABLE_FIXTURES = [
  'examples/hello.re',
  'examples/args-check.re',
  'examples/read-check.re',
  'examples/read-encoding.re',
  'examples/write-check.re',
  'examples/agent-business-starter.re',
  'examples/agent-file-report.re',
  'examples/agent-args-policy.re',
]

test('native workspace builds offline with no third-party dependency graph', () => {
  const result = buildNativeWorkspace()
  assert.equal(result.status, 0, `${result.stdout}\n${result.stderr}`)
  assert.equal(existsSync(NATIVE_BINARY), true)
})

test('native lexer token stream matches Node oracle on executable fixtures', async () => {
  ensureNativeBinary()
  for (const relative of EXECUTABLE_FIXTURES) {
    const file = join(ROOT, relative)
    const source = await readFile(file, 'utf8')
    const grammar = parseExecutableGrammar(source, { file: relative })
    assert.equal(grammar.ok, true, relative)
    const expected = tokenizeCompactSource(
      source.slice(grammar.value.bodyOffset),
      {
        file: relative,
        fullSource: source,
        sourceOffset: grammar.value.bodyOffset,
        startLine: 2,
      },
    )
    assert.equal(expected.ok, true, relative)
    const actual = runNative('lex', file)
    assert.equal(actual.status, 0, `${relative}: ${actual.stderr}`)
    const tokens = JSON.parse(actual.stdout).tokens
    assert.deepEqual(tokens, expected.tokens.map((token) => ({
      column: token.column,
      end: byteOffset(source, token.end),
      kind: token.kind,
      line: token.line,
      start: byteOffset(source, token.start),
      text: token.text,
    })), relative)
  }
})

test('native parser acceptance and diagnostic identity match Node oracle', async () => {
  ensureNativeBinary()
  for (const relative of EXECUTABLE_FIXTURES) {
    const file = join(ROOT, relative)
    const source = await readFile(file, 'utf8')
    const expected = parseProgram(source, { file: relative })
    assert.equal(expected.ok, true, relative)
    const actual = runNative('check', file)
    assert.equal(actual.status, 0, `${relative}: ${actual.stderr}`)
    assert.equal(JSON.parse(actual.stdout).ok, true, relative)
  }

  const invalidCases = [
    ['missing-header', 'unit @x', 'missing-grammar-header'],
    ['bad-header', 're 0.1\nunit @x', 'invalid-grammar-header'],
    ['unsupported-version', 're 9.9 compact\nunit @x', 'unsupported-language-version'],
    ['non-ascii-trivia', 're 0.1 compact\nunit\u00a0@x', 'non-ascii-compact-trivia'],
    ['annotation', 're 0.1 compact\n#[x]', 'unsupported-v1-annotation'],
    ['unterminated-string', 're 0.1 compact\nunit @x\nfn @main() -> process.status { %x = process.exit("', 'unterminated-string'],
    ['invalid-string', String.raw`re 0.1 compact
unit @x
fn @main() -> process.status { %x = process.exit("\q") }`, 'invalid-string-literal'],
    ['invalid-string-control', `re 0.1 compact
unit @x
cap @stdout: process.stdout@0.1.0
fn @main() -> process.status { %x = @stdout.write("a
b") }`, 'invalid-string-literal'],
    ['invalid-numeric', `re 0.1 compact
unit @x
fn @main() -> process.status { %x = process.exit(01) }`, 'invalid-numeric-literal'],
    ['invalid-decimal', `re 0.1 compact
unit @x
fn @main() -> process.status { %x = process.exit(1.) }`, 'invalid-numeric-literal'],
    ['decimal-scale', `re 0.1 compact
unit @x
fn @main() -> process.status { %x = process.exit(1.${'0'.repeat(256)}) }`, 'decimal-scale-out-of-range'],
    ['invalid-bytes', `re 0.1 compact
unit @x
cap @output: fs.write@0.1.0
fn @main() -> process.status { %x = @output.write_file(path: "output.txt", data: "hex:ABC") }`, 'invalid-bytes-literal'],
    ['unsupported-encoding', `re 0.1 compact
unit @x
cap @input: fs.read@0.1.0
fn @main() -> process.status { %x = @input.read_file(encoding: text.encoding.utf16) }`, 'unsupported-text-encoding'],
    ['parse-token', 're 0.1 compact\nunit @x\nbad', 'unexpected-token'],
  ]
  for (const [name, source, code] of invalidCases) {
    const file = join(NATIVE_ROOT, `target/${name}.re`)
    const path = writeFixture(file, Buffer.from(source, 'utf8'))
    const expected = parseProgram(source, { file: path })
    assert.equal(expected.ok, false, name)
    assert.equal(expected.diagnostics[0].code, code, name)
    const actual = runNative('check', path)
    assert.equal(actual.status, 65, `${name}: ${actual.stderr}`)
    const diagnostic = JSON.parse(actual.stdout).diagnostics[0]
    assert.deepEqual(normalizeDiagnostic(diagnostic), normalizeDiagnostic(expected.diagnostics[0]), name)
  }

  const escapedPair = String.raw`re 0.1 compact
unit @escaped_pair
cap @stdout: process.stdout@0.1.0
fn @main() -> process.status {
  %written = @stdout.write("\ud83d\ude00")
  return match %written {
    ok(_) => process.exit(0)
    err(_) => process.exit(1)
  }
}
`
  const escapedPairPath = writeFixture(
    join(NATIVE_ROOT, 'target/escaped-pair.re'),
    Buffer.from(escapedPair, 'utf8'),
  )
  assert.equal(parseProgram(escapedPair, { file: escapedPairPath }).ok, true)
  assert.equal(runNative('check', escapedPairPath).status, 0)
})

test('native checker accepts canonical graphs and preserves their revision', () => {
  ensureNativeBinary()
  const canonical = join(ROOT, 'test', 'golden', 'canonical-hello.re')
  const checked = runNative('check', canonical)
  assert.equal(checked.status, 0, checked.stderr)
  assert.equal(JSON.parse(checked.stdout).ok, true)

  const manifest = runNative('manifest', canonical)
  assert.equal(manifest.status, 0, manifest.stderr)
  const value = JSON.parse(manifest.stdout)
  assert.equal(value.schema, 're.native-review-manifest@0.1.0')
  assert.equal(
    value.graph_revision,
    'sha256:fbc879084d06d619f700d640826bebd4e758489171e269d162c57f1c26a19083',
  )
  assert.ok(value.reachable.includes('return'))
  assert.deepEqual(value.executed, [])
  assert.equal(value.execution_evidence, 'not-collected')
})

test('native bytecode translator emits a verified graph-bound artifact', () => {
  ensureNativeBinary()
  const source = join(ROOT, 'examples', 'hello.re')
  const translated = runNativeArgs(['translate', source])
  assert.equal(translated.status, 0, translated.stderr)
  assert.match(translated.stdout, /^re 0\.1 bytecode\n/u)
  const artifact = writeFixture(
    join(NATIVE_ROOT, 'target', 'wp254-hello.bytecode'),
    Buffer.from(translated.stdout, 'utf8'),
  )
  const verified = runNativeArgs(['verify', source, artifact])
  assert.equal(verified.status, 0, verified.stderr)
  const result = JSON.parse(verified.stdout)
  assert.equal(result.ok, true)
  assert.equal(result.schema, 're.native-bytecode-verification@0.1.0')
  assert.match(result.artifact_digest, /^sha256:[0-9a-f]{64}$/u)

  const drifted = translated.stdout.replace('destination=0', 'destination=1')
  const driftedPath = writeFixture(
    join(NATIVE_ROOT, 'target', 'wp254-hello-drift.bytecode'),
    Buffer.from(drifted, 'utf8'),
  )
  const rejected = runNativeArgs(['verify', source, driftedPath])
  assert.equal(rejected.status, 65)
  assert.equal(JSON.parse(rejected.stdout).diagnostics[0].code, 'bytecode-register-invalid')
})

test('native compile output is reproducible and independent of its paths', async () => {
  ensureNativeBinary()
  const workspace = await mkdtemp(join(tmpdir(), 'revia-compile-repro-'))
  try {
    await mkdirSync(join(workspace, 'a'), { recursive: true })
    await mkdirSync(join(workspace, 'b'), { recursive: true })
    const source = join(workspace, 'a', 'src.re')
    await copyFile(join(ROOT, 'examples', 'write-check.re'), source)
    const renamed = join(workspace, 'b', 'renamed.re')
    await copyFile(source, renamed)

    const compile = (input, output) => {
      const result = runNativeArgs(['compile', input, output])
      assert.equal(result.status, 0, result.stderr)
      const reported = JSON.parse(result.stdout)
      assert.equal(reported.ok, true)
      assert.equal(reported.schema, 're.native-compile-result@0.1.0')
      return reported
    }

    const first = compile(source, join(workspace, 'a', 'out.rea'))
    const second = compile(source, join(workspace, 'b', 'out.rea'))
    const third = compile(renamed, join(workspace, 'b', 'renamed.rea'))

    assert.deepEqual(second, first)
    assert.deepEqual(third, first)
    assert.match(first.artifact_digest, /^sha256:[0-9a-f]{64}$/u)

    const bytes = await readFile(join(workspace, 'a', 'out.rea'))
    assert.deepEqual(await readFile(join(workspace, 'b', 'out.rea')), bytes)
    assert.deepEqual(await readFile(join(workspace, 'b', 'renamed.rea')), bytes)
    const text = bytes.toString('utf8')
    assert.ok(text.endsWith(`artifact_digest ${first.artifact_digest}\n`), text.slice(-80))

    const verified = runNativeArgs(['verify', source, join(workspace, 'a', 'out.rea')])
    assert.equal(verified.status, 0, verified.stderr)
    assert.equal(JSON.parse(verified.stdout).ok, true)
  } finally {
    await rm(workspace, { recursive: true, force: true })
  }
})

test('native conformance runner reports deterministic fixture outcomes', () => {
  ensureNativeConformanceBinary()
  const result = spawnWithStatus(NATIVE_CONFORMANCE_BINARY, EXECUTABLE_FIXTURES, { cwd: ROOT })
  assert.equal(result.status, 0, `${result.stdout}\n${result.stderr}`)
  const report = JSON.parse(result.stdout)
  assert.deepEqual(report, {
    accepted_count: EXECUTABLE_FIXTURES.length,
    fixture_count: EXECUTABLE_FIXTURES.length,
    rejected_count: 0,
    results: EXECUTABLE_FIXTURES.map((file) => ({
      accepted: true,
      file,
    })),
    schema: 're.native-conformance-report@0.1.0',
  })
})

test('native release boundary contains no Node, JavaScript, or registry dependency', () => {
  ensureNativeBinary()
  const lock = readFileSync(join(NATIVE_ROOT, 'Cargo.lock'), 'utf8')
  assert.doesNotMatch(lock, /registry\+|git\+/u)

  const sourceFiles = listFiles(NATIVE_ROOT, {
    skip: new Set([join(NATIVE_ROOT, 'target')]),
  })
  assert.ok(sourceFiles.length > 0)
  assert.ok(sourceFiles.every((file) => !/\.(?:[cm]?js|map)$/u.test(file)), sourceFiles.join('\n'))

  if (process.platform === 'darwin' || process.platform === 'linux') {
    const dependencyCommand = process.platform === 'darwin' ? 'otool' : 'ldd'
    const dependencyArgs = process.platform === 'darwin' ? ['-L', NATIVE_BINARY] : [NATIVE_BINARY]
    const dependencies = spawnSync(dependencyCommand, dependencyArgs, { encoding: 'utf8' })
    assert.equal(dependencies.status, 0, dependencies.stderr)
    const dependencyLines = dependencyLinesForScan(
      dependencies.stdout,
      process.platform,
      NATIVE_BINARY,
    )
    assert.doesNotMatch(dependencyLines, /(?:node|javascript)/iu)
  }
})

test('native dependency scan skips only the Darwin target header', () => {
  const linuxDependencies = 'libnode.so.1 => /usr/lib/libnode.so.1\nlibc.so.6 => /lib/libc.so.6\n'
  assert.equal(
    dependencyLinesForScan(linuxDependencies, 'linux'),
    linuxDependencies.trimEnd(),
  )
  assert.match(dependencyLinesForScan(linuxDependencies, 'linux'), /libnode/u)
  assert.throws(
    () => dependencyLinesForScan('', 'linux'),
    /native dependency scan output empty/u,
  )
  assert.throws(
    () => dependencyLinesForScan(' \t\n', 'linux'),
    /native dependency scan output empty/u,
  )
  assert.equal(
    dependencyLinesForScan(' \t\nlibc.so.6 => /lib/libc.so.6\n', 'linux'),
    'libc.so.6 => /lib/libc.so.6',
  )
  assert.equal(
    dependencyLinesForScan(
      '/tmp/node-build/revia:\n\t/usr/lib/libSystem.B.dylib\n',
      'darwin',
      '/tmp/node-build/revia',
    ),
    '\t/usr/lib/libSystem.B.dylib',
  )
  assert.equal(
    dependencyLinesForScan(
      '/TMP/Node-Build/Revia:\n\t/usr/lib/libSystem.B.dylib\n',
      'darwin',
      '/tmp/node-build/revia',
    ),
    '\t/usr/lib/libSystem.B.dylib',
  )
  assert.equal(
    dependencyLinesForScan(
      '/tmp/revia (architecture x86_64):\n\t/usr/lib/libSystem.B.dylib\n/tmp/revia (architecture arm64):\n\t/usr/lib/libSystem.B.dylib\n',
      'darwin',
      '/tmp/revia',
    ),
    '\t/usr/lib/libSystem.B.dylib\n\t/usr/lib/libSystem.B.dylib',
  )
  assert.throws(
    () => dependencyLinesForScan(
      '/tmp/other (architecture arm64):\n\t/usr/lib/libSystem.B.dylib\n',
      'darwin',
      '/tmp/revia',
    ),
    /native dependency scan header invalid/u,
  )
  assert.throws(
    () => dependencyLinesForScan(
      '/tmp/revia:\n\t/usr/lib/libSystem.B.dylib\n/tmp/other (architecture arm64):\n\t/usr/lib/libSystem.B.dylib\n',
      'darwin',
      '/tmp/revia',
    ),
    /native dependency scan header invalid/u,
  )
  assert.throws(
    () => dependencyLinesForScan('', 'darwin', '/tmp/revia'),
    /native dependency scan header invalid/u,
  )
  assert.equal(
    dependencyLinesForScan(
      '/tmp/revia:\n\t/usr/lib/libnode.dylib\n',
      'darwin',
      '/tmp/revia',
    ),
    '\t/usr/lib/libnode.dylib',
  )
  assert.throws(
    () => dependencyLinesForScan('\t/usr/lib/libSystem.B.dylib\n', 'darwin', '/tmp/revia'),
    /native dependency scan header invalid/u,
  )
})

// A binary that merely exists is not the tree: an older one answers for source
// it was never built from, and the suite reports the disagreement as a product
// defect. The decision is the one in `native-build-input.js`, shared with the
// release guard and asserted at its boundary in `native-binary-staleness.test.js`,
// because a tree restored from an archive can land the newest source on the
// binary's own mtime and an inline `>` read that as fresh.
//
// A rebuild says why. It used to arrive as a compile with no account of itself,
// so the cost of the equality case could not be counted — how often a build
// happens because the source merely shares the binary's timestamp was a number
// nobody could produce. One line on stderr, once per rebuilding binary, makes it
// greppable: `revia build: rebuilding <binary> (<reason>)`. The reasons are the
// shared vocabulary, so `source-equal` and `build-input-changed` are the two that
// name the cases a timestamp comparison cannot separate.
function ensureNativeBinary() {
  const decided = nativeBinaryState(NATIVE_BINARY, NATIVE_ROOT)
  if (decided.state === 'fresh') return
  process.stderr.write(`revia build: rebuilding ${NATIVE_BINARY} (${decided.reason})\n`)
  cancelBuildInputTransaction(NATIVE_BINARY)
  rmSync(NATIVE_BINARY, { force: true })
  const transaction = beginBuildInputTransaction(NATIVE_BINARY, NATIVE_ROOT)
  execFileSync('cargo', ['build', '--workspace', '--offline'], {
    cwd: NATIVE_ROOT,
    env: { ...process.env, CARGO_INCREMENTAL: '0' },
  })
  recordBuildInputFingerprint(NATIVE_BINARY, NATIVE_ROOT, { transaction })
}

function dependencyLinesForScan(output, platform, binaryPath) {
  const lines = output.split(/\r?\n/u)
  if (platform !== 'darwin') {
    if (output.trim().length === 0) throw new Error('native dependency scan output empty')
    return lines.filter((line) => line.trim().length > 0).join('\n')
  }
  let sawHeader = false
  const dependencies = []
  for (const line of lines) {
    if (isDarwinDependencyHeader(line, binaryPath)) {
      sawHeader = true
    } else if (line.trim().length === 0) {
      continue
    } else if (looksLikeDarwinDependencyHeader(line)) {
      throw new Error('native dependency scan header invalid')
    } else if (!sawHeader) {
      throw new Error('native dependency scan header invalid')
    } else {
      dependencies.push(line)
    }
  }
  if (!sawHeader) throw new Error('native dependency scan header invalid')
  if (dependencies.length === 0) throw new Error('native dependency scan output empty')
  return dependencies.join('\n')
}

test('native canonical output is a stable, name-independent program', async () => {
  ensureNativeBinary()
  const workspace = await mkdtemp(join(tmpdir(), 'revia-canonical-'))
  try {
    const compact = join(ROOT, 'examples', 'args-check.re')
    const first = runNative('canonical', compact)
    assert.equal(first.status, 0, first.stderr)
    assert.equal(first.stdout.split('\n')[0], 're 0.1 canonical')
    const renamed = join(workspace, 'renamed.re')
    await copyFile(compact, renamed)
    const second = runNative('canonical', renamed)
    assert.equal(second.status, 0, second.stderr)
    assert.equal(second.stdout, first.stdout, 'canonical text depends on the input path')
    const program = join(workspace, 'program.re')
    await writeFile(program, first.stdout)
    const again = runNative('canonical', program)
    assert.equal(again.status, 0, again.stderr)
    assert.equal(again.stdout, first.stdout, 'canonical text is not its own fixed point')
    const checked = runNative('check', program)
    assert.equal(checked.status, 0, checked.stderr)
    assert.equal(JSON.parse(checked.stdout).ok, true)
  } finally {
    await rm(workspace, { recursive: true, force: true })
  }
})

test('native lexer reports byte spans that match the source bytes', async () => {
  ensureNativeBinary()
  const workspace = await mkdtemp(join(tmpdir(), 'revia-lexer-spans-'))
  try {
    const source = readFileSync(join(ROOT, 'examples', 'write-check.re'))
      .toString('utf8')
      .replace('"output.txt"', '"dau-ra-tiếng-việt.txt"')
    const file = join(workspace, 'unicode-path.re')
    writeFileSync(file, source)
    const bytes = readFileSync(file)
    assert.ok(
      bytes.some((byte) => byte > 0x7f),
      'the fixture must contain multi-byte text for the span check to bite',
    )
    const checked = runNative('check', file)
    assert.equal(checked.status, 0, checked.stderr)
    const first = runNative('lex', file)
    assert.equal(first.status, 0, first.stderr)
    assert.equal(first.stderr, '')
    const result = JSON.parse(first.stdout)
    assert.equal(result.schema, 're.native-lexer-result@0.1.0')
    assert.equal(result.ok, true)
    assert.ok(result.tokens.length > 20)
    assert.ok(
      result.tokens.some((token) => Buffer.byteLength(token.text, 'utf8') !== [...token.text].length),
      'the token stream must carry a multi-byte token',
    )
    for (const token of result.tokens) {
      assert.equal(typeof token.text, 'string')
      assert.ok(Number.isInteger(token.start) && Number.isInteger(token.end))
      assert.ok(token.start >= 0 && token.end >= token.start && token.end <= bytes.length)
      assert.equal(
        bytes.subarray(token.start, token.end).toString('utf8'),
        token.text,
        `token span ${token.start}..${token.end} does not cover its text`,
      )
    }
    const sentinel = result.tokens[result.tokens.length - 1]
    assert.equal(sentinel.kind, 'end')
    assert.equal(sentinel.start, bytes.length)
    assert.equal(sentinel.end, bytes.length)
    assert.equal(sentinel.text, '')
    assert.equal(runNative('lex', file).stdout, first.stdout)
  } finally {
    await rm(workspace, { recursive: true, force: true })
  }
})

test('reserved reviewed-task entries have no argv execution path', () => {
  ensureNativeBinary()
  const reserved = [
    ['task-request', ['config.json', 'request.json', 'sandbox', 'bundle.json', 'review.json']],
    ['approval-authority', ['socket', 'state', 'policy.json']],
    ['task-run', ['bundle.json', 'socket', 'sandbox']],
  ]
  for (const [verb, entries] of reserved) {
    const invoked = runNativeArgs([verb, ...entries])
    assert.equal(invoked.status, 64, `${verb} must stay undispatched`)
    assert.equal(invoked.stdout, '')
    assert.ok(invoked.stderr.startsWith('Usage: revia '), invoked.stderr.slice(0, 40))
    const documented = runNativeArgs(['help', verb])
    assert.equal(documented.status, 0, documented.stderr)
    assert.match(documented.stdout, /Reserved WP-313/)
    assert.match(documented.stdout, new RegExp(`^revia ${verb} `))
  }
})

function looksLikeDarwinDependencyHeader(line) {
  return line.trimEnd().endsWith(':')
}

function isDarwinDependencyHeader(line, binaryPath) {
  const normalizedLine = line.toLowerCase()
  const normalizedPath = binaryPath.toLowerCase()
  if (normalizedLine === `${normalizedPath}:`) return true
  const prefix = `${normalizedPath} (architecture `
  if (!normalizedLine.startsWith(prefix) || !normalizedLine.endsWith('):')) return false
  const architecture = normalizedLine.slice(prefix.length, -2)
  return architecture.length > 0 && !architecture.includes(')')
}

function ensureNativeConformanceBinary() {
  const decided = nativeBinaryState(NATIVE_CONFORMANCE_BINARY, NATIVE_ROOT)
  if (decided.state === 'fresh') return
  process.stderr.write(
    `revia build: rebuilding ${NATIVE_CONFORMANCE_BINARY} (${decided.reason})\n`,
  )
  cancelBuildInputTransaction(NATIVE_CONFORMANCE_BINARY)
  rmSync(NATIVE_CONFORMANCE_BINARY, { force: true })
  const transaction = beginBuildInputTransaction(NATIVE_CONFORMANCE_BINARY, NATIVE_ROOT)
  execFileSync('cargo', ['build', '--workspace', '--offline'], {
    cwd: NATIVE_ROOT,
    env: { ...process.env, CARGO_INCREMENTAL: '0' },
  })
  recordBuildInputFingerprint(NATIVE_CONFORMANCE_BINARY, NATIVE_ROOT, { transaction })
}

const NATIVE_RUN_TIMEOUT_MS = 120000
const NATIVE_RUN_ATTEMPTS = 3

function sleepMilliseconds(milliseconds) {
  Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, milliseconds)
}

// A child the host killed reports no exit status at all rather than a non-zero
// one, so `assert.equal(result.status, 0)` fails as `null !== 0` on a run that
// never reached the binary's own logic. The kill is intermittent, so retry it;
// when it persists, name the cause instead of the symptom.
function spawnWithStatus(command, arguments_, options = {}) {
  let lastSignal = null
  for (let attempt = 0; attempt < NATIVE_RUN_ATTEMPTS; attempt += 1) {
    if (attempt > 0) sleepMilliseconds(250)
    const result = spawnSync(command, arguments_, {
      encoding: 'utf8',
      timeout: NATIVE_RUN_TIMEOUT_MS,
      ...options,
    })
    if (result.status !== null) return result
    lastSignal = result.signal
  }
  throw new Error(
    `native binary produced no exit status after ${NATIVE_RUN_ATTEMPTS} attempts ` +
      `(signal ${lastSignal}) for ${command} ${arguments_.join(' ')}: a SIGKILL ` +
      'here is the host refusing the ad-hoc code signature, not a defect in the tree',
  )
}

function spawnNative(binaryPath, arguments_) {
  return spawnWithStatus(binaryPath, arguments_)
}

function runNative(command, file) {
  return spawnNative(NATIVE_BINARY, [command, file])
}

function runNativeArgs(arguments_) {
  return spawnNative(NATIVE_BINARY, arguments_)
}

function byteOffset(source, codeUnitOffset) {
  return Buffer.byteLength(source.slice(0, codeUnitOffset), 'utf8')
}

function normalizeDiagnostic(diagnostic) {
  return {
    byte_end: diagnostic.byte_end,
    byte_start: diagnostic.byte_start,
    code: diagnostic.code,
    column: diagnostic.column,
    end_column: diagnostic.end_column,
    end_line: diagnostic.end_line,
    line: diagnostic.line,
    phase: diagnostic.phase,
    rule: diagnostic.rule,
  }
}

function writeFixture(file, bytes) {
  mkdirSync(dirname(file), { recursive: true })
  writeFileSync(file, bytes)
  return file
}

function listFiles(directory, { skip = new Set() } = {}) {
  return readdirSync(directory).flatMap((entry) => {
    const file = join(directory, entry)
    if (skip.has(file)) return []
    if (statSync(file).isDirectory()) return listFiles(file, { skip })
    return [file]
  })
}

function printableStrings(bytes) {
  const strings = []
  let current = ''
  for (const byte of bytes) {
    if (byte >= 0x20 && byte <= 0x7e) {
      current += String.fromCharCode(byte)
      continue
    }
    if (current.length >= 4) strings.push(current)
    current = ''
  }
  if (current.length >= 4) strings.push(current)
  return strings.join('\n').split(sep).join('/')
}
