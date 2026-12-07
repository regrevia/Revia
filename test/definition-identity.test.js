import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { spawnSync } from 'node:child_process'
import test from 'node:test'

import { checkSource } from '../src/toolchain/demo-toolchain.js'
import { minimalStdOperationContract } from '../src/toolchain/minimal-std-subset.js'
import { demoSchemaDefinitions } from '../src/host/demo-schema.js'
import {
  definitionCatalog,
  definitionDigest,
  resolveDefinitionByDigest,
  schemaDefinitionDigest,
  serializeDefinitionValue,
} from '../src/toolchain/definition-identity.js'

const HELLO = await readFile(new URL('../examples/hello.re', import.meta.url), 'utf8')
const DUPLICATE = HELLO
  .replace('unit @hello', 'unit @duplicate')
  .replace('%printed = @stdout.write("Hello, World!\\n")', '%first = @stdout.write("z")\n  %second = @stdout.write("ä")')
  .replace('return match %printed', 'return match %second')
const REORDERED = DUPLICATE.replace(
  '%first = @stdout.write("z")\n  %second = @stdout.write("ä")',
  '%second = @stdout.write("ä")\n  %first = @stdout.write("z")',
)
const IDENTICAL = HELLO
  .replace('%printed = @stdout.write("Hello, World!\\n")', '%first = @stdout.write("same")\n  %second = @stdout.write("same")')
  .replace('return match %printed', 'return match %second')
const IDENTICAL_REORDERED = IDENTICAL.replace(
  '%first = @stdout.write("same")\n  %second = @stdout.write("same")',
  '%second = @stdout.write("same")\n  %first = @stdout.write("same")',
)

function remapUids(value, mappings = new Map(), replace = false) {
  if (Array.isArray(value)) return value.map((item) => remapUids(item, mappings, replace))
  if (value === null || typeof value !== 'object') return value
  const result = {}
  for (const [key, child] of Object.entries(value)) {
    if (key === 'uid') {
      if (replace) {
        result[key] = child
      } else {
        if (!mappings.has(child)) {
          mappings.set(child, `${mappings.size.toString(32).padStart(25, 'b')}a`)
        }
        result[key] = mappings.get(child)
      }
    } else if (replace && ['endpoint', 'producer'].includes(key) && typeof child === 'string') {
      result[key] = mappings.get(child) ?? child
    } else {
      result[key] = remapUids(child, mappings, replace)
    }
  }
  return result
}

function changePureRevision(value) {
  if (Array.isArray(value)) return value.map(changePureRevision)
  if (value === null || typeof value !== 'object') return value
  return Object.fromEntries(Object.entries(value).map(([key, child]) => [
    key,
    key === 'schemaReference' && child === 'process.exit@0.1.0'
      ? 'process.exit@9.9.9'
      : changePureRevision(child),
  ]))
}

test('native built-in schema artifact is synchronized with the Node registry', async () => {
  const artifact = JSON.parse(await readFile(
    new URL('../native/revia-core/data/builtin-host-schema.json', import.meta.url), 'utf8',
  ))
  assert.deepEqual(artifact, {
    schema: 'revia.host-schema-definitions@0.1.0',
    definitions: demoSchemaDefinitions(),
  })
})

test('equivalent definitions share a name-free digest across modules and aliases', () => {
  const first = checkSource(HELLO)
  const second = checkSource(HELLO
    .replace('unit @hello', 'unit @another_module')
    .replaceAll('@stdout', '@output'))
  assert.equal(first.ok, true)
  assert.equal(second.ok, true)
  const firstIdentity = definitionCatalog(first.program).value[0]
  const secondIdentity = definitionCatalog(second.program).value[0]
  assert.match(firstIdentity.digest, /^sha256:[0-9a-f]{64}$/u)
  assert.equal(firstIdentity.digest, secondIdentity.digest)
  assert.notEqual(first.program.unit, second.program.unit)

  const renamed = structuredClone(first.program.functions[0])
  renamed.name = '@renamed'
  renamed.uid = 'zzzzzzzzzzzzzzzzzzzzzzzzzz'
  assert.equal(definitionDigest(renamed), firstIdentity.digest)

  const resolved = resolveDefinitionByDigest(second.program, firstIdentity.digest)
  assert.equal(resolved.ok, true)
  assert.equal(resolved.value.length, 1)
  assert.equal(resolved.value[0].function.name, '@main')
  assert.equal(resolved.value[0].digest, firstIdentity.digest)
  const missing = resolveDefinitionByDigest(second.program, `sha256:${'0'.repeat(64)}`)
  assert.equal(missing.ok, false)
  assert.equal(missing.diagnostics[0].code, 'definition-not-found')
  const invalid = resolveDefinitionByDigest(second.program, 'not-a-digest')
  assert.equal(invalid.diagnostics[0].code, 'invalid-definition-digest')
  const undefinedDigest = resolveDefinitionByDigest(second.program, undefined)
  assert.equal(JSON.parse(serializeDefinitionValue(undefinedDigest)).diagnostics[0].code, 'invalid-definition-digest')
})

test('duplicate statement order, all UIDs, and locale cannot change identity', () => {
  const first = definitionCatalog(checkSource(DUPLICATE).program).value[0].digest
  assert.equal(definitionCatalog(checkSource(REORDERED).program).value[0].digest, first)
  const original = checkSource(HELLO).program.functions[0]
  const mappings = new Map()
  assert.equal(
    definitionDigest(remapUids(remapUids(original, mappings, false), mappings, true)),
    definitionDigest(original),
  )

  for (const locale of ['C', 'en_US.UTF-8', 'sv_SE.UTF-8']) {
    const script = `
      import { checkSource } from './src/toolchain/demo-toolchain.js';
      import { definitionCatalog } from './src/toolchain/definition-identity.js';
      const source = Buffer.from(process.env.REVIA_SOURCE, 'base64').toString('utf8');
      const checked = checkSource(source);
      if (!checked.ok) throw new Error(JSON.stringify(checked.diagnostics));
      console.log(definitionCatalog(checked.program).value[0].digest);
    `
    const result = spawnSync(process.execPath, ['--input-type=module', '-e', script], {
      encoding: 'utf8',
      env: { ...process.env, LANG: locale, LC_ALL: locale, REVIA_SOURCE: Buffer.from(DUPLICATE).toString('base64') },
    })
    assert.equal(result.status, 0, result.stderr)
    assert.equal(result.stdout.trim(), first)
  }
})

test('identical normalized calls have no source-order endpoint', () => {
  const expected = definitionCatalog(checkSource(IDENTICAL).program).value[0].digest
  assert.equal(definitionCatalog(checkSource(IDENTICAL_REORDERED).program).value[0].digest, expected)
})

test('canonical object keys use UTF-8 order at non-BMP boundaries', () => {
  const expected = createHash('sha256')
    .update('{"members":{"\uE000":{},"\u{10000}":{}}}')
    .digest('hex')
  assert.equal(
    schemaDefinitionDigest({ members: { '\u{10000}': {}, '\uE000': {} } }),
    `sha256:${expected}`,
  )
})

test('pure operation revision labels are metadata and multiple matches all resolve', () => {
  const checked = checkSource(HELLO)
  const original = checked.program.functions[0]
  const digest = definitionDigest(original)
  assert.equal(definitionDigest(changePureRevision(original)), digest)
  const renamed = structuredClone(original)
  renamed.name = '@renamed'
  const resolved = resolveDefinitionByDigest({
    ...checked.program,
    functions: [original, renamed],
  }, digest)
  assert.equal(resolved.ok, true)
  assert.deepEqual(resolved.value.map(({ name }) => name), ['@main', '@renamed'])
  assert.equal(resolved.value[1].function.name, '@renamed')
})

test('body and dependency content, not aliases or revision labels, move the digest', () => {
  const original = definitionCatalog(checkSource(HELLO).program).value[0].digest
  const edited = definitionCatalog(checkSource(HELLO.replace('Hello, World!', 'Hello, Revia!')).program).value[0].digest
  assert.notEqual(original, edited)
  const definition = demoSchemaDefinitions().find(({ identity }) => identity === 'process.stdout')
  const digest = schemaDefinitionDigest(definition)
  assert.equal(schemaDefinitionDigest({ ...definition, identity: 'renamed', revision: '9.9.9' }), digest)
  const changed = structuredClone(definition)
  changed.members.write.returns = 'result<text.utf8, io.write_error>'
  assert.notEqual(schemaDefinitionDigest(changed), digest)
  assert.notEqual(
    definitionDigest(checkSource(HELLO).program.functions[0], [changed]),
    original,
  )
})

test('named argument order normalizes through checked bindings', async () => {
  const source = await readFile(new URL('../examples/write-check.re', import.meta.url), 'utf8')
  const reordered = source.replace(/path: "([^"]+)", data: "([^"]+)"/u, 'data: "$2", path: "$1"')
  assert.notEqual(reordered, source)
  assert.equal(
    definitionCatalog(checkSource(reordered).program).value[0].digest,
    definitionCatalog(checkSource(source).program).value[0].digest,
  )
})

test('definition commands keep file and schema failures in JSON', async (context) => {
  const directory = await mkdtemp(join(tmpdir(), 'revia-definition-errors-'))
  context.after(() => rm(directory, { recursive: true, force: true }))
  const cli = new URL('../src/cli/re.js', import.meta.url).pathname
  const missing = join(directory, 'missing.re')
  const digest = `sha256:${'0'.repeat(64)}`
  for (const [command, schema] of [
    ['definition', 're.definition-catalog-result@0.1.0'],
    ['definition-resolve', 're.definition-resolution-result@0.1.0'],
  ]) {
    const args = command === 'definition'
      ? [cli, command, missing]
      : [cli, command, '--digest', digest, missing]
    const result = spawnSync(process.execPath, args, { encoding: 'utf8' })
    assert.equal(result.status, 65, result.stderr)
    const body = JSON.parse(result.stdout)
    assert.equal(body.schema, schema)
    assert.equal(body.ok, false)
    assert.equal(body.diagnostics[0].code, 'input-file-unreadable')
    assert.equal(result.stderr, '')
  }

  const invalid = join(directory, 'invalid.re')
  await writeFile(invalid, Buffer.from([0xff]))
  for (const command of ['definition', 'definition-resolve']) {
    const args = command === 'definition'
      ? [cli, command, invalid]
      : [cli, command, '--digest', digest, invalid]
    const result = spawnSync(process.execPath, args, { encoding: 'utf8' })
    assert.equal(result.status, 65)
    assert.equal(JSON.parse(result.stdout).ok, false)
    assert.equal(result.stderr, '')
  }

  const unknown = join(directory, 'unknown.re')
  await writeFile(unknown, HELLO.replace('process.stdout@0.1.0', 'process.stdout@9.9.9'))
  const rejected = spawnSync(process.execPath, [cli, 'definition', unknown], { encoding: 'utf8' })
  assert.equal(rejected.status, 65)
  assert.equal(JSON.parse(rejected.stdout).schema, 're.check-result@0.1.0')
  assert.equal(JSON.parse(rejected.stdout).diagnostics[0].code, 'missing-schema-revision')
})

test('0.2 result bindings hash projected result types rather than aliases or UIDs', async () => {
  const fixture = JSON.parse(await readFile('test/fixtures/definition-identity-native.json', 'utf8'))
  const originalCase = fixture.cases.find(({ id }) => id === 'result-binding')
  const renamedCase = fixture.cases.find(({ id }) => id === 'result-binding-renamed')
  const original = checkSource(originalCase.source)
  const renamed = checkSource(renamedCase.source)
  assert.equal(original.ok, true)
  assert.equal(renamed.ok, true)
  const first = definitionCatalog(original.program).value[0].digest
  assert.equal(first, originalCase.digest)
  assert.equal(definitionCatalog(renamed.program).value[0].digest, first)
  const canonical = await readFile('test/fixtures/result-binding-echo-canonical.re', 'utf8')
  const canonicalGraph = checkSource(canonical)
  assert.equal(canonicalGraph.ok, true, JSON.stringify(canonicalGraph.diagnostics))
  assert.equal(definitionCatalog(canonicalGraph.program).value[0].digest, first)
  const mappings = new Map()
  const remapped = remapUids(remapUids(original.program.functions[0], mappings, false), mappings, true)
  assert.equal(definitionDigest(remapped), first)
  const legacy = fixture.cases.find(({ id }) => id === 'hello')
  assert.equal(definitionCatalog(checkSource(legacy.source).program).value[0].digest, legacy.digest)
})

test('minimal std intrinsic has one shared contract and identical compact/canonical identity', async () => {
  const operation = 'std.bytes.decode_utf8'
  const artifact = JSON.parse(await readFile('native/revia-core/data/minimal-std-operation-contracts.json', 'utf8'))
  assert.deepEqual(artifact, { [operation]: minimalStdOperationContract(operation) })
  const fixture = JSON.parse(await readFile('test/fixtures/definition-identity-native.json', 'utf8'))
  const item = fixture.cases.find(({ id }) => id === 'std-bytes-decode')
  const canonical = fixture.cases.find(({ id }) => id === 'std-bytes-decode-canonical')
  assert.equal(definitionCatalog(checkSource(item.source).program).value[0].digest, item.digest)
  assert.equal(definitionCatalog(checkSource(canonical.source).program).value[0].digest, item.digest)
  assert.equal(checkSource(item.source.replace(operation, 'std.text.scalar_count')).ok, false)
  const malformed = checkSource(item.source.replace('"hex:410042"', '"not-hex"'))
  assert.equal(malformed.ok, false)
  assert.ok(malformed.diagnostics.some(({ code }) => code === 'invalid-bytes-literal'))
})

test('CLI resolves a definition by digest without turning it into a store', () => {
  const cli = new URL('../src/cli/re.js', import.meta.url).pathname
  const expected = definitionCatalog(checkSource(HELLO).program).value[0].digest
  const catalog = spawnSync(process.execPath, [cli, 'definition', 'examples/hello.re'], { encoding: 'utf8' })
  assert.equal(catalog.status, 0, catalog.stderr)
  const catalogBody = JSON.parse(catalog.stdout)
  assert.equal(catalogBody.schema, 're.definition-catalog-result@0.1.0')
  assert.equal(catalogBody.definitions[0].digest, expected)

  const resolved = spawnSync(process.execPath, [cli, 'definition-resolve', '--digest', expected, 'examples/hello.re'], { encoding: 'utf8' })
  assert.equal(resolved.status, 0, resolved.stderr)
  const body = JSON.parse(resolved.stdout)
  assert.equal(body.schema, 're.definition-resolution-result@0.1.0')
  assert.equal(body.definitions[0].function.name, '@main')
  const missing = spawnSync(process.execPath, [cli, 'definition-resolve', '--digest', `sha256:${'0'.repeat(64)}`, 'examples/hello.re'], { encoding: 'utf8' })
  assert.equal(missing.status, 65)
  assert.equal(JSON.parse(missing.stdout).diagnostics[0].code, 'definition-not-found')
})
