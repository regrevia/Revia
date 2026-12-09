import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { readFileSync } from 'node:fs'
import test from 'node:test'
import { fileURLToPath } from 'node:url'

import {
  EVIDENCE_SCHEMA,
  replayCorpus,
} from '../scripts/report-declared-capability-evidence.mjs'
import { releaseBinaryState, releaseBinarySkipReason } from './release-binary-state.js'

const repositoryRoot = fileURLToPath(new URL('../', import.meta.url))
const corpus = JSON.parse(readFileSync('test/fixtures/declared-capability-execution-corpus.json', 'utf8'))

test('the native driver executes both the granted and missing-policy boundary', {
  skip: releaseBinaryState(repositoryRoot).state === 'fresh'
    ? false
    : releaseBinarySkipReason(releaseBinaryState(repositoryRoot)),
  timeout: 30_000,
}, () => {
  const native = releaseBinaryState(repositoryRoot)
  const selected = { ...corpus, cases: [corpus.cases[0], corpus.cases[2]] }
  const result = replayCorpus(selected, { executable: native.binary })
  assert.equal(result.matched, true)
  assert.equal(result.cases.length, 2)
  assert.equal(result.cases[0].actual.exit_code, 0)
  assert.equal(result.cases[1].actual.exit_code, 65)
})

test('the preserved report binds all native CLI cases to fixture bytes and source identity', () => {
  const report = JSON.parse(readFileSync(new URL('../docs/evidence/declared-capability-execution-22508e9.json', import.meta.url), 'utf8'))
  assert.equal(report.schema, EVIDENCE_SCHEMA)
  assert.equal(report.status, 'measured')
  assert.equal(report.matched, true)
  assert.equal(report.target, 'darwin-arm64')
  assert.equal(report.source_revision, '22508e9dd21c41b96abfdbb687c8ef42db3452c0')
  assert.match(report.measurement.native_executable_sha256, /^[0-9a-f]{64}$/u)
  assert.equal(report.measurement.build_input_state, 'build-input-matches')
  assert.equal(report.measurement.corpus_sha256,
    createHash('sha256').update(readFileSync('test/fixtures/declared-capability-execution-corpus.json')).digest('hex'))
  assert.equal(report.cases.length, corpus.cases.length)
  assert.equal(new Set(report.cases.map(({ id }) => id)).size, corpus.cases.length)
  for (const [index, entry] of corpus.cases.entries()) {
    const actual = report.cases[index]
    assert.equal(actual.id, entry.id)
    assert.equal(actual.matched, true)
    assert.equal(actual.actual.exit_code, entry.expected.exit)
    assert.equal(actual.input.program_sha256,
      createHash('sha256').update(entry.program).digest('hex'))
    assert.equal(actual.input.registry_sha256,
      createHash('sha256').update(JSON.stringify(entry.registry)).digest('hex'))
    assert.deepEqual(actual.input.policy, entry.policy === null
      ? null
      : { sha256: createHash('sha256').update(typeof entry.policy === 'string' ? entry.policy : JSON.stringify(entry.policy)).digest('hex') })
    if (entry.expected.schema !== '') {
      assert.equal(JSON.parse(actual.actual[entry.expected.channel]).schema, entry.expected.schema)
    }
    const produced = actual.actual[entry.expected.channel]
    for (const fragment of entry.expected.contains) assert.ok(produced.includes(fragment))
    const ignored = entry.expected.channel === 'stdout' ? actual.actual.stderr : actual.actual.stdout
    assert.equal(ignored.includes('native-host-capability-policy-invalid'), false)
    if (entry.expected.silent !== null) assert.equal(actual.actual[entry.expected.silent].trim(),'')
  }
  assert.equal(JSON.stringify(report).includes('/Users/'), false)
  const description = readFileSync(new URL('../docs/work-packages/declared-capability-execution.md', import.meta.url), 'utf8')
  for (const value of [report.source_revision, report.measurement.corpus_sha256, report.measurement.native_executable_sha256]) {
    assert.ok(description.includes(value))
  }
  assert.equal(report.cases.filter(({ actual: { exit_code } }) => exit_code === 0).length, 2)
  assert.equal(report.cases.filter(({ actual: { exit_code } }) => exit_code === 65).length, 12)
  assert.ok(description.includes('**14 of 14 expected outcomes matched**'))
  assert.ok(description.includes('**two** `0`, **twelve** `65`'))
})


test('the reporter replays the real positive and absent-policy CLI boundaries', () => {
  const selected = { ...corpus, cases: [corpus.cases[0], corpus.cases[2]] }
  assert.equal(selected.cases[0].id, 'granted-concat-runs')
  assert.equal(selected.cases[1].id, 'policy-absent')
  const calls = []
  const result = replayCorpus(selected, {
    executable: 'revia',
    execute(executable, args, options) {
      calls.push({ executable, args, options })
      const entry = selected.cases[calls.length - 1]
      assert.equal(args.includes('--capability-policy'), entry.policy !== null)
      if (selected.cases[calls.length - 1].id === 'policy-absent') {
        return {
          status: 65,
          stdout: '',
          stderr: JSON.stringify({ schema: 're.native-host-execution-result@0.1.0', diagnostics: [{ code: 'native-host-capability-policy-missing' }] }),
        }
      }
      return {
        status: 0,
        stdout: JSON.stringify({ schema: 're.native-host-execution-result@0.1.0', ok: true, code: 0 }),
        stderr: '',
      }
    },
  })
  assert.equal(result.matched, true)
  assert.equal(calls.length, 2)
  assert.deepEqual(calls[0].args, ['execute', '--schema-registry', 'registry.json', '--capability-policy', 'policy.json', 'program.re', corpus.input_digest])
  assert.ok(calls[1].options.cwd && typeof calls[1].options.cwd === 'string')
  assert.equal(result.cases[1].actual.invocation_count, null)
  assert.match(result.cases[0].input.registry_sha256, /^[0-9a-f]{64}$/u)
  assert.match(result.cases[0].input.program_sha256, /^[0-9a-f]{64}$/u)
  assert.equal(result.cases[0].actual.stdout.includes('<case>'), false)
})

test('the reporter rejects status or result-document mismatches and empty corpora', () => {
  const selected = { ...corpus, cases: corpus.cases.slice(0, 1) }
  const wrongExit = replayCorpus(selected, {
    executable: 'revia',
    execute: () => ({ status: 65, stdout: '{"schema":"re.native-host-execution-result@0.1.0","ok":true,"code":0}', stderr: '' }),
  })
  assert.equal(wrongExit.cases[0].exit_code, false)
  assert.equal(wrongExit.matched, false)
  const arbitraryText = replayCorpus(selected, {
    executable: 'revia',
    execute: () => ({ status: 0, stdout: 're.native-host-execution-result@0.1.0 "ok":true "code":0', stderr: '' }),
  })
  assert.equal(arbitraryText.cases[0].schema, false)
  assert.equal(arbitraryText.matched, false)
  assert.throws(() => replayCorpus({ ...corpus, cases: [] }, {}), /empty corpus/u)
})
