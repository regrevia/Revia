import { lstat, readdir } from 'node:fs/promises'
import { join } from 'node:path'

// The files this repository publishes: the five source roots plus the
// explicit paths below. `--refresh` rebuilds the allowlist from exactly this
// selection, so a file that is admitted once but reachable from neither the
// roots nor this list would be silently dropped on the next refresh.
const SOURCE_ROOTS = [
  'doc',
  'native',
  'src',
  'test',
  'test-support',
]

const EXPLICIT_PATHS = [
  '.gitattributes',
  '.gitignore',
  '.github/workflows/validate.yml',
  'AGENTS.md',
  'bin/revia',
  'bin/revia.ps1',
  'CONTRIBUTING.md',
  'docs/README.md',
  'examples/README.md',
  'experiments/README.md',
  'LICENSE',
  'LICENSE-PREVIEW-0.1.md',
  'NOTICE.md',
  'NOTICE-PREVIEW-0.1.md',
  'QUICKSTART.md',
  'README.md',
  'README.zh-CN.md',
  'SECURITY.md',
  'SOURCE-LICENSE.md',
  'package.json',
  'projects/README.md',
  'examples/agent-expense-review-run.json',
  'examples/agent-expense-review',
  'examples/args-check.re',
  'examples/cf-branch.re',
  'examples/cf-concurrent.re',
  'examples/cf-loop.re',
  'examples/cf-retry.re',
  'examples/p0-demo-runtime.re',
  'examples/read-check.re',
  'examples/read-encoding.re',
  'examples/schema-ops.re',
  'examples/write-check.re',
  'scripts/build-source-import-manifest.js',
  'scripts/doc-claim-probe.sh',
  'scripts/run-agent-authoring-loop-conformance.js',
  'scripts/run-agent-project-benchmark.js',
  'scripts/run-agent-writing-evaluation.js',
  'scripts/run-backend-feasibility.js',
  'scripts/run-external-runner.js',
  'scripts/run-human-semantic-review-conformance.js',
  'scripts/run-llvm-aot-external-evidence.js',
  'scripts/run-minimal-std-abi.js',
  'scripts/run-minimal-std-cache.js',
  'scripts/run-minimal-std-native-runner.js',
  'scripts/run-module-artifact-cache-benchmark.js',
  'scripts/run-native-runtime-abi.js',
  'scripts/run-portable-conformance-matrix.js',
  'scripts/portable-conformance-evidence-store.js',
  'scripts/package-native-release.sh',
  'scripts/record-release-build-inputs.js',
  'scripts/report-declared-capability-evidence.mjs',
  'scripts/render-homebrew-formula.js',
  'scripts/run-portable-execution-hard-gate.js',
  'scripts/run-portable-executor-benchmark.js',
  'scripts/run-portable-fault-protocol-benchmark.js',
  'scripts/run-portable-runtime-abi.js',
  'scripts/run-portable-runtime-package.js',
  'scripts/run-portable-vm-aot.js',
  'scripts/run-portable-vm-conformance.js',
  'scripts/run-portable-vm-std.js',
  'scripts/run-project-build-benchmark.js',
  'scripts/run-public-ai-native-demo.js',
  'scripts/run-real-host-adapter-evidence.js',
  'scripts/run-standalone-cross-platform-ci-claim.js',
  'scripts/run-standalone-fault-host-boundary.js',
  'scripts/run-standalone-minimal-std.js',
  'scripts/run-standalone-portable-vm.js',
  'scripts/run-standalone-semantic-performance-hard-gate.js',
  'scripts/run-standalone-task-lifecycle-core.js',
  'scripts/run-task-runtime-lifecycle-benchmark.js',
  'scripts/test-cli-surface.ps1',
  'scripts/release-contract-smoke.mjs',
  'scripts/run-tracked-tests.js',
  'scripts/source-import-selection.mjs',
  'scripts/validate-public-tree.sh',
  'scripts/validate-release-provenance.mjs',
]

// The explicit paths above are published whether they are files or
// directories, so the kind a path had is what the list means: a path that
// changed kind is published as the wrong thing and whatever it replaced drops
// out of the set without a word. The directory is named here so the kind can be
// checked rather than assumed, and a file that grew into a directory is refused
// for the same reason a directory that shrank into a file is.
const EXPLICIT_DIRECTORIES = new Set(['examples/agent-expense-review'])

export async function selectFiles(root) {
  const selected = new Set()
  for (const entry of SOURCE_ROOTS) {
    // Every other link in the tree is refused: a link inside a walked root is
    // named by the walk, an explicit path is refused by its own check, and the
    // allowlist and manifest have names of their own. A link standing on a
    // source root was the one that got through -- the walk is entered before
    // anything looks at the root itself -- so a root pointing elsewhere
    // published whatever it pointed at instead of the tree. The root is asked
    // first, and only a link is refused, so absent and file roots keep the
    // names below.
    const rootStat = await lstat(join(root, entry)).catch(() => null)
    if (rootStat?.isSymbolicLink()) throw new Error('source-import-symlink')
    // A published root is listed nowhere, so a tree that lost one has no stale
    // entry to report: only restoring the directory fixes it. Without this the
    // raw ENOENT from readdir carries a path, and the gate drops it to the
    // unnamed failure, which names neither the root nor the repair. The catch
    // sits here rather than inside walk so a directory that disappears partway
    // through a walk is not reported as a root that was never there.
    const paths = await walk(root, entry).catch((error) => {
      if (error?.code === 'ENOENT') throw new Error('source-import-source-root-missing')
      throw error
    })
    for (const path of paths) selected.add(path)
  }
  for (const entry of EXPLICIT_PATHS) {
    const stat = await lstat(join(root, entry)).catch((error) => {
      // A published path that is gone means the tree lost a file the build
      // must publish; a path the allowlist forgot is a stale list. Both used
      // to report the unnamed failure, which names neither repair.
      if (error?.code === 'ENOENT') throw new Error('source-import-explicit-path-missing')
      // The file is not gone: the directory holding it cannot be entered, so
      // no refresh reaches it and no list edit describes it. Left bare, the
      // EACCES carried an absolute path that stableCode() dropped.
      throw new Error('source-import-explicit-path-unreadable')
    })
    if (stat.isSymbolicLink()) throw new Error('source-import-symlink')
    // The path is there and is neither gone nor unreadable, so no permission
    // and no refresh fixes it: it was replaced by the other kind, and only
    // putting that kind back publishes the path the list means.
    if (stat.isDirectory() !== EXPLICIT_DIRECTORIES.has(entry)) {
      throw new Error('source-import-explicit-path-invalid')
    }
    if (stat.isDirectory()) {
      for (const path of await walk(root, entry)) selected.add(path)
    } else if (stat.isFile()) {
      selected.add(entry)
    } else {
      throw new Error('source-import-entry-invalid')
    }
  }
  return [...selected].sort(compareUtf8)
}

async function walk(root, relative) {
  const absolute = join(root, relative)
  // A directory the process is not allowed to enter would otherwise stop the
  // walk with EACCES, whose message carries an absolute path, so the gate
  // dropped it to the unnamed failure in the one mode that walks at all. The
  // root's own absence stays the caller's ENOENT: this maps only the refusal.
  const entries = await readdir(absolute, { withFileTypes: true }).catch((error) => {
    if (error?.code === 'ENOENT') throw error
    // A root the tree has a file at instead of a directory has nothing to
    // enter, so no permission fixes it: it has to be removed and replaced.
    // Reporting the refusal for it sent the operator to look at mode bits.
    if (error?.code === 'ENOTDIR') throw new Error('source-import-source-root-invalid')
    throw new Error('source-import-directory-unreadable')
  })
  const files = []
  for (const entry of entries.sort((left, right) => compareUtf8(left.name, right.name))) {
    if (entry.isDirectory() && ['node_modules', 'scratch', 'target'].includes(entry.name)) {
      continue
    }
    const path = `${relative}/${entry.name}`
    if (entry.isSymbolicLink()) throw new Error('source-import-symlink')
    if (entry.isDirectory()) files.push(...await walk(root, path))
    else if (entry.isFile()) files.push(path)
    else throw new Error('source-import-entry-invalid')
  }
  return files
}

// The allowlist is reviewed as a diff. Rendered on one line, admitting a single
// file rewrites every other line with it and buries the admission; rendered one
// path per line, the admission is the only line the diff shows. Both the
// checked-in file and `--refresh` go through this function so the two cannot
// disagree about the layout.
export const ALLOWLIST_SCHEMA = 'revia.source-import-allowlist@1.0.0'

export function renderAllowlist(files) {
  // The last entry carries no comma, so a one-line addition is a one-line diff
  // rather than a rewrite of the entry above it.
  const entries = [...files].sort(compareUtf8).map((path) => `    ${JSON.stringify(path)}`)
  const body = entries.length === 0 ? '' : `\n${entries.join(',\n')}\n  `
  return `{\n  "files": [${body}],\n  "schema": "${ALLOWLIST_SCHEMA}"\n}\n`
}

export function compareUtf8(left, right) {
  return Buffer.compare(Buffer.from(left), Buffer.from(right))
}
