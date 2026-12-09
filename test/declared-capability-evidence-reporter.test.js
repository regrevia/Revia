import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import test from 'node:test'

import { replayCorpus } from '../scripts/report-declared-capability-evidence.mjs'

const corpus = JSON.parse(readFileSync('test/fixtures/declared-capability-execution-corpus.json', 'utf8'))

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
