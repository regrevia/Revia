import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import test from 'node:test'

const repository = new URL('../', import.meta.url)
const record = JSON.parse(readFileSync(new URL('runtime/rc2.2.2/macos-unsigned-install-evidence.json', repository), 'utf8'))
const nativeEvidence = JSON.parse(readFileSync(new URL('runtime/rc2.2.2/darwin-arm64-native-evidence.json', repository), 'utf8'))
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
  for (const key of ['clean_user_profile_verified', 'disposable_vm_verified']) {
    assert.equal(installation[key], false)
    assert.equal(installation[key], record.isolation[key])
  }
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
