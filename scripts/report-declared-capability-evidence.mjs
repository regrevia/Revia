import { createHash } from 'node:crypto'
import { spawnSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { basename, dirname, join, resolve } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import assert from 'node:assert/strict'

import { releaseBinaryState, releaseBinarySkipReason } from '../test/release-binary-state.js'

export const EVIDENCE_SCHEMA = 'revia.declared-capability-evidence@0.1.0'
export const CORPUS_SCHEMA = 're.declared-capability-execution-corpus@0.1.0'
export const SUPPORTED_RESULT_SCHEMAS = new Set([
  're.native-graph-result@0.1.0',
  're.native-host-execution-result@0.1.0',
])

const sha256 = (bytes) => createHash('sha256').update(bytes).digest('hex')

function replayArguments(corpus, entry) {
  const args = ['execute', '--schema-registry', 'registry.json']
  if (entry.policy !== null) args.push('--capability-policy', 'policy.json')
  args.push('program.re', corpus.input_digest)
  return args
}

export function replayCorpus(corpus, {
  executable,
  execute = spawnSync,
} = {}) {
  assert.equal(corpus.schema, CORPUS_SCHEMA)
  assert.equal(corpus.version, '0.1.0')
  assert.match(corpus.input_digest, /^sha256:[0-9a-f]{64}$/u)
  assert.ok(Array.isArray(corpus.cases))
  assert.ok(corpus.cases.length > 0, 'an empty corpus cannot be sealed evidence')
  assert.equal(new Set(corpus.cases.map(({ id }) => id)).size, corpus.cases.length)
  const cases = []
  for (const entry of corpus.cases) {
    assert.match(entry.id, /^[a-z][a-z0-9-]+$/u, 'case id must remain a safe filename')
    assert.equal(typeof entry.catches, 'string')
    assert.ok(entry.catches.trim())
    assert.equal(typeof entry.program, 'string')
    assert.equal(typeof entry.registry, 'object')
    assert.ok(entry.registry !== null)
    assert.ok([null, 'stdout', 'stderr'].includes(entry.expected.silent))
    assert.ok(['stdout', 'stderr'].includes(entry.expected.channel))
    assert.ok(SUPPORTED_RESULT_SCHEMAS.has(entry.expected.schema) || entry.expected.schema === '')
    assert.ok(Array.isArray(entry.expected.contains))
    const root = mkdtempSync(join(tmpdir(), 'revia-declared-evidence-'))
    let child
    try {
      const program = Buffer.from(entry.program, 'utf8')
      const registry = Buffer.from(JSON.stringify(entry.registry), 'utf8')
      const policy = entry.policy === null
        ? null
        : Buffer.from(typeof entry.policy === 'string' ? entry.policy : JSON.stringify(entry.policy), 'utf8')
      writeFileSync(join(root, 'program.re'), program)
      writeFileSync(join(root, 'registry.json'), registry)
      if (policy !== null) writeFileSync(join(root, 'policy.json'), policy)
      const args = replayArguments(corpus, entry)
      child = execute(executable, args, {
        cwd: root,
        encoding: 'utf8',
        timeout: 15_000,
        maxBuffer: 4 * 1024 * 1024,
      })
    } catch (error) {
      child = { status: null, stdout: '', stderr: '', error }
    }
    const outputs = Object.fromEntries(['stdout', 'stderr'].map((key) => {
      let text = String(child[key] ?? '')
      text = text.replaceAll(root, '<case>')
      text = text.replaceAll(root.replaceAll('\\', '\\\\'), '<case>')
      return [key, text]
    }))
    const expected = entry.expected
    const produced = outputs[expected.channel]
    const ignored = outputs[expected.channel === 'stdout' ? 'stderr' : 'stdout']
    let resultObject = null
    let shapeMatches = expected.schema === ''
    if (expected.schema !== '') {
      try {
        resultObject = JSON.parse(produced)
        shapeMatches = resultObject.schema === expected.schema
      } catch {
        // A fragment inside arbitrary text cannot stand in for a result document.
      }
    }
    const checks = {
      exit_code: child.status === expected.exit,
      schema: shapeMatches,
      fragments: expected.contains.every((fragment) => produced.includes(fragment)),
      other_channel_policy_error_absent: !ignored.includes('native-host-capability-policy-invalid'),
      silent_channel: expected.silent === null || outputs[expected.silent].trim() === '',
    }
    const record = {
      id: entry.id,
      catches: entry.catches,
      input: {
        registry_sha256: sha256(readFileSync(join(root, 'registry.json'))),
        program_sha256: sha256(readFileSync(join(root, 'program.re'))),
        policy: entry.policy === null ? null : { sha256: sha256(readFileSync(join(root, 'policy.json'))) },
        command: [basename(executable), ...replayArguments(corpus, entry)],
      },
      actual: {
        exit_code: child.status,
        stdout: outputs.stdout,
        stderr: outputs.stderr,
        ...(child.error === undefined ? {} : { execution_error: String(child.error.code ?? 'execution-failed') }),
        ...(resultObject === null ? {} : { invocation_count: Array.isArray(resultObject.invocations) ? resultObject.invocations.length : null }),
      },
      ...checks,
      matched: Object.values(checks).every(Boolean),
    }
    cases.push(record)
    try {
      const relative = root.slice(tmpdir().length + 1)
      assert.ok(relative.startsWith('revia-declared-evidence-'), 'refusing to remove an unrelated directory')
      rmSync(root, { recursive: true, force: true })
    } catch (error) {
      record.matched = false
      record.cleanup = 'failed'
      record.cleanup_error = error.code ?? 'unknown'
    }
  }
  return {
    cases,
    matched: cases.every(({ matched }) => matched),
  }
}

function git(root, args) {
  const result = spawnSync('git', args, {
    cwd: root,
    encoding: 'utf8',
    timeout: 10_000,
    env: { ...process.env, GIT_CONFIG_COUNT: '0' },
  })
  assert.equal(result.status, 0, 'source revision and worktree state are required')
  return result.stdout.trim()
}

export function measureEvidence(root, outputPath) {
  assert.equal(typeof outputPath, 'string')
  assert.ok(outputPath, 'evidence output path is required')
  const sourceRevision = git(root, ['rev-parse', 'HEAD'])
  assert.match(sourceRevision, /^[0-9a-f]{40}$/u)
  const tracked = git(root, ['status', '--porcelain', '--untracked-files=no'])
  assert.equal(tracked, '', 'tracked source must be committed before it can be sealed evidence')
  const binary = releaseBinaryState(root)
  assert.equal(binary.state, 'fresh', releaseBinarySkipReason(binary))
  const binaryBytes = readFileSync(binary.binary)
  const corpusPath = join(root, 'test', 'fixtures', 'declared-capability-execution-corpus.json')
  const corpusBytes = readFileSync(corpusPath)
  const corpus = JSON.parse(corpusBytes.toString('utf8'))
  const actual = replayCorpus(corpus, { executable: binary.binary })
  const report = {
    schema: EVIDENCE_SCHEMA,
    version: '0.1.0',
    status: actual.matched ? 'measured' : 'fault-observed',
    source_revision: actual.matched ? sourceRevision : null,
    target: `${process.platform}-${process.arch}`,
    measurement: {
      executable: 'native-target-release',
      source: 'declared-capability-execution-corpus.json',
      corpus_sha256: sha256(corpusBytes),
      native_executable_sha256: sha256(binaryBytes),
      input_digest: corpus.input_digest,
      build_input_state: binary.reason,
      invocation_values: false,
    },
    limits: [
      'CLI process exits, result documents, and invocation records only; value correctness remains at named adapter tests.',
      'A declaration is not an implementation or a grant. All three are required.',
      'This is not a Node execution claim, production readiness, stable V1.0, or cross-platform equivalence.',
    ],
    cases: actual.cases,
    matched: actual.matched,
  }
  const parent = dirname(outputPath)
  mkdirSync(parent, { recursive: true })
  writeFileSync(outputPath, `${JSON.stringify(report, null, 2)}\n`, { flag: 'wx' })
  assert.equal(actual.matched, true, 'corpus-execution-expectation-mismatch')
  return report
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  if (process.argv.length !== 3) {
    console.error('usage: node scripts/report-declared-capability-evidence.mjs OUTPUT.json')
    process.exitCode = 64
  } else {
    process.exitCode = 0
    try {
      const report = measureEvidence(dirname(dirname(fileURLToPath(import.meta.url))), resolve(process.argv[2]))
      console.log(JSON.stringify({ schema: report.schema, status: report.status, cases: report.cases.length, matched: report.matched, source_revision: report.source_revision }))
    } catch (error) {
      console.error(error.message)
      process.exitCode = 65
    }
  }
}
