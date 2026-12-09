# Single-module project host observations

The source-built native CLI can save the real bridge observations for one
selected `project-run` module. This opt-in diagnostic output stays outside the authoritative run/receipt
formats and does not silently change declared project authority.

## Invocation

Build the native executable by the repository's `native:record-inputs` —
build — finalize — check sequence. Then run from the repository root:

```sh
mkdir -p scratch/project-observations
native/target/release/revia project-init scratch/project-observations/project
native/target/release/revia project-run \
  --host-observations scratch/project-observations/observations.json \
  --project-receipt scratch/project-observations/project-receipt.json \
  --print-values \
  scratch/project-observations/project \
  scratch/project-observations/cache \
  scratch/project-observations/build \
  sha256:cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc \
  sha256:dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd \
  revia.app.main \
  sha256:eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee
```

`revia.app.main` is the actual module emitted by native `project-init`.
The hexadecimal values above are bounded test identity labels, not producer
attestations. Use your deployment's meaningful digests for actual authority
workflows. The optional receipt and value flags can be omitted independently
when those outputs are not wanted.

The starter module performs one `process.stdout.write`. The selected module,
runtime artifact, project metadata and receipt are still checked by the normal
project execution path; an observation path does not replace that path.

## Report

The file is `revia.project-host-observation-report@0.1.0`, not the
single-file `revia.host-observation-report@0.1.0` or a digital signature.
Its execution-identity fields come from the completed, validated
`NativeProjectRun`:

| Field | Binding |
|---|---|
| `project_digest` | The loaded project's content identity |
| `project_graph_revision` | The root project graph revision |
| `graph_revision` | The selected module's checked graph revision |
| `artifact_digest` | The selected module's trusted bytecode artifact |
| `translation_digest` | The checked module translation identity |
| `run_digest` | The actual project-run envelope identity |
| `vm_receipt_digest` | The underlying VM execution receipt |
| `module` | The executed, translated module name |
| `input_digest` | The execution request's input digest |

These are different project layers. `project_digest` and
`project_graph_revision` must not be substituted with a source filename or a
single-file graph identifier. `run_digest` follows the actual selected output
mode: `--print-values` still selects `re.native-project-run@0.2.0`, and the
report ties to that run rather than changing the old default result contract.

Every item in `observations` comes directly from the executing bridge's host
records:

| Field | Meaning |
|---|---|
| `sequence` | Numeric observation order, beginning at zero |
| `instance` / `member` | Invoked instance and member |
| `invocation_id` | The bridge-assigned invocation identifier from this execution |
| `operation` | Actual host operation, such as `process.stdout.write` or `fs.write.write_file` |
| `argument_digest` | SHA-256 digest of the actual request argument, not its contents |
| `payload_digest` | SHA-256 digest of the actual request payload, not a returned value |
| `outcome` | Host outcome kind, for example `text`, `unit`, or `error` |
| `error` | The existing host error name, if observed; otherwise `null` |
| `effect_committed` | Whether the successful host write committed its effect |

The regular project-run output does not expose an `invocations` array. This
report makes its real observation identifiers available only through this
explicit output; it does not insert an array into existing run/receipt formats
or imply that a producer has signed the observations.

Argument text, request payloads, returned invocation values, and literal input
paths are not included in the observation records. Only their request digests
are retained. Existing typed return values stay in the established
project-run value/evidence contracts when requested; the observation records
do not also echo them.

The report is operator-selected diagnostic output outside the selected project.
It is not a guest filesystem operation and gives the guest no additional file
access, authority, or producer identity.

## Output, receipt, and failure rules

With no observation flag, no observation file is created. Adding only
`--host-observations` does not alter ordinary serialized project-run stdout.
It composes with the established `--project-receipt` and `--print-values`
options without pretending these distinct outputs have one format.

Pick a new report path on each invocation. The writer creates only a
previously nonexistent file:

- An existing report returns `65` and `native-host-observation-output-exists`.
  Its bytes are left intact.
- Other creation or writing failures return `74` and
  `native-host-observation-write-failure`.
- Missing parent directories are not created automatically.

A report failure after execution does not roll back effects the program already
requested or fabricate a successful new execution result. The normal envelope
is not printed after that failed report write.

`--project-receipt` and `--host-observations` require distinct destinations.
Equivalent destination paths are refused before translation or guest effects,
with exit `65` and a structured project error naming
`native-host-observation-output-conflicts-receipt`. This prevents the receipt
writer from replacing a report just created during the same invocation.

The scope is one selected module from `project-run`. `project-run-sandbox`,
`project-execute`, `project-execute-plan` and other plan variants are not changed
by this flag and keep their existing validators. No aggregate multi-module trace
is claimed.

## Project replay and inventory

Project-run can use the project directory as the host root for declared file
effects. If such a program creates an unlisted file there, loading the same
project later can reject it as `unlisted-project-file`. This is existing
input-inventory behavior; the host-observation flag does not silently heal it.
For intended repeated output operations with the same checked input source,
see [Replaying project effects in an explicit sandbox](project-sandbox-replay.md).
The native `project-run-sandbox` route has been executed twice against the
same explicitly provisioned workspace without bypassing this check.

Keep the report and project receipt outside the project when comparing repeated
executions, and do not interpret a detected source-state change as an unchanged
source authority. This documents the sandbox replay response to
[issue #81](https://github.com/regrevia/Revia/issues/81), not an automatic
versioned artifact stored in the source tree.

The executable regression is
`native/revia-cli/tests/project_host_observations_cli.rs`. It covers real binary
`fs.write`, default-output preservation, run and receipt identity binding,
value-bearing runs, receipt verification, argument/payload digests without
literal inputs, existing-file protection, pre-effect receipt-alias failure,
help, and unsupported command surfaces. These are bounded single-artifact/native
measurements, not Node feature parity, a whole-project audit, or Stable V1.0.

The separate `project-run-sandbox --host-observations <new-file>` option shares
the observation record encoding and these project/run identity fields, but
uses the distinct `revia.project-sandbox-host-observation-report@0.1.0` envelope.
The [sandbox replay guide](project-sandbox-replay.md) shows its real binary
effect, default-output preservation, and unchanged sandbox/read authority; it
does not imply a shared signed provenance or a multi-module execution receipt.
