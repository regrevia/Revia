import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import test from 'node:test'

import { loadProjectDirectory } from '../src/toolchain/project-loader.js'
import { SchemaRegistry } from '../src/host/schema-registry.js'

import {
  functionEffectInterfaceDigest,
  validateFunctionEffectDeclaration,
} from '../src/toolchain/function-effect-contract.js'
import { checkSourceWithEffectContracts } from '../src/toolchain/demo-toolchain.js'
import { moduleInterfaceDigest, validatePackageManifest } from '../src/toolchain/module-contract.js'
import {
  checkProjectFunctionCallCeilings,
  lowerValidatedModuleSurface,
} from '../src/toolchain/module-surface.js'

const declared = () => ({
  kind: 'primitive',
  name: 'bool',
})
const digest = (character) => `sha256:${character.repeat(64)}`

function contract() {
  return {
    body: {
      calls: [],
      capability_calls: [{
        capability: { instance: '@output', member: 'write', reference: 'process.stdout@0.1.0' },
        error_type: declared('c'), id: 'publish', input_type: declared('a'),
        node_uid: `${'d'.repeat(25)}e`, output_type: declared('b'),
        resource: { access: 'write', constructor: 'process.stdout' },
      }],
      control_flow: {
        kind: 'result-flow', propagation: false, schema: 're.control-flow-contract@0.1.0',
        uses: [{ kind: 'match', variants: ['err', 'ok'] }],
        value: { endpoint: 'publish.result', type: { kind: 'sum', variants: ['err', 'ok'] } },
      },
      effect_edges: [{ access: 'write', call: 'publish', from: 'request', resource: 'process.stdout', to: 'publish' }],
    },
    error_type: declared('c'), input_type: declared('a'),
    module: 'agent.output', name: 'publish', output_type: declared('b'),
    requires: {
      capabilities: [{ member: 'write', reference: 'process.stdout@0.1.0' }],
      effects: [{ access: 'write', resource: { domain_digest: digest('2') } }],
    },
    schema: 're.function-declaration@0.2.0',
  }
}

test('an explicit function ceiling produces a caller-readable interface', () => {
  const result = validateFunctionEffectDeclaration(contract())
  assert.equal(result.ok, true, JSON.stringify(result.diagnostics))
  assert.equal(result.value.interface.schema, 're.function-effect-interface@0.1.0')
  assert.deepEqual(result.value.interface.requires, result.value.requires)
  assert.equal(result.value.interface_digest, functionEffectInterfaceDigest(result.value.interface))
  const renamed = contract()
  renamed.body.capability_calls[0].capability.instance = '@renamed'
  renamed.body.capability_calls[0].id = 'send'
  renamed.body.effect_edges[0].call = 'send'
  renamed.body.effect_edges[0].to = 'send'
  renamed.body.control_flow.value.endpoint = 'send.result'
  assert.equal(validateFunctionEffectDeclaration(renamed).value.interface_digest, result.value.interface_digest)
  const ceiling = contract()
  ceiling.requires.effects.push({ access: 'read', resource: { domain_digest: digest('2') } })
  const widened = validateFunctionEffectDeclaration(ceiling)
  assert.equal(widened.ok, true, JSON.stringify(widened.diagnostics))
  assert.notEqual(widened.value.interface_digest, result.value.interface_digest)
  assert.equal(validateFunctionEffectDeclaration(contract(), {
    resourceArguments: { publish: {} },
  }).ok, true)
  assert.equal(validateFunctionEffectDeclaration(contract(), {
    resourceArguments: { publish: { data: 'text' } },
  }).diagnostics[0].code, 'invalid-function-resource-arguments')
})

test('declared registry supplies the same capability and resource effect authority', async () => {
  const fixture = JSON.parse(await readFile(
    new URL('./fixtures/function-effect-declared-registry.json', import.meta.url), 'utf8',
  ))
  const registry = SchemaRegistry.load(fixture.registry.definitions).value
  const checked = validateFunctionEffectDeclaration(fixture.declaration, { registry })
  assert.equal(checked.ok, true, JSON.stringify(checked.diagnostics))
  assert.equal(checked.value.interface_digest, fixture.expected_interface_digest)
  assert.equal(
    functionEffectInterfaceDigest(checked.value.interface, { registry }),
    fixture.expected_interface_digest,
  )

  const unsegmentedExact = structuredClone(fixture.declaration)
  unsegmentedExact.requires.effects[0].resource.segments = []
  assert.equal(
    validateFunctionEffectDeclaration(unsegmentedExact, { registry }).ok,
    true,
  )
  const segmentedRegistry = SchemaRegistry.load(fixture.segmented_registry.definitions).value
  const segmentedExact = structuredClone(fixture.declaration)
  segmentedExact.requires.effects[0].resource.segments = []
  assert.equal(
    validateFunctionEffectDeclaration(segmentedExact, { registry: segmentedRegistry }).diagnostics[0].code,
    'function-effect-not-declared',
  )
  const concrete = structuredClone(fixture.declaration)
  concrete.requires.effects[0].resource.segments = fixture.exact_segments
  const concreteResult = validateFunctionEffectDeclaration(concrete, {
    registry: segmentedRegistry,
    resourceArguments: fixture.resource_arguments,
  })
  assert.equal(concreteResult.ok, true, JSON.stringify(concreteResult.diagnostics))
  const changedArguments = structuredClone(fixture.resource_arguments)
  changedArguments.emit.path = 'other.txt'
  assert.equal(
    validateFunctionEffectDeclaration(concrete, {
      registry: segmentedRegistry,
      resourceArguments: changedArguments,
    }).diagnostics[0].code,
    'function-effect-not-declared',
  )
  assert.equal(
    validateFunctionEffectDeclaration(concrete, {
      registry: segmentedRegistry,
      resourceArguments: { missing: {} },
    }).diagnostics[0].code,
    'invalid-function-resource-arguments',
  )

  const wrongEffect = structuredClone(fixture.declaration)
  wrongEffect.requires.effects[0].access = 'read'
  assert.equal(
    validateFunctionEffectDeclaration(wrongEffect, { registry }).diagnostics[0].code,
    'function-effect-not-declared',
  )
  const wrongResource = structuredClone(fixture.declaration)
  wrongResource.body.capability_calls[0].resource.constructor = 'demo.missing'
  wrongResource.body.effect_edges[0].resource = 'demo.missing'
  assert.equal(
    validateFunctionEffectDeclaration(wrongResource, { registry }).diagnostics[0].code,
    'function-resource-schema-mismatch',
  )
})

test('capability and effect exceedances fail closed before execution', () => {
  const wrongCapability = contract()
  wrongCapability.body.capability_calls[0].capability.reference = 'fs.write@0.1.0'
  const capability = validateFunctionEffectDeclaration(wrongCapability)
  assert.equal(capability.ok, false)
  assert.equal(capability.diagnostics[0].code, 'function-capability-not-declared')

  const wrongEffect = contract()
  wrongEffect.requires.effects[0].access = 'read'
  const effect = validateFunctionEffectDeclaration(wrongEffect)
  assert.equal(effect.ok, false)
  assert.equal(effect.diagnostics[0].code, 'function-effect-not-declared')
  assert.equal(effect.diagnostics[0].actual.access, 'write')
  assert.equal(effect.diagnostics[0].actual.domain_digest, digest('2'))
  assert.equal(effect.diagnostics[0].export, 'agent.output.publish')
  assert.equal(effect.diagnostics[0].call, 'publish')
})

test('contract members, effect domains, and schema/resource bindings are closed', () => {
  const member = contract()
  member.requires.capabilities[0].member = 'missing'
  assert.equal(validateFunctionEffectDeclaration(member).diagnostics[0].code, 'function-capability-not-declared')

  const schema = contract()
  schema.requires.capabilities[0].reference = 'unknown@0.1.0'
  assert.equal(validateFunctionEffectDeclaration(schema).diagnostics[0].code, 'missing-schema-revision')

  const bodyMember = contract()
  bodyMember.requires.capabilities = []
  assert.equal(validateFunctionEffectDeclaration(bodyMember).diagnostics[0].code, 'function-capability-not-declared')

  const domain = contract()
  domain.body.capability_calls[0].resource.constructor = 'fs.storage'
  domain.body.effect_edges[0].resource = 'fs.storage'
  const resource = validateFunctionEffectDeclaration(domain)
  assert.equal(resource.diagnostics[0].code, 'function-resource-schema-mismatch')

  const missingDomain = contract()
  missingDomain.requires.effects = [{ access: 'write', resource: { domain_digest: digest('f') } }]
  assert.equal(validateFunctionEffectDeclaration(missingDomain).diagnostics[0].code, 'function-effect-not-declared')

  const duplicate = contract()
  duplicate.requires.capabilities.push(structuredClone(duplicate.requires.capabilities[0]))
  assert.equal(validateFunctionEffectDeclaration(duplicate).diagnostics[0].code, 'duplicate-function-required-capability')
})

function canonical(value) {
  if (Array.isArray(value)) return `[${value.map(canonical).join(',')}]`
  if (value !== null && typeof value === 'object') {
    return `{${Object.keys(value).sort().map((key) => `${JSON.stringify(key)}:${canonical(value[key])}`).join(',')}}`
  }
  return JSON.stringify(value)
}

function manifestFor(declaration, schema = 're.module-interface@0.2.0') {
  const checked = validateFunctionEffectDeclaration(declaration)
  const exported = {
    contract_digest: checked.value.interface_digest,
    effect_contract: checked.value.interface,
    kind: 'function',
    name: declaration.name,
  }
  const interface_ = {
    dependencies: [], exports: [exported], module: declaration.module, schema,
  }
  const entry = {
    implementation_digest: digest('a'),
    interface: interface_,
    interface_digest: moduleInterfaceDigest(interface_),
    name: declaration.module,
  }
  return {
    entry,
    manifest: { external_interfaces: [], modules: [entry], package: 'agent.output', schema: 're.package-manifest@0.1.0' },
  }
}

function sourceFor(declaration) {
  return `re 1.0 compact\nmodule ${declaration.module}\nexport ${declaration.name}\ncapability ${declaration.module}.output write process.stdout@0.1.0 uid ${'d'.repeat(25)}e\nfunction-declaration ${declaration.module}.${declaration.name} ${canonical(declaration)}\n`
}

test('project lowering enforces the public function export and its digest', () => {
  const declaration = contract()
  const { entry, manifest } = manifestFor(declaration)
  assert.deepEqual(validatePackageManifest(manifest), { ok: true })
  const lowered = lowerValidatedModuleSurface(sourceFor(declaration), manifest, entry)
  assert.equal(lowered.ok, true, JSON.stringify(lowered.diagnostics))
  assert.equal(lowered.value.function_declarations[0].interface_digest, entry.interface.exports[0].contract_digest)

  const wrongBody = contract()
  wrongBody.requires.effects = []
  const rejected = lowerValidatedModuleSurface(sourceFor(wrongBody), manifest, entry)
  assert.equal(rejected.ok, false)
  assert.equal(rejected.diagnostics[0].code, 'function-effect-not-declared')

  const aliasAttack = contract()
  const source = sourceFor(aliasAttack).replace(
    'capability agent.output.output write process.stdout@0.1.0',
    'capability agent.output.output write process.stdout@9.9.9',
  )
  const alias = lowerValidatedModuleSurface(source, manifest, entry)
  assert.equal(alias.diagnostics[0].code, 'function-capability-review-mismatch')
})

test('module schemas keep legacy contracts separate from explicit ceilings', () => {
  const declaration = contract()
  const { manifest } = manifestFor(declaration, 're.module-interface@0.1.0')
  const legacy = validatePackageManifest(manifest)
  assert.equal(legacy.ok, false)
  assert.ok(legacy.diagnostics.some(({ code }) => code === 'unexpected-module-export-field'))

  const missing = manifestFor(declaration)
  delete missing.manifest.modules[0].interface.exports[0].effect_contract
  missing.entry.interface_digest = moduleInterfaceDigest(missing.entry.interface)
  const missingResult = validatePackageManifest(missing.manifest)
  assert.equal(missingResult.ok, false)
  assert.ok(missingResult.diagnostics.some(({ code }) => code === 'missing-function-effect-contract'))

  const forged = manifestFor(declaration)
  forged.manifest.modules[0].interface.exports[0].contract_digest = digest('f')
  const forgedResult = validatePackageManifest(forged.manifest)
  assert.equal(forgedResult.ok, false)
  assert.ok(forgedResult.diagnostics.some(({ code }) => code === 'function-effect-contract-digest-mismatch'))
})

test('project-check enforces the effect ceiling inside the project allowlist', async (context) => {
  const root = await mkdtemp(join(tmpdir(), 'revia-effect-project-'))
  context.after(() => rm(root, { force: true, recursive: true }))
  const { mkdir } = await import('node:fs/promises')
  await mkdir(join(root, 'modules'))
  const declaration = contract()
  const source = sourceFor(declaration)
  const { manifest } = manifestFor(declaration)
  const sourceDigest = `sha256:${createHash('sha256').update(source).digest('hex')}`
  manifest.modules[0].implementation_digest = sourceDigest
  const project = {
    allowed_capabilities: ['process.stdout@0.1.0'],
    modules: [{ name: declaration.module, path: 'modules/main.re', source_sha256: sourceDigest }],
    package_manifest: manifest,
    resources: [{ alias: 'output', key: 'process.stdout', uid: `${'a'.repeat(25)}e` }],
    schema: 're.project-manifest@0.1.0',
  }
  const manifestBytes = `${canonical(project)}\n`
  await writeFile(join(root, 'project.json'), manifestBytes)
  await writeFile(join(root, 'modules/main.re'), source)
  const valid = await loadProjectDirectory(root)
  assert.equal(valid.ok, true, JSON.stringify(valid))

  const narrowed = contract()
  narrowed.requires.effects = []
  const narrowedSource = sourceFor(narrowed)
  const narrowedDigest = `sha256:${createHash('sha256').update(narrowedSource).digest('hex')}`
  project.modules[0].source_sha256 = narrowedDigest
  project.package_manifest.modules[0].implementation_digest = narrowedDigest
  await writeFile(join(root, 'project.json'), `${canonical(project)}\n`)
  await writeFile(join(root, 'modules/main.re'), narrowedSource)
  const rejected = await loadProjectDirectory(root)
  assert.equal(rejected.ok, false)
  assert.ok(rejected.diagnostics.some(({ code }) => code === 'function-effect-not-declared'))

  project.modules[0].source_sha256 = sourceDigest
  project.package_manifest.modules[0].implementation_digest = sourceDigest
  await writeFile(join(root, 'modules/main.re'), source)
  project.allowed_capabilities = []
  await writeFile(join(root, 'project.json'), `${canonical(project)}\n`)
  const outside = await loadProjectDirectory(root)
  assert.equal(outside.ok, false)
  assert.ok(outside.diagnostics.some(({ code }) => code === 'function-capability-not-project-allowed'))
})

test('public contract sets are canonical and non-function exports cannot claim effects', () => {
  const declaration = contract()
  declaration.requires.capabilities.push({ member: 'write_file', reference: 'fs.write@0.1.0' })
  declaration.requires.effects.push({ access: 'write', resource: { domain_digest: digest('3') } })
  const { manifest } = manifestFor(declaration)
  const reordered = structuredClone(manifest)
  reordered.modules[0].interface.exports[0].effect_contract.requires.capabilities.reverse()
  reordered.modules[0].interface.exports[0].effect_contract.requires.effects.reverse()
  assert.equal(moduleInterfaceDigest(reordered.modules[0].interface), manifest.modules[0].interface_digest)
  assert.deepEqual(validatePackageManifest(reordered), { ok: true })

  const nonFunction = structuredClone(manifest)
  nonFunction.modules[0].interface.exports[0].kind = 'type'
  const result = validatePackageManifest(nonFunction)
  assert.equal(result.ok, false)
  assert.ok(result.diagnostics.some(({ code }) => code === 'non-function-effect-contract'))

  const badType = structuredClone(manifest)
  badType.modules[0].interface.exports[0].effect_contract.input_type = { kind: 'declared' }
  const invalid = validatePackageManifest(badType)
  assert.equal(invalid.ok, false)
  assert.ok(invalid.diagnostics.some(({ code }) => code === 'invalid-function-effect-contract'))
})

test('a helper cannot launder a wider effect ceiling through a narrow caller', () => {
  const caller = contract()
  caller.name = 'review'
  caller.body.calls = ['agent.output.publish']
  caller.body.capability_calls = []
  caller.body.effect_edges = []
  caller.requires = { capabilities: [], effects: [] }
  const helper = contract()
  const { manifest } = manifestFor(helper)
  const callerInterface = validateFunctionEffectDeclaration(caller).value.interface
  manifest.modules[0].interface.exports.push({
    contract_digest: functionEffectInterfaceDigest(callerInterface),
    effect_contract: callerInterface,
    kind: 'function',
    name: 'review',
  })
  manifest.modules[0].interface_digest = moduleInterfaceDigest(manifest.modules[0].interface)
  const source = `re 1.0 compact\nmodule agent.output\nexport review\nexport publish\ncapability agent.output.output write process.stdout@0.1.0 uid ${'d'.repeat(25)}e\nfunction-declaration agent.output.review ${canonical(caller)}\nfunction-declaration agent.output.publish ${canonical(helper)}\n`
  const result = lowerValidatedModuleSurface(source, manifest, manifest.modules[0])
  assert.equal(result.ok, false)
  assert.equal(result.diagnostics[0].code, 'function-call-effect-contract-exceeded')

  const cyclic = structuredClone(caller)
  cyclic.body.calls = ['agent.output.review']
  const cyclicSource = source.replace(canonical(caller), canonical(cyclic))
  const cycle = lowerValidatedModuleSurface(cyclicSource, manifest, manifest.modules[0])
  assert.equal(cycle.ok, false)
  assert.equal(cycle.diagnostics[0].code, 'function-call-cycle')
})

test('legacy bodies cannot satisfy a v0.2 export or borrow another review alias', () => {
  const declaration = contract()
  const { manifest, entry } = manifestFor(declaration)
  const legacy = lowerValidatedModuleSurface(
    sourceFor(declaration).replace('re.function-declaration@0.2.0', 're.function-declaration@0.1.0'),
    manifest,
    entry,
  )
  assert.equal(legacy.ok, false)
  assert.equal(legacy.diagnostics[0].code, 'function-export-effect-contract-mismatch')

  const renamed = lowerValidatedModuleSurface(
    sourceFor(declaration).replace('capability agent.output.output', 'capability agent.output.renamed'),
    manifest,
    entry,
  )
  assert.equal(renamed.ok, false)
  assert.equal(renamed.diagnostics[0].code, 'function-capability-review-mismatch')
})

function pureFunction(module, name, calls) {
  const value = contract()
  value.module = module
  value.name = name
  value.body.calls = calls
  value.body.capability_calls = []
  value.body.effect_edges = []
  value.requires = { capabilities: [], effects: [] }
  return value
}

function functionExport(declaration) {
  const checked = validateFunctionEffectDeclaration(declaration)
  return {
    contract_digest: checked.value.interface_digest,
    effect_contract: checked.value.interface,
    kind: 'function',
    name: declaration.name,
  }
}

test('project checking detects cross-module cycles and resolves external contracts', async (context) => {
  const functions = [
    pureFunction('agent.a', 'call', ['agent.b.call']),
    pureFunction('agent.b', 'call', ['agent.c.call']),
    pureFunction('agent.c', 'call', ['agent.a.call']),
  ]
  const root = await mkdtemp(join(tmpdir(), 'revia-effect-cycles-'))
  context.after(() => rm(root, { force: true, recursive: true }))
  const { mkdir } = await import('node:fs/promises')
  await mkdir(join(root, 'modules'))
  const packageManifest = {
    external_interfaces: [],
    modules: functions.map((declaration) => {
      const interface_ = { dependencies: [], exports: [functionExport(declaration)], module: declaration.module, schema: 're.module-interface@0.2.0' }
      return {
        implementation_digest: `sha256:${createHash('sha256').update(`module ${declaration.module}`).digest('hex')}`,
        interface: interface_,
        interface_digest: moduleInterfaceDigest(interface_),
        name: declaration.module,
      }
    }),
    package: 'agent',
    schema: 're.package-manifest@0.1.0',
  }
  for (const [from, to, binding] of [['agent.a', 'agent.b', 'b'], ['agent.b', 'agent.c', 'c']]) {
    const sourceModule = packageManifest.modules.find(({ name }) => name === from)
    const targetModule = packageManifest.modules.find(({ name }) => name === to)
    sourceModule.interface.dependencies.push({
      binding, interface_digest: targetModule.interface_digest, module: to, scope: 'package',
    })
    sourceModule.interface_digest = moduleInterfaceDigest(sourceModule.interface)
  }
  const modules = []
  for (const declaration of functions) {
    const entry = packageManifest.modules.find(({ name }) => name === declaration.module)
    const imports = entry.interface.dependencies.map((dependency) =>
      `import ${dependency.module}@${dependency.interface_digest} as ${dependency.binding}\n`).join('')
    const source = `re 1.0 compact\nmodule ${declaration.module}\n${imports}export ${declaration.name}\nfunction-declaration ${declaration.module}.${declaration.name} ${canonical(declaration)}\n`
    const sourceDigest = `sha256:${createHash('sha256').update(source).digest('hex')}`
    entry.implementation_digest = sourceDigest
    modules.push({ name: declaration.module, path: `modules/${declaration.module}.re`, source_sha256: sourceDigest })
    await writeFile(join(root, `modules/${declaration.module}.re`), source)
  }
  await writeFile(join(root, 'project.json'), `${canonical({
    allowed_capabilities: [], modules, package_manifest: packageManifest, resources: [], schema: 're.project-manifest@0.1.0',
  })}\n`)
  const cyclic = await loadProjectDirectory(root)
  assert.equal(cyclic.ok, false)
  assert.ok(
    cyclic.diagnostics.some(({ code }) => code === 'function-call-cycle'),
    JSON.stringify(cyclic),
  )

  const externalDeclaration = pureFunction('agent.external', 'run', [])
  const externalInterface = {
    dependencies: [], exports: [functionExport(externalDeclaration)], module: 'agent.external', schema: 're.module-interface@0.2.0',
  }
  const externalDigest = moduleInterfaceDigest(externalInterface)
  const caller = pureFunction('agent.local', 'call', ['agent.external.run'])
  const localInterface = {
    dependencies: [{
      binding: 'external', interface_digest: externalDigest, module: 'agent.external', package_digest: digest('e'), scope: 'external',
    }],
    exports: [functionExport(caller)],
    module: 'agent.local',
    schema: 're.module-interface@0.2.0',
  }
  const manifest = {
    external_interfaces: [{
      interface: externalInterface, interface_digest: externalDigest, module: 'agent.external', package_digest: digest('e'),
    }],
    modules: [{
      implementation_digest: digest('a'), interface: localInterface, interface_digest: moduleInterfaceDigest(localInterface), name: 'agent.local',
    }],
    package: 'agent.local', schema: 're.package-manifest@0.1.0',
  }
  const source = `re 1.0 compact\nmodule agent.local\nimport external agent.external@${externalDigest} from ${digest('e')} as external\nexport call\nfunction-declaration agent.local.call ${canonical(caller)}\n`
  const lowered = lowerValidatedModuleSurface(source, manifest, manifest.modules[0])
  assert.equal(lowered.ok, true, JSON.stringify(lowered.diagnostics))
  assert.equal(checkProjectFunctionCallCeilings(lowered.value.function_declarations, manifest), null)
  const sourceDigest = `sha256:${createHash('sha256').update(source).digest('hex')}`
  manifest.modules[0].implementation_digest = sourceDigest
  await rm(join(root, 'modules'), { force: true, recursive: true })
  await mkdir(join(root, 'modules'))
  await writeFile(join(root, 'modules/agent.local.re'), source)
  await writeFile(join(root, 'project.json'), `${canonical({
    allowed_capabilities: [],
    modules: [{ name: 'agent.local', path: 'modules/agent.local.re', source_sha256: sourceDigest }],
    package_manifest: manifest,
    resources: [],
    schema: 're.project-manifest@0.1.0',
  })}\n`)
  const externalLoaded = await loadProjectDirectory(root)
  assert.equal(externalLoaded.ok, true, JSON.stringify(externalLoaded))

  const writer = contract()
  writer.module = 'agent.external'
  writer.name = 'run'
  const writerInterface = {
    dependencies: [], exports: [functionExport(writer)], module: 'agent.external', schema: 're.module-interface@0.2.0',
  }
  const writerDigest = moduleInterfaceDigest(writerInterface)
  manifest.external_interfaces.unshift({
    interface: writerInterface, interface_digest: writerDigest, module: 'agent.external', package_digest: digest('f'),
  })
  localInterface.dependencies[0].interface_digest = writerDigest
  localInterface.dependencies[0].package_digest = digest('f')
  manifest.modules[0].interface_digest = moduleInterfaceDigest(localInterface)
  for (const _ of [0, 1]) {
    const conflict = lowerValidatedModuleSurface(source.replace(externalDigest, writerDigest).replace(digest('e'), digest('f')), manifest, manifest.modules[0])
    assert.equal(conflict.ok, false, JSON.stringify(conflict.diagnostics))
    assert.equal(conflict.diagnostics[0].code, 'function-call-effect-contract-exceeded')
    manifest.external_interfaces.reverse()
  }
})

test('a compact program uses the same explicit contract without grammar changes', async () => {
  const source = await import('node:fs/promises').then(({ readFile }) => readFile(new URL('../examples/hello.re', import.meta.url), 'utf8'))
  const requires = {
    capabilities: [{ member: 'write', reference: 'process.stdout@0.1.0' }],
    effects: [{ access: 'write', resource: { domain_digest: digest('2') } }],
  }
  const accepted = checkSourceWithEffectContracts(source, { contract: { name: '@main', requires } })
  assert.equal(accepted.ok, true, JSON.stringify(accepted.diagnostics))
  assert.equal(accepted.interfaces[0].name, 'main')
  const rejected = checkSourceWithEffectContracts(source, {
    contract: { name: '@main', requires: { ...requires, effects: [] } },
  })
  assert.equal(rejected.ok, false)
  assert.equal(rejected.diagnostics[0].code, 'function-effect-not-declared')
})
