export const SOURCE_DIAGNOSTIC_REPAIR_SCHEMA = 're.source-diagnostic@0.2.0'
export const SOURCE_EXPLANATION_SCHEMA = 're.source-explanation@0.1.0'

const CATALOG = Object.freeze({
  'unsupported-language-version': {
    summary: 'The source header names an unsupported language version.',
    details: 'Use a version registered by this toolchain. The CLI tests each supported version against the actual source and checker. Only one accepted candidate yields a machine repair; multiple accepted versions remain a choice.',
  },
  'unknown-capability-instance': {
    summary: 'The capability instance has no declaration.',
    details: 'A declaration can be inserted before the first function only when the called member has exactly one provider in the registry and that reference resolves.',
  },
  'missing-schema-revision': {
    summary: 'The named schema revision is unavailable.',
    details: 'Use a revision the registry resolves. The replacement is limited to the revision named on a cap declaration line.',
  },
  'unexpected-token': {
    summary: 'The token does not match the active compact grammar.',
    details: 'When the expected token is `_`, `re 0.1 compact` accepts only `ok(_)` and `err(_)`. Naming a payload such as `%data` is accepted by the bounded `re 0.2 compact` form, not by this `0.1` source. Changing the source version is not a same-semantics repair, so applicability remains `inspect`.',
  },
})

export function explainSourceCode(code) {
  const entry = CATALOG[code]
  return entry === undefined
    ? null
    : {
      code,
      schema: SOURCE_EXPLANATION_SCHEMA,
      ...entry,
    }
}

export function enrichSourceDiagnostics(source, diagnostics, {
  explain = false,
  registry,
  definitions = [],
  repairs = false,
  verifyLanguageVersion = null,
} = {}) {
  return diagnostics.map((diagnostic) => {
    const enriched = { ...diagnostic }
    const explanation = explainSourceCode(diagnostic.code)
    if (explain && explanation !== null) {
      enriched.explanation_code = diagnostic.code
      enriched.explanation = explanation
    }
    if (!repairs) {
      if (explain && typeof diagnostic.repair === 'object' && diagnostic.repair !== null) {
        enriched.repair = {
          ...diagnostic.repair,
          applicability: diagnostic.repair.applicability ?? 'inspect',
        }
      }
      return enriched
    }

    const repair = uniqueRepair(source, diagnostic, registry, definitions, verifyLanguageVersion)
    if (repair !== null) {
      Object.assign(enriched, completeDiagnostic(source, diagnostic, repair))
      enriched.schema = SOURCE_DIAGNOSTIC_REPAIR_SCHEMA
      enriched.repair = {
        ...(typeof diagnostic.repair === 'object' && diagnostic.repair !== null
          ? diagnostic.repair
          : {}),
        ...repair,
      }
    } else if (typeof diagnostic.repair === 'object' && diagnostic.repair !== null) {
      enriched.repair = { ...diagnostic.repair, applicability: 'inspect' }
    }
    return enriched
  })
}

function uniqueRepair(source, diagnostic, registry, definitions, verifyLanguageVersion) {
  if (diagnostic.code === 'unsupported-language-version') {
    const expected = Array.isArray(diagnostic.expected)
      ? diagnostic.expected
      : [diagnostic.expected]
    const supported = Array.isArray(diagnostic.supported)
      ? diagnostic.supported
      : expected
    if (supported.length === 0 || typeof verifyLanguageVersion !== 'function') return null
    if (!Number.isSafeInteger(diagnostic.byte_start)
      || !Number.isSafeInteger(diagnostic.byte_end)
      || diagnostic.byte_start < 0
      || diagnostic.byte_end < diagnostic.byte_start) return null
    const start = characterOffsetForByte(source, diagnostic.byte_start)
    const end = characterOffsetForByte(source, diagnostic.byte_end)
    if (start === null || end === null || source.slice(start, end) !== diagnostic.actual) {
      return null
    }
    const accepted = [...new Set(supported)].filter((version) =>
      typeof version === 'string' && /^\d+\.\d+$/u.test(version)
      && verifyLanguageVersion(
        source.slice(0, start) + version + source.slice(end),
      ).ok === true)
    if (accepted.length !== 1) return null
    return replacement(diagnostic.byte_start, diagnostic.byte_end, accepted[0])
  }
  if (diagnostic.code === 'unknown-capability-instance') {
    const call = callSpan(source, diagnostic)
    if (call === null) return null
    const providers = definitions.filter((definition) =>
      Object.hasOwn(definition.members ?? {}, call.member))
    if (providers.length !== 1) return null
    const reference = `${providers[0].identity}@${providers[0].revision}`
    if (registry?.resolve(reference).ok !== true) return null
    const insertion = source.search(/^fn\s/m)
    if (insertion < 0) return null
    return replacement(
      Buffer.byteLength(source.slice(0, insertion), 'utf8'),
      Buffer.byteLength(source.slice(0, insertion), 'utf8'),
      `cap ${diagnostic.instance}: ${reference}\n\n`,
    )
  }
  if (diagnostic.code === 'missing-schema-revision') {
    if (typeof diagnostic.reference !== 'string') return null
    const separator = diagnostic.reference.lastIndexOf('@')
    if (separator <= 0) return null
    const identity = diagnostic.reference.slice(0, separator)
    const providers = definitions.filter((definition) => definition.identity === identity)
    if (providers.length !== 1) return null
    const candidate = `${identity}@${providers[0].revision}`
    if (registry?.resolve(candidate).ok !== true) return null
    const bounds = lineBounds(source, diagnostic.line)
    if (bounds === null) return null
    const line = source.slice(bounds.start, bounds.end)
    if (!line.trimStart().startsWith('cap ')) return null
    const column = line.indexOf(diagnostic.reference)
    if (column < 0) return null
    const start = bounds.start + column
    return replacement(
      Buffer.byteLength(source.slice(0, start), 'utf8'),
      Buffer.byteLength(source.slice(0, start + diagnostic.reference.length), 'utf8'),
      candidate,
    )
  }
  return null
}

function callSpan(source, diagnostic) {
  if (typeof diagnostic.instance !== 'string'
    || !/^@[a-z][a-z0-9_]*$/u.test(diagnostic.instance)) return null
  const bounds = lineBounds(source, diagnostic.line)
  if (bounds === null) return null
  const line = source.slice(bounds.start, bounds.end)
  const calls = [...line.matchAll(new RegExp(
    `${diagnostic.instance}\\.([a-z][a-z0-9_]*)\\s*\\(`,
    'g',
  ))]
  if (calls.length !== 1) return null
  const start = bounds.start + calls[0].index
  return {
    member: calls[0][1],
    byte_start: Buffer.byteLength(source.slice(0, start), 'utf8'),
    byte_end: Buffer.byteLength(source.slice(0, start + diagnostic.instance.length), 'utf8'),
  }
}

function completeDiagnostic(source, diagnostic, repair) {
  const span = diagnostic.code === 'unknown-capability-instance'
    ? callSpan(source, diagnostic)
    : repair
  if (span === null) throw new TypeError('invalid primary diagnostic span')
  const start = characterOffsetForByte(source, span.byte_start)
  const end = characterOffsetForByte(source, span.byte_end)
  if (start === null || end === null) throw new TypeError('invalid primary diagnostic span')
  const completed = {
    severity: diagnostic.severity ?? 'error',
    phase: diagnostic.phase ?? 'check',
    rule: diagnostic.rule ?? diagnostic.code,
    lexeme: diagnostic.lexeme ?? source.slice(start, end),
  }
  if (!Number.isSafeInteger(diagnostic.byte_start)
    || !Number.isSafeInteger(diagnostic.byte_end)) {
    Object.assign(completed, {
      byte_start: span.byte_start,
      byte_end: span.byte_end,
      ...sourcePosition(source, start, end),
    })
  }
  return completed
}

function sourcePosition(source, start, end) {
  const startPosition = positionAt(source, start)
  const endPosition = positionAt(source, end)
  return {
    column: startPosition.column,
    end_column: endPosition.column,
    end_line: endPosition.line,
    line: startPosition.line,
  }
}

function positionAt(source, offset) {
  const before = source.slice(0, offset)
  const lineStart = before.lastIndexOf('\n') + 1
  return {
    column: [...source.slice(lineStart, offset)].length + 1,
    line: [...before].filter((character) => character === '\n').length + 1,
  }
}

function replacement(byteStart, byteEnd, value) {
  return {
    action: 'replace',
    applicability: 'machine-applicable',
    byte_end: byteEnd,
    byte_start: byteStart,
    replacement: value,
  }
}

function lineBounds(source, line) {
  if (!Number.isSafeInteger(line) || line < 1) return null
  let start = 0
  for (let current = 1; current < line; current += 1) {
    const newline = source.indexOf('\n', start)
    if (newline < 0) return null
    start = newline + 1
  }
  const newline = source.indexOf('\n', start)
  return { start, end: newline < 0 ? source.length : newline }
}

function characterOffsetForByte(source, byteOffset) {
  if (byteOffset === 0) return 0
  let bytes = 0
  let characters = 0
  for (const character of source) {
    bytes += Buffer.byteLength(character, 'utf8')
    characters += character.length
    if (bytes === byteOffset) return characters
    if (bytes > byteOffset) return null
  }
  return null
}
