import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { readFile } from 'node:fs/promises'
import test from 'node:test'

import { runSource } from '../src/toolchain/demo-toolchain.js'
import {
  LANGUAGE_EDITION_CONTRACT,
  languageEdition,
} from '../src/toolchain/edition-contract.js'
import { parseExecutableGrammar } from '../src/toolchain/executable-grammar.js'
import { parseProgram } from '../src/toolchain/parser.js'

const fixture = JSON.parse(await readFile('test/fixtures/language-edition-hello.json', 'utf8'))
const hello = await readFile(fixture.source, 'utf8')
const digest = (value) => `sha256:${createHash('sha256').update(value).digest('hex')}`

test('the 0.1 header resolves to a distinct frozen parser edition', () => {
  assert.equal(LANGUAGE_EDITION_CONTRACT.schema, 're.language-edition-contract@0.1.0')
  assert.equal(languageEdition('0.1').grammar, fixture.grammar)
  assert.equal(languageEdition('0.2').grammar, 'compact-result-binding@0.2')
  assert.equal(languageEdition('1.0'), null)
  assert.deepEqual(languageEdition('0.1'), languageEdition('0.1'))
  const header = parseExecutableGrammar(hello)
  assert.equal(header.ok, true)
  assert.equal(languageEdition(header.value.version).grammar, fixture.grammar)
  assert.equal(languageEdition(header.value.version).header, 're 0.1 compact')
})

test('a pinned 0.1 program keeps its exact parse and execution meaning', async () => {
  assert.equal(digest(hello), fixture.source_sha256)
  const parsed = parseProgram(hello, { file: fixture.source })
  assert.equal(parsed.ok, true)
  assert.equal(parsed.value.version, '0.1')
  assert.equal(digest(JSON.stringify(parsed)), fixture.parse_sha256)
  const executed = await runSource(hello, { file: fixture.source })
  assert.equal(executed.programStdout, fixture.expected_stdout)
  assert.deepEqual(executed.outcome, {
    kind: 'process-status', status: { code: fixture.expected_exit_code },
  })
})

test('later syntax cannot be smuggled into a 0.1 header', () => {
  const rebound = hello.replace('ok(_)', 'ok(%printed_result)')
  const rejected = parseProgram(rebound, { file: 'rebound-0.1.re' })
  assert.equal(rejected.ok, false)
  assert.equal(rejected.diagnostics[0].code, 'unexpected-token')
  assert.equal(rejected.diagnostics[0].expected, '_')
})

test('unimplemented language editions and the separate module surface stay distinct', () => {
  for (const version of ['1.0', '9.9']) {
    const result = parseProgram(hello.replace('re 0.1 compact', `re ${version} compact`))
    assert.equal(result.ok, false)
    assert.equal(result.diagnostics[0].code, 'unsupported-language-version')
    assert.equal(result.diagnostics[0].phase, 'header')
  }
  assert.equal(fixture.module_surface.header, 're 1.0 compact')
  assert.equal(fixture.module_surface.relationship, 'separate-surface-not-a-language-edition')
})
