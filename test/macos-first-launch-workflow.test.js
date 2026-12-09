import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import test from 'node:test'

const workflow = readFileSync(new URL('../.github/workflows/validate.yml', import.meta.url), 'utf8')
const script = readFileSync(new URL('../scripts/verify-macos-first-launch.py', import.meta.url), 'utf8')

test('the local macOS candidate downloads only its own uploaded artifact identity', () => {
  const steps = workflow.slice(
    workflow.indexOf('- name: Upload the measured macOS candidate archive'),
    workflow.indexOf('\n  macos-unsigned-first-launch:'),
  )
  assert.ok(steps.includes('id: candidate-artifact'))
  assert.ok(steps.includes('uses: actions/download-artifact@634f93cb2916e3fdff6788551b99b062d0335ce0'))
  assert.ok(steps.includes('artifact-ids: ${{ steps.candidate-artifact.outputs.artifact-id }}'))
  assert.ok(steps.includes('run-id: ${{ github.run_id }}'))
  assert.ok(!steps.includes('gh run download'))
  assert.ok(!steps.includes('--name revia-darwin-arm64-local-candidate'))
  assert.ok(steps.includes('expected_binary='))
  assert.ok(steps.includes('execute "$RUNNER_TEMP/downloaded/unpack/hello.re"'))
})

test('the preserved native candidate output is explicit and checked', () => {
  const steps = workflow.slice(
    workflow.indexOf('- name: Upload the measured macOS candidate archive'),
    workflow.indexOf('\n  macos-unsigned-first-launch:'),
  )
  assert.ok(steps.includes('name: revia-darwin-arm64-local-candidate'))
  assert.match(steps, /- name: Upload the measured macOS candidate archive\n\s+uses: actions\/upload-artifact@[0-9a-f]{40}(?:\s+# v4)?\n\s+id: candidate-artifact/u)
  assert.ok(steps.includes('path: ${{ runner.temp }}/downloaded'))
  assert.ok(steps.includes('grep -Fqx "$(shasum -a 256 "$archive"'))
  assert.ok(steps.includes('test "$(shasum -a 256 "$RUNNER_TEMP/downloaded/unpack/revia"'))
})

test('the first-launch workflow uses a separate disposable hosted VM, not every PR', () => {
  assert.match(workflow, /workflow_dispatch:/u)
  assert.match(workflow, /macos-unsigned-first-launch:[\s\S]*?if: github\.event_name == 'workflow_dispatch'/u)
  assert.match(workflow, /macos-unsigned-first-launch:[\s\S]*?runs-on: macos-15/u)
  assert.ok(workflow.includes('--github-hosted-vm'))
  assert.ok(workflow.includes('name: macos-unsigned-first-launch'))
  assert.ok(workflow.includes('observation.json'))
  assert.match(workflow, /first_launch_only:\s*\n\s+description:[^\n]+\n\s+type: boolean\s*\n\s+default: false/u)
  const ordinaryJobs = workflow.match(/if: github\.event_name != 'workflow_dispatch' \|\| inputs\.first_launch_only != true/gu)
  assert.equal(ordinaryJobs.length, 3)
  assert.match(workflow, /macos-unsigned-first-launch:[\s\S]*?if: github\.event_name == 'workflow_dispatch'/u)
})

test('the probe binds public bytes and changes only its own binary quarantine', () => {
  assert.ok(script.includes('https://github.com/regrevia/Revia/releases/download/v{version}/{name}'))
  assert.ok(script.includes("expect(digest(archive_bytes) == expected_archive,"))
  assert.ok(script.includes("expect(digest(executable_bytes) == expected_binary,"))
  assert.ok(script.includes("Signature=adhoc"))
  assert.ok(script.includes("TeamIdentifier")
               && script.includes("TeamIdentifier=not set"))
  assert.ok(script.includes("'notarization': 'pending'"))
  assert.ok(script.includes("'xattr', '-d', 'com.apple.quarantine', str(binary)"))
  assert.ok(script.includes("spctl', '--status"))
  assert.ok(!script.includes('sudo'))
  assert.ok(!script.includes("spctl', '--master-disable"))
  assert.ok(!script.includes("xattr', '-dr"))
  assert.ok(script.includes("'RUNNER_ENVIRONMENT': 'github-hosted'"))
  assert.ok(script.includes("'disposable_vm_verified': True"))
  assert.ok(script.includes("real_browser_download_verified': False"))
  assert.ok(script.includes("clean_user_profile_verified': False"))
  assert.ok(script.includes("observation.json"))
})

test('the probe persists a bounded outcome before failing and keeps separate provenance', () => {
  assert.match(script, /except subprocess\.TimeoutExpired:\s*\n\s*result\['state'\] = 'spawn-timed-out'/u)
  assert.ok(script.includes('result[\'status\'] = \'fault-observed\''))
  assert.match(script, /result\['failure'\] = clean\(f'\{type\(error\).__name__\}: \{error\}'\)/u)
  assert.match(script, /finally:\s*[\s\S]*?checkpoint\(\)/u)
  assert.ok(script.indexOf('phase(\'signature\')') < script.indexOf('phase(\'quarantine_read_back\')'))
  assert.ok(script.indexOf('phase(\'quarantine_read_back\')') < script.indexOf("result['first_launch_after_quarantine'] = command("))
  assert.ok(script.indexOf('phase(\'quarantine_removal\'') < script.indexOf("command('scoped-version'"))
  assert.ok(script.includes("'hello_sha256': digest(hello_bytes)"))
  assert.ok(script.includes("'native_source_commit': release['source_commit']"))
  assert.ok(script.includes("'verification_revision': os.environ.get('GITHUB_SHA')"))
  assert.ok(script.includes("'real_browser_download_verified': False"))
  assert.ok(!script.includes("'blocked' if"))
})
