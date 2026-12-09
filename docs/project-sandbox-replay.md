# Replaying project effects in an explicit sandbox

A file-writing program needs an explicit output boundary when it is replayed.
Ordinary native `project-run` uses its project directory as the host root. If a
module creates a new file there, that file was not part of the checked project's
input inventory. A later ordinary load can consequently reject it as
`unlisted-project-file`; this is not an unchanged-input authority.

Do not suppress that check. When repeated file effects are intended, choose the
existing native `project-run-sandbox` command and give it a caller-provisioned
output directory. The command retains the independently checked and translated
project identity while routing relative file-write effects to that selected
sandbox.

This page covers a bounded native selected-module path. The plan-execution
commands and their multi-module state/hand-off artifacts are separate and are
not converted into one replay contract here.

## Run the same module twice

This example creates a real project from `project-init`, installs a real source
that writes `hex:410042` into `output.txt`, computes its new manifest with
`project-reseal`, and executes the same command twice into the same explicit
output directory. Generate a fresh temporary workspace before replaying; the
example assumes a source-built release executable and a shell from the
repository root.

```sh
work="$(mktemp -d "${TMPDIR:-/tmp}/revia-replay-doc.XXXXXX")"
cli="native/target/release/revia"

"$cli" project-init "$work/project"
cp examples/write-check.re "$work/project/modules/main.re"
"$cli" project-reseal "$work/project"
mkdir "$work/output"

module="$(python3 - "$work/project/project.json" <<'PY'
import json
import sys
with open(sys.argv[1], encoding='utf-8') as manifest:
    print(json.load(manifest)["modules"][0]["name"])
PY
)"

replay () {
    "$cli" project-run-sandbox \
        "$work/project" "$work/cache" "$work/build" \
        sha256:cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc \
        sha256:dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd \
        "$module" \
        sha256:eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee \
        "$work/output"
}

replay > "$work/first.json"
replay > "$work/second.json"
cmp "$work/first.json" "$work/second.json"

python3 - "$work" <<'PY'
from pathlib import Path
import json
import sys

root = Path(sys.argv[1])
assert (root / "output/output.txt").read_bytes() == b"A\0B"
assert not (root / "project/output.txt").exists()
result = json.loads((root / "first.json").read_text())
assert result["schema"] == "re.native-project-run-observation@0.1.0"
assert result["run"]["outcome_code"] == 0
assert result["run"] == json.loads((root / "second.json").read_text())["run"]
for name in (
    "artifact_digest", "graph_revision", "input_digest", "project_digest",
    "project_graph_revision", "run_digest", "translation_digest", "vm_receipt_digest",
):
    assert len(result["run"][name]) == len("sha256:") + 64
print("binary output: 410042; replay output: identical")
PY

rm -rf -- "$work"
```

The generated module path and name are read from the project's real manifest,
not guessed or fabricated. `project-reseal` re-binds changed source/interface
identity before the translation and run; the guest does not receive permission
to update its own input manifest. Cache/build state remains outside the checked
project and the explicit output directory.

For the bounded file-writing example with the identities shown above, the two
printed envelopes are byte-identical. The outer schema is
`re.native-project-run-observation@0.1.0`; its nested run remains
`re.native-project-run@0.1.0`. Checked native regression compares the full run
identity: selected artifact and graph revisions, build/cache/input bindings,
project identity, translation/run digests, and the VM receipt digest.

That is a deterministic bounded fixture, not a claim that arbitrary external
state reads, clock calls, randomness, changed source bytes or changed invocation
inputs will always produce the same receipt. It also does not claim a durable
signed artifact or a producer attestation.

## Sandbox, not a wider source inventory

The sandbox must already exist as a real directory. Before translation, missing
roots, regular files and symlink roots are refused with exit `65`, empty stderr,
and one `native-project-sandbox-invalid` diagnostic in the existing
`re.native-project-runtime-result@0.1.0` envelope. They are not silently created
or followed, and no guest execution is commissioned by that precondition check.
The caller must choose and provision this output workspace separately from the
project whose inputs it wants to retain.

For this native bridge, the caller-selected directory is the `SystemHost` root for
both `fs.read` and `fs.write`; it is not write-only. You can supply a UTF-8 input
file there and read it through a declared `@input.read_file` capability. This is
an explicit, bounded filesystem authority chosen by the caller, not a claim that
the file became a checked project input or part of a signed input attestation.
It also does not bypass project graph/source checks or authorize relative paths
outside that root.

Other adapters and runtime surfaces are not assumed to have the same root
selection. The new measurements here concern this selected-module native
command and its real `SystemHost`; do not infer Node or universal read authority.

A relative operand such as `output.txt` or `input.txt` is resolved beneath the
selected workspace. Files written there are normal replay effects, not an
automatic declaration that they can replace `<project>/modules` or other source
inputs. For reading, `input.txt` must be present in this selected workspace;
its contents are not re-parsed as a module source or import. Ordinary
`project-run` instead uses the project directory as the host root. The explicit
sandbox argument selects a different host filesystem root while retaining the
independently checked project, graph and translation identities.

Escaping this workspace through `../` stays refused at the host boundary. In the
checked escape example, the guest error branch reports a completed run with
`outcome_code:2`; no escaped file is created. Do not mistake this guest
error-result binding for the CLI's own process usage error.

## Capture the explicit output sandbox host observations

Keep the completed, fresh project and sandbox from the preceding example before
its cleanup command. Add the following line immediately after
`project-run-sandbox` in its invocation:

```sh
  --host-observations "$work/observations.json" \
```

The report destination is a new file outside the checked project and outside
its selected output sandbox. Do not reuse an existing report path on the next
replay: the operator-facing writer refuses replacement. The other eight
positional arguments and the two result envelopes remain unchanged.

A file-writing run emits one record in
`revia.project-sandbox-host-observation-report@0.1.0`, rather than the ordinary
`revia.project-host-observation-report@0.1.0` schema. It binds the actual
completed run's `project_digest`, `project_graph_revision`, selected `module`,
`graph_revision`, `artifact_digest`, `input_digest`, `translation_digest`,
`run_digest`, and `vm_receipt_digest`. These are copied from the validated
`NativeProjectRun`, not synthesized from the output pathname.

For this real `fs.write.write_file` example, the observation records
`instance: @output`, `member: write_file`, a nonempty bridge invocation ID,
outcome `unit`, `effect_committed: true`, `sequence: 0`, and a declared
`observation_count: 1`. The path argument is `output.txt`, whose SHA-256 is
`sha256:43b65f5aa80a1aef86d9ae47da928a5999b881b124b78e7fe3dc50169cf6aa8c`.

The report retains SHA-256 digests of the relative path argument and the actual
`0x41,0x00,0x42` binary payload. It does not contain `hex:410042`, that payload
in plaintext, or the caller's absolute report/project/sandbox paths. This is
observational evidence, not a source signature, producer attestation, or
versioned output artifact declaration.

The normal outer result remains `re.native-project-run-observation@0.1.0`,
with its checked nested run unchanged. For the deterministic fixture, the
serialized stdout with only this optional report added is compared
byte-for-byte with a run without it. The new schema distinguishes explicit
sandbox routing; it does not make the two commands interchangeable.

Writing the diagnostic occurs after the selected host execution completes.
If the requested report already exists, the CLI exits 65, writes no normal run
stdout, emits `native-host-observation-output-exists` on stderr, and preserves
the old report bytes. Already committed guest effects are not rolled back; the
measured sandbox file still contains the expected binary output.

The observation option adds no `--project-receipt` or multi-module plan
surface. Recording it does not create another filesystem root: the caller-chosen
sandbox already bounds the measured filesystem reads and writes. Neither flag
changes graph/source checks or turns sandbox data into checked project inputs.
Escape and invalid-root refusal behavior remains enforced as described above.
The executable contract is in
`native/revia-cli/tests/project_sandbox_replay_cli.rs`.

## Optional typed value evidence

Add `--print-values` to this same command to select the established nested
`re.native-project-run@0.2.0` result with an `invocation_values` array. The
outer result remains `re.native-project-run-observation@0.1.0`:

```sh
"$cli" project-run-sandbox --print-values \
  "$work/project" "$work/cache" "$work/build" \
  sha256:cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc \
  sha256:dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd \
  "$module" \
  sha256:eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee \
  "$work/output"
```

For the file-writing module above, the real array contains one object:
`{"type":"unit","value":null}`. This comes from the same trusted-translation
and value-evidence helper used by ordinary `project-run`; it is not synthesized
from observation records or an adapter mock. A run that returns text or bytes
would intentionally expose those values to the operator selecting this flag.

Without this option, the nested run keeps its 0.1 form and does not add
`invocation_values`. With both `--print-values` and `--host-observations`,
report identities match that actual valued run and ordinary stdout matches the
value-only invocation; the diagnostic destination is not folded into result
authority. The observation records remain digest-only, without an extra copy of
the returned text/bytes. They are not made equivalent to typed return values,
project receipts or signatures.

Neither option aggregates multiple modules, broadens the plan-command flags,
changes result-export authority to Node, or constitutes a release attestation.

For the original, non-sandboxed project's one-shot diagnostic output and
matching independent project receipt controls, see
[`project-run --host-observations`](project-host-observations.md).

## Read caller-supplied UTF-8 data in the sandbox

The explicit directory can contain filesystem input without putting those
files in the checked project. This runnable example uses the checked-in
`examples/read-check.re` module and a fresh workspace. Run it from the
repository root after the documented source-bound release build:

```sh
work="$(mktemp -d "${TMPDIR:-/tmp}/revia-read-sandbox.XXXXXX")"
cli="native/target/release/revia"

"$cli" project-init "$work/project"
cp examples/read-check.re "$work/project/modules/main.re"
"$cli" project-reseal "$work/project"
mkdir "$work/sandbox"
printf 'sandbox-read\n' > "$work/sandbox/input.txt"

module="$(python3 - "$work/project/project.json" <<'PY'
import json
import sys
with open(sys.argv[1], encoding="utf-8") as manifest:
    print(json.load(manifest)["modules"][0]["name"])
PY
)"

"$cli" project-run-sandbox --print-values \
  --host-observations "$work/observations.json" \
  "$work/project" "$work/cache" "$work/build" \
  sha256:cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc \
  sha256:dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd \
  "$module" \
  sha256:eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee \
  "$work/sandbox" > "$work/result.json"

python3 - "$work" <<'PY'
from pathlib import Path
import hashlib
import json
import sys

root = Path(sys.argv[1])
result = json.loads((root / "result.json").read_text())
assert result["run"]["schema"] == "re.native-project-run@0.2.0"
assert result["run"]["invocation_values"] == [
    {"type": "text.utf8", "value": "sandbox-read\n"}
]
report_text = (root / "observations.json").read_text()
report = json.loads(report_text)
record = report["observations"][0]
assert record["operation"] == "fs.read.read_file"
assert record["outcome"] == "text"
assert record["error"] is None
assert record["effect_committed"] is False
assert record["argument_digest"] == "sha256:" + hashlib.sha256(b"input.txt").hexdigest()
assert record["payload_digest"] == "sha256:" + hashlib.sha256(b"").hexdigest()
assert not (root / "project/input.txt").exists()
assert str(root) not in report_text
assert "sandbox-read" not in report_text
print("UTF-8 read and digest-only observation verified")
PY

rm -rf -- "$work"
```

The file becomes available to `fs.read` because the caller selected this real
host root; it is not silently made a checked input module. This bounded proof
uses valid UTF-8, not a claim that invalid UTF-8 becomes a returned text value
or that arbitrary binary output is supported by this operation.

The successful `fs.read` has an `observation` whose outcome is the bridge-level
`text`, with `error: null`. A read has `effect_committed: false`, rather than
claiming a stdout/file write. The path's argument digest is a SHA-256 of the
request operand; this `fs.read` request has no supplied binary payload, so its
`payload_digest` is the SHA-256 of empty bytes. Neither is a digest of the file's
returned content. Apply your own version/authority policy to changing external
data rather than calling file existence a producer attestation.

The optional typed value output deliberately includes that returned UTF-8
content in `invocation_values`. The separate report does not also copy it there.

For an operand `../outside.txt`, the measured run follows the guest error
branch with `outcome_code:2`, not an escaped successful read. Its typed value is
`{"type":"fs.read_error","value":"outside_sandbox"}`. The actual bridge
observation instead has `outcome: "error"` and
`error: "path_outside_sandbox"`, again with `effect_committed: false`. These two
identifiers are deliberately kept distinct: the first is the typed guest-facing
read error, and the second is the existing host error name. The checked
regression places a controlled file at that parent path and checks both exact
classified errors while retaining that outside file's bytes, rather than hiding
the result as an unclassified file-not-found or CLI host failure. No successful
outside-content value is observed.

The executable regression is
`native/revia-cli/tests/project_sandbox_replay_cli.rs`. The same real CLI path
also checks that the sandbox report remains tied to the actual typed run and
does not include the caller's absolute filesystem root.

## Preserve evidence and clean snapshots

Keep comparison results, receipts, caches and reports outside the source
project. Those files should not change its source inventory or authorize merely
existing paths. A replay still starts from bytes that can be checked, translated,
and bound to a project/module identity. If an inventory change is intended,
re-seal it as part of the project workflow, then measure a new run; do not call
that an unchanged execution snapshot.

When using ordinary `project-run` with file effects, its output may become part
of the project directory on purpose. Subsequent ordinary loading must preserve
`unlisted-project-file` handling for unexpected new input state; the explicit
sandbox is the supported measured route for this replay scenario, not a blanket
read/write exception for every project.

The native regression is
`native/revia-cli/tests/project_sandbox_replay_cli.rs`. It exercises the same
real `fs.write` and verifies two complete serialized runs, 13 identity fields,
binary output fidelity, no project-root side effect, `../` escape refusal, and
invalid-sandbox refusal. It uses a genuine project manifest and checked source;
it does not mock the host. Native measurements do not assert Node CLI parity,
production readiness, Stable V1.0, or every adapter's read confinement.

This records the measured answer to
[issue #81](https://github.com/regrevia/Revia/issues/81): an explicit capability
output sandbox gives the required replay route without weakening ordinary
inventory checks. Additional output-artifact formats would need separately
defined authority and stability semantics rather than assuming that any file a
program happens to write is already a declared versioned artifact.
