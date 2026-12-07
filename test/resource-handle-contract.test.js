import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import test from 'node:test'

import { lowerConcurrency } from '../src/toolchain/concurrency-contract.js'

const corpus = JSON.parse(await readFile('test/fixtures/resource-handle-corpus.json', 'utf8'))

export function baseContract() {
  return {
    kind: 'par',
    region: {
      branches: [
        {
          effects: [{
            after: [], cancellation: 'cooperative', footprint: [{
              handle: 'child_handle', mode: 'read', resource: {
                domain_digest: `sha256:${'a'.repeat(64)}`,
                segments: [{ canonical_hex: 'aa', type_digest: `sha256:${'b'.repeat(64)}` }],
              },
            }], id: 'work', operation_digest: `sha256:${'c'.repeat(64)}`,
          }],
          id: 'owner', output_type: 'unit',
        },
        {
          effects: [{
            after: [], cancellation: 'cooperative', footprint: [{
              handle: 'borrowed_handle', mode: 'read', resource: {
                domain_digest: `sha256:${'a'.repeat(64)}`,
                segments: [{ canonical_hex: 'bb', type_digest: `sha256:${'b'.repeat(64)}` }],
              },
            }], id: 'borrow', operation_digest: `sha256:${'c'.repeat(64)}`,
          }],
          id: 'sibling', output_type: 'unit',
        },
      ],
      cancel_reason_type: { arguments: [], declaration_digest: `sha256:${'d'.repeat(64)}`, kind: 'declared' },
      deadline: null,
      handles: [
        {
          closed_by: 'owner', escapes: false, id: 'child_handle', owner: 'owner', used_by: ['owner'],
        },
        {
          closed_by: null, escapes: false, id: 'borrowed_handle', owner: 'parent', used_by: ['sibling'],
        },
      ],
      id: 'runtime',
      join_type: { arguments: [], declaration_digest: `sha256:${'e'.repeat(64)}`, kind: 'declared' },
      task_outcome_digest: `sha256:${'f'.repeat(64)}`,
    },
    schema: 're.concurrency-contract@0.1.0',
  }
}

test('the checked-in handle corpus accepts owner close and parent borrowing', () => {
  const valid = corpus.cases.find(({ id }) => id === 'owner-close-and-borrow')
  assert.ok(valid)
  assert.deepEqual(valid.input, baseContract())
  for (const item of corpus.cases.filter(({ expected }) => expected.ok === true)) {
    assert.equal(lowerConcurrency(item.input).ok, true, item.id)
  }
})

test('escapes and cross-scope handle uses name handle, owner region, and use site', () => {
  for (const item of corpus.cases.filter(({ expected }) => expected.ok !== true)) {
    const result = lowerConcurrency(item.input)
    assert.equal(result.ok, false, item.id)
    assert.equal(result.diagnostics[0].code, item.expected.code, item.id)
    for (const [field, expected] of Object.entries(item.expected.details)) {
      assert.deepEqual(result.diagnostics[0][field], expected, `${item.id}:${field}`)
    }
  }
})
