import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import test from 'node:test'

import { lowerConcurrency } from '../src/toolchain/concurrency-contract.js'
import {
  executeSupervisedProject,
  supervisionContractDigest,
  validateSupervisionContract,
} from '../src/toolchain/supervision-contract.js'

const digest = (letter) => `sha256:${letter.repeat(64)}`

function project() {
  const lowered = lowerConcurrency({
    kind: 'par',
    region: {
      branches: ['worker', 'sibling'].map((id) => ({
        effects: [{
          after: [], cancellation: 'cooperative', footprint: [{
            handle: null, mode: 'read', resource: {
              domain_digest: digest('a'), segments: [{
                canonical_hex: Buffer.from(id).toString('hex'), type_digest: digest('b'),
              }],
            },
          }], id: 'run', operation_digest: digest('c'),
        }], id, output_type: 'unit',
      })),
      cancel_reason_type: { arguments: [], declaration_digest: digest('d'), kind: 'declared' },
      deadline: null, handles: [], id: 'runtime',
      join_type: { arguments: [], declaration_digest: digest('e'), kind: 'declared' },
      task_outcome_digest: digest('f'),
    },
    schema: 're.concurrency-contract@0.1.0',
  })
  assert.equal(lowered.ok, true)
  const revision = digest('a')
  return {
    graph_revision: revision,
    plan: lowered.plan,
    schema: 're.project-concurrency@0.1.0',
    tasks: ['worker', 'sibling'].map((branch) => {
      const task = { branch, graph_revision: revision, scope_path: ['runtime'] }
      return {
        ...task,
        mutable_aliases: [], resources: [{ alias: branch, key: branch, mode: 'read' }],
        task_id: `sha256:${createHash('sha256').update(JSON.stringify(task)).digest('hex')}`,
      }
    }),
  }
}

export function contract(overrides = {}) {
  return {
    children: project().tasks.map((task) => ({
      branch: task.branch,
      entry: 'run',
      graph_revision: task.graph_revision,
      module: `agent.${task.branch}`,
      restart: 'transient',
      scope_path: task.scope_path,
      task_id: task.task_id,
    })),
    graph_revision: digest('a'),
    restart: { max_restarts: 1, window_ms: 100 },
    schema: 're.supervision-contract@0.1.0',
    strategy: 'one_for_one',
    supervisor: 'agent.runtime.supervisor',
    ...overrides,
  }
}

function outcomes(worker) {
  return async ({ attempt, unit }) => {
    if (unit === 'worker') return worker(attempt)
    return { outcome: 'completed', value: { branch: 'sibling', step: 'finished' } }
  }
}

test('a failed child restarts alone while its sibling completes', async () => {
  const calls = []
  const result = await executeSupervisedProject(project(), contract(), {
    now: () => 10,
    perform: outcomes(async (attempt) => {
      calls.push(attempt)
      return attempt === 1
        ? { outcome: 'err', error: { code: 'worker-failed' } }
        : { outcome: 'completed', value: { branch: 'worker', attempt } }
    }),
  })
  assert.equal(result.ok, true, JSON.stringify(result))
  assert.deepEqual(calls, [1, 2])
  assert.equal(result.receipt.schema, 're.supervision-receipt@0.1.0')
  assert.equal(result.receipt.contract_digest, supervisionContractDigest(contract()))
  assert.equal(result.receipt.supervisor, 'agent.runtime.supervisor')
  assert.equal(result.receipt.strategy, 'one_for_one')
  const worker = result.receipt.units.find(({ unit }) => unit === 'worker')
  const sibling = result.receipt.units.find(({ unit }) => unit === 'sibling')
  assert.equal(worker.outcome, 'completed')
  assert.equal(worker.attempts, 2)
  assert.deepEqual(worker.failures, [{ attempt: 1, error: { code: 'worker-failed' } }])
  assert.equal(sibling.outcome, 'completed')
  assert.equal(sibling.attempts, 1)
  assert.equal(sibling.value.step, 'finished')
  assert.equal(result.receipt.units[0].module, 'agent.sibling')
  assert.equal(validateSupervisionContract(project(), contract()).ok, true)
})

test('a restart beyond its finite bound fails closed without cancelling siblings', async () => {
  let siblings = 0
  const result = await executeSupervisedProject(project(), contract(), {
    now: () => 10,
    perform: outcomes(async () => ({ outcome: 'err', error: { code: 'still-failing' } })),
  })
  assert.equal(result.ok, false)
  assert.equal(result.diagnostics[0].code, 'supervision-restart-limit-exceeded')
  assert.equal(result.diagnostics[0].unit, 'worker')
  assert.equal(result.receipt.units.find(({ unit }) => unit === 'worker').outcome, 'restart_limit_exceeded')
  assert.equal(result.receipt.units.find(({ unit }) => unit === 'sibling').outcome, 'completed')
})

test('temporary, permanent, and elapsed restart windows are explicit', async () => {
  const temporary = contract()
  temporary.children.find(({ branch }) => branch === 'worker').restart = 'temporary'
  const failed = await executeSupervisedProject(project(), temporary, {
    perform: outcomes(async () => ({ outcome: 'err', error: { code: 'once' } })),
  })
  assert.equal(failed.ok, false)
  assert.equal(failed.diagnostics[0].code, 'supervised-unit-failed')
  assert.equal(failed.receipt.units.find(({ unit }) => unit === 'sibling').outcome, 'completed')

  const permanent = contract()
  permanent.children.find(({ branch }) => branch === 'worker').restart = 'permanent'
  const restarted = await executeSupervisedProject(project(), permanent, {
    perform: outcomes(async (attempt) => attempt === 1
      ? { outcome: 'err', error: { code: 'once' } }
      : { outcome: 'completed', value: attempt }),
  })
  assert.equal(restarted.ok, true)

  let now = 0
  const expiredContract = contract()
  expiredContract.restart.max_restarts = 2
  const expired = await executeSupervisedProject(project(), expiredContract, {
    now: () => now,
    perform: outcomes(async (attempt) => {
      if (attempt === 2) now = 101
      return { outcome: 'err', error: { code: 'late' } }
    }),
  })
  assert.equal(expired.ok, false)
  assert.equal(expired.diagnostics[0].code, 'supervision-restart-window-exceeded')
})

test('host faults are not silently contained and an absent supervisor stays visible', async () => {
  const host = await executeSupervisedProject(project(), contract(), {
    perform: async ({ unit }) => {
      if (unit === 'worker') throw new Error('host panic')
      return { outcome: 'completed', value: 'sibling-done' }
    },
  })
  assert.equal(host.ok, false)
  assert.equal(host.diagnostics[0].code, 'supervision-host-fault')
  assert.equal(host.receipt.units.find(({ unit }) => unit === 'sibling').outcome, 'completed')
  const absent = await executeSupervisedProject(project(), null, {
    perform: outcomes(async () => ({ outcome: 'err', error: { code: 'unowned' } })),
  })
  assert.equal(absent.ok, false)
  assert.equal(absent.diagnostics[0].code, 'unsupervised-unit-failure')
  assert.equal(absent.receipt.supervision.declared, false)
})

test('successful unsupervised runs and malformed performer outcomes remain distinguishable', async () => {
  const successful = await executeSupervisedProject(project(), null, {
    perform: async ({ unit }) => ({ outcome: 'completed', value: unit }),
  })
  assert.equal(successful.ok, true)
  assert.equal(successful.receipt.supervision.declared, false)
  assert.equal(successful.receipt.contract_digest, null)
  assert.deepEqual(successful.receipt.units.map(({ unit }) => unit), ['sibling', 'worker'])

  const malformed = await executeSupervisedProject(project(), contract(), {
    perform: async ({ unit }) => unit === 'worker'
      ? { outcome: 'err', error: { code: 'NOT A DIAGNOSTIC' } }
      : { outcome: 'completed', value: 'sibling-finished' },
  })
  assert.equal(malformed.ok, false)
  assert.equal(malformed.diagnostics[0].code, 'supervision-host-fault')
  assert.equal(malformed.receipt.units.find(({ unit }) => unit === 'worker').attempts, 1)
  assert.equal(malformed.receipt.units.find(({ unit }) => unit === 'worker').host_error, 'invalid-supervised-unit-error')
  assert.equal(malformed.receipt.units.find(({ unit }) => unit === 'sibling').outcome, 'completed')
})

test('restart intensity belongs to the supervisor across all children', async () => {
  const result = await executeSupervisedProject(project(), contract(), {
    now: () => 0,
    perform: async ({ attempt, unit }) => attempt === 1
      ? { outcome: 'err', error: { code: `${unit}-failed` } }
      : { outcome: 'completed', value: unit },
  })
  assert.equal(result.ok, false)
  assert.equal(result.diagnostics[0].code, 'supervision-restart-limit-exceeded')
  assert.equal(result.diagnostics[0].unit, 'worker')
  assert.equal(result.receipt.supervision.restarts, 1)
  assert.equal(result.receipt.units.find(({ unit }) => unit === 'sibling').restarts, 1)
  assert.equal(result.receipt.units.find(({ unit }) => unit === 'worker').attempts, 1)
})

test('child revision, host-fault identity, and canonical outcome values fail closed', async () => {
  const stale = contract()
  stale.children[0].graph_revision = digest('f')
  const checked = validateSupervisionContract(project(), stale)
  assert.equal(checked.ok, false)
  assert.equal(checked.diagnostics[0].code, 'supervision-child-not-in-project')

  const host = await executeSupervisedProject(project(), contract(), {
    perform: async ({ unit }) => {
      if (unit === 'worker') throw new Error('panic')
      return { outcome: 'err', error: { code: 'typed-sibling-failure' } }
    },
  })
  assert.equal(host.diagnostics[0].code, 'supervision-host-fault')
  assert.equal(host.diagnostics[0].unit, 'worker')

  const invalid = await executeSupervisedProject(project(), contract(), {
    perform: async ({ unit }) => ({
      outcome: 'completed', value: unit === 'worker' ? 1n : 'sibling',
    }),
  })
  assert.equal(invalid.ok, false)
  assert.equal(invalid.diagnostics[0].code, 'supervision-host-fault')
  assert.equal(invalid.receipt.units.find(({ unit }) => unit === 'worker').host_error, 'invalid-supervised-unit-value')

  let now = 10
  const backwards = await executeSupervisedProject(project(), contract(), {
    now: () => now,
    perform: async ({ attempt, unit }) => {
      if (unit === 'worker' && attempt === 2) now = 9
      return unit === 'worker'
        ? { outcome: 'err', error: { code: 'worker-failed' } }
        : { outcome: 'completed', value: 'sibling' }
    },
  })
  assert.equal(backwards.diagnostics[0].code, 'supervision-host-fault')
  assert.equal(backwards.receipt.supervision.restart_window_ms, 0)
  assert.equal(backwards.receipt.units.find(({ unit }) => unit === 'worker').restart_window_ms, 0)
})

test('contract binding rejects detached children, stale identities, bad bounds, and unknown fields before execution', async () => {
  let calls = 0
  for (const mutate of [
    (value) => { value.children[0].task_id = digest('e') },
    (value) => { value.children[0].scope_path = ['other'] },
    (value) => { value.children.pop() },
    (value) => { value.restart.max_restarts = -1 },
    (value) => { value.restart.window_ms = 0 },
    (value) => { value.strategy = 'one_for_all' },
    (value) => { value.children[0].restart = 'always' },
    (value) => { value.extra = true },
  ]) {
    const invalid = contract()
    mutate(invalid)
    const result = await executeSupervisedProject(project(), invalid, {
      perform: async () => { calls += 1; return { outcome: 'completed', value: null } },
    })
    assert.equal(result.ok, false)
    assert.ok(result.diagnostics[0].code.startsWith('invalid-supervision') || result.diagnostics[0].code.startsWith('supervision-'))
  }
  assert.equal(calls, 0)
})
