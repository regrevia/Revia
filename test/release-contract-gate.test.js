// Guards the release contract against drift.
//
// The pre-publication gate used to assert CLI behaviour the native binary never
// had (`check --format json`, a single-argument `run`) and to call helper
// scripts written for the retired Node CLI. Those assertions could only be
// discovered by attempting a publication. This test keeps one portable contract
// script as the single source of truth and fails when a workflow reintroduces a
// shape the binary does not implement.

import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import {
  chmodSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import test from 'node:test';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const CONTRACT = join(ROOT, 'scripts', 'release-contract-smoke.mjs');
const GATE = readFileSync(join(ROOT, '.github', 'workflows', 'release-gate.yml'), 'utf8');
const SMOKE = readFileSync(join(ROOT, '.github', 'workflows', 'release-smoke.yml'), 'utf8');
const VALIDATE = readFileSync(join(ROOT, '.github', 'workflows', 'validate.yml'), 'utf8');
const POSIX = process.platform !== 'win32';

function makeStub(body) {
  const dir = mkdtempSync(join(tmpdir(), 'revia-contract-stub-'));
  const stub = join(dir, 'revia-stub.sh');
  writeFileSync(
    stub,
    `#!/bin/sh\nset -eu\nout() { printf '%s\\n' "$1"; }\n${body}\n`,
    'utf8',
  );
  chmodSync(stub, 0o755);
  return { dir, stub };
}

const HONEST_STUB = `
case "\${1:-}" in
  --version) out 'revia 0.0.0-test'; exit 0 ;;
  '') printf 'Usage: revia <check|compile|run>\\n' >&2; exit 64 ;;
esac
case "$1" in
  check)
    if [ "\${3:-}" = 'unexpected-argument' ]; then
      printf 'Usage: revia <check|compile|run>\\n' >&2
      exit 64
    fi
    if [ ! -f "$2" ]; then exit 66; fi
    out '{"schema":"re.native-parser-result@0.2.0","ok":true,"discarded_values":[]}'
    ;;
  manifest)
    out '{"graph_revision":"sha256:0000000000000000000000000000000000000000000000000000000000000000"}'
    ;;
  compile)
    printf 'artifact-bytes' > "$3"
    ;;
  run)
    out '{"schema":"re.native-host-execution-result@0.1.0","ok":true,"program_stdout":"Hello, World!\\n","input_digest":"'"$4"'","outcome":{"code":0,"type":"process.status"},"receipt_digest":"sha256:1111111111111111111111111111111111111111111111111111111111111111"}'
    ;;
  *) exit 65 ;;
esac
`;

test('each native lane establishes a build record before verifying or measuring it', () => {
  const mac = VALIDATE.slice(VALIDATE.indexOf('  macos-native:'));
  const packageStep = mac.indexOf('sh scripts/package-native-release.sh --build');
  // Repo-hosted macOS support is macos-15, not macos-14-arm64-us-default.
  assert.match(mac, /runs-on: macos-15\n/u);
  const check = mac.indexOf('record-release-build-inputs.js --root .. --check');
  assert.ok(packageStep >= 0);
  assert.ok(check > packageStep, 'a clean macOS runner must package/finalize the binary before --check');
  const macBegin = mac.indexOf('record-release-build-inputs.js --root .. --rebuild');
  const macRelease = mac.indexOf('cargo build --workspace --release');
  const macFinalized = mac.indexOf('node ../scripts/record-release-build-inputs.js --root ..\n', macRelease);
  const macSuite = mac.indexOf('cargo test --workspace');
  assert.ok(macBegin >= 0 && macBegin < macRelease && macRelease < macFinalized, 'macOS must establish its release output first');
  assert.ok(macFinalized < macSuite, 'WP283 needs the release binary before workspace tests');
  assert.ok(mac.includes('id: candidate-artifact'));
  assert.ok(mac.includes('steps.version.outputs.number'));
  assert.ok(!mac.includes('revia-1.0.0-'), 'candidate target artifact path must follow VERSION');
  const upload = mac.indexOf('id: candidate-artifact');
  const download = mac.indexOf('artifact-ids: ${{ steps.candidate-artifact.outputs.artifact-id }}', upload);
  assert.ok(download > upload, 'the exact CI artifact identity must be selected after upload');
  assert.ok(mac.includes('run-id: ${{ github.run_id }}'));
  assert.ok(!mac.includes('gh run download'))
  assert.ok(mac.slice(download).includes('revia-${version}-darwin-arm64.tar.gz'));
  assert.ok(mac.slice(download).includes('tar -xzf "$archive"'));
  assert.ok(mac.slice(download).includes('unpack/revia" execute'));
  const node= VALIDATE.slice(VALIDATE.indexOf('  node:'), VALIDATE.indexOf('  native:'));
  assert.ok(
    node.indexOf('record-release-build-inputs.js --root .. --rebuild')
      < node.indexOf('cargo build --workspace --release'),
  );
  assert.ok(
    node.indexOf('cargo build --workspace --release')
      < node.indexOf('record-release-build-inputs.js --root .. --check'),
  );
  const native = VALIDATE.slice(VALIDATE.indexOf('  native:'), VALIDATE.indexOf('  macos-native:'));
  const begin = native.indexOf('record-release-build-inputs.js --root .. --rebuild');
  const build = native.indexOf('cargo build --workspace --release');
  const record = native.indexOf('node ../scripts/record-release-build-inputs.js --root ..\n', build);
  assert.ok(begin >= 0 && begin < build && build < record);
  const manifest = native.indexOf('npm run source:manifest', record);
  assert.ok(record < manifest && manifest < native.indexOf('cargo test --workspace'));
});

test('artifact download authentication retains a bounded read-only scope', () => {
  assert.match(VALIDATE, /^permissions:\n  contents: read\n(?:  #.*\n)+  actions: read\n/mu);
  assert.ok(VALIDATE.includes('uses: actions/download-artifact@634f93cb2916e3fdff6788551b99b062d0335ce0'))
  assert.ok(VALIDATE.includes('artifact-ids: ${{ steps.candidate-artifact.outputs.artifact-id }}'))
  assert.doesNotMatch(VALIDATE, /(?:contents|actions|packages|checks|issues|pull-requests|statuses):\s*write/u);
});

test('draft download jobs have viewer access while public execution stays unauthenticated', () => {
  const jobs = ['provenance', 'smoke', 'windows-x64-native', 'publish', 'post-publish-smoke']
  for (const [index, name] of jobs.slice(0, 3).entries()) {
    const start = GATE.indexOf(`  ${name}:`);
    const next = GATE.indexOf(`\n  ${jobs[index + 1]}:`, start + 1);
    const body = GATE.slice(start, next);
    assert.match(body, /permissions:\n\s+contents: write/u, name);
  }
  assert.match(GATE, /  post-publish-smoke:[\s\S]*?permissions: \{\}/u);
  assert.ok(GATE.includes("unset GH_TOKEN GITHUB_TOKEN"));
  assert.ok(GATE.includes("Remove-Item Env:GH_TOKEN"));
});

test('pending targets report skips without turning missing archives into failures', () => {
  assert.ok(GATE.includes('id: target-state'));
  for (const step of [
    'Download POSIX draft asset',
    'Smoke POSIX draft asset without repository token',
    'Download Windows draft asset',
    'Smoke Windows draft asset without repository token',
  ]) {
    const start = GATE.indexOf(`- name: ${step}`);
    const end = GATE.indexOf('\n      - name: ', start + 1);
    const body = GATE.slice(start, end);
    assert.ok(body.includes("steps.target-state.outputs.status == 'measured-native'"), step);
  }
  assert.ok(GATE.includes('[ "$status" = pending ] || [ "$status" = measured-native ]'));
  assert.ok(GATE.includes("case \"$status\" in\n            pending) printf '%s\\n' \"pending target: $TARGET\" ;;"));
});

test('the gate delegates its binary assertions to the shared release contract', () => {
  const invocations = GATE.match(/node (?:scripts|contract)\/release-contract-smoke\.mjs/g) ?? [];
  assert.ok(
    invocations.length >= 4,
    `release-gate.yml must run the shared contract on every release surface, found ${invocations.length}`,
  );
  // POSIX draft asset, Windows draft asset, self-hosted Windows asset use the
  // checked-out script; the published-asset job has no checkout, so it fetches
  // the script from the tag it is verifying.
  assert.match(GATE, /node scripts\/release-contract-smoke\.mjs/);
  assert.match(GATE, /\$raw\/scripts\/release-contract-smoke\.mjs/);
  // POSIX draft asset, Windows draft asset, self-hosted Windows asset, published asset.
  assert.match(GATE, /REVIA_CONTRACT_ROOT="\$PWD\/public-assets"/);
});

test('neither workflow asserts a CLI shape the native binary does not have', () => {
  for (const [name, workflow] of [['release-gate.yml', GATE], ['release-smoke.yml', SMOKE]]) {
    assert.ok(!workflow.includes('--format json'), `${name} still passes --format json to check`);
    assert.ok(
      !/revia(?:\.exe|\.ps1)?\s+run\s+[^\n]*\.re\s*\)/.test(workflow),
      `${name} still calls run with a single argument`,
    );
    assert.ok(!workflow.includes('re.native-review-manifest@0.1.0'), `${name} asserts a retired schema`);
  }
});

test('the gate no longer calls the retired Node CLI helper scripts', () => {
  for (const script of ['test-json-contract.sh', 'test-compact-determinism.sh', 'test-compact-determinism.ps1']) {
    assert.ok(!GATE.includes(script), `release-gate.yml still calls ${script}`);
  }
});

test('the contract asserts the parsed, compiled, and executed shapes', () => {
  const contract = readFileSync(CONTRACT, 'utf8');
  for (const fragment of [
    're.native-parser-result@0.2.0',
    're.native-host-execution-result@0.1.0',
    'graph_revision',
    'program_stdout',
    'receipt_digest',
    'compile is not byte-deterministic',
    'expectStatus(64',
    'expectStatus(66',
  ]) {
    assert.ok(contract.includes(fragment), `contract is missing the ${fragment} assertion`);
  }
  assert.ok(existsSync(CONTRACT));
});

test('the contract passes a binary that honours the contract', { skip: !POSIX }, () => {
  const { dir, stub } = makeStub(HONEST_STUB);
  try {
    const result = spawnSync(process.execPath, [CONTRACT], {
      encoding: 'utf8',
      env: { ...process.env, REVIA_EXECUTABLE: stub },
    });
    assert.equal(result.status, 0, `contract rejected a conforming binary:\n${result.stdout}\n${result.stderr}`);
    assert.match(result.stdout, /release contract passed/);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test('the contract keeps accepting the historical parser envelope', { skip: !POSIX }, () => {
  const { dir, stub } = makeStub(HONEST_STUB.replace(
    're.native-parser-result@0.2.0',
    're.native-parser-result@0.1.0',
  ));
  try {
    const result = spawnSync(process.execPath, [CONTRACT], {
      encoding: 'utf8',
      env: { ...process.env, REVIA_EXECUTABLE: stub },
    });
    assert.equal(result.status, 0, result.stderr);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test('the contract rejects a binary whose stdout drifts', { skip: !POSIX }, () => {
  const { dir, stub } = makeStub(HONEST_STUB.replace('Hello, World!', 'Goodbye, World!'));
  try {
    const result = spawnSync(process.execPath, [CONTRACT], {
      encoding: 'utf8',
      env: { ...process.env, REVIA_EXECUTABLE: stub },
    });
    assert.notEqual(result.status, 0, 'contract accepted a binary with the wrong program stdout');
    assert.match(result.stderr, /program stdout/);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test('the contract refuses to guess when no binary is named', { skip: !POSIX }, () => {
  const home = mkdtempSync(join(tmpdir(), 'revia-contract-empty-'));
  try {
    const result = spawnSync(process.execPath, [CONTRACT], {
      encoding: 'utf8',
      env: { PATH: process.env.PATH, HOME: home },
    });
    assert.equal(result.status, 70);
    assert.match(result.stderr, /REVIA_EXECUTABLE/);
  } finally {
    rmSync(home, { recursive: true, force: true });
  }
});
