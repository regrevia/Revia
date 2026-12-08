import assert from 'node:assert/strict'
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { demoSchemaDefinitions } from '../src/host/demo-schema.js'
import { SchemaRegistry } from '../src/host/schema-registry.js'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { spawnSync } from 'node:child_process'
import test from 'node:test'

import { checkSource } from '../src/toolchain/demo-toolchain.js'
import {
  SOURCE_DIAGNOSTIC_REPAIR_SCHEMA,
  SOURCE_EXPLANATION_SCHEMA,
  enrichSourceDiagnostics,
  explainSourceCode,
} from '../src/toolchain/diagnostic-guidance.js'

const HELLO = await readFile(new URL('../examples/hello.re', import.meta.url), 'utf8')
const ROOT = new URL('../', import.meta.url).pathname
const BOUND = await readFile(new URL('../test/fixtures/result-binding-echo.re', import.meta.url), 'utf8')

function applyRepair(source, diagnostic) {
  const { byte_start: start, byte_end: end, replacement } = diagnostic.repair
  const bytes = Buffer.from(source)
  return Buffer.concat([
    bytes.subarray(0, start),
    Buffer.from(replacement),
    bytes.subarray(end),
  ]).toString('utf8')
}

for (const [name, source, expected] of [
  ['wrong version', BOUND.replace('re 0.2 compact', 're 0.3 compact'), '0.2'],
  ['missing cap', HELLO.replace('cap @stdout: process.stdout@0.1.0\n\n', ''), null],
  ['missing schema revision', HELLO.replace('process.stdout@0.1.0', 'process.stdout@9.9.9'), 'process.stdout@0.1.0'],
]) {
  test(`a unique ${name} repair can be applied without parsing prose`, () => {
    const rejected = checkSource(source, { diagnosticGuidance: true })
    assert.equal(rejected.ok, false)
    const [diagnostic] = rejected.diagnostics
    assert.equal(diagnostic.schema, SOURCE_DIAGNOSTIC_REPAIR_SCHEMA)
    assert.equal(diagnostic.repair.applicability, 'machine-applicable')
    assert.equal(diagnostic.repair.action, 'replace')
    if (name === 'missing cap') {
      assert.equal(diagnostic.lexeme, '@stdout')
      assert.equal(diagnostic.byte_end - diagnostic.byte_start, 7)
      assert.notEqual(diagnostic.byte_start, diagnostic.repair.byte_start)
    }
    for (const field of [
      'code', 'severity', 'phase', 'rule', 'file', 'lexeme',
      'byte_start', 'byte_end', 'line', 'column', 'end_line', 'end_column',
    ]) {
      assert.ok(Object.hasOwn(diagnostic, field), `${name}: missing ${field}`)
    }
    if (expected !== null) assert.equal(diagnostic.repair.replacement, expected)
    const repaired = applyRepair(source, diagnostic)
    const accepted = checkSource(repaired)
    assert.equal(accepted.ok, true, JSON.stringify(accepted.diagnostics))
  })
}

test('default diagnostic bytes and schema stay on the existing contract', () => {
  const source = HELLO.replace('re 0.1 compact', 're 0.3 compact')
  const [diagnostic] = checkSource(source).diagnostics
  assert.equal(diagnostic.schema, 're.source-diagnostic@0.1.0')
  assert.equal(diagnostic.repair.applicability, undefined)
  assert.equal(diagnostic.explanation_code, undefined)
  assert.deepEqual(diagnostic.repair, { action: 'choose', expected: ['0.1', '0.2'] })
})

test('a multi-version unknown-version diagnostic stays a choice rather than a fabricated unique replacement', () => {
  const source = HELLO.replace('re 0.1 compact', 're 0.3 compact')
  const [diagnostic] = checkSource(source, { diagnosticGuidance: true }).diagnostics
  assert.equal(diagnostic.schema, 're.source-diagnostic@0.1.0')
  assert.equal(diagnostic.repair.applicability, 'inspect')
  assert.equal(diagnostic.repair.replacement, undefined)
  assert.deepEqual(diagnostic.repair.expected, ['0.1', '0.2'])
})

test('default missing-capability diagnostics keep their original fields', () => {
  const [diagnostic] = checkSource(HELLO.replace('cap @stdout: process.stdout@0.1.0\n\n', '')).diagnostics
  assert.deepEqual(diagnostic, {
    code: 'unknown-capability-instance',
    column: 14,
    file: '<input>',
    instance: '@stdout',
    line: 7,
  })
})

test('an ambiguous capability provider never invents a declaration', () => {
  const definitions = ['one', 'two'].map((identity) => ({
    identity,
    revision: '0.1.0',
    members: { write: {} },
  }))
  const [diagnostic] = enrichSourceDiagnostics(HELLO, [{
    code: 'unknown-capability-instance',
    instance: '@stdout',
    member: 'write',
    line: 7,
  }], {
    definitions,
    registry: { resolve: () => ({ ok: true }) },
    repairs: true,
  })
  assert.equal(diagnostic.schema, undefined)
  assert.equal(diagnostic.repair, undefined)
  assert.equal(diagnostic.explanation, undefined)
})

test('multiple revisions are not a unique schema-revision repair', () => {
  const [diagnostic] = enrichSourceDiagnostics(
    HELLO.replace('process.stdout@0.1.0', 'process.stdout@9.9.9'),
    [{ code: 'missing-schema-revision', line: 6, reference: 'process.stdout@9.9.9' }],
    {
      definitions: ['0.1.0', '0.2.0'].map((revision) => ({
        identity: 'process.stdout', revision, members: {},
      })),
      registry: { resolve: () => ({ ok: true }) },
      repairs: true,
    },
  )
  assert.equal(diagnostic.repair, undefined)
  assert.equal(diagnostic.schema, undefined)
})

test('custom registry authority drives machine repairs instead of the default schema', () => {
  const strings = {
    identity: 'revia.strings', revision: '0.1.0',
    members: {
      scalar_count: {
        access: [], params: [{ name: 'value', primary: true, type: 'text.utf8' }],
        returns: 'number.i64',
      },
    },
  }
  const registry = SchemaRegistry.load([
    strings,
    ...demoSchemaDefinitions().filter(({ identity }) => identity === 'process.stdout'),
  ]).value
  assert.equal(registry.definitions()[0], registry.resolve('revia.strings@0.1.0').value)
  assert.ok(Object.isFrozen(registry.definitions()))
  const missing = `re 0.1 compact
unit @scalar
cap @output: process.stdout@0.1.0
fn @main() -> process.status {
  %number = @strings.scalar_count("abc")
  return match %number {
    ok(_) => process.exit(0)
    err(_) => process.exit(1)
  }
}
`
  const [repair] = checkSource(missing, {
    registry,
    diagnosticGuidance: { explain: true, repairs: true },
  }).diagnostics
  assert.equal(repair.code, 'unknown-capability-instance')
  assert.equal(repair.schema, SOURCE_DIAGNOSTIC_REPAIR_SCHEMA)
  assert.equal(repair.repair.applicability, 'machine-applicable')
  const applied = applyRepair(missing, repair)
  assert.ok(applied.includes('cap @strings: revia.strings@0.1.0\n\nfn @main'))
  const repairedResult = checkSource(applied, { registry })
  assert.equal(repairedResult.diagnostics.every(({ code }) => code !== 'unknown-capability-instance'), true)
  assert.equal(repairedResult.diagnostics.every(({ code }) => code !== 'missing-schema-revision'), true)
  assert.equal(repairedResult.diagnostics.some(({ code }) => code === 'unsupported-demo-operation'), true)

  const definitions = demoSchemaDefinitions()
  const custom = definitions.filter(({ identity }) => identity === 'process.stdout')
    .map((definition) => ({ ...definition, revision: '0.2.0' }))
  const customRegistry = SchemaRegistry.load(custom).value
  const wrongRevision = HELLO.replace('process.stdout@0.1.0', 'process.stdout@9.9.9')
  const [revision] = checkSource(wrongRevision, {
    registry: customRegistry,
    diagnosticGuidance: { explain: true, repairs: true },
  }).diagnostics
  assert.equal(revision.code, 'missing-schema-revision')
  assert.equal(revision.repair.replacement, 'process.stdout@0.2.0')
  const corrected = applyRepair(wrongRevision, revision)
  assert.ok(corrected.includes('process.stdout@0.2.0'))
  assert.equal(checkSource(corrected, { registry: customRegistry }).diagnostics.every(
    ({ code }) => code !== 'missing-schema-revision',
  ), true)
})

test('result binding explains the version gate and remains inspect-only', () => {
  const source = HELLO.replace('ok(_)', 'ok(%data)')
  const [diagnostic] = checkSource(source, { diagnosticGuidance: true }).diagnostics
  assert.equal(diagnostic.code, 'unexpected-token')
  assert.equal(diagnostic.expected, '_')
  assert.equal(diagnostic.repair.applicability, 'inspect')
  assert.equal(diagnostic.schema, 're.source-diagnostic@0.1.0')
  assert.equal(diagnostic.explanation_code, 'unexpected-token')
  assert.equal(diagnostic.explanation.schema, SOURCE_EXPLANATION_SCHEMA)
  assert.match(diagnostic.explanation.details, /bounded `re 0\.2 compact`/u)
  assert.match(diagnostic.explanation.details, /not a same-semantics repair/u)
  assert.match(diagnostic.explanation.details, /only `ok\(_\)` and `err\(_\)`/u)
  assert.deepEqual(diagnostic.explanation, explainSourceCode('unexpected-token'))
  assert.equal(explainSourceCode('not-a-catalogued-code'), null)
})

test('CLI opt-ins expose repairs and explanations without changing the default command', async (context) => {
  const directory = await mkdtemp(join(tmpdir(), 'revia-issue64-'))
  context.after(() => rm(directory, { recursive: true, force: true }))
  const file = join(directory, 'wrong.re')
  await writeFile(file, BOUND.replace('re 0.2 compact', 're 0.3 compact'))
  const root = ROOT
  const legacy = spawnSync(process.execPath, ['src/cli/re.js', 'check', '--format', 'json', file], {
    cwd: root, encoding: 'utf8',
  })
  assert.equal(legacy.status, 65)
  assert.equal(JSON.parse(legacy.stdout).diagnostics[0].schema, 're.source-diagnostic@0.1.0')

  const guided = spawnSync(process.execPath, [
    'src/cli/re.js', 'check', '--format', 'json', '--repairs', '--explain', file,
  ], { cwd: root, encoding: 'utf8' })
  assert.equal(guided.status, 65, guided.stderr)
  const diagnostic = JSON.parse(guided.stdout).diagnostics[0]
  assert.equal(diagnostic.schema, SOURCE_DIAGNOSTIC_REPAIR_SCHEMA)
  assert.equal(diagnostic.repair.applicability, 'machine-applicable')
  assert.equal(diagnostic.repair.replacement, '0.2')
  assert.equal(diagnostic.explanation_code, 'unsupported-language-version')
  await writeFile(file, applyRepair(
    BOUND.replace('re 0.2 compact', 're 0.3 compact'),
    diagnostic,
  ))
  const repaired = spawnSync(process.execPath, [
    'src/cli/re.js', 'check', '--format', 'json', file,
  ], { cwd: root, encoding: 'utf8' })
  assert.equal(repaired.status, 0, repaired.stderr)
  assert.equal(JSON.parse(repaired.stdout).ok, true)

  await writeFile(file, BOUND.replace('re 0.2 compact', 're 0.3 compact'))
  const onlyRepairs = spawnSync(process.execPath, [
    'src/cli/re.js', 'check', '--format', 'json', '--repairs', file,
  ], { cwd: root, encoding: 'utf8' })
  assert.equal(onlyRepairs.status, 65, onlyRepairs.stderr)
  const repairOnlyDiagnostic = JSON.parse(onlyRepairs.stdout).diagnostics[0]
  assert.equal(repairOnlyDiagnostic.repair.applicability, 'machine-applicable')
  assert.equal(repairOnlyDiagnostic.explanation_code, undefined)

  const binding = join(directory, 'binding.re')
  await writeFile(binding, HELLO.replace('ok(_)', 'ok(%data)'))
  const explanation = spawnSync(process.execPath, [
    'src/cli/re.js', 'check', '--format', 'json', '--explain', binding,
  ], { cwd: root, encoding: 'utf8' })
  assert.equal(explanation.status, 65, explanation.stderr)
  assert.match(explanation.stdout, /bounded `re 0\.2 compact`/u)
  assert.match(explanation.stdout, /"explanation_code":"unexpected-token"/u)
  assert.equal(JSON.parse(explanation.stdout).diagnostics[0].repair.applicability, 'inspect')

  const invalid = spawnSync(process.execPath, ['src/cli/re.js', 'check', '--repairs', file], {
    cwd: root, encoding: 'utf8',
  })
  assert.equal(invalid.status, 64)
})
