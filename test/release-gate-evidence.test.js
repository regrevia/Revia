import assert from 'node:assert/strict'
import {
  existsSync,
  readFileSync,
  readdirSync,
} from 'node:fs'
import { join } from 'node:path'
import test from 'node:test'
import { fileURLToPath } from 'node:url'

const repositoryRoot = fileURLToPath(new URL('../', import.meta.url))

function read(relativePath) {
  return readFileSync(join(repositoryRoot, relativePath), 'utf8')
}

const gate = read('docs/stable-release-gate.md')
const notes = read('RELEASE_NOTES.md')
const policy = read('docs/release-policy.md')
const developmentStatus = read('docs/development-status.md')

test('development status distinguishes the public candidate and the later source snapshot', () => {
  const exportManifest = JSON.parse(read('runtime/rc2.2.2/export-manifest.json'))
  const matrix = JSON.parse(read('runtime/rc2.2.2/target-matrix.json'))
  const measured = matrix.targets
    .filter(({ status }) => status === 'measured-native')
    .map(({ target }) => target)
    .sort()
  assert.deepEqual(measured, ['darwin-arm64', 'linux-x64', 'windows-x64'])
  assert.ok(developmentStatus.includes(`latest public prerelease is\n[\`${exportManifest.tag}\`]`))
  assert.ok(developmentStatus.includes(exportManifest.source_commit))
  assert.ok(developmentStatus.includes('macOS arm64, Linux x64, and Windows x64'))
  assert.ok(developmentStatus.includes(exportManifest.tag))
  assert.ok(developmentStatus.includes(`releases/tag/${exportManifest.tag}`))
  assert.doesNotMatch(developmentStatus, /latest (?:published candidate|public prerelease)[^.\n]*rc\.2\.2\.1/iu)
  const binding = developmentStatus.split('| Result payload binding |')[1]
    .split('| Native result value evidence |')[0]
  assert.ok(binding.includes('bounded `re 0.2 compact`'))
  assert.ok(binding.includes('both the native and Node reference toolchains'))
  assert.ok(binding.includes('[result-value-binding.md](result-value-binding.md)'))
  assert.doesNotMatch(developmentStatus, /binding stays scheduled/iu)
  const main = developmentStatus.split('## Main-Branch Evidence / Main 分支证据')[1]
    .split('## Release And Trust Boundary')[0]
  for (const runId of ['48236735758', '48236735688', '48236735725']) {
    assert.ok(main.includes(runId))
  }
  assert.ok(main.includes('fbcbe37deeffcfc24446f4bc9d2047340acac0d4'))
})

test('the Stable gate and published candidate retain separate evidence boundaries', () => {
  assert.doesNotMatch(gate, /ca268c4/u)
  assert.match(gate, /`docs\/release-policy\.md`/u)
  assert.match(gate, /`revia project-check`/u)
  assert.match(gate, /`revia project-surface-check`/u)
  assert.match(gate, /`cargo test --workspace`/u)
  assert.match(gate, /does not extend to later commits/u)
  assert.match(gate, /证据只覆盖该 commit/u)
  assert.doesNotMatch(policy, /project-surface-check workflow/u)
  assert.match(policy, /native artifacts to source revision\s+`96ca3671ca9eea0d93cd11dc79ff16376a2eacaa`/u)
  assert.match(policy, /remain pending; no additional target is implied/u)
  assert.match(policy, /does not change any Stable V1\.0 gate/u)
})

test('the gate names checks the shipped workflows actually run', () => {
  for (const workflow of [
    '.github/workflows/validate.yml',
    '.github/workflows/linux-native.yml',
    '.github/workflows/windows-native.yml',
  ]) {
    assert.match(read(workflow), /cargo test --workspace/u, workflow)
  }
  const windows = read('.github/workflows/windows-native.yml')
  assert.match(windows, /digest mismatch/u)
  const tests = read('native/revia-cli/tests/project_template.rs')
  assert.match(tests, /project-check/u)
  assert.match(tests, /project-surface-check/u)
})

test('the release policy names the native-artifact provenance and tag separately', () => {
  const english = policy.match(
    /code-validation snapshot for the released native artifacts is\s+public main commit `([0-9a-f]{40})`/u,
  )
  const chinese = policy.match(
    /本策略记录已发布 native 制品的代码验证快照为公开 main commit\s+`([0-9a-f]{40})`/u,
  )
  assert.ok(english, 'release policy must name the English artifact source')
  assert.ok(chinese, 'release policy must name the Chinese artifact source')
  assert.equal(english[1], chinese[1])
  const exported = JSON.parse(read('runtime/rc2.2.2/export-manifest.json'))
  assert.equal(english[1], exported.source_commit)
  assert.match(policy, /The tag points to `4b869385ee6677ced2de5e8db1436e64d525558b`/u)
  assert.equal(gate.includes(english[1]), false)
})

test('the release notes describe the later snapshot the same way', () => {
  assert.doesNotMatch(notes, /current main source/u)
  assert.doesNotMatch(notes, /当前 main 源码/u)
  assert.doesNotMatch(notes, /project-surface-check gate/u)
  assert.match(notes, /`ca268c4`/u)
  assert.match(notes, /`docs\/release-policy\.md`/u)
  assert.match(notes, /`cargo test --workspace`/u)
  assert.match(notes, /re-verified the digest of the\s+executable/u)
  assert.match(notes, /核对自己构建的\s*可执行文件摘要/u)
})

// A workflow that invokes a renamed or deleted file fails only when that gate
// is triggered, which for the release workflows can be the worst possible
// moment. The paths are checked in the tree instead, so a rename has to be
// carried into every workflow that names it.
const WORKFLOW_PATH =
  /\b((?:scripts|test|runtime|bin|native|experiments|examples|docs)\/[A-Za-z0-9_./-]+\.(?:sh|mjs|js|json|ps1|rs|toml|yml|md))(?![\w-])/gu

test('every file the workflows invoke exists in the tree', () => {
  const directory = join(repositoryRoot, '.github/workflows')
  const workflows = readdirSync(directory).filter((name) => name.endsWith('.yml'))
  assert.ok(workflows.length >= 7, `expected the workflows, found ${workflows.length}`)
  const referenced = new Set()
  for (const workflow of workflows) {
    for (const match of read(join('.github/workflows', workflow)).matchAll(WORKFLOW_PATH)) {
      referenced.add(match[1])
    }
  }
  assert.ok(
    referenced.size >= 8,
    `expected the workflow references, found ${referenced.size}`,
  )
  const missing = [...referenced]
    .filter((relativePath) => !existsSync(join(repositoryRoot, relativePath)))
    .sort()
  assert.deepEqual(missing, [], 'every path a workflow invokes exists')
})

// A workflow that omits `permissions` inherits the repository default for the
// token, so a gate can quietly gain write access it never needed. The block is
// read from the workflows themselves and only `{}` or read-only scopes pass.
test('every workflow narrows the token permissions it runs with', () => {
  const directory = join(repositoryRoot, '.github/workflows')
  const workflows = readdirSync(directory).filter((name) => name.endsWith('.yml'))
  assert.ok(workflows.length >= 7, `expected the workflows, found ${workflows.length}`)
  const broad = []
  for (const workflow of workflows) {
    const lines = read(join('.github/workflows', workflow)).split('\n')
    const start = lines.findIndex((line) => /^permissions:/u.test(line))
    if (start === -1) {
      broad.push(`${workflow}: no permissions block`)
      continue
    }
    if (/^permissions: \{\}$/u.test(lines[start])) continue
    for (let index = start + 1; index < lines.length; index += 1) {
      const line = lines[index]
      if (line.trim() === '' || line.startsWith('  ')) {
        const scope = /^\s+([a-z-]+):\s*(\S+)\s*$/u.exec(line)
        if (scope !== null && !/^(?:read|none)$/u.test(scope[2])) {
          broad.push(`${workflow}: ${scope[1]} ${scope[2]}`)
        }
        continue
      }
      break
    }
  }
  assert.deepEqual(broad, [], 'every workflow blocks with read-only or no permissions')
})
