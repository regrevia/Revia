# Declared Capability Execution: Measured Evidence

Status: **measured** for the exact native revision and bounded corpus below. This
page now records evidence; it does not claim Stable V1.0, complete declared
capability support, Node execution parity, or production readiness.

The Issue 3 prerequisite named in [availability.md](availability.md) is
satisfied. Its conformance corpus exists, and execution has been replayed into a
single origin-linked record by `scripts/report-declared-capability-evidence.mjs`.
The planning and earlier work-package results remain where they were; this is the
later execution observation, not a copy of the plan.

## Measurement identity

| Fact | Recorded value |
|---|---|
| Verification revision | `22508e9dd21c41b96abfdbb687c8ef42db3452c0` |
| Record schema | `revia.declared-capability-evidence@0.1.0` |
| Execution target | `darwin-arm64` only |
| Native executable SHA-256 | `e2531446fdce38a36248e6e5aefb58829c96b3e87d8bb4630ddf636f5d6c8794` |
| Binary freshness check | `build-input-matches`, by the shared `releaseBinaryState` guard |
| Corpus schema / version | `re.declared-capability-execution-corpus@0.1.0` / `0.1.0` |
| Corpus SHA-256 | `bc86e9fbb2391b843034f8d4a1368cf43a90cd9fb1d2f1f61697561b83737487` |
| Corpus replay | **14 of 14 expected outcomes matched** |
| Expected program exits | **two** `0`, **twelve** `65` |
| Original observation | [declared-capability-execution-22508e9.json](../evidence/declared-capability-execution-22508e9.json) |

The revision is a development-source revision, **not** a promise that the old
public RC2.2.2 archive contains newer source improvements. The SHA-256 belongs
to one explicitly guarded executable. It is input/output binding, not a
Developer ID signature or a producer attestation. Later source comments and
this page do not retroactively change that executable's verification revision.

The corpus's `input_digest` is the argument supplied to each native execution;
it is deliberately not relabeled as the measured source or binary digest. Those
are distinct identities in the receipt.

## Reproduction

On a checkout of the named revision, build and record the same native source as
specified by the repository guide, then run:

```sh
node scripts/report-declared-capability-evidence.mjs \
  scratch/declared-capability-measurement.json
```

The command requires the source's tracked files to be committed. Stale, absent,
or mismatched native release output is refused rather than presented as
evidence. A new output path is created rather than overwriting an existing
record. On success, the command prints a short summary and writes the complete
14-case observation. Individual exit `65` records are expected refusal cases,
not a failure of the replay tool. Its overall status is `measured` only if every
case completes and matches its fixture within the same execution; errors,
missing schema documents, wrong channels, and empty-channel violations prevent that status.

The regression uses real temporary registry, policy, and program files in the
same directory and the real CLI `execute --schema-registry ... --capability-policy
...` arguments where a policy exists. A case without a policy does not receive
that flag. Every case records the bytes written for the registry, program and
optional policy, as SHA-256 digests, with the exact exit and both output channels.
No developer-path or temporary-directory string is retained in the report.

## What the corpus measures

It distinguishes declaration, implementation and authorization:

- a declaration in the registry does not imply the host serves the member;
- a policy grant cannot authorize an unserved member;
- a graph that needs a policy without one is refused;
- the granted positive members are executed by the native host, with their
  `re.native-host-execution-result@0.1.0` document preserved;
- negative cases preserve their expected result schema, exit and stated
  diagnostics, without treating any arbitrary text containing a schema name as
  a valid result document.

The preserved accepted case records no synthetic stdout. It contains an actual
invocation record and its typed process status. The refusal cases are an explicit
corpus of known violations, not a claim that every permissive operation is
safe, that every host adapter has a CLI failure case, or that all future members
are implemented.

## Explicit limits

`--print-values` was not requested for this fixed `0.1` corpus. These comparisons
carry process exits, invocation records and `0.1` result documents, not full
return-value equivalence at the CLI. Value-level adapter behavior remains in the
appropriately identified core adapter tests and in the separate bounded `0.2`
result-value contract. One CLI corpus run is not Node/native execution parity,
Node portable-bytecode/AOT equivalence, broad `fs` authority, or a production
sandbox approval.

The actual `darwin-arm64` replay does not make Linux or Windows native execution
equivalent. Their native workspace and Node guard runs remain separate evidence.
The sealed observation is a committed, origin-linked data record, not a release
archive, npm/Homebrew publication, Stable V1.0 assertion, signed tag, SBOM or
artifact attestation.
