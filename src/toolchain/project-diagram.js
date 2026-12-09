// Project a checked project graph into DOT for visual review.
export function renderProjectDiagram(project, { agentName, view = 'auto' } = {}) {
  const automaticView = agentName !== undefined || project.agents.length === 1 ? 'states' : 'modules'
  if ((view === 'auto' ? automaticView : view) === 'modules') {
    return { ok: true, value: renderModules(project) }
  }

  const agents = project.agents.filter(({ agent }) => agentName === undefined || agent === agentName)
  if (agents.length === 0) {
    const code = agentName === undefined ? 'project-diagram-no-agent' : 'project-diagram-agent-not-found'
    return { ok: false, diagnostics: [{ code }] }
  }
  if (agents.length > 1) {
    return { ok: false, diagnostics: [{ code: 'project-diagram-agent-required' }] }
  }
  return { ok: true, value: renderStates(project, agents[0].contract) }
}

function renderStates(project, contract) {
  const module = project.modules.find(({ name }) => name === contract.module)
  const declaredInModule = module.agent_declarations?.some(({ agent }) => agent === contract.agent)
  const source = declaredInModule ? module.relative_path : 'project.json'
  const terminals = new Map(contract.terminal_states.map(({ outcome, state }) => [state, outcome]))
  const depths = stateDepths(contract.initial_state, contract.transitions)
  const lines = contract.states.map((state) => {
    const initial = state === contract.initial_state
    const outcome = terminals.get(state)
    const description = outcome ?? (initial ? 'initial state' : 'state')
    const tooltip = `${source} / ${contract.agent} / ${state} (${description})`
    const terminal = outcome === undefined ? '' : ', peripheries=2'
    const highlight = initial ? ', style="rounded,filled", fillcolor="#dbeafe"' : ''
    return `  ${quote(state)} [tooltip=${quote(tooltip)}${terminal}${highlight}];`
  })
  lines.push(`  { rank=source; ${quote(contract.initial_state)}; }`)
  for (const { from, event, to } of contract.transitions) {
    const tooltip = `${source} / ${contract.agent} / ${from} -> ${to} (${event})`
    // Keep return edges visible without letting them rank the forward path.
    const constraint = depths.get(to) <= depths.get(from) ? ', constraint=false' : ''
    lines.push(`  ${quote(from)} -> ${quote(to)} [label=${quote(event)}, tooltip=${quote(tooltip)}${constraint}];`)
  }
  return dotGraph(project.graph_revision, 'LR', `Agent state transitions — ${contract.agent}`, lines)
}

function stateDepths(initial, transitions) {
  const successors = new Map()
  for (const { from, to } of transitions) {
    if (!successors.has(from)) successors.set(from, [])
    successors.get(from).push(to)
  }
  const depths = new Map([[initial, 0]])
  const queue = [initial]
  for (let index = 0; index < queue.length; index += 1) {
    const from = queue[index]
    for (const to of successors.get(from) ?? []) {
      if (depths.has(to)) continue
      depths.set(to, depths.get(from) + 1)
      queue.push(to)
    }
  }
  return depths
}

function renderModules(project) {
  const modules = project.modules.map(({ name, relative_path: path }) => (
    `  ${quote(name)} [tooltip=${quote(path)}];`
  ))
  const externalModules = new Map()
  const edges = []
  for (const { name, relative_path: path, surface } of project.modules) {
    for (const dependency of surface.interface.dependencies) {
      let target = dependency.module
      if (dependency.scope === 'external') {
        target = `external:${dependency.package_digest}:${dependency.module}`
        const label = `${dependency.module} (external)`
        const tooltip = `${dependency.package_digest} / ${dependency.interface_digest}`
        externalModules.set(target, `  ${quote(target)} [label=${quote(label)}, tooltip=${quote(tooltip)}, style=dashed];`)
      }
      const tooltip = `${path} / ${dependency.binding} / ${dependency.interface_digest}`
      edges.push(`  ${quote(name)} -> ${quote(target)} [label=${quote(dependency.binding)}, tooltip=${quote(tooltip)}];`)
    }
  }
  return dotGraph(project.graph_revision, 'TB', 'Module dependencies', [...modules, ...externalModules.values(), ...edges])
}

function dotGraph(revision, rankdir, label, lines) {
  return [
    'digraph Revia {',
    `  graph [rankdir=${rankdir}, labelloc=t, labeljust=l, label=${quote(label)}, tooltip=${quote(revision)}, fontname="Arial", pad=0.25];`,
    '  node [shape=box, style=rounded, color="#64748b", fontname="Arial"];',
    '  edge [color="#475569", fontname="Arial", fontsize=10];',
    ...lines,
    '}',
    '',
  ].join('\n')
}

function quote(value) {
  return JSON.stringify(value)
}
