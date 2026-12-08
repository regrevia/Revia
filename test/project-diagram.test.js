import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import test from 'node:test'

const root = new URL('../', import.meta.url)
const expenseProject = 'examples/agent-expense-review'
const templateProject = 'projects/_template'

function re(...args) {
  return spawnSync(process.execPath, ['src/cli/re.js', ...args], {
    cwd: root,
    encoding: 'utf8',
  })
}

function successfulOutput(...args) {
  const result = re(...args)
  assert.equal(result.status, 0, result.stderr)
  assert.equal(result.stderr, '')
  return result.stdout
}

test('project-diagram exports every checked state transition with its direction and event', () => {
  const { graph } = JSON.parse(successfulOutput('project-check', '--format', 'json', expenseProject))
  const [{ contract }] = graph.agents
  const dot = successfulOutput('project-diagram', expenseProject)

  assert.equal(dot, successfulOutput('project-diagram', '--view', 'states', '--agent', contract.agent, expenseProject))
  assert.match(dot, /rankdir=LR/u)
  assert.ok(dot.includes(graph.graph_revision))
  assert.ok(dot.includes('modules/intake.re'))
  assert.match(dot, /rank=source; "created"/u)
  assert.match(dot, /"succeeded" \[.*peripheries=2/u)

  const nodes = Array.from(dot.matchAll(/^  "([^"\n]+)" \[/gmu), ([, node]) => node)
  assert.deepEqual(nodes.sort(), contract.states.slice().sort())
  const transitions = Array.from(
    dot.matchAll(/^  "([^"]+)" -> "([^"]+)" \[label="([^"]+)"/gmu),
    ([, from, to, event]) => ({ event, from, to }),
  )
  assert.deepEqual(transitions, contract.transitions)
  assert.match(dot, /"waiting_approval" -> "running" \[label="approval_granted"[^\n]*constraint=false/u)
  assert.match(dot, /"retry_wait" -> "ready" \[label="retry_due"[^\n]*constraint=false/u)

  const excerptStates = new Set(['ready', 'running', 'waiting_approval', 'retry_wait', 'succeeded'])
  const excerpt = transitions.filter(({ from, to }) => excerptStates.has(from) && excerptStates.has(to))
  assert.deepEqual(excerpt.map(({ event }) => event).sort(), [
    'approval_granted', 'approval_required', 'retry_due',
    'task_started', 'task_succeeded', 'transient_failure',
  ])
})

test('project-diagram exports checked module dependencies and works for an Agent-free project', () => {
  const { graph } = JSON.parse(successfulOutput('project-check', '--format', 'json', expenseProject))
  const dot = successfulOutput('project-diagram', '--view', 'modules', expenseProject)
  assert.match(dot, /rankdir=TB/u)
  const modules = Array.from(dot.matchAll(/^  "([^"\n]+)" \[/gmu), ([, name]) => name)
  assert.deepEqual(modules.sort(), graph.modules.map(({ name }) => name).sort())
  const dependencies = Array.from(
    dot.matchAll(/^  "([^"]+)" -> "([^"]+)" \[/gmu),
    ([, from, to]) => `${from} -> ${to}`,
  )
  const expected = graph.modules.flatMap(({ name, surface }) => (
    surface.interface.dependencies.map(({ module }) => `${name} -> ${module}`)
  ))
  assert.deepEqual(dependencies.sort(), expected.sort())

  const templateDot = successfulOutput('project-diagram', templateProject)
  assert.match(templateDot, /"revia\.app\.main" \[/u)
  assert.doesNotMatch(templateDot, / -> /u)
})

test('project-diagram refuses missing Agents and unchecked input without emitting a graph', () => {
  for (const [args, diagnostic] of [
    [['--view', 'states', templateProject], 'project-diagram-no-agent'],
    [['--agent', 'unknown', expenseProject], 'project-diagram-agent-not-found'],
    [['examples/nonexistent-diagram-project'], 'project-root-unreadable'],
  ]) {
    const result = re('project-diagram', ...args)
    assert.equal(result.status, 65, result.stderr)
    assert.equal(result.stdout, '')
    assert.ok(result.stderr.includes(diagnostic), result.stderr)
  }
})

test('project-diagram renders SVG with Graphviz and reports an unavailable renderer', () => {
  const dot = spawnSync('dot', ['-V'], { encoding: 'utf8' })
  const svg = re('project-diagram', '--format', 'svg', expenseProject)
  if (dot.error?.code === 'ENOENT') {
    assert.equal(svg.status, 70, svg.stderr)
    assert.equal(svg.stdout, '')
    assert.match(svg.stderr, /project-diagram-graphviz-not-found/u)
    return
  }

  assert.equal(dot.status, 0, dot.stderr)
  assert.equal(svg.status, 0, svg.stderr)
  assert.match(svg.stdout, /<svg\b/u)
  assert.equal((svg.stdout.match(/class="node"/gu) ?? []).length, 10)
  assert.equal((svg.stdout.match(/class="edge"/gu) ?? []).length, 15)
  assert.match(svg.stdout, /modules\/intake\.re/u)
})
