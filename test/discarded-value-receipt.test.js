import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { readFile } from 'node:fs/promises'
import test from 'node:test'

import { checkSource } from '../src/toolchain/demo-toolchain.js'
import { collectDiscardedValues } from '../src/toolchain/discarded-values.js'

const CLI = new URL('../src/cli/re.js', import.meta.url).pathname

test('opt-in check receipt names wildcard result payloads without changing defaults', async () => {
  const source = await readFile('examples/agent-args-policy.re', 'utf8')
  const checked = checkSource(source, { includeDiscardedValues: true })
  assert.equal(checked.ok, true)
  assert.deepEqual(checked.discarded_values, [
    {
      binding: '%arguments', branch: 'ok', carried: false,
      line: 11, statement: 2, value_type: 'list<text.utf8>',
    },
    {
      binding: '%arguments', branch: 'err', carried: false,
      line: 11, statement: 2, value_type: 'process.args_error',
    },
  ])
  assert.equal(checkSource(source).discarded_values, undefined)
  const ordinary = spawnSync(process.execPath, [CLI, 'check', '--format', 'json', 'examples/agent-args-policy.re'], { encoding: 'utf8' })
  assert.equal(ordinary.status, 0, ordinary.stderr)
  assert.equal(JSON.parse(ordinary.stdout).schema, 're.check-result@0.1.0')
  assert.equal(JSON.parse(ordinary.stdout).discarded_values, undefined)
  const receipt = spawnSync(process.execPath, [CLI, 'check', '--format', 'json', '--discarded-values', 'examples/agent-args-policy.re'], { encoding: 'utf8' })
  assert.equal(receipt.status, 0, receipt.stderr)
  const body = JSON.parse(receipt.stdout)
  assert.equal(body.schema, 're.check-result@0.2.0')
  assert.equal(body.ok, true)
  assert.deepEqual(body.discarded_values, checked.discarded_values)
})

test('plain responses disclose only ok and explicit 0.2 bindings are not discarded', () => {
  assert.deepEqual(collectDiscardedValues({ functions: [{
    statements: [
      {
        binding: '%report', kind: 'let', uid: 'producer',
        value: { returnType: 'number.i64' },
      },
      {
        kind: 'return', location: { line: 6 },
        value: {
          input: { producer: 'producer' },
          branches: [
            { variant: 'ok', binding: undefined },
            { variant: 'err', binding: undefined },
          ],
        },
      },
    ],
  }] }), [{
    binding: '%report', branch: 'ok', carried: false,
    line: 6, statement: 2, value_type: 'number.i64',
  }])
  const bound = checkSource(`re 0.2 compact
unit @echo
cap @input: fs.read@0.1.0
cap @stdout: process.stdout@0.1.0
fn @main() -> process.status {
  %contents = @input.read_file("in.txt")
  return match %contents {
    ok(%text) => @stdout.write(%text)
    err(_) => process.exit(1)
  }
}
`, { includeDiscardedValues: true })
  assert.equal(bound.ok, true, JSON.stringify(bound.diagnostics))
  assert.deepEqual(bound.discarded_values, [{
    binding: '%contents', branch: 'err', carried: false,
    line: 7, statement: 2, value_type: 'fs.read_error',
  }])
})
