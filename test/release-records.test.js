import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { readFile, readdir } from 'node:fs/promises'
import test from 'node:test'

const repository = new URL('../', import.meta.url)

async function readJson(relativePath) {
  return JSON.parse(await readFile(new URL(relativePath, repository), 'utf8'))
}

const DIGEST = /^(?:sha256:)?[0-9a-f]{64}$/u

function digestOf(value) {
  assert.equal(typeof value, 'string')
  assert.match(value, DIGEST)
  return value.startsWith('sha256:') ? value.slice('sha256:'.length) : value
}

const version = (await readFile(new URL('VERSION', repository), 'utf8')).split('\n')[0].trim()
const metadata = await readJson('runtime/build-metadata.json')
const candidate = await readJson(metadata.candidate_manifest)
const candidateDirectory = new URL('./', new URL(metadata.candidate_manifest, repository))
const exportManifest = await readJson(new URL('export-manifest.json', candidateDirectory))
const evidence = Object.fromEntries(await Promise.all(
  candidate.targets.map(async ({ target }) => [
    target,
    await readJson(new URL(`${target}-native-evidence.json`, candidateDirectory)),
  ]),
))

test('the release record names the version in VERSION once, consistently', () => {
  assert.equal(metadata.release, `Revia ${version}`)
  assert.equal(candidate.version, version)
  assert.equal(candidate.release_version, version)
  assert.equal(exportManifest.version, version)
  assert.equal(exportManifest.tag, `v${version}`)
})

test('every build record agrees with the candidate manifest', () => {
  const builds = new Map(metadata.builds.map((build) => [build.target, build]))
  assert.deepEqual(
    [...builds.keys()].sort(),
    candidate.targets.map((target) => target.target).sort(),
  )
  for (const target of candidate.targets) {
    const build = builds.get(target.target)
    assert.equal(build.status, 'measured-native')
    assert.equal(build.source_commit, candidate.source_commit)
    assert.equal(
      digestOf(build.source_inventory_digest),
      digestOf(candidate.source_inventory_digest),
    )
    assert.equal(digestOf(build.archive_sha256), digestOf(target.archive_sha256))
    assert.equal(digestOf(build.binary_sha256), digestOf(target.binary_sha256))
  }
})

test('native evidence records the artifacts the candidate manifest ships', () => {
  for (const target of candidate.targets) {
    const record = evidence[target.target]
    assert.equal(record.version, candidate.version)
    assert.equal(record.target, target.target)
    assert.equal(record.status, 'measured-native')
    assert.equal(record.source_commit, candidate.source_commit)
    assert.equal(
      digestOf(record.source_inventory_digest),
      digestOf(candidate.source_inventory_digest),
    )
    assert.equal(digestOf(record.archive_sha256), digestOf(target.archive_sha256))
    assert.equal(digestOf(record.binary_sha256), digestOf(target.binary_sha256))
  }
})

test('the export manifest carries the same source record and shipped archives', () => {
  assert.equal(exportManifest.status, 'measured-native')
  assert.equal(exportManifest.source_commit, candidate.source_commit)
  assert.equal(
    digestOf(exportManifest.source_inventory_digest),
    digestOf(candidate.source_inventory_digest),
  )
  assert.deepEqual(
    [...exportManifest.targets].sort(),
    candidate.targets.map((target) => target.target).sort(),
  )
  const files = new Map(exportManifest.files.map((file) => [file.path, file]))
  for (const target of candidate.targets) {
    const file = files.get(target.archive)
    assert.ok(file, `export manifest is missing ${target.archive}`)
    assert.equal(digestOf(file.sha256), digestOf(target.archive_sha256))
  }
  const checksums = files.get('checksums.txt')
  assert.ok(checksums, 'export manifest is missing checksums.txt')
  assert.match(checksums.sha256, /^sha256:[0-9a-f]{64}$/u)
})
// The candidate manifest and the public export are written by different
// steps: the export lists what users download, the candidate lists what was
// measured. Nothing compared their archives, so an export could ship one
// measured target and omit another while every record still claimed both.
test('the public export ships the artifacts the candidate lists', () => {
  assert.deepEqual(
    [...exportManifest.targets].sort(),
    candidate.targets.map((target) => target.target).sort(),
  )
  for (const target of candidate.targets) {
    const archive = exportManifest.files.find(
      (file) =>
        file.path.endsWith(`-${target.target}.tar.gz`) ||
        file.path.endsWith(`-${target.target}.zip`),
    )
    assert.ok(archive, `the export does not ship a ${target.target} archive`)
    assert.equal(digestOf(archive.sha256), digestOf(target.archive_sha256))
    assert.ok(Number.isInteger(archive.size) && archive.size > 0)
  }
})

// `runtime/checksums.txt` is the plain digest list readers check a download
// against. Only the RC1 lines and the export manifest's listing were covered,
// so the current candidate could ship a stale or misspelled digest line.
test('runtime checksums name the candidate archives and binaries', async () => {
  const lines = (await readFile(new URL('runtime/checksums.txt', repository), 'utf8'))
    .trim()
    .split('\n')
  const sums = new Map()
  for (const line of lines) {
    const [sum, name] = line.split(/\s+/u)
    assert.match(sum, /^[0-9a-f]{64}$/u, `checksums.txt has a malformed digest: ${line}`)
    assert.ok(name, `checksums.txt has a digest without a file name: ${line}`)
    assert.equal(sums.has(name), false, `checksums.txt repeats ${name}`)
    sums.set(name, sum)
  }
  assert.equal(sums.size, lines.length, 'checksums.txt repeats a line')
  for (const target of candidate.targets) {
    assert.equal(sums.get(target.archive), digestOf(target.archive_sha256), `${target.target} archive`)
    assert.equal(sums.get(target.binary), digestOf(target.binary_sha256), `${target.target} binary`)
  }
  for (const name of sums.keys()) {
    // The checksum list is cumulative. Historical Revia release filenames are
    // not current targets, but they remain intentional, separately verifiable
    // records instead of an invented new-target mismatch.
    const declared = exportManifest.files.some((file) => file.path === name)
    const recorded = name.startsWith('revia-1.0.0-rc.') || declared
    assert.ok(recorded, `checksums.txt lists ${name} for no release record`)
  }
})

// The RC1 lines in `runtime/checksums.txt` were only whitelisted by name, and
// the sealed export's archive entry was never compared with them: the two
// records that describe the same download could disagree while both tests
// passed.
test('the RC1 checksum lines restate the sealed export and candidate digests', async () => {
  const lines = (await readFile(new URL('runtime/checksums.txt', repository), 'utf8'))
    .trim()
    .split('\n')
  const sums = new Map(lines.map((line) => {
    const [sum, name] = line.split(/\s+/u)
    return [name, sum]
  }))
  const candidate = await readJson('runtime/rc1/candidate-manifest.json')
  const sealed = await readJson('runtime/rc1/export-manifest.json')
  const archive = `revia-${candidate.version}-darwin-arm64.tar.gz`
  const binary = `revia-${candidate.version}-darwin-arm64`

  const runner = candidate.files.find((file) => file.path === 'revia')
  assert.ok(runner, 'the RC1 candidate no longer lists the executable')
  assert.equal(sums.get(binary), runner.digest.replace(/^sha256:/u, ''), 'the RC1 binary digest moved')

  const shipped = sealed.files.find((entry) => entry.path === archive)
  assert.ok(shipped, `the sealed export no longer lists ${archive}`)
  assert.equal(sums.get(archive), shipped.sha256, 'the RC1 archive digest moved')
})

// `runtime/rc2.2.1/target-matrix.json` publishes the desktop targets for the
// current release, but only its pending-row count was read: the version field
// was compared with nothing, and a measured row could name a target the
// candidate does not ship while every other record stayed green.
test('the current target matrix names the release it measures', async () => {
  const matrix = await readJson(metadata.target_matrix)
  const rc1 = await readJson('runtime/rc1/target-matrix.json')
  assert.equal(matrix.schema, 'revia.public-target-matrix@1.0.0')
  assert.equal(matrix.version, candidate.version)
  assert.deepEqual(
    matrix.targets.map((row) => row.target).sort(),
    rc1.targets.map((row) => row.target).sort(),
    'the target matrix no longer carries the desktop targets',
  )
  const measured = matrix.targets
    .filter((row) => row.status === 'measured-native')
    .map((row) => row.target)
  assert.deepEqual(
    measured.sort(),
    candidate.targets.map((target) => target.target).sort(),
    'the matrix measures targets the candidate does not ship',
  )
  for (const row of matrix.targets) {
    assert.ok(
      row.status === 'measured-native' || row.status === 'pending',
      `the matrix records an unknown status for ${row.target}`,
    )
  }
})

// `runtime/checksums.txt` is what a verifier runs against a downloaded archive,
// while the manifests are what the release record cites. If the two disagree,
// the verification succeeds on files the release record does not describe.
test('the published checksum list agrees with the release manifests', async () => {
  const checksums = await readFile(new URL('runtime/checksums.txt', repository), 'utf8')
  const listed = exportManifest.files.find((file) => file.path === 'checksums.txt')
  assert.ok(listed !== undefined, 'the export manifest must publish checksums.txt')
  assert.equal(
    createHash('sha256').update(checksums).digest('hex'),
    digestOf(listed.sha256),
    'the export manifest publishes the digest of this checksum list',
  )
  const expected = new Map()
  for (const file of exportManifest.files) {
    expected.set(file.path, digestOf(file.sha256))
  }
  for (const target of candidate.targets) {
    expected.set(target.archive, digestOf(target.archive_sha256))
    expected.set(target.binary, digestOf(target.binary_sha256))
  }
  const lines = [...checksums.matchAll(/^([0-9a-f]{64}) {2}(\S+)$/gmu)]
  const current = lines.filter((line) => line[2].includes(candidate.version))
  assert.ok(current.length >= 4, `expected the current release entries, found ${current.length}`)
  for (const [, digest, name] of current) {
    assert.equal(digest, expected.get(name), `${name} must match the release manifests`)
  }
})

// Each release directory holds records that travel together: the candidate, the
// target matrix, the native and server evidence, and the export manifest. A
// record copied forward from the previous release keeps every digest field
// valid, so only its version tells a verifier which release it describes.
test('every release record names the release directory it sits in', async () => {
  const releases = new Map([
    ['rc1', '1.0.0-rc.1'],
    ['rc2', '1.0.0-rc.2'],
    ['rc2.1', '1.0.0-rc.2.1'],
    ['rc2.2', '1.0.0-rc.2.2'],
    ['rc2.2.1', '1.0.0-rc.2.2.1'],
    ['rc2.2.2', '1.0.0-rc.2.2.2'],
  ])
  for (const [release, releaseVersion] of releases) {
    const directory = new URL(`runtime/${release}/`, repository)
    const names = (await readdir(directory)).filter((name) => name.endsWith('.json')).sort()
    if (release === 'rc2.2.2') {
      const required = [
        'candidate-manifest.json',
        'darwin-arm64-native-evidence.json',
        'export-manifest.json',
        'linux-x64-native-evidence.json',
        'target-matrix.json',
        'windows-x64-native-evidence.json',
      ]
      for (const name of required) {
        assert.ok(names.includes(name), `${release} lacks ${name}`)
      }
    } else {
      assert.ok(names.length >= 8, `${release} publishes too few records: ${names.length}`)
    }
    for (const name of names) {
      const record = await readJson(`runtime/${release}/${name}`)
      assert.equal(
        record.version,
        releaseVersion,
        `runtime/${release}/${name} names the wrong release`,
      )
    }
  }
})
