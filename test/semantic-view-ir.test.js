import assert from 'node:assert/strict'
import test from 'node:test'

import { buildSemanticViewIR } from '../src/toolchain/semantic-view-ir.js'
import { buildFactLedger } from '../src/toolchain/fact-ledger.js'

const digest = (letter) => `sha256:${letter.repeat(64)}`

const project = {
  graph_revision: digest('a'),
  modules: [{
    name: 'api',
    source_sha256: digest('b'),
    surface: { capabilities: [], errors: [] },
  }],
}

test('semantic view IR derives one fact identity across locales', () => {
  const chinese = buildSemanticViewIR(project, { locale: 'zh-CN' })
  const english = buildSemanticViewIR(project, { locale: 'en-US' })
  assert.equal(chinese.ok, true)
  assert.equal(english.ok, true)
  assert.equal(chinese.value.schema, 're.semantic-view-ir@0.2.0')
  assert.equal(chinese.value.semantic_fact_digest, english.value.semantic_fact_digest)
  assert.deepEqual(
    chinese.value.facts.map(({ fact_id }) => fact_id),
    english.value.facts.map(({ fact_id }) => fact_id),
  )
  assert.notEqual(chinese.value.locale, english.value.locale)
  assert.match(chinese.value.semantic_fact_digest, /^sha256:[0-9a-f]{64}$/u)
})

test('semantic view rejects unsupported locale and keeps ledger evidence', () => {
  assert.equal(buildSemanticViewIR(project, { locale: 'fr-FR' }).ok, false)
  const ledger = buildFactLedger(project)
  const view = buildSemanticViewIR(project)
  assert.equal(view.value.facts.length, ledger.value.facts.length)
  assert.ok(view.value.facts.every((fact) => fact.graph_revision === project.graph_revision))
})

test('a view that cannot reach facts says whose refusal it is relaying', () => {
  const refused = buildSemanticViewIR({ graph_revision: 'not-a-digest', modules: [] })
  assert.equal(refused.ok, false)
  assert.equal(refused.diagnostics.length, 1)
  assert.deepEqual(Object.keys(refused.diagnostics[0]), ['code'])
  // The ledger refuses this project, and the view relays that name rather
  // than folding every failure into its own fallback.
  const ledger = buildFactLedger({ graph_revision: 'not-a-digest', modules: [] })
  assert.equal(ledger.ok, false)
  assert.equal(refused.diagnostics[0].code, ledger.diagnostics[0].code)
  assert.notEqual(refused.diagnostics[0].code, 'invalid-semantic-view')
  // The control: the same shape with a revision the ledger accepts projects,
  // so the refusal above is the revision and not the fixture.
  assert.equal(buildSemanticViewIR(project).ok, true)
})

test('an unsupported locale names the value it refused and projects nothing', () => {
  for (const locale of ['fr-FR', '', null, 7]) {
    const refused = buildSemanticViewIR(project, { locale })
    assert.equal(refused.ok, false)
    assert.equal(refused.value, undefined)
    assert.equal(refused.diagnostics.length, 1)
    assert.deepEqual(Object.keys(refused.diagnostics[0]).sort(), ['code', 'locale'])
    assert.equal(refused.diagnostics[0].code, 'unsupported-semantic-view-locale')
    assert.deepEqual(refused.diagnostics[0].locale, locale)
  }
  // Both supported locales project, so the loop above is refusing the locale
  // rather than this fixture.
  for (const locale of ['zh-CN', 'en-US']) {
    assert.equal(buildSemanticViewIR(project, { locale }).ok, true)
  }
})
