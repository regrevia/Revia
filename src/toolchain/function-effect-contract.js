import { Buffer } from 'node:buffer'
import { createHash } from 'node:crypto'

import { demoSchemaDefinitions } from '../host/demo-schema.js'
import { SchemaRegistry } from '../host/schema-registry.js'
import { validateBusinessFunction } from './business-function.js'
import { validateTypeReference } from './type-contract.js'

export const FUNCTION_EFFECT_DECLARATION_SCHEMA = 're.function-declaration@0.2.0'
export const FUNCTION_EFFECT_INTERFACE_SCHEMA = 're.function-effect-interface@0.1.0'
const DIGEST = /^sha256:[0-9a-f]{64}$/u
const NAME = /^[a-z][a-z0-9_]*$/u
const MODULE = /^[a-z][a-z0-9_]*(?:\.[a-z][a-z0-9_]*)*$/u
const loaded = SchemaRegistry.load(demoSchemaDefinitions())
if (!loaded.ok) throw new Error('Built-in schema registry is invalid')

export function validateFunctionEffectDeclaration(input, {
  registry = loaded.value,
  resourceArguments = {},
} = {}) {
  try {
    exactFields(input, [
      'body', 'error_type', 'input_type', 'module', 'name', 'output_type',
      'requires', 'schema',
    ])
    if (input.schema !== FUNCTION_EFFECT_DECLARATION_SCHEMA) {
      fail('unsupported-function-declaration')
    }
    const { requires: _requires, ...baseDeclaration } = input
    const base = validateBusinessFunction({
      ...baseDeclaration,
      schema: 're.function-declaration@0.1.0',
    })
    if (!base.ok) {
      return { ok: false, diagnostics: base.diagnostics }
    }
    const requires = normalizeRequires(input.requires, registry)
    checkEffectCeiling(base.value.body, requires, registry, resourceArguments)
    const value = { ...base.value, requires, schema: input.schema }
    const interface_ = {
      error_type: value.error_type,
      input_type: value.input_type,
      module: value.module,
      name: value.name,
      output_type: value.output_type,
      requires,
      schema: FUNCTION_EFFECT_INTERFACE_SCHEMA,
    }
    return {
      ok: true,
      value: {
        ...value,
        declaration_digest: digest(value),
        interface: interface_,
        interface_digest: functionEffectInterfaceDigest(interface_, { registry }),
      },
    }
  } catch (error) {
    const diagnostic = error?.diagnostic ?? { code: 'invalid-function-effect-contract' }
    return {
      ok: false,
      diagnostics: [{
        ...(typeof input?.module === 'string' && typeof input?.name === 'string'
          ? { export: `${input.module}.${input.name}` }
          : {}),
        ...diagnostic,
      }],
    }
  }
}

export function checkFunctionEffectCeiling(function_, requires, {
  registry = loaded.value,
  resourceArguments = {},
} = {}) {
  try {
    const body = compactBody(function_)
    const validatedRequires = normalizeRequires(requires, registry)
    checkEffectCeiling(body, validatedRequires, registry, resourceArguments)
    return { ok: true, value: validatedRequires }
  } catch (error) {
    return {
      ok: false,
      diagnostics: [error?.diagnostic ?? { code: 'invalid-function-effect-contract' }],
    }
  }
}

export function functionEffectInterfaceDigest(interface_, { registry = loaded.value } = {}) {
  try {
    exactFields(interface_, [
      'error_type', 'input_type', 'module', 'name', 'output_type', 'requires', 'return_type', 'schema',
    ], ['error_type', 'input_type', 'output_type', 'return_type'])
    if (interface_.schema !== FUNCTION_EFFECT_INTERFACE_SCHEMA
      || !MODULE.test(interface_.module)
      || !NAME.test(interface_.name)) fail('invalid-function-effect-interface')
    if (interface_.return_type !== undefined && typeof interface_.return_type !== 'string') {
      fail('invalid-function-effect-interface')
    }
    for (const field of ['error_type', 'input_type', 'output_type']) {
      if (interface_[field] !== undefined && !validateTypeReference(interface_[field]).ok) {
        fail('invalid-function-effect-interface')
      }
    }
    return digest({
      ...interface_,
      requires: normalizeRequires(interface_.requires, registry),
    })
  } catch (error) {
    throw Object.assign(new Error('invalid function effect interface'), {
      diagnostic: error?.diagnostic ?? { code: 'invalid-function-effect-interface' },
    })
  }
}

export function functionEffectDeclarationDigest(value) {
  const { declaration_digest, interface: _interface, interface_digest, ...declaration } = value
  return digest(declaration)
}

export function normalizeFunctionEffectRequirements(requires) {
  return normalizeRequires(requires)
}

export function functionEffectRequirementsContains(outer, inner) {
  const outerNormalized = normalizeRequires(outer)
  const innerNormalized = normalizeRequires(inner)
  const members = new Set(outerNormalized.capabilities.map(
    ({ reference, member }) => `${reference}\u0000${member}`,
  ))
  return innerNormalized.capabilities.every(({ reference, member }) =>
    members.has(`${reference}\u0000${member}`))
    && innerNormalized.effects.every((required) =>
      outerNormalized.effects.some((allowed) => effectContains(allowed, {
        mode: required.access,
        resource: required.resource,
      })))
}

function compactBody(function_) {
  const capability_calls = []
  const effect_edges = []
  for (const statement of function_.statements) {
    if (statement.kind === 'let' && statement.value.target.kind === 'capability-member') {
      addCall(statement.value)
    }
    if (statement.kind === 'return') {
      for (const branch of statement.value.branches) {
        if (branch.value.target.kind === 'capability-member') addCall(branch.value)
      }
    }
  }
  function addCall(call) {
    const { instance, member, schemaReference: reference } = call.target
    capability_calls.push({
      capability: { instance, member, reference },
      id: call.uid,
    })
    effect_edges.push({ call: call.uid })
  }
  return { capability_calls, effect_edges }
}

function checkEffectCeiling(body, requires, registry, resourceArguments) {
  const concreteArguments = validateResourceArguments(body, resourceArguments, registry)
  const capabilities = new Map(requires.capabilities.map((entry) => [
    `${entry.reference}\u0000${entry.member}`,
    entry,
  ]))
  for (const call of body.capability_calls) {
    const { member, reference } = call.capability
    if (!capabilities.has(`${reference}\u0000${member}`)) {
      fail('function-capability-not-declared', { call: call.id, member, reference })
    }
    const footprints = schemaFootprints(
      reference,
      member,
      registry,
      concreteArguments.get(call.id),
    )
    const domains = footprints.map(({ resource }) => resource.domain_digest)
    if (call.resource !== undefined) {
      const lineage = registry.resourceLineage(reference, call.resource.constructor)
      if (!lineage.ok) fail('function-resource-schema-mismatch', {
        constructor: call.resource.constructor,
        call: call.id,
        member,
        reference,
      })
      const resolved = registry.resolve(reference)
      if (!resolved.ok) fail(resolved.error.code, resolved.error)
      const constructorDomains = lineage.value.map((constructor) =>
        resolved.value.resource_catalog?.[constructor]?.domain_digest)
      if (!constructorDomains.some((domain) => domains.includes(domain))) {
        fail('function-resource-schema-mismatch', {
          constructor: call.resource.constructor,
          member,
          reference,
        })
      }
      if (footprints.some(({ mode }) => mode !== call.resource.access)) {
        fail('function-resource-schema-mismatch', {
          constructor: call.resource.constructor,
          member,
          reference,
        })
      }
    }
    for (const footprint of footprints) {
      if (!requires.effects.some((allowed) => effectContains(allowed, footprint))) {
        fail('function-effect-not-declared', {
          actual: {
            access: footprint.mode,
            domain_digest: footprint.resource.domain_digest,
          },
          call: call.id,
          member,
          reference,
        })
      }
    }
  }
}

function normalizeRequires(input, registry = loaded.value) {
  exactFields(input, ['capabilities', 'effects'])
  if (!Array.isArray(input.capabilities) || !Array.isArray(input.effects)) {
    fail('invalid-function-required-contract')
  }
  const capabilityKeys = new Set()
  const capabilities = input.capabilities.map((entry) => {
    exactFields(entry, ['member', 'reference'])
    if (!NAME.test(entry.member)) fail('invalid-function-required-capability')
    const resolved = registry.resolve(entry.reference)
    if (!resolved.ok) fail(resolved.error.code, resolved.error)
    if (resolved.value.members?.[entry.member] === undefined) {
      // An unknown member is not an authorized capability, even if an effect
      // with the same name appears elsewhere in the contract.
      fail('function-capability-not-declared', {
        member: entry.member,
        reference: entry.reference,
      })
    }
    const key = `${entry.reference}\u0000${entry.member}`
    if (capabilityKeys.has(key)) fail('duplicate-function-required-capability', {
      member: entry.member,
      reference: entry.reference,
    })
    capabilityKeys.add(key)
    return { member: entry.member, reference: entry.reference }
  }).sort((left, right) => compareText(
    `${left.reference}\u0000${left.member}`,
    `${right.reference}\u0000${right.member}`,
  ))
  const effectKeys = new Set()
  const effects = input.effects.map((entry) => {
    exactFields(entry, ['access', 'resource'])
    if (!['read', 'write'].includes(entry.access)) fail('invalid-function-required-effect')
    exactFields(entry.resource, ['domain_digest', 'segments'], ['segments'])
    if (!DIGEST.test(entry.resource.domain_digest)) fail('invalid-function-required-effect')
    if (entry.resource.segments !== undefined && entry.resource.segments !== null) {
      if (!Array.isArray(entry.resource.segments)) fail('invalid-function-required-effect')
      for (const segment of entry.resource.segments) {
        exactFields(segment, ['canonical_hex', 'type_digest'])
        if (!/^(?:[0-9a-f]{2})*$/u.test(segment.canonical_hex)
          || !DIGEST.test(segment.type_digest)) fail('invalid-function-required-effect')
      }
    }
    const key = stableJson(entry)
    if (effectKeys.has(key)) fail('duplicate-function-required-effect', entry)
    effectKeys.add(key)
    return structuredClone(entry)
  }).sort((left, right) => compareText(stableJson(left), stableJson(right)))
  return { capabilities, effects }
}

function validateResourceArguments(body, input, registry) {
  if (input === null || typeof input !== 'object' || Array.isArray(input)) {
    fail('invalid-function-resource-arguments')
  }
  const calls = new Map(body.capability_calls.map((call) => [call.id, call]))
  const builtins = new Set([
    'fs.read@0.1.0', 'fs.write@0.1.0', 'process.args@0.1.0', 'process.stdout@0.1.0',
  ])
  return new Map(Object.entries(input).map(([callId, values]) => {
    const call = calls.get(callId)
    if (call === undefined || values === null || typeof values !== 'object' || Array.isArray(values)) {
      fail('invalid-function-resource-arguments', { call: callId })
    }
    const { member, reference } = call.capability
    if (Object.keys(values).length === 0) return [callId, values]
    if (builtins.has(reference)) {
      fail('invalid-function-resource-arguments', { call: callId, reference })
    }
    const resolved = registry.resolve(reference)
    if (!resolved.ok) fail(resolved.error.code, resolved.error)
    const declaration = resolved.value.members?.[member]
    if (declaration === undefined) fail('function-capability-not-declared', { member, reference })
    const parameters = new Map(declaration.params.map((parameter) => [parameter.name, parameter]))
    for (const [name, value] of Object.entries(values)) {
      const parameter = parameters.get(name)
      if (parameter === undefined) {
        fail('invalid-function-resource-arguments', { call: callId, parameter: name })
      }
      if (typeof value !== 'string' || !['fs.path', 'text.utf8'].includes(parameter.type)) {
        fail('invalid-function-resource-argument-type', {
          call: callId,
          parameter: name,
          type: parameter.type,
        })
      }
    }
    return [callId, values]
  }))
}

function schemaFootprints(reference, member, registry, concrete = {}) {
  const resolved = registry.resolve(reference)
  if (!resolved.ok) fail(resolved.error.code, resolved.error)
  const declaration = resolved.value.members?.[member]
  if (declaration === undefined) {
    fail('function-capability-not-declared', { member, reference })
  }
  const arguments_ = Object.fromEntries(declaration.params.map(({ name }) => [
    name,
    Object.hasOwn(concrete, name) ? concrete[name] : null,
  ]))
  const footprints = registry.resourceFootprint(reference, member, arguments_)
  if (!footprints.ok) fail(footprints.error.code, footprints.error)
  return footprints.value
}

function effectContains(allowed, actual) {
  if (allowed.access !== actual.mode
    || allowed.resource.domain_digest !== actual.resource.domain_digest) return false
  const allowedSegments = allowed.resource.segments
  if (allowedSegments === undefined || allowedSegments === null) return true
  return actual.resource.segments !== null
    && stableJson(allowedSegments) === stableJson(actual.resource.segments)
}

function exactFields(value, fields, optional = []) {
  if (value === null || typeof value !== 'object' || Array.isArray(value)) {
    fail('invalid-function-effect-contract')
  }
  const actual = Object.keys(value).sort(compareText)
  const wanted = [...fields].sort(compareText)
  const required = wanted.filter((field) => !optional.includes(field))
  if (required.some((field) => !actual.includes(field))
    || actual.some((field) => !wanted.includes(field))) {
    fail('unexpected-function-effect-contract-field', {
      field: actual.find((field) => !wanted.includes(field)) ?? wanted.find((field) => !actual.includes(field)),
    })
  }
}

function digest(value) {
  return `sha256:${createHash('sha256').update(stableJson(value)).digest('hex')}`
}

function stableJson(value) {
  if (Array.isArray(value)) return `[${value.map(stableJson).join(',')}]`
  if (value !== null && typeof value === 'object') {
    return `{${Object.keys(value).sort(compareText).map(
      (key) => `${JSON.stringify(key)}:${stableJson(value[key])}`,
    ).join(',')}}`
  }
  return JSON.stringify(value)
}

function compareText(left, right) {
  return Buffer.compare(Buffer.from(left, 'utf8'), Buffer.from(right, 'utf8'))
}

function fail(code, details = {}) {
  throw Object.assign(new Error(code), { diagnostic: { code, ...details } })
}
