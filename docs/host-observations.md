# Native host observations

The source-built native CLI can preserve a bounded, digest-only observation
report for one completed `execute`, checked-artifact `run`, or sandboxed
`runtime-run` execution. `HostBackedBridge` already records this information
while dispatching host requests; this option exposes it without adding fields
to the authoritative execution result or changing its receipt digest.

This is a **native CLI diagnostic report**, not a Node reference-toolchain flag,
a full system audit log, a signature, or a producer attestation. It does not
change a program's declared capabilities or add filesystem/process authority.

For one selected module in `project-run`, see [project host observations](project-host-observations.md).
For its explicit output-sandbox counterpart, see [project sandbox replay and observations](project-sandbox-replay.md).
Both reports bind actual project/module identities and neither is a multi-module
aggregate or a producer attestation.

## Explicit single-artifact output

```sh
mkdir -p scratch/host-observation
cp test/fixtures/result-binding-echo.re scratch/host-observation/read.re
printf 'hello-observation\n' > scratch/host-observation/in.txt

native/target/release/revia execute \
  --host-observations scratch/host-observation/report.json \
  scratch/host-observation/read.re \
  sha256:0000000000000000000000000000000000000000000000000000000000000000
```

The example uses the checked-in `result-binding-echo.re` fixture. Its input read
and stdout write are both observed after checking and executing the program.
Run the command from the repository root and build the native executable using
the repository's `native:record-inputs` → build → finalize → check sequence.
Choose a new output filename on each invocation; rerunning with the same file
name will refuse to overwrite it.

The option is accepted for `execute`, checked-artifact `run`, and sandboxed
`runtime-run`, combining their supported invocation options as needed. It is
not accepted for `project-run`, whose argument validator and output contract
are unchanged. If an invocation does not include `--host-observations`, no
observation file is produced.

### Checked artifact

The same report can be requested for a separately compiled, checked artifact
without rebuilding it during `run`:

```sh
native/target/release/revia compile \
  scratch/host-observation/read.re \
  scratch/host-observation/read.rbc
native/target/release/revia run \
  --host-observations scratch/host-observation/compiled-report.json \
  scratch/host-observation/read.re \
  scratch/host-observation/read.rbc \
  sha256:0000000000000000000000000000000000000000000000000000000000000000
```

The compiled command retains the existing artifact verification and execution
path; it does not bypass bytecode inspection and re-translate an unverified
different artifact. Use a different report path because existing evidence stays
intact.

### Sandboxed runtime bundle

A packaged runtime bundle also exposes the records from its actual
sandbox-bound host bridge:

```sh
mkdir -p scratch/host-observation/sandbox
cp examples/hello.re scratch/host-observation/hello.re
native/target/release/revia runtime-package \
  scratch/host-observation/hello.re \
  scratch/host-observation/runtime.rebundle
native/target/release/revia runtime-run \
  --host-observations scratch/host-observation/runtime-report.json \
  scratch/host-observation/runtime.rebundle \
  sha256:0000000000000000000000000000000000000000000000000000000000000000 \
  scratch/host-observation/sandbox
```

The runtime bundle is still verified before execution. The guest's file
operations remain confined to the specified sandbox. The report is written by
the command's explicitly authorized output path, not by a guest filesystem
capability. Its `effect_committed` fields describe the guest's observed host
operations; the diagnostic file is not another guest stdout or file write.

Existing `--authority-pin`, `--authority-receipt`, and `--print-values` options
retain their separate behavior. The report is not included in the runtime
bundle digest or substituted for an execution or load-receipt document.

## Record contents

The file contains `revia.host-observation-report@0.1.0`, with top-level
`artifact_digest`, `graph_revision`, `input_digest`, `observation_count`,
`observations`, and `schema`. These are the corresponding identifiers emitted
by the completed execution, not claims that the supplied input digest is a
source-code or binary digest.

Each observation contains:

| Field | Meaning |
|---|---|
| `sequence` | Numeric, zero-based observation order |
| `instance` / `member` | Capability instance and invoked member |
| `invocation_id` | Identifier shared with the execution's `invocations[]` entry |
| `operation` | Actual host operation, for example `fs.read.read_file` or `process.stdout.write` |
| `argument_digest` | Digest of the **request argument**, not its plaintext |
| `payload_digest` | Digest of the **request payload**, not the returned contents |
| `outcome` | Host outcome kind, e.g. `text`, `unit`, or `error` |
| `error` | Existing error name, if one was observed, otherwise `null` |
| `effect_committed` | Whether the recorded successful operation committed a stdout/file write side effect |

For the example above, a successful `fs.read.read_file` has `outcome:"text"`
and `effect_committed:false`; the following stdout write has
`effect_committed:true`. Missing input takes the program's error branch and
records `outcome:"error"`, `error:"file_not_found"`, and
`effect_committed:false`. A program may therefore have a completed result with
`ok:true` and its requested process status even though an individual host request
was refused.

Argument contents, file contents, returned values, and raw request payloads are
**not emitted into this report**. Existing observations already contain the
argument and payload digests; this flag serializes those values rather than
adding a second data-capture path. `--print-values` remains a separate opt-in
for the execution result's typed return values, not a permission to include
plaintext in the observation file.

A read-only program can legitimately produce an empty `observations` array and
`observation_count:0`. The count, sequence, operation and effect flag describe
what the configured bridge observed, not every system call or side effect in
other processes or adapters.

## Failure and write boundaries

Observation serialization happens after the VM finishes executing and before
the normal execution result is printed. A graph, policy, bridge-construction, or
VM failure that prevents that completion keeps its existing diagnostics and does
not fabricate a file with an empty observation list. The report is not a
replacement for `--failure-details` or capability-policy diagnostics.

Output creation uses `create_new`:

- An existing output file returns `65` and
  `native-host-observation-output-exists`. It is not truncated, renamed, or
  replaced.
- Other creation or write failures return `74` and
  `native-host-observation-write-failure`.
- The option does not automatically create missing parent directories.

A report write failure does not roll back effects the program already requested.
It also does not print the normal execution envelope after the failed write.
These behaviors are separate from the result a program itself requested.
Replaying into protected audit storage requires its own provenance and signing
process; this unsigned diagnostic file does not assert that status.

The focused executable-level regression is
`native/revia-cli/tests/host_observations_cli.rs`. It covers successful and
missing reads, a true source→compile→run path, a packaged runtime bundle in a
real sandbox, argument/payload digests without source text, exact invocation
identifiers, unchanged default output and receipt identity, existing-file
preservation, and invalid invocation handling. It does not imply project-run
support, cross-toolchain equivalence, or Stable V1.0.
