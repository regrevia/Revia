import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { readFileSync } from 'node:fs'
import test from 'node:test'

const repository = new URL('../', import.meta.url)
const record = JSON.parse(readFileSync(new URL('runtime/rc2.2.2/macos-unsigned-install-evidence.json', repository), 'utf8'))
const nativeEvidence = JSON.parse(readFileSync(new URL('runtime/rc2.2.2/darwin-arm64-native-evidence.json', repository), 'utf8'))
const firstLaunch = JSON.parse(readFileSync(new URL('runtime/rc2.2.2/macos-first-launch-evidence.json', repository), 'utf8'))
const guide = readFileSync(new URL('docs/macos-unsigned-install.md', repository), 'utf8')

test('Darwin target evidence binds installation compatibility and the observation', () => {
  const installation = nativeEvidence.installation
  assert.equal(installation.format, 'macOS-arm64-tar.gz')
  assert.equal(installation.executable, 'revia')
  assert.equal(installation.signature_type, record.signature.kind)
  assert.equal(installation.team_id, record.signature.team_id)
  assert.equal(installation.notarization, record.signature.notarization)
  assert.equal(installation.gatekeeper_default, 'rejected')
  assert.equal(
    installation.installer_compatibility,
    'unsigned-prerelease-explicit-single-executable-quarantine-removal',
  )
  assert.equal(installation.documentation, record.procedure.documentation)
  assert.equal(installation.evidence, 'macos-unsigned-install-evidence.json')
  assert.equal(installation.clean_user_profile_verified, false)
  assert.equal(record.isolation.clean_user_profile_verified, false)
  assert.equal(installation.disposable_vm_verified, true)
  assert.equal(firstLaunch.isolation.disposable_vm_verified, true)
  assert.equal(firstLaunch.isolation.clean_user_profile_verified, false)
  assert.equal(installation.first_launch_evidence, 'macos-first-launch-evidence.json')
})

test('the unsigned macOS observation binds actual bytes without overstating trust', () => {
  assert.equal(record.schema, 'revia.macos-unsigned-install-evidence@0.1.0')
  assert.equal(record.version, nativeEvidence.version)
  assert.equal(record.release, `v${nativeEvidence.version}`)
  assert.equal(record.target, 'darwin-arm64')
  assert.equal(record.signature.kind, 'adhoc')
  assert.equal(record.signature.team_id, null)
  assert.equal(record.signature.notarization, 'pending')
  assert.equal(record.gatekeeper_default_result, 'rejected')
  assert.equal(record.procedure.documented, true)
  assert.equal(record.procedure.native_hello_check_ok, true)
  assert.equal(record.procedure.before_scoped_removal_exit_code, 0)
  assert.match(record.procedure.documentation, /^docs\/macos-unsigned-install\.md$/u)
  for (const key of ['clean_user_profile_verified', 'disposable_vm_verified']) {
    assert.equal(record.isolation[key], false)
  }
  assert.equal(record.notarized_install_claimed, false)
  assert.match(record.archive_sha256, /^[0-9a-f]{64}$/u)
  assert.match(nativeEvidence.archive_sha256, new RegExp(`^${record.archive_sha256}$`, 'u'))
  assert.equal(record.binary_sha256, nativeEvidence.binary_sha256)
})

test('the hosted disposable-VM observation binds bytes, launch results, and isolation limits', () => {
  assert.equal(firstLaunch.schema, 'revia.macos-first-launch-evidence@0.1.0')
  assert.equal(firstLaunch.status, 'measured')
  assert.equal(firstLaunch.target, nativeEvidence.target)
  assert.equal(firstLaunch.release, `v${nativeEvidence.version}`)
  assert.equal(firstLaunch.release_input.native_source_commit, nativeEvidence.source_commit)
  assert.equal(firstLaunch.release_input.native_source_inventory_digest,
    nativeEvidence.source_inventory_digest)
  assert.equal(firstLaunch.release_input.archive_sha256,
    nativeEvidence.archive_sha256)
  assert.equal(firstLaunch.release_input.binary_sha256,
    nativeEvidence.binary_sha256)
  assert.equal(firstLaunch.release_input.hello_sha256,
    createHash('sha256').update(readFileSync(new URL('examples/hello.re', repository))).digest('hex'))
  assert.match(firstLaunch.isolation.workflow.run_url,
    /^https:\/\/github\.com\/regrevia\/Revia\/actions\/runs\/\d+$/u)
  assert.doesNotMatch(JSON.stringify(firstLaunch), /\/Users\/|\/home\/runner\//u)
  assert.equal(firstLaunch.signature.signature_type, 'adhoc')
  assert.equal(firstLaunch.signature.team_id, null)
  assert.equal(firstLaunch.signature.notarization, 'pending')
  assert.equal(firstLaunch.isolation.runner_environment, 'github-hosted')
  assert.equal(firstLaunch.isolation.real_browser_download_verified, false)
  assert.equal(firstLaunch.quarantine_read_back.kind,
    'explicit-synthetic-not-a-browser-download')
  assert.equal(firstLaunch.first_launch_after_quarantine.state,
    'process-exit-zero')
  assert.equal(firstLaunch.first_launch_after_quarantine.exit_code, 0)
  assert.match(firstLaunch.first_launch_after_quarantine.stdout,
    /^revia native /u)
  assert.equal(firstLaunch.quarantine_removal.removed_from,
    'unpacked/revia')
  assert.equal(firstLaunch.quarantine_removal.recursive, false)
  assert.equal(firstLaunch.quarantine_removal.system_policy_changed, false)
  assert.equal(firstLaunch.scoped_procedure.version.exit_code, 0)
  assert.equal(firstLaunch.scoped_procedure.hello_check_ok, true)
})

test('the unsigned install guide keeps the exact archive recipe and user limit', () => {
  assert.ok(guide.includes(nativeEvidence.archive_sha256))
  assert.ok(guide.includes(record.archive_sha256))
  assert.ok(guide.includes('xattr -d com.apple.quarantine ./revia'))
  assert.ok(guide.includes('./revia --version'))
  assert.ok(guide.includes('./revia check ./hello.re'))
  assert.ok(guide.includes('TeamIdentifier=not set'))
  assert.ok(guide.includes('Signature=adhoc'))
  assert.ok(guide.includes('is explicitly **not evidence'))
  assert.ok(!guide.includes('xattr -dr com.apple.quarantine'))
  assert.ok(!guide.includes('/Users/'))
  assert.ok(!guide.includes('via.gitignore'))
  assert.ok(!/notarized artifact available|Developer ID signed today|all macOS users can launch without consent/iu.test(guide))
})
