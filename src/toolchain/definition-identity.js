import { createHash } from 'node:crypto'
import { demoSchemaDefinitions } from '../host/demo-schema.js'
import { minimalStdOperationContract } from './minimal-std-subset.js'

export const DEFINITION_IDENTITY_SCHEMA = 're.definition-identity@0.1.0'
export const DEFINITION_CATALOG_SCHEMA = 're.definition-catalog-result@0.1.0'
export const DEFINITION_RESOLUTION_SCHEMA = 're.definition-resolution-result@0.1.0'

export function serializeDefinitionValue(value) {
  return `${canonicalJson(value)}\n`
}
const SYNTAX_SCHEMA = 're.definition-syntax@0.1.0'
const DIGEST = /^sha256:[0-9a-f]{64}$/u

export function schemaDefinitionDigest(definition) {
  // Schema names and revision labels are metadata here. Member names, parameter
  // types, returns, effects, and resources are the dependency's actual content.
  const { identity: _identity, revision: _revision, ...syntax } = definition
  return digest(syntax)
}

export function definitionDigest(function_, definitions = demoSchemaDefinitions()) {
  return digest(normalizeFunction(function_, definitions))
}

export function definitionCatalog(program, definitions = demoSchemaDefinitions()) {
  const identities = program.functions.map((function_) => ({
    name: function_.name,
    digest: definitionDigest(function_, definitions),
  }))
  identities.sort((left, right) => compareText(left.name, right.name))
  return { ok: true, value: identities }
}

export function resolveDefinitionByDigest(
  program,
  wanted,
  definitions = demoSchemaDefinitions(),
) {
  if (typeof wanted !== 'string' || !DIGEST.test(wanted)) {
    return {
      ok: false,
      diagnostics: [{
        code: 'invalid-definition-digest',
        ...(typeof wanted === 'string' ? { digest: wanted } : {}),
      }],
    }
  }
  const matches = program.functions
    .map((function_) => ({
      name: function_.name,
      function: function_,
      digest: definitionDigest(function_, definitions),
    }))
    .filter((definition) => definition.digest === wanted)
  if (matches.length === 0) {
    return {
      ok: false,
      diagnostics: [{ code: 'definition-not-found', digest: wanted }],
    }
  }
  matches.sort((left, right) => compareText(left.name, right.name))
  return { ok: true, value: matches }
}

function normalizeFunction(function_, definitions) {
  const literals = (function_.literals ?? []).map((literal) => ({
    type: literal.type,
    value: literal.value,
  }))
  literals.sort((left, right) => compareText(canonicalJson(left), canonicalJson(right)))
  const literalRoles = new Map((function_.literals ?? []).map((literal) => [
    literal.uid,
    digest({ type: literal.type, value: literal.value }),
  ]))
  const lets = function_.statements
    .filter((statement) => statement.kind === 'let')
    .map((statement) => ({
      uid: statement.uid,
      value: normalizeCall(statement.value, definitions, literalRoles),
    }))
  lets.sort((left, right) => compareText(canonicalJson(left.value), canonicalJson(right.value)))
  const callResultTypes = new Map(lets.map((statement) => [
    statement.uid,
    statement.value.return_type,
  ]))
  // Content, not a source-order index, identifies a producer edge. Identical
  // calls intentionally share a role; no ordinal can leak through a sort tie.
  const callRoles = new Map(lets.map((statement) => [statement.uid, digest(statement.value)]))
  const statements = lets.map(({ value }) => ({ kind: 'let', value }))
  for (const statement of function_.statements) {
    if (statement.kind !== 'return') continue
    statements.push({
      kind: 'return',
      value: normalizeMatch(statement.value, definitions, literalRoles, callRoles, callResultTypes),
    })
  }
  return {
    schema: SYNTAX_SCHEMA,
    return_type: function_.returnType,
    literals,
    statements,
  }
}

function normalizeMatch(match, definitions, literalRoles, callRoles, callResultTypes) {
  const valueRoles = new Map(literalRoles)
  const resultType = callResultTypes.get(match.input.producer)
  for (const branch of match.branches) {
    if (branch.binding === undefined) continue
    const type = resultTypePart(resultType, branch.variant)
    if (type === null) {
      throw new TypeError(`result binding has no projected type: ${branch.variant}`)
    }
    valueRoles.set(branch.uid, digest({
      kind: 'result-binding',
      variant: branch.variant,
      type,
    }))
  }
  const branches = match.branches.map((branch) => ({
    variant: branch.variant,
    value: normalizeCall(branch.value, definitions, valueRoles),
  }))
  branches.sort((left, right) => compareText(left.variant, right.variant))
  return {
    input: {
      kind: match.input.kind,
      endpoint: callRoles.get(match.input.producer) ?? { unresolved: match.input.producer },
    },
    branches,
  }
}

function resultTypePart(resultType, variant) {
  if (typeof resultType !== 'string' || !resultType.startsWith('result<') || !resultType.endsWith('>')) {
    return null
  }
  const inner = resultType.slice(7, -1)
  let depth = 0
  for (let index = 0; index < inner.length; index += 1) {
    const character = inner[index]
    if (character === '<') depth += 1
    if (character === '>') depth -= 1
    if (character === ',' && depth === 0) {
      const ok = inner.slice(0, index).trim()
      const error = inner.slice(index + 1).trim()
      return variant === 'ok' ? ok : variant === 'err' ? error : null
    }
    if (depth < 0) return null
  }
  return null
}

function normalizeCall(call, definitions, literalRoles) {
  const target = call.target.kind === 'capability-member'
    ? {
      kind: call.target.kind,
      member: call.target.member,
      dependency_digest: dependencyDigest(call.target.schemaReference, definitions),
    }
    : {
      kind: call.target.kind,
      operation: call.target.operation,
      dependency_digest: intrinsicOperationDigest(call.target),
    }
  const arguments_ = Object.entries(call.typedArguments ?? {})
    .map(([name, argument]) => ({
      name,
      type: argument.type,
      endpoint: literalRoles.get(argument.endpoint) ?? { unresolved: argument.endpoint },
    }))
  arguments_.sort((left, right) => compareText(left.name, right.name))
  return {
    target,
    return_type: call.returnType,
    arguments: arguments_,
  }
}

function intrinsicOperationDigest(target) {
  const contract = target.operation === 'process.exit'
    ? {
      module: 'process',
      name: 'exit',
      parameters: [{ name: 'code', type: 'process.exit_code' }],
      returns: 'process.status',
    }
    : minimalStdOperationContract(target.operation)
  if (contract === null) {
    throw new TypeError(`unknown definition dependency: ${target.operation}`)
  }
  return schemaDefinitionDigest({
    identity: target.operation,
    revision: target.schemaReference,
    members: { [target.operation]: contract },
  })
}

function dependencyDigest(reference, definitions) {
  const definition = definitions.find((candidate) =>
    `${candidate.identity}@${candidate.revision}` === reference)
  if (definition === undefined) {
    throw new TypeError(`unknown definition dependency: ${reference}`)
  }
  return schemaDefinitionDigest(definition)
}

function digest(value) {
  return `sha256:${createHash('sha256').update(canonicalJson(value), 'utf8').digest('hex')}`
}

function compareText(left, right) {
  return Buffer.compare(Buffer.from(left, 'utf8'), Buffer.from(right, 'utf8'))
}

function canonicalJson(value) {
  if (Array.isArray(value)) return `[${value.map(canonicalJson).join(',')}]`
  if (value !== null && typeof value === 'object') {
    return `{${Object.keys(value).sort(compareText)
      .map((key) => `${JSON.stringify(key)}:${canonicalJson(value[key])}`)
      .join(',')}}`
  }
  return JSON.stringify(value)
}
