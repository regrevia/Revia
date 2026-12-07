// Observation only: wildcard branches discard rather than carry their payload.
// This reads a checked graph and never changes its identity or execution.

export function collectDiscardedValues(program) {
  const discarded = []
  for (const function_ of program.functions) {
    const producers = new Map(
      function_.statements
        .filter(({ kind }) => kind === 'let')
        .map((statement) => [statement.uid, statement]),
    )
    for (const [index, statement] of function_.statements.entries()) {
      if (statement.kind !== 'return') continue
      const match = statement.value
      const producer = producers.get(match.input.producer)
      if (producer === undefined) continue
      const halves = resultHalves(producer.value.returnType)
      for (const branch of match.branches) {
        // Explicit 0.2 bindings carry their payload and are not discarded.
        if (branch.binding !== undefined) continue
        const valueType = halves === null
          ? producer.value.returnType
          : branch.variant === 'ok'
            ? halves.ok
            : halves.error
        if (halves === null && branch.variant === 'err'
          && producer.value.returnType !== undefined) continue
        discarded.push({
          binding: producer.binding,
          branch: branch.variant,
          carried: false,
          line: statement.location?.line ?? 0,
          statement: index + 1,
          value_type: valueType ?? 'unresolved',
        })
      }
    }
  }
  return discarded
}

function resultHalves(value) {
  if (typeof value !== 'string' || !value.startsWith('result<') || !value.endsWith('>')) return null
  const inner = value.slice(7, -1)
  let depth = 0
  for (let index = 0; index < inner.length; index += 1) {
    const character = inner[index]
    if (character === '<') depth += 1
    if (character === '>') depth -= 1
    if (character === ',' && depth === 0) {
      const ok = inner.slice(0, index).trim()
      const error = inner.slice(index + 1).trim()
      return ok.length > 0 && error.length > 0 ? { ok, error } : null
    }
    if (depth < 0) return null
  }
  return null
}
