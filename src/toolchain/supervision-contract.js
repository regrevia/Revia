import { validateProjectConcurrency } from './project-runtime.js'
import { createHash } from 'node:crypto'

export const SUPERVISION_CONTRACT_SCHEMA = 're.supervision-contract@0.1.0'
export const SUPERVISION_RECEIPT_SCHEMA = 're.supervision-receipt@0.1.0'

const NAME = /^[a-z][a-z0-9_]*(?:\.[a-z][a-z0-9_]*)*$/u
const UNIT = /^[a-z][a-z0-9_.-]*$/u
const DIAGNOSTIC_CODE = /^[a-z][a-z0-9_]*(?:-[a-z0-9_]+)*$/u
const DIGEST = /^sha256:[0-9a-f]{64}$/u
const CONTRACT_FIELDS = ['children', 'graph_revision', 'restart', 'schema', 'strategy', 'supervisor']
const CHILD_FIELDS = ['branch', 'entry', 'graph_revision', 'module', 'restart', 'scope_path', 'task_id']
const RESTARTS = new Set(['permanent', 'temporary', 'transient'])
const MAX_UNITS = 256
const MAX_ATTEMPTS = 1024

export function validateSupervisionContract(project, input) {
  try {
    const graph = validateProjectConcurrency(project)
    const contract = normalizeContract(input)
    if (contract.graph_revision !== graph.graph_revision) {
      fail('supervision-graph-revision-mismatch')
    }
    const tasks = new Map(graph.tasks.map((task) => [taskKey(task), task]))
    for (const child of contract.children) {
      const task = tasks.get(taskKey(child))
      if (task === undefined || task.task_id !== child.task_id
        || task.graph_revision !== child.graph_revision) {
        fail('supervision-child-not-in-project', { unit: child.branch })
      }
      tasks.delete(taskKey(child))
    }
    if (tasks.size > 0) {
      fail('supervision-child-missing', { unit: [...tasks.keys()][0] })
    }
    return { ok: true, value: contract }
  } catch (error) {
    return { ok: false, diagnostics: [diagnostic(error)] }
  }
}

export function supervisionContractDigest(input) {
  return digest(normalizeContract(input))
}

export async function executeSupervisedProject(project, input, options = {}) {
  let contract
  let graph
  try {
    graph = validateProjectConcurrency(project)
    if (input === null) {
      contract = null
    } else {
      const validated = validateSupervisionContract(project, input)
      if (!validated.ok) return validated
      contract = validated.value
    }
    if (typeof options.perform !== 'function') fail('invalid-supervision-performer')
    if (options.now !== undefined && typeof options.now !== 'function') {
      fail('invalid-supervision-clock')
    }
  } catch (error) {
    return { ok: false, diagnostics: [diagnostic(error)] }
  }

  const children = contract?.children ?? graph.tasks.map((task) => ({
    branch: task.branch,
    entry: null,
    graph_revision: task.graph_revision,
    module: null,
    restart: 'temporary',
    scope_path: [...task.scope_path],
    task_id: task.task_id,
  })).sort((left, right) => compare(taskKey(left), taskKey(right)))
  const budget = { elapsed_ms: 0, restarts: 0, started: null }
  const units = await Promise.all(children.map((child) => (
    runUnit(child, contract, options, budget)
  )))
  const hostFault = units.find((unit) => unit.outcome === 'host_fault')
  const failed = hostFault ?? units.find((unit) => unit.outcome !== 'completed')
  const base = {
    contract_digest: contract === null ? null : digest(contract),
    graph_revision: graph.graph_revision,
    schema: SUPERVISION_RECEIPT_SCHEMA,
    supervision: {
      declared: contract !== null,
      restart: contract?.restart ?? null,
      restart_window_ms: budget.elapsed_ms,
      restarts: budget.restarts,
    },
    units,
  }
  const receipt = contract === null ? base : {
    ...base,
    strategy: contract.strategy,
    supervisor: contract.supervisor,
  }
  if (failed === undefined) {
    return { ok: true, receipt, value: receipt }
  }
  const code = hostFault !== undefined
    ? 'supervision-host-fault'
    : contract === null
      ? 'unsupervised-unit-failure'
      : failed.outcome === 'restart_limit_exceeded'
        ? 'supervision-restart-limit-exceeded'
        : failed.outcome === 'restart_window_exceeded'
          ? 'supervision-restart-window-exceeded'
          : 'supervised-unit-failed'
  return {
    diagnostics: [{
      code,
      ...(contract === null ? { declared: false } : {
        strategy: contract.strategy,
        supervisor: contract.supervisor,
      }),
      task_id: failed.task_id,
      unit: failed.unit,
    }],
    ok: false,
    receipt,
  }
}

async function runUnit(child, contract, options, budget) {
  const base = {
    attempts: 0,
    branch: child.branch,
    entry: child.entry,
    failures: [],
    graph_revision: child.graph_revision,
    module: child.module,
    outcome: 'failed',
    restart_window_ms: null,
    restarts: 0,
    scope_path: [...child.scope_path],
    task_id: child.task_id,
    unit: child.branch,
    value: null,
  }
  const now = () => {
    const value = options.now?.() ?? 0
    if (!Number.isSafeInteger(value) || value < 0) {
      throw Object.assign(new TypeError('invalid clock'), {
        diagnostic: { code: 'invalid-supervision-clock', unit: child.branch },
      })
    }
    return value
  }
  try {
    for (let attempt = 1; attempt <= MAX_ATTEMPTS; attempt += 1) {
      base.attempts = attempt
      const result = await options.perform({
        attempt,
        child: structuredClone(child),
        scope_path: [...child.scope_path],
        signal: undefined,
        supervisor: contract?.supervisor ?? null,
        task_id: child.task_id,
        unit: child.branch,
      })
      const outcome = normalizeOutcome(result)
      if (outcome.outcome === 'completed') {
        return { ...base, outcome: 'completed', value: outcome.value }
      }
      base.failures.push({ attempt, error: outcome.error })
      if (contract === null || child.restart === 'temporary') return base
      const at = now()
      budget.started ??= at
      const elapsed = at - budget.started
      if (!Number.isSafeInteger(elapsed) || elapsed < 0) {
        return { ...base, outcome: 'host_fault', host_error: 'non-monotonic-supervision-clock' }
      }
      base.restart_window_ms = elapsed
      budget.elapsed_ms = elapsed
      if (budget.restarts >= contract.restart.max_restarts) {
        return { ...base, outcome: 'restart_limit_exceeded' }
      }
      if (elapsed > contract.restart.window_ms) {
        return { ...base, outcome: 'restart_window_exceeded' }
      }
      budget.restarts += 1
      base.restarts += 1
    }
    return { ...base, outcome: 'restart_limit_exceeded' }
  } catch (error) {
    return {
      ...base,
      host_error: error?.diagnostic?.code ?? 'host-fault',
      outcome: 'host_fault',
    }
  }
}

function normalizeOutcome(value) {
  if (!isObject(value)) fail('invalid-supervised-unit-outcome')
  if (value.outcome === 'completed') {
    exactFields(value, ['outcome', 'value'], 'supervised-unit-outcome')
    const completed = structuredClone(value.value)
    assertJsonValue(completed, 0, new Set())
    return { outcome: 'completed', value: completed }
  }
  if (value.outcome === 'err') {
    exactFields(value, ['error', 'outcome'], 'supervised-unit-outcome')
    if (!isObject(value.error) || typeof value.error.code !== 'string'
      || !DIAGNOSTIC_CODE.test(value.error.code)) {
      fail('invalid-supervised-unit-error')
    }
    const error = structuredClone(value.error)
    assertJsonValue(error, 0, new Set())
    return { error, outcome: 'err' }
  }
  fail('invalid-supervised-unit-outcome')
}

function assertJsonValue(value, depth, ancestors) {
  if (depth > 128) fail('invalid-supervised-unit-value')
  if (value === null || typeof value === 'boolean' || typeof value === 'string') return
  if (typeof value === 'number' && Number.isFinite(value)) return
  if (typeof value !== 'object') fail('invalid-supervised-unit-value')
  if (ancestors.has(value)) fail('invalid-supervised-unit-value')
  if (!Array.isArray(value)
    && Object.getPrototypeOf(value) !== Object.prototype
    && Object.getPrototypeOf(value) !== null) {
    fail('invalid-supervised-unit-value')
  }
  ancestors.add(value)
  for (const child of Array.isArray(value) ? value : Object.values(value)) {
    assertJsonValue(child, depth + 1, ancestors)
  }
  ancestors.delete(value)
}

function normalizeContract(input) {
  if (!isObject(input)) fail('invalid-supervision-contract')
  exactFields(input, CONTRACT_FIELDS, 'supervision-contract')
  if (input.schema !== SUPERVISION_CONTRACT_SCHEMA
    || input.strategy !== 'one_for_one'
    || !NAME.test(input.supervisor)
    || !DIGEST.test(input.graph_revision)) {
    fail('invalid-supervision-contract')
  }
  if (!isObject(input.restart)) fail('invalid-supervision-restart-policy')
  exactFields(input.restart, ['max_restarts', 'window_ms'], 'supervision-restart-policy')
  if (!Number.isSafeInteger(input.restart.max_restarts)
    || input.restart.max_restarts < 0
    || input.restart.max_restarts >= MAX_ATTEMPTS
    || !Number.isSafeInteger(input.restart.window_ms)
    || input.restart.window_ms <= 0) {
    fail('invalid-supervision-restart-policy')
  }
  if (!Array.isArray(input.children)
    || input.children.length === 0
    || input.children.length > MAX_UNITS) {
    fail('invalid-supervision-children')
  }
  const children = input.children.map(normalizeChild).sort((left, right) => (
    compare(taskKey(left), taskKey(right))
  ))
  if (new Set(children.map(taskKey)).size !== children.length) {
    fail('duplicate-supervision-child')
  }
  return {
    children,
    graph_revision: input.graph_revision,
    restart: { ...input.restart },
    schema: SUPERVISION_CONTRACT_SCHEMA,
    strategy: input.strategy,
    supervisor: input.supervisor,
  }
}

function normalizeChild(child) {
  if (!isObject(child)) fail('invalid-supervision-child')
  exactFields(child, CHILD_FIELDS, 'supervision-child')
  if (!UNIT.test(child.branch)
    || !UNIT.test(child.entry)
    || !NAME.test(child.module)
    || !RESTARTS.has(child.restart)
    || !DIGEST.test(child.graph_revision)
    || !DIGEST.test(child.task_id)
    || !Array.isArray(child.scope_path)
    || child.scope_path.length === 0
    || child.scope_path.some((part) => !UNIT.test(part))) {
    fail('invalid-supervision-child', { unit: child.branch })
  }
  return {
    branch: child.branch,
    entry: child.entry,
    graph_revision: child.graph_revision,
    module: child.module,
    restart: child.restart,
    scope_path: [...child.scope_path],
    task_id: child.task_id,
  }
}

function taskKey(task) {
  return JSON.stringify([...task.scope_path, task.branch])
}

function digest(value) {
  return `sha256:${createHash('sha256').update(canonical(value), 'utf8').digest('hex')}`
}

function canonical(value) {
  if (Array.isArray(value)) return `[${value.map(canonical).join(',')}]`
  if (isObject(value)) {
    return `{${Object.keys(value).sort(compare).map((key) => (
      `${JSON.stringify(key)}:${canonical(value[key])}`
    )).join(',')}}`
  }
  return JSON.stringify(value)
}

function exactFields(value, fields, kind) {
  if (!isObject(value)) fail(`invalid-${kind}`)
  const expected = [...fields].sort(compare)
  const actual = Object.keys(value).sort(compare)
  if (actual.length !== expected.length || actual.some((key, index) => key !== expected[index])) {
    fail(`invalid-${kind}`)
  }
}

function diagnostic(error) {
  return error?.diagnostic ?? { code: 'invalid-supervision-runtime' }
}

function fail(code, details = {}) {
  throw Object.assign(new TypeError(code), { diagnostic: { code, ...details } })
}

function isObject(value) {
  return value !== null && typeof value === 'object' && !Array.isArray(value)
}

function compare(left, right) {
  return Buffer.from(left).compare(Buffer.from(right))
}
