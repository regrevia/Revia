# Native Build-Input Binding

The native reuse guard binds a watched source snapshot to the exact binary
that the build transaction produced. A record is not merely a later statement
that some source files existed when a recorder ran.

## Build transaction

```sh
npm run native:record-inputs -- --rebuild
cargo build --workspace --release --offline --manifest-path native/Cargo.toml
npm run native:record-inputs
npm run native:record-inputs -- --check
```

`--begin` works before the first binary exists. It writes a pending
transaction without deleting anything. `--rebuild` is the explicit compiler
entry: it first cancels any stale pending record and detaches the old output
and its finalized sidecar, then begins the transaction. A failed/cancelled
rebuild therefore cannot reuse the old record. Recreating identical bytes is
allowed without treating mtime as proof; beginning and then only changing
mtime still fails closed. The transaction always uses the host Cargo target
(`revia` on macOS/Linux, `revia.exe` on Windows); an alternate executable in the
release directory cannot redirect the pending-file identity, detached output,
or finalized record.
`revia.native-build-transaction@0.2.0` under
`native/target/.build-transactions`, including the pre-build binary
digest when an older binary is present. The pending file survives
`cargo clean --release`, which removes only the release output directory. The
normal mode requires that pending snapshot, verifies that the watched inputs
have not changed, hashes the resulting binary, and atomically publishes the
record. A new binding requires different output bytes or an output detached
before the transaction; advancing only its mtime returns
`build-output-not-produced` instead of signing the old binary with new inputs.
`--cancel` removes only that pending transaction file. Repeating `--begin`
for the same unchanged tree is idempotent; beginning with changed inputs or
finalizing after an input change fails closed.

A later recorder without the matching pre-build transaction cannot bless an
older output. If the record is already current, the normal mode reports
`unchanged` without writing or creating a new build claim. `--check` is the
read-only path and never creates, finalizes, or repairs a transaction.

The debug native test driver detaches a stale output before `--begin`, then
uses the same begin/finalize calls around Cargo. That explicit detachment is
how a build that reproduces identical bytes remains distinguishable from a
late recorder: the transaction saw no previous output, and the build created
a new file. Small synthetic tests may begin and finalize an unchanged tree in
one helper call; that is fixture construction, not a production compiler
path.

## Record and watch set

`revia.native-build-inputs@0.2.0` contains exactly:

- `input_digest`: SHA-256 over the versioned watch-set definition and each
  watched relative path/content digest, in path order;
- `binary_digest`: SHA-256 of the exact executable bytes;
- `watch_set`: a `revia.native-build-watch-set@0.1.0` descriptor;
- `watch_set_digest`: digest of that descriptor;
- `schema`: the record version.

The initial watch set includes every `.rs` and `.toml` under `native/`, plus
`native/Cargo.lock`, excluding `target`. The reader checks both the descriptor
and its digest, so editing an extension list without updating its identity
cannot silently redefine what was measured.

`binaryBuildState` returns `fresh` only when the schema, watch set, source
fingerprint, and executable digest all match the current tree. It reports
`binary-changed` for a replaced executable, `build-input-changed` for changed
inputs, `build-watch-set-changed` for a changed input definition,
`build-input-unbound` for a legacy record with no exact output binding,
`build-input-record-invalid` for malformed evidence, and
`build-input-unrecorded` when no record exists, or
`build-transaction-pending` when a pre-build snapshot exists but a finalized
record does not. Pending never authorizes the output. If the builder stopped
before producing a replacement, `--check` names the pending snapshot and the
recovery paths: finish that builder and finalize without `--check`, replace it
with `--rebuild`, or discard it with `--cancel`. An abandoned input snapshot is
not silently retried after edits. Repeating the same `--begin` reports
`transaction-unchanged`; `--rebuild` reports `transaction-replaced` when it
replaces an abandoned snapshot. If there has never been a binary, the guard
keeps the distinct `absent / absent` response even with a pending snapshot.

The three boundaries are independent: **content-bound** means the recorded
input and exact output bytes match this source tree; **transaction-finalized**
means the pre-build snapshot was successfully paired with a newly produced or
explicitly rebuilt output and the pending file removed; **unsigned** means this
mechanism does not identify or attest a producer. Replacing both the binary and
the record with a different self-consistent pair is accepted by this byte guard,
and its focused test explicitly expects that result: it is outside the guard's
detection boundary rather than evidence of a trusted producer.

`test/build-input-binding.test.js` reproduces both issue-70 probes and the
matching control. `test/record-release-build-inputs.test.js` additionally
covers the CLI's first-build transaction, late-write refusal, binary
replacement, read-only drift detection, and the existing transition receipts.

## Evidence boundary

This is content binding against accidental binary/source mix-ups, not
producer authentication or attestation. Matching hashes do not establish who
built the executable, which compiler invocation produced it, or that a build
was reproducible. A transaction binds the recorded pre-build snapshot and the
resulting bytes; it does not independently observe Cargo's internal
dependency decisions.

Compiler/toolchain identity, target, feature flags, and relevant environment
identity are additional reviewed provenance fields, not silently inferred
from this source watch set. Their presence on a separate project lock does
not change this record's narrower claim.
