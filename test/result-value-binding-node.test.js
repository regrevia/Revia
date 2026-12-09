import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import test from 'node:test'

import {
  buildSource,
  checkSource,
  runSource,
} from '../src/toolchain/demo-toolchain.js'
import { parseExecutableSource } from '../src/toolchain/executable-source.js'
import { parseProgram } from '../src/toolchain/parser.js'
import { SchemaRegistry } from '../src/host/schema-registry.js'

const CONFORMANCE = JSON.parse(await readFile('test/fixtures/result-binding-echo.json', 'utf8'))
const SOURCE = await readFile(CONFORMANCE.source, 'utf8')

async function fixture(context) {
  const root = await mkdtemp(join(tmpdir(), 'revia-node-result-binding-'))
  context.after(() => rm(root, { recursive: true, force: true }))
  await writeFile(join(root, 'in.txt'), 'hello-value\n')
  return root
}

test('Node 0.2 binds a result payload and evaluates it in a branch', async (context) => {
  const root = await fixture(context)
  const parsed = parseProgram(SOURCE)
  assert.equal(parsed.ok, true)
  assert.equal(parsed.value.version, '0.2')
  assert.equal(parsed.value.functions[0].statements[1].value.branches[0].binding, '%text')
  const checked = checkSource(SOURCE)
  assert.equal(checked.ok, true, JSON.stringify(checked.diagnostics))
  const result = await runSource(SOURCE, { fileSandboxRoot: root })
  assert.equal(result.outcome.kind, 'process-status')
  assert.equal(result.outcome.status.code, 0)
  assert.equal(result.programStdout, 'hello-value\n')
})

test('Node build stub preserves the same result-binding execution', async (context) => {
  const root = await fixture(context)
  const built = buildSource(SOURCE)
  assert.equal(built.ok, true, JSON.stringify(built.diagnostics))
  for (const file of built.value.files) {
    await writeFile(join(root, file.path), file.content)
  }
  const result = spawnSync(process.execPath, ['run.mjs'], { cwd: root, encoding: 'utf8' })
  assert.equal(result.status, 0, result.stderr)
  assert.equal(result.stdout, 'hello-value\n')
})

test('Node binding type, scope, reserved alias, and legacy rules fail closed', async (context) => {
  const root = await fixture(context)
  const typed = SOURCE.replace('ok(%text) => @stdout.write(%text)', 'ok(_) => process.exit(0)')
    .replace('err(_) => process.exit(1)', 'err(%error) => @stdout.write(%error)')
  const wrongType = checkSource(typed)
  assert.equal(wrongType.ok, false)
  assert.ok(wrongType.diagnostics.some(({ code }) => code === 'result-binding-type-mismatch'))

  const scoped = checkSource(SOURCE.replace('err(_) => process.exit(1)', 'err(_) => @stdout.write(%text)'))
  assert.equal(scoped.ok, false)
  assert.ok(scoped.diagnostics.some(({ code }) => code === 'unknown-edge-endpoint'))

  const reserved = checkSource(SOURCE.replace('%text', '%uaaaaaa'))
  assert.equal(reserved.ok, false)
  assert.ok(reserved.diagnostics.some(({ code }) => code === 'reserved-canonical-label'))

  const legacy = parseProgram(SOURCE.replace('re 0.2 compact', 're 0.1 compact'))
  assert.equal(legacy.ok, false)
  assert.equal(legacy.diagnostics[0].code, 'unexpected-token')
  assert.equal(legacy.diagnostics[0].expected, '_')
  assert.ok(root)
})

test('the availability status distinguishes the bounded route A delivery from history', async () => {
  const availability = await readFile('docs/work-packages/availability.md', 'utf8')
  const status = availability.split('## 1. What "available" means on this page')[0]
  assert.ok(status.includes('bounded `re 0.2 compact` route A slice is now\nimplemented and measured in both toolchains'))
  assert.ok(status.includes('[result-value-binding.md](../result-value-binding.md)'))
  assert.ok(status.includes('original scheduling decision and route B are retained below as\nhistory'))
  assert.ok(status.includes('does\nnot imply a general pattern system, full Node/bytecode/AOT parity, or Stable V1.0'))
})

test('legacy 0.1 does not acquire the 0.2 stdout status lowering', () => {
  const legacy = SOURCE
    .replace('re 0.2 compact', 're 0.1 compact')
    .replace('ok(%text) => @stdout.write(%text)', 'ok(_) => @stdout.write("legacy\\n")')
  const checked = checkSource(legacy)
  assert.equal(checked.ok, false)
  assert.ok(checked.diagnostics.some(({ code }) => code === 'invalid-return-operation'))
})

test('shared refusal corpus produces the same native diagnostic codes', async () => {
  const corpus = JSON.parse(await readFile('test/fixtures/result-binding-refusals.json', 'utf8'))
  for (const item of corpus.cases) {
    const registry = item.registry === null || item.registry === undefined
      ? undefined
      : SchemaRegistry.load(item.registry.definitions).value
    const result = checkSource(item.source, { registry })
    assert.equal(result.ok, false, item.id)
    assert.ok(result.diagnostics.some(({ code }) => code === item.expected_code), `${item.id}:${JSON.stringify(result.diagnostics)}`)
  }
})

test('wrong-scope documentation retains the actual diagnostic code from both toolchains', async () => {
  const source = SOURCE.replace('err(_) => process.exit(1)', 'err(_) => @stdout.write(%text)')
  const observed = checkSource(source)
  assert.equal(observed.ok, false)
  assert.ok(observed.diagnostics.some(({ code }) => code === 'unknown-edge-endpoint'), JSON.stringify(observed.diagnostics))
  const corpus = JSON.parse(await readFile('test/fixtures/result-binding-refusals.json', 'utf8'))
  const wrongScope = corpus.cases.find(({ id }) => id === 'wrong-scope')
  assert.equal(wrongScope.expected_code, 'unknown-edge-endpoint')
  const documentation = await readFile('docs/result-value-binding.md', 'utf8')
  assert.ok(documentation.includes('`unknown-edge-endpoint`'), 'the actual scope diagnostic must remain documented')
  assert.equal(documentation.includes('unknown-value-endpoint'), false)
})

test('Node canonical 0.2 preserves binding and executes identically', async (context) => {
  const root = await fixture(context)
  const built = buildSource(SOURCE)
  const canonical = built.value.files.find(({ path }) => path === 'program.re').content
  assert.equal(canonical, await readFile(CONFORMANCE.canonical, 'utf8'))
  assert.ok(canonical.startsWith('re 0.2 canonical\n'))
  assert.ok(canonical.includes('ok(%text)'))
  const releaseLock = JSON.parse(built.value.files.find(({ path }) => path === 'release-lock.json').content)
  assert.equal(releaseLock.language.canonical_schema, 're.canonical@0.2.0')
  const parsed = parseExecutableSource(canonical)
  assert.equal(parsed.ok, true, JSON.stringify(parsed.diagnostics))
  assert.equal(parsed.value.version, '0.2')
  const result = await runSource(canonical, { fileSandboxRoot: root })
  assert.equal(result.outcome.status.code, 0)
  assert.equal(result.programStdout, 'hello-value\n')
})
