import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import test from 'node:test'

const workflow = readFileSync(new URL('../.github/workflows/validate.yml', import.meta.url), 'utf8')
const script = readFileSync(new URL('../scripts/verify-macos-first-launch.py', import.meta.url), 'utf8')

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
