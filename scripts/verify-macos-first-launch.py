#!/usr/bin/env python3
"""Measure an explicit unsigned macOS prerelease installation on a fresh VM."""
import argparse
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import tarfile
import urllib.request


class ProbeFailure(Exception):
    """A named failed phase that must not erase earlier observations."""


def arguments():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--release-root', type=Path, required=True)
    parser.add_argument('--hello', type=Path, required=True)
    parser.add_argument('--out', type=Path, required=True)
    parser.add_argument('--github-hosted-vm', action='store_true')
    return parser.parse_args()


def digest(contents):
    return hashlib.sha256(contents).hexdigest()


def process_result(operation, command, cwd, label):
    """The exit of a directly spawned process is not a GUI/Gatekeeper verdict."""
    result = {
        'operation': operation,
        'command': label,
        'state': 'unobserved',
        'exit_code': None,
    }
    try:
        child = subprocess.run(command, cwd=cwd, capture_output=True,
                               timeout=30)
        result['exit_code'] = child.returncode
        result['stdout'] = child.stdout.decode('utf-8', errors='replace')[:4000]
        result['stderr'] = child.stderr.decode('utf-8', errors='replace')[:4000]
        result['state'] = 'process-exit-zero' if child.returncode == 0 else 'process-exit-nonzero'
    except subprocess.TimeoutExpired:
        result['state'] = 'spawn-timed-out'
        result['timeout_seconds'] = 30
    except OSError as error:
        result['state'] = 'spawn-failed'
        result['os_error'] = type(error).__name__
        result['diagnostic'] = str(error)[:800]
    return result


def main():
    args = arguments()
    root = args.out.resolve()
    checkout = Path(__file__).resolve().parent.parent
    report_path = root / 'observation.json'
    output_log = []
    steps = []
    result = {
        'schema': 'revia.macos-first-launch-evidence@0.1.0',
        'status': 'started',
        'target': 'darwin-arm64',
        'first_launch_after_quarantine': {
            'state': 'not-attempted',
            'exit_code': None,
        },
        'scoped_procedure': None,
        'isolation': None,
        'notarized_install_claimed': False,
    }

    def clean(value):
        if not isinstance(value, str):
            return value
        prefixes = [
            (str(root), '<output>'),
            (str(checkout), '<checkout>'),
            (str(Path.home()), '<home>'),
        ]
        if os.environ.get('RUNNER_TEMP'):
            prefixes.append((str(Path(os.environ['RUNNER_TEMP']).resolve()), '<runner-temp>'))
        for original, replacement in prefixes:
            value = value.replace(original, replacement)
        return value

    def phase(name, function=None, **record):
        item = {'name': name, 'state': 'started', **(function or {}), **record}
        result[name] = item
        steps.append(name)
        output_log.append(name)
        return item

    def checkpoint():
        result['completed_phases'] = steps
        report_path.write_text(json.dumps(result, indent=2) + '\n', encoding='utf-8')

    def command(operation, command, label):
        observation = process_result(operation, command, root, label)
        for field in ['stdout', 'stderr', 'diagnostic']:
            if field in observation:
                observation[field] = clean(observation[field])
        return observation

    def expect(condition, message):
        if not condition:
            raise ProbeFailure(message)

    root.mkdir(parents=True, exist_ok=False)
    checkpoint()
    try:
        isolation = phase('isolation')
        master = command('assessment-status', ['spctl', '--status'],
                         'spctl --status')
        assert_master = (master['stdout'] + master['stderr'])
        expect('assessments enabled' in assert_master, 'system assessments are not enabled')
        master['observed_policy'] = 'enabled'
        verification_scope = phase('policy_preflight')
        verification_scope['system_policy_changed'] = False
        verification_scope['gatekeeper_master_status'] = master
        if args.github_hosted_vm:
            expected = {
                'GITHUB_ACTIONS': 'true',
                'RUNNER_ENVIRONMENT': 'github-hosted',
                'RUNNER_OS': 'macOS',
                'RUNNER_ARCH': 'ARM64',
                'GITHUB_EVENT_NAME': 'workflow_dispatch',
            }
            for name, value in expected.items():
                expect(os.environ.get(name) == value,
                       f'expected hosted MacOS arm64 job: {name}')
            expect(os.environ.get('GITHUB_RUN_ID', '').isdecimal(),
                   'missing hosted run identity')
            isolation.update({
                'kind': 'provider-classified-github-hosted-disposable-macos-vm',
                'disposable_vm_verified': True,  # provider's runner class, not a self-asserted local VM
                'clean_user_profile_verified': False,
                'real_browser_download_verified': False,
                'provider_documentation': 'https://docs.github.com/en/actions/concepts/runners/about-github-hosted-runners',
                'runner_environment': os.environ['RUNNER_ENVIRONMENT'],
                'runner_image_os': os.environ.get('ImageOS'),
                'workflow': {
                    'run_url': f"https://github.com/regrevia/Revia/actions/runs/{os.environ['GITHUB_RUN_ID']}",
                    'run_attempt': os.environ['GITHUB_RUN_ATTEMPT'],
                    'verification_revision': os.environ.get('GITHUB_SHA'),
                    'verification_ref': os.environ.get('GITHUB_REF_NAME'),
                },
                'claim_boundary': 'The provider classifies each standard hosted runner as a fresh VM. This is not a real browser or another clean user account.',
            })
        else:
            isolation.update({
                'kind': 'existing-profile-observation',
                'disposable_vm_verified': False,
                'clean_user_profile_verified': False,
                'real_browser_download_verified': False,
            })
        expect(os.name == 'posix' and os.uname().sysname == 'Darwin', 'requires macOS')
        expect(os.uname().machine == 'arm64', 'requires macOS arm64')
        os_version = command('os-version', ['sw_vers', '-productVersion'], 'sw_vers -productVersion')
        expect(os_version['state'] == 'process-exit-zero', 'OS version unavailable')
        result['os_version'] = os_version['stdout'].strip()
        record = phase('release_input')
        input_path = (args.release_root / 'darwin-arm64-native-evidence.json').resolve()
        record_bytes = input_path.read_bytes()
        release = json.loads(record_bytes)
        version = release['version']
        result['version'] = version
        result['release'] = f'v{version}'
        expect(release['target'] == 'darwin-arm64', 'wrong release target')
        expect(release['status'] == 'measured-native', 'wrong release status')
        expected_archive = release['archive_sha256'].removeprefix('sha256:')
        expected_binary = release['binary_sha256']
        name = f'revia-{version}-darwin-arm64.tar.gz'
        url = f'https://github.com/regrevia/Revia/releases/download/v{version}/{name}'
        hello_bytes = args.hello.read_bytes()
        record.update({
            'url': url,
            'version': version,
            'release': f'v{version}',
            'archive_sha256': expected_archive,
            'binary_sha256': expected_binary,
            'native_source_commit': release['source_commit'],
            'native_source_inventory_digest': release['source_inventory_digest'],
            'release_record_sha256': digest(record_bytes),
            'hello_sha256': digest(hello_bytes),
        })

        public_archive = phase('public_download')
        with urllib.request.urlopen(url, timeout=90) as response:
            archive_bytes = response.read()
        expect(digest(archive_bytes) == expected_archive, 'public archive digest changed')
        public_archive['state'] = 'digest-verified'
        public_archive['download_bytes'] = len(archive_bytes)
        public_archive['actual_sha256'] = digest(archive_bytes)
        with tarfile.open(fileobj=io.BytesIO(archive_bytes), mode='r:gz') as archive:
            native = archive.extractfile('revia')
            expect(native is not None, 'archive has no native member')
            executable_bytes = native.read()
            license_bytes = archive.extractfile('LICENSE').read()
        expect(digest(executable_bytes) == expected_binary, 'archive executable digest changed')
        binary = root / 'revia'
        binary.write_bytes(executable_bytes)
        binary.chmod(0o700)
        (root / 'LICENSE').write_bytes(license_bytes)
        (root / 'download.tar.gz').write_bytes(archive_bytes)
        (root / 'hello.re').write_bytes(hello_bytes)
        signature = command('signature-inspection', ['codesign', '-dv', '--verbose=2', str(binary)],
                            'codesign -dv --verbose=2 revia')
        expect('Signature=adhoc' in signature['stderr'], 'signature is not ad-hoc')
        expect('TeamIdentifier=not set' in signature['stderr'], 'unexpected signing team')
        assessment = command('gatekeeper-assessment', ['spctl', '-a', '-vv', '-t', 'execute', str(binary)],
                             'spctl -a -vv -t execute revia')
        expect('rejected' in assessment['stderr'], 'unexpected Gatekeeper assessment')
        signature_record = phase('signature')
        signature_record.update({
            'signature_type': 'adhoc',
            'team_id': None,
            'notarization': 'pending',
            'signature_inspection': signature,
            'gatekeeper_default_assessment': assessment,
            'claim_boundary': 'spctl default rejection is separate from direct-spawn behavior and from UI consent.',
        })

        quarantine = phase('quarantine_read_back')
        marker = '0081;69400000;ReviaCI;https://github.com/regrevia/Revia/releases'
        quarantine['kind'] = 'explicit-synthetic-not-a-browser-download'
        for label, path in [('archive', root / 'download.tar.gz'), ('binary', binary)]:
            write = command(f'set-{label}-quarantine',
                            ['xattr', '-w', 'com.apple.quarantine', marker, str(path)],
                            f'xattr -w com.apple.quarantine {label}')
            expect(write['state'] == 'process-exit-zero', f'could not mark {label}')
            read = command(f'read-{label}-quarantine',
                           ['xattr', '-p', 'com.apple.quarantine', str(path)],
                           f'xattr -p com.apple.quarantine {label}')
            expect(read['stdout'].strip() == marker, f'quarantine marker for {label} was not recorded')
            quarantine[label] = {'mark': marker, 'set': write, 'read_back': read}
        result['first_launch_after_quarantine'] = command(
            'first-launch-after-quarantine', [str(binary), '--version'], 'revia --version')
        checkpoint()
        remediation = phase('scoped_procedure')
        removed = command('removal', ['xattr', '-d', 'com.apple.quarantine', str(binary)],
                          'xattr -d com.apple.quarantine revia')
        expect(removed['state'] == 'process-exit-zero', 'documented scoped removal failed')
        absence = command('absence', ['xattr', '-p', 'com.apple.quarantine', str(binary)],
                          'xattr -p com.apple.quarantine revia')
        expect(absence['state'] == 'process-exit-nonzero', 'quarantine attribute still present')
        quarantine_check = phase('quarantine_removal', recursive=False, removed_from='unpacked/revia',
                                system_policy_changed=False, removal=removed, absence=absence)
        installed = command('scoped-version', [str(binary), '--version'], 'revia --version')
        expect(installed['state'] == 'process-exit-zero' and installed['stdout'].strip() == f'revia native {version}',
               'scoped native version did not succeed')
        check = command('hello-check', [str(binary), 'check', str(root / 'hello.re')],
                        'revia check hello.re')
        expect(check['state'] == 'process-exit-zero', 'documented Hello check failed')
        expect(json.loads(check['stdout'])['ok'] is True, 'Hello check is not valid')
        expect(digest(binary.read_bytes()) == expected_binary, 'binary bytes changed during measurement')
        remediation.update({'version': installed, 'hello_check': check, 'hello_check_ok': True})
        result['status'] = 'measured'
    except Exception as error:
        result['status'] = 'fault-observed'
        result['failure'] = clean(f'{type(error).__name__}: {error}')
    finally:
        result['verification_scope'] = 'Unchanged public unsigned archive and its documented single-file procedure only; no newly signed distribution.'
        checkpoint()
    print('observation.json')
    print(json.dumps(result, indent=2))
    return 0 if result['status'] == 'measured' else 65


if __name__ == '__main__':
    raise SystemExit(main())
