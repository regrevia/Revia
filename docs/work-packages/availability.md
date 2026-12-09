# Availability Work Package: Declared Capability Execution Closure

Status: in progress. The bounded `re 0.2 compact` route A slice is now
implemented and measured in both toolchains; [result-value-binding.md](../result-value-binding.md)
is its current contract. Issues 1-4 remain closed for their defined acceptance
scopes. The original scheduling decision and route B are retained below as
history, not as the current implementation status. This bounded delivery does
not imply a general pattern system, full Node/bytecode/AOT parity, or Stable V1.0.

This page is the plan and the acceptance record for the next maturity slice of
the native toolchain: what a declared host capability can actually do end to
end, what refuses it, and in what order the remaining availability gaps are
closed. The companion page
[declared-capability-execution.md](declared-capability-execution.md) is
reserved as the later sealed evidence product; it intentionally carries no
claims yet.

## 1. What "available" means on this page

Three different facts are routinely conflated when a capability is discussed,
so this package keeps them separate:

| Fact | Meaning | Where it lives |
|---|---|---|
| Declared | A program states `capability @alias: family@version` and the registry describes the member's parameter and result types | graph + `--schema-registry` artifact |
| Implemented | The production host actually serves the member | `production_member` in `native/revia-core/src/declared_host.rs` |
| Authorized | An explicit `--capability-policy` artifact grants `reference.member` to this run | `revia.capability-policy@0.1.0` |

A registry **declares shape, never permission**. A policy can grant only what
the host implements. A program is refused unless all three line up, and each
refusal names its own diagnostic instead of collapsing into a generic host
fault. That three-way split is the reason Issue 1 exists: before it, a
declaring graph could reach the host adapter without any authorization artifact
and failed late inside the VM.

Availability labels used below:

- **measured** — reproduced by a checked-in test or recorded command on this
  source tree.
- **verified-only** — established by inspection or a bounded probe, not by a
  checked-in end-to-end test.
- **pending** — planned, no evidence yet.
- **fault-observed** — a defect was seen and is recorded as a known limitation.

## 2. Measured snapshot

- Source: `361de41` plus the WP-357 boundary change in section 4.
- Rust gates on this tree: `cargo fmt --all -- --check`,
  `cargo check --workspace --offline`, and
  `cargo clippy --workspace --offline --all-targets -- -D warnings` pass.
- `cargo test --workspace --offline` passes on the hosted Linux and Windows
  lanes, including the declared capability harnesses named in section 3, the
  14-case corpus in section 5, and the 22-case host boundary corpus in
  section 4. On a macOS host whose `target/` sits on an external volume the
  run is not a measurement: the harness process is killed with `signal: 9`
  and the crash report reads `CODESIGNING` / `Invalid Page`, on a different
  test each run, while the same tests pass when the compiled binary is
  invoked directly. Cite a lane, not a laptop.
- `npm test` passes after the source import manifest is regenerated.
- No production-readiness, cross-platform, or Stable V1.0 claim is made by this
  page.

## 3. Issue 1 (P0, closed): declared capability execution closure

### 3.1 The counterexample this closes

A graph declares `capability @strings: revia.strings@0.1.0` and calls
`@strings.concat(...)`. With a schema registry supplied, the pre-WP-355 CLI
compiled, verified, and executed it, sent the call through
`HostBackedBridge` -> `SystemHost` -> `DeclaredCapabilityHost`, and failed
inside the VM. Nothing in that path required the run to say *who authorized
the call*: the registry was silently doing double duty as permission. Two
concrete defects sat behind that:

1. `HostRequest::declared` (`native/revia-core/src/minimal_std.rs:1038`)
   rendered each argument with `serialize_vm_value`
   (`native/revia-core/src/vm.rs:470`), producing typed envelopes
   (`{"<arg>":{"type":"text.utf8","value":"ab"}}`), while the host decoded them
   as bare JSON strings. Every production call therefore failed with
   `ArgumentTypeMismatch`, which the VM rewrote into
   `native-vm-capability-failed`.
2. Without a policy artifact, the CLI passed an empty declared-schema list, so
   the "host boundary" the earlier work packages reached was a boundary that
   could not authorize anything.

### 3.2 What was built

- `native/revia-core/src/declared_host.rs` (new): `DeclaredCapabilityHost<H>`
  wraps any `HostAdapter`, owns a `CapabilityPolicy`, serves exactly
  `revia.strings@0.1.0.concat`, `revia.strings@0.1.0.scalar_count`, and
  `revia.clock@0.1.0.monotonic_nanos`, delegates every other operation to the
  inner adapter unchanged, and refuses a policy grant for a member the build
  does not serve at binding time (`native-host-capability-policy-not-served`).
- Policy model: `revia.capability-policy@0.1.0` with a closed field set
  (`schema`, `grants`; grants carry `reference` + non-empty unique `members`).
  Every rejection has a stable reason suffix, e.g.
  `native-capability-policy-invalid:grant-member-duplicate:<reference>.<member>`.
  The reasons are enumerated in section 3.5.
- CLI: `--schema-registry` and `--capability-policy` on both `execute` and
  `run`; a graph that references a declared member with no policy is refused
  with `native-host-capability-policy-missing` (exit 65) before a host is
  built; a policy that cannot be read is exit 66 and one that cannot be parsed
  is exit 65.
- Tests:
  - `native/revia-core/src/declared_host.rs` unit tests: 13, covering policy
    round-trip and every reachable rejection, member semantics, denial that
    never reaches the inner host, pass-through of operations the adapter does
    not serve, oversize output, and wrong argument shapes.
  - `native/revia-cli/tests/wp355_declared_capability_policy_cli.rs` (new):
    9 end-to-end CLI tests using the real `revia` binary, the real
    `SystemHost`, a real registry file, and real policy files.

### 3.3 End-to-end path that is now measured

```
.re source --compile--> .rebc --run/execute--> graph check
  -> referenced_declared_references() sees the declared member
  -> --capability-policy required            (missing => exit 65, stderr diagnostic)
  -> CapabilityPolicy::parse + binding check (unserved gift => exit 65)
  -> DeclaredCapabilityHost over SystemHost  (ungranted => CapabilityDenied)
  -> bridge typed envelope decoded by typed_argument()
  -> Text/Int outcome
  -> VM branch-result => exit status of process.exit(...)
```

The successful `run` stdout carries `re.native-host-execution-result@0.1.0`
with `ok: true`, `invocations[]` naming the instance, member, outcome and
invocation id, and `trace[]` with `invoke-capability` / `branch-result` /
`return-status` at pc 0/1/2. That invocation record is the traceability the
acceptance criteria asked for.

### 3.4 Evidence quality caveat (recorded, not hidden)

The declared-call result value cannot be printed or bound from program text:
the language accepts only `ok(_)` / `err(_)` match arms after a declared call,
so a program can observe the result only through the exit status and the
runtime diagnostics. End-to-end CLI evidence is therefore **exit-status and
diagnostic evidence**. Value-level correctness (`concat` joins in argument
order, `scalar_count` counts characters rather than bytes, the clock is
monotonic, an oversize concat is a declared failure) is proven at the
`DeclaredCapabilityHost` unit level, not at the CLI level. This is a ceiling of
the current language surface, not a gap in the tests; lifting it is part of
Issue 4.

### 3.5 Rejection vocabulary (fail-closed)

Policy parse failures, all prefixed `native-capability-policy-invalid:`:
`not-json`, `not-an-object`, `unknown-field:<name>`, `missing-field:<name>`,
`schema-unsupported:<value>`, `schema-not-text`, `grants-not-an-array`,
`grant-not-an-object`, `unknown-grant-field:<name>`,
`missing-grant-field:<name>`, `grant-reference-not-text`,
`grant-reference-empty`, `grant-members-not-an-array`,
`grant-members-empty:<reference>`, `grant-member-not-text:<reference>`,
`grant-member-empty:<reference>`,
`grant-member-duplicate:<reference>.<member>`. One reason is outside that
vocabulary because it is not a policy-parse failure at all: a policy file
opening with a UTF-8 byte-order mark is refused with
`byte-order-mark-not-allowed`, the same code the single-file reader and the
project manifest use, since the text is well-formed and only its prefix is not.
The two `duplicate-field`
branches in `CapabilityPolicy::parse` are defensive: `parse_json` collapses an
object to unique keys, so text input cannot reach them. They are pinned by
inspection, not by a test, and that is stated rather than papered over.

Every reason above is pinned end to end by
[`native/revia-cli/tests/wp358_policy_rejection_corpus.rs`](../../native/revia-cli/tests/wp358_policy_rejection_corpus.rs):
18 policies that differ only in their bytes, run over one program and one schema
registry through the shipped `execute` path. Each case asserts exit status 65, a
single stderr diagnostic, `ok:false`, the host-result schema, an empty stdout,
and its reason token by exact equality rather than by substring. The same file
checks that the tested vocabulary is still the documented one, so this paragraph
and the corpus cannot drift apart silently. The one reason that is not reachable
there, `native-host-bridge-declared-member-unknown`, stays at the core boundary:
the CLI derives the bound host from the same registry the graph was checked
against, so the declared sets cannot disagree through that entry point.

Binding and execution failures: `native-host-capability-policy-missing`,
`native-host-capability-policy-not-served:<reference>.<member>`,
`native-host-bridge-capability-denied`, `native-host-bridge-declared-member-unknown`.

### 3.6 Open findings from Issue 1

| Finding | Kind | Consequence |
|---|---|---|
| `vm.rs` collapses every non-value bridge failure into `native-vm-capability-failed` | fault-observed | An end-to-end caller cannot tell denial, wrong-argument, and host fault apart; the precise code is tested at the core boundary instead. Fixing this changes observable CLI output, so it needed its own compatibility decision: [vm-failure-diagnostics.md](vm-failure-diagnostics.md) records it — the collapse stays the shipped contract, and any finer detail must arrive as a versioned additive member, never as a changed token. |
| Native `execute`, checked-artifact `run`, and sandboxed `runtime-run` expose `HostBackedBridge::observations()` | measured for single-artifact-only | The option writes digest-only observations for the three measured single-artifact paths without changing result/receipt behavior. Existing files cannot be overwritten. Other project paths, Node parity and other targets stay unclaimed. See `native/revia-cli/tests/host_observations_cli.rs`. |
| Single-module `project-run` exposes host observations | measured for one selected module | `revia.project-host-observation-report@0.1.0` binds actual project/module identities and shares bridge observation encoding. Default run/receipt behavior is unchanged; report and receipt destinations cannot alias. No plan aggregate or producer attestation. Regression: `native/revia-cli/tests/project_host_observations_cli.rs`. |
| Explicit-sandbox selected module exposes host observations | measured | `project-run-sandbox --host-observations <new-file>` shares the shared bridge encoding and actual project/run identities through the distinct `revia.project-sandbox-host-observation-report@0.1.0` schema. Default stdout, existing root refusal, and ordinary inventory authority stay unchanged. Existing reports cannot be replaced; already committed guest effects are not rolled back when a report is refused. The explicit output boundary is not a read allowlist or producer attestation, and plan surfaces are not widened. Regression: `native/revia-cli/tests/project_sandbox_replay_cli.rs`. |
| Explicit-sandbox selected module can expose typed return values | measured | `project-run-sandbox --print-values` uses the established trusted-translation/value-evidence helper to emit nested `re.native-project-run@0.2.0` values. The default nested 0.1 result and the outer observation wrapper remain unchanged. With `--host-observations`, the distinct report binds the actual valued run, and the real unit-returning `fs.write` case retains both the typed null value and binary host effect. No independent receipt, plan-option extension, Node implementation equivalence or producer attestation is asserted. |
| Selected-module sandbox supports filesystem reads and typed UTF-8 evidence | measured | A caller-provided `input.txt` under `project-run-sandbox` is actually read outside the checked project, yields the nested 0.2 `text.utf8` value, and records `@input`/`fs.read.read_file` observations with outcome `text`, null error and `effect_committed: false`. Parent escape returns guest `fs.read_error:outside_sandbox` and outcome code 2 while the bridge retains `path_outside_sandbox` and no committed effect. These measurements distinguish filesystem root from project input inventory and optional returned content from digest-only observations; they do not prove a universal read boundary or a new release. Regression: `native/revia-cli/tests/project_sandbox_replay_cli.rs`. |
| Repeated ordinary `project-run` after fs.write creates an unlisted project file | fault-observed | The ordinary path purposely still removes this input-inventory mismatch from replay authority. It is not fixed by accepting new project contents: use a provisioned explicit output sandbox instead. The original two-command failure was measured separately from observation output. |
| Explicit selected-module `project-run-sandbox` replays its file effect | measured | Two real `fs.write` executions of the same checked module into the same explicit output sandbox produced byte-identical normal output and identical source/artifact/run/VM receipt identities, with `output.txt` carrying 0x41,0x00,0x42 and no new project-root effect file. Escaped `../` writes stay rejected, while missing, regular-file and symlink sandbox roots produce a pre-translation `native-project-sandbox-invalid` structured error through the platform-independent command precondition, rather than relying on filesystem error mapping. `../` refusal flows through the designed guest `err` result (`outcome_code:2`), not a generic CLI process error. See `native/revia-cli/tests/project_sandbox_replay_cli.rs`; no read-allowlist broadening, versioned output artifact or Node equivalence is claimed. Closes the measured recipe question in [issue #81](https://github.com/regrevia/Revia/issues/81). |
| Local macOS CI candidate retrieval uses an exact uploaded artifact identity | verified-only | The native candidate upload already produced `candidate-artifact`; the pinned downloader now takes that exact `artifact-id` with the current `run-id` rather than enumerating a human-readable artifact name immediately after upload. An observed prior ephemeral lookup failure is recorded in [issue #82](https://github.com/regrevia/Revia/issues/82). The workflow regression preserves archive and extracted-binary digests and real local-candidate execution; it does not assert public release/first-launch results or a service-wide availability guarantee. |
| `wp354` adapter handlers ignore `request.argument` | verified-only | WP-354 pins dispatch, not the wire encoding. The typed encoding is now pinned by the WP-355 decoder tests and the CLI end-to-end path. |
| No CLI negative for every bridge error variant | measured for the policy vocabulary; one variant stays core-only | WP-358 pins all 18 text-driven policy rejections end to end (section 3.5). `native-host-bridge-declared-member-unknown` is unreachable from the CLI by construction, so it remains pinned at the core boundary by `wp351_declared_host_dispatch`; its precise code is still collapsed to `native-vm-capability-failed` on the CLI path, which is the first row of this table. |

Issue 1 is closed on the four acceptance criteria it owned: the host is bound to
the production path, undeclared/unauthorized calls are rejected at the
authorization boundary, the CLI validation uses the native binary and the real
adapter, and no new open items were introduced. The four rows above are
disclosed limits of the slice, not latent failures inside it; the first row is a
real defect in a different component (the VM's diagnostic collapse) and is
labelled fault-observed for exactly that reason, with its fix deferred behind a
compatibility decision.

One ordering statement is verified-only rather than measured: the CLI rejects a
referenced-declared graph without a policy *before* constructing a host. In
`native/revia-cli/src/main.rs` the order is fixed by `read_capability_policy`
(`:1127` for `execute`, `:8090` for `run`) running before
`system_host_bridge_with_policy` (`:1143`, `:8103`), and
`referenced_declared_references` is consulted inside it (`:8438`). No test
asserts the absence of host construction; the tests pin the refusal, its
diagnostic, and its exit status.

## 4. Issue 2 (P0, closed): security isolation of the execution boundary

Goal: make "the guest cannot escape the declared surface" a measured property.

Closed with a 22-case corpus,
[`test/fixtures/host-boundary-refusal-corpus.json`](../../test/fixtures/host-boundary-refusal-corpus.json)
(`re.host-boundary-refusal-corpus@0.1.0`), driven by
[`native/revia-cli/tests/wp357_host_boundary_corpus.rs`](../../native/revia-cli/tests/wp357_host_boundary_corpus.rs),
plus one Unix-only driver test for the symlink forms. Each case carries a
`catches` line stating what an implementation change would break, asserts the
result schema and fragments on the stream that must carry them, and names the
stream that must stay empty. The harness was flipped twice in review: mutating
one case's expected exit, and inverting the absolute-write case's after-state to
demand the file appeared. Both mutations failed the corpus at the mutated
assertion, which is the evidence that the corpus bites rather than merely
passes.

### 4.1 What a program can reach, and what refuses it

The language-visible host surface is exactly four builtin members plus the
process status domain, and the declared families the registry/policy pair
admits. A member outside the builtin table is not expressible from program
text: the graph builder has no entry for it and rejects the reference as
`unknown-capability-member` before a host exists (that diagnostic is covered by
the graph tests, not by this corpus). Each reachable operation now has both
directions measured:

| Operation | Granted / positive case | Refusal case |
|---|---|---|
| `fs.read@0.1.0.read_file` | `builtin-read-granted` | `builtin-read-missing-file`, `builtin-read-relative-escape`, `builtin-read-absolute-path`, `builtin-read-size-limit`, and the driver's symlink read |
| `fs.write@0.1.0.write_file` | `builtin-write-granted` | `builtin-write-relative-escape`, `builtin-write-absolute-path`, and the driver's symlink write |
| `process.stdout@0.1.0.write` | `builtin-stdout-granted` (content visible in `program_stdout`) | `builtin-stdout-over-limit` (1,048,577 bytes) |
| `process.args@0.1.0.read` | `builtin-args-empty` | none: the member returns the host's argument list, which `execute` pins to empty; that pinning is host configuration (4.2), so the case proves the member is served and accepted, not what it returns |
| `process.exit@0.1.0.process.exit` | every case above exits through it | `exit-status-domain-refused` (status 256 refused while the artifact is built) |
| `revia.clock@0.1.0.monotonic_nanos` | `declared-clock-granted`, `artifact-run-granted` | `declared-clock-ungranted`, `declared-family-without-registry-refused`, `declared-unsupported-family-refused` |
| compiled artifact replay | `artifact-run-granted` | `artifact-run-without-grant`, `artifact-run-registry-not-grant` |

### 4.2 The boundary is the host configuration, not the policy

Measured, and recorded because the intuitive reading is the opposite:

- A program using a builtin capability runs with **no** `--capability-policy`,
  and runs again under a policy whose grant list is empty
  (`policy-does-not-gate-builtins`). The policy neither widens nor narrows the
  builtin surface.
- A policy that *names* a builtin is itself refused, as
  `native-host-capability-policy-not-served:fs.read@0.1.0.read_file`, exit 65
  with empty stdout (`policy-naming-builtin-refused`,
  `policy-naming-write-builtin-refused`). A policy can only authorize declared
  families the host actually serves.
- What holds is `SystemHost`: sandbox root = the `.re` source's parent
  directory, empty argument/environment/secret maps, a 1 MiB read budget, a
  lexical `validate_path` plus canonical-prefix check, and `symlink_metadata`
  refusing symlinks on the write side. The read budget is measured by the
  2 MiB refusal case; the identical `MAX_OUTPUT_BYTES = 1_048_576` constant
  also guards the stdout write and the `fs.write` payload in host code, but
  only the stdout limit is corpus-exercised, so the write payload limit stays
  verified-only. The empty argument/environment/secret maps are host
  configuration read from `system_host_bridge_with_policy`, not corpus
  assertions. A refused path
  survives as a program-visible `err` — the guest takes its own err branch and
  the CLI still exits 0 with `"ok":true` and an empty stderr — so asserting a
  host fault or exit 65 for those cases would pin the wrong behaviour.
- The 0..=255 status domain is enforced while the bytecode is built, not by
  the host: status 256 exits 65 with a graph-result
  `bytecode-literal-type-invalid` on stdout before any host exists.

The residual trust boundary is explicit: `SystemHost` and the
`DeclaredCapabilityHost` around it are trusted code. The guest cannot escape
them, and that is the measured claim; nothing here constrains host code
itself. The policy artifact is an operator-side authorization record, not a
sandbox, and it does not constrain the builtin surface at all.

### 4.3 Compile-time authority is not carried by the artifact

The widening probe is a corpus case rather than prose. `compile
--schema-registry <registry> <source> <artifact>` has no policy flag; the same
artifact is then replayed three ways. Under a granting policy: exit 0 with an
`ok` invocation. Under a policy that grants only a sibling family: exit 65,
`native-vm-capability-failed` on stderr. With no policy: exit 65,
`native-host-capability-policy-missing`. A registry without a policy never
authorizes anything (`artifact-run-registry-not-grant`). Authorization is
re-derived on every `run`; the artifact carries the typed call shape, never
the permission.

### 4.4 Disclosed findings

| Finding | Kind | Consequence |
|---|---|---|
| A refused filesystem path folds into the guest's own `err` branch (exit 2 here) while the CLI exits 0 | measured | There is no distinct diagnostic code for a path refusal; a caller reading only the exit status cannot tell refusal from a handled program error. |
| An ungranted **served** declared member collapses into `native-vm-capability-failed` | fault-observed | Same VM diagnostic collapse as section 3.6; `declared-clock-ungranted` pins the collapsed code, not a precise denial. The compatibility decision is recorded in [vm-failure-diagnostics.md](vm-failure-diagnostics.md). |
| `EnvironmentRead`, `SecretRead`, `RandomBytes`, `LogEvent`, `TraceEvent` exist in the adapter and in `MemoryHost` but are unreachable from program text | pending | They are unreachable today because the graph's builtin table has no member for them; the moment a language surface appears they become boundary items and need the same refusal evidence. |
| The symlink forms are a Unix-only driver test, not corpus cases | measured (recorded) | The fixture format has no portable way to create a symlink, and the Windows runner lacks the privilege. Both directions (read and write) are asserted on Unix and the gap is named rather than hidden. |
| `execute` derives its sandbox from the source path and cannot be pointed elsewhere | verified-only | Only `runtime-run` and `project-run-sandbox` take an explicit sandbox directory; the isolation measured above is the default path, and those two CLI paths are not covered by this corpus. |

Acceptance for this issue: every enumerated operation has a refusal case and,
where the boundary admits one, a granted case next to it (section 4.1); the
artifact-widening claim is measured (4.3); the residual trust boundary is
stated (4.2); and the boundary claim in
[`docs/load-time-authority.md`](../load-time-authority.md) is updated to the
measured set.

## 5. Issue 3 (P0, closed): conformance corpus for the declared surface

Goal: turn the WP-355 fixtures into a corpus other implementations can run.

- **Delivered as data.** `test/fixtures/declared-capability-execution-corpus.json`
  (`re.declared-capability-execution-corpus@0.1.0`) carries 14 cases, each a
  `(registry, policy, program, expected exit and diagnostic)` tuple plus a
  `catches` line that states what an implementation change would break.
  `registry` and `policy` are JSON artifacts; a policy may also be a raw string
  so the non-JSON case is expressible. `expected` names the stream
  (`stdout`/`stderr`), the result schema and fragments that stream must carry,
  and the stream that must stay empty. The two granted cases assert exit 0, the
  host-result schema, `"ok":true`, and an empty stderr; nothing wider, because
  the return value is not observable.
- **Consumed in one command.**
  `cargo test -p revia-cli --test wp356_declared_capability_corpus --offline`
  replays all 14 cases against `env!("CARGO_BIN_EXE_revia")`, one temp
  directory per case, through `execute` (no prior `compile` artifact). Each
  case is a CLI run: nothing in the corpus rests on a library-only test.
- **Two planned negatives were wrong, and the page says so.** Section 3.6
  proposed "non-`result` return type" and "unknown error variant" as negatives.
  Both are legal declarations: `host_schema_registry.rs` reads error variants
  from the definition's `types` table, not from a member's `errors` field, and
  `validate_declarations` treats variant names as declaration-local rather than
  a closed vocabulary, so a non-`result` return with an empty `errors` list is
  well formed. The corpus therefore drops those two bullets instead of
  inventing a rejection the checker does not and should not produce, and adds
  the structurally malformed declarations that *are* refused:
  a registry carrying another schema id, a duplicate declaration of one
  reference, and an error family nothing references (the round-trip guard).
- **Coverage of the section 3.6 list.** Unknown declared member
  (`unknown-capability-member`), wrong parameter type
  (`literal-type-mismatch`, with a well-formed literal of the wrong declared
  type — an integer literal in a named-argument position dies in the parser,
  so it cannot stand in for type checking), and host fault
  (`host-fault-output-limit`, the 65,536-byte declared text budget surfacing as
  `native-vm-capability-fault`) are all pinned at the CLI with exact exit codes
  and diagnostics.
- **Comparison with the Node reference path.** `src/host/` declares error
  *variants* in its adapter contracts (`declaredError`, with
  `undeclared-error-variant` as the refusal), but no Node module consumes
  `revia.host-schema-definitions@0.1.0` or runs a declared call. The overlap is
  the declaration vocabulary only; the execution path has no Node opposite
  number, and this page does not claim parity.
- **Acceptance evidence.** The corpus runs in one command; no case is a unit
  test; every case states what it catches. The harness was also mutation
  checked: flipping the expected channel of a negative case makes it fail, and
  restoring the file makes it pass.
- **Limits.** Declared-call return values cannot be bound or printed
  (`ok(_)`/`err(_)` only), so CLI evidence stops at exit status and
  diagnostics; value-level correctness rests on the 13 `declared_host` tests.
  A denied member and every other bridge failure collapse to
  `native-vm-capability-failed` at `vm.rs:417`, so the denial case can only
  assert the collapsed code, and the granted cases carry no fragment about the
  value they computed. The corpus does not enumerate one negative per
  bridge error variant; that needs the `vm.rs` compatibility decision, not a
  fixture.

## 6. Issue 4 (P1, closed): semantic interfaces for capability results

Goal: let a program actually observe what a capability returned.

- Specify binding a declared result to a value (`ok(%value)` / `err(%error)`)
  and rendering it, with the typed envelope preserved end to end.
- Specify how a `number.i64` return (e.g. `scalar_count`) is stored in a
  `result` binding; today it has no value position: the response is a plain
  `ok`, so matching it silently takes the `ok` branch and the value is dropped
  (measured in `result-value-interface.md`, section 1).
- Decide the stable way to print or compare a capability result so CLI evidence
  can be value-level instead of exit-status-level.
- Acceptance: an impact analysis for the language change, a versioned grammar
  note, and a CLI test that prints a capability value.

Delivered as route B in
[`result-value-interface.md`](result-value-interface.md): that page is the
impact analysis, the versioned grammar note is in
[`../language-reference.md`](../language-reference.md),
and `native/revia-cli/tests/wp4_result_value_cli.rs` prints a capability value.

Route B is CLI value-level evidence only: `revia execute --print-values` adds an
additive, non-digest `invocation_values[]` for each invocation, with the default
output and every `receipt_digest` unchanged. The language change (route A —
`ok(%value)` / `err(%error)`, payload-carrying `BranchResult`, artifact
`@0.2.0`) is **scheduled**, not implemented, which is what section 10 allows.
It still changes language semantics and was not folded into Issues 1-3. This is
the historical scheduling record, not the current status: the bounded slice is
now delivered as documented at the top of this page and in
[result-value-binding.md](../result-value-binding.md). Later proposed
generalizations remain outside that measured slice.

## 7. Sequencing

1. Issue 1 — closed (this page).
2. Issue 3 — closed (this page): the corpus and its negatives are in place for
   Issue 2 to enumerate against.
3. Issue 2 — closed (this page): the isolation claim is measured against the
   corpus from Issue 3.
4. Issue 4 — closed (this page): the section 6 value interface
   shipped as route B, and the language change is scheduled there.
5. WP-358 — closed: the section 3.5 policy vocabulary has a CLI negative for
   every text-reachable reason, and the two remaining boundaries are named
   rather than assumed.
6. WP-359 — closed: the staged artifact path (`run`) carries the same opt-in
   value evidence as `execute`, so the two paths cannot disagree about what a
   capability call returned; the default staged result is unchanged and the
   member stays outside every `receipt_digest`.
7. WP-360 — decision recorded: the `native-vm-capability-failed` collapse is the
   shipped 0.1 contract, not a placeholder waiting to be split; a finer
   diagnosis may only arrive as a versioned additive member, and the record
   names what that forbids ([vm-failure-diagnostics.md](vm-failure-diagnostics.md)).
8. WP-361 — closed: `runtime-run` accepts the opt-in `--print-values`, so all
   three VM-backed CLI paths (`execute`, `run`, `runtime-run`) print the same
   value evidence for the same source, artifact, and input digest; the default
   replay bytes and the authority receipt are unchanged
   (`wp361_runtime_run_value_evidence_cli`, in
   [result-value-interface.md](result-value-interface.md) §5).
9. WP-362 — closed: the boundary for the remaining execution family is measured
   rather than assumed. `project-run` (and `project-execute*`) is refused the
   flag outright, its flat envelope carries no per-invocation data, and
   `project-run-verify` rejects both an added value member and an edited field,
   so value evidence there requires a versioned envelope — recorded as deferred
   item 1 in [result-value-interface.md](result-value-interface.md) §4
   (`wp362_project_value_evidence_boundary_cli`).
10. WP-363 — closed: value evidence on the project path arrives as an opt-in
    versioned envelope, not as a widened `@0.1.0`. `project-run --print-values`
    emits `re.native-project-run@0.2.0` (`@0.1.0` plus `invocation_values`),
    `project-run-verify` and `project-run-receipt-verify` accept both schemas,
    the default bytes and their digests are unchanged, and the other project
    commands still refuse the flag
    (`wp362_project_value_evidence_boundary_cli`, in
    [result-value-interface.md](result-value-interface.md) §5).
11. WP-364 — closed: the release gate asserts the binary that actually ships.
    `scripts/release-contract-smoke.mjs` is the single source of truth for the
    executable contract (version banner, parsed `check` result, byte-identical
    compiles across fresh processes, executed `run` envelope, exit `64` with a
    `Usage: revia` diagnostic, exit `66` for unreadable input) and runs on every
    target and both operating systems, replacing the POSIX-only shell contract.
    All four gate surfaces — draft POSIX asset, draft Windows asset,
    self-hosted Windows asset, published asset — delegate to it. The gate had
    been asserting CLI shapes the native binary does not offer (`check --format
    json`, single-argument `run`, a `65`-exit diagnostic sample that in fact
    parses with `ok:true`), so the four helpers encoding the same assumptions
    were retired as superseded by a stricter contract rather than silently
    kept: `scripts/test-json-contract.sh`,
    `scripts/test-compact-determinism.sh`, `scripts/test-compact-determinism.ps1`,
    `scripts/test-compact-determinism-contract.sh`. The launcher-level release
    smoke keeps its own assertions because `bin/revia` is a downloader, not a
    passthrough. Guarded by `test/release-contract-gate.test.js`.
12. WP-365 — closed: the documented permission scope matches the measured one.
    The execution contract had documented the policy as `{"schema": 1, ...}`
    while the binary reads a text schema and rejects the numeric form with
    `native-capability-policy-invalid:schema-not-text` (exit 65); both language
    versions now show the shape the shipped toolchain accepts, and both `execute`
    and `run` help state that the policy admits declared host members only, not
    that it is a filesystem or process sandbox. Pinned by
    `wp365_permission_scope_cli`, which also measures that a policy granting an
    unrelated declared member leaves a built-in `fs.read` call executing with
    `"ok":true` and `outcome.code: 0`, so no test or document can promote the
    artifact into a general permission boundary.

13. WP-366 — closed: the examples index says which stage produces the
    diagnostic. It called `examples/diagnostic-error.re` "structured diagnostic
    and exit 65" without naming the toolchain; measured, the Node reference
    `check` exits 65 with one diagnostic line on stderr, while the native
    `revia check` is a parser only and answers `re.native-parser-result@0.1.0`
    with `"ok":true` and exit 0, and the native diagnostic appears from
    `translate` or `compile` as `unknown-argument` in
    `re.native-graph-result@0.1.0` with exit 65. The index now gives the command
    for each toolchain, and the design-fixture note states that both `check`
    implementations reject those files with `unexpected-token`. The preview
    command table in `docs/language.md` now says the same for the shipped
    surface: `check` takes a bare file, so the preview forms `check --format
    json` and `check --write` exit 64 with `Usage: revia` on stderr. Pinned by
    `wp366_check_stage_cli`, which holds each stage to its measured exit code
    and diagnostic so no later edit can present the parser as the checker.

14. WP-367 — closed: the first-run path teaches a program, not just a command.
    `QUICKSTART.md` ran `examples/hello.re` and then jumped to the full test
    suites, so a reader never met the diagnostic themselves. The new "Your first
    program" section copies `examples/hello.re` into the Git-ignored `scratch/`,
    changes the literal, and records the measured output of `npm run re -- run
    scratch/first.re` (`Hello, Revia!`), `npm run re -- check scratch/first.re`
    (`OK scratch/first.re`), the argument-name diagnostic
    `scratch/first.re:9:28: unexpected-argument (expected data, got message)` on
    stderr with exit 65, and the machine-readable forms: `check --format json`
    answers `re.check-result@0.1.0` with `schema`, `file`, `ok`, and
    `diagnostics`, and `manifest` answers `re.review-manifest@0.1.0` with the
    declared capability, effect calls, and error paths. Pinned by
    `quickstart-first-program`, which runs the same flow in a temporary
    directory and asserts those outputs, so the tutorial cannot drift from the
    CLI. The same fresh-clone walk found the native block unusable as written:
    `cd native && cargo test --workspace --offline` exits 101 with
    "build the release binary before this test", because
    `wp283_release_evidence_cli` executes `native/target/release/revia` and a
    clone has no `target/`. The CI workflows already build the release binaries
    before testing; `QUICKSTART.md` and `AGENTS.md` now say so, and the focused
    test keeps the build step ahead of `cargo test`.
15. (WP-368) The same walk found the native block in `README.md`,
    `README.zh-CN.md`, and `CONTRIBUTING.md` with the same two defects plus a
    third: the block never changes into `native/`, so its first command is
    `cargo test --workspace --offline` from the repository root, which exits 101
    with "could not find `Cargo.toml`". All three documents now `cd native`,
    build the release binary first, and then test; `test/quickstart-first-program.test.js`
    asserts the order in all four documents and that the three block-bearing
    documents change into `native/`. `README.md` and `README.zh-CN.md` also
    stated current-source evidence at main commit `ca268c4`; both now name
    `45e6e66` as the commit that was passing when the file was last updated and
    say the evidence does not extend to later commits.

16. (WP-369) The first-run walk also checked the opposite direction: every
    `re 0.1 compact` sample embedded in `doc/` and `docs/` was extracted and run
    through `node src/cli/re.js check`. Four fences open with the program header
    and three of them are rejected with exit `65`: `doc/00-overview.md` twice
    (the original Hello World draft and a later `process.exit(0, after: …)`
    sketch) and `doc/01-syntax.md` section 8 (the compact half of a
    compact/canonical illustration). Only `docs/language.md` embeds a runnable
    program. None of the three was rewritten: they are design history, and the
    two documents now say at the top of the sample that the shape is not
    executable and point at `QUICKSTART.md` and `examples/` for runnable code.
    The same walk found the tutorial's missing second step. `QUICKSTART.md` now
    has "Your second program": it creates `scratch/input.txt` and a `fs.read`
    program with `@files.read_file(path: "input.txt")`, then
    `npm run re -- check scratch/read.re` answers `OK scratch/read.re` and
    `npm run re -- run scratch/read.re` exits 0 with empty stdout and stderr.
    Two properties of that surface are now written down because a reader would
    otherwise discover them as a surprise: file paths resolve relative to the
    directory of the program file, and a path that leaves it still passes
    `check` but takes the `err` branch at run time (exit `3` in the sample, with
    empty streams, no stack trace), and a `0.1` match cannot name the value it
    matched, so the program can branch on the read but cannot print it until
    `re 0.2 compact`. Pinned by two tests in
    `test/quickstart-first-program.test.js`: the tutorial flow, extracted from
    the documented heredoc and replayed in a temporary directory, and the fence
    audit above, which fails if a design document starts presenting an
    unexecuted shape as runnable.

17. (WP-370) The third first-run walk ran every `examples/*.re` file from the
    repository root, the directory `examples/README.md` tells a reader to use.
    Nineteen of twenty settled as documented, but `read-check.re` and
    `read-encoding.re` both exited `2` with empty streams: both call
    `@input.read_file("input.txt")`, paths resolve relative to the program file,
    and `examples/input.txt` did not exist, so the documented first-run command
    took each program's own `err` branch. `examples/input.txt` now ships with
    the line `example input for read-check.re`, both samples exit `0`, and the
    README states the file each sample needs, the directory-relative rule, the
    exit `2` that a removed input produces, and the `examples/output.txt` that
    `write-check.re` writes (now Git-ignored). `test/examples-runnable.test.js`
    copies the examples into a temporary directory, runs all twenty, and pins
    the exact split: seven print a fixed report, six exit `0` silently, one
    (`diagnostic-error.re`) exits `65` with `:9:28: unexpected-argument`, and
    the six design fixtures (`cf-*`, `p0-demo-runtime.re`, `schema-ops.re`)
    exit `65` with `unexpected-token`. An example missing from the tables fails
    the test, so a new sample cannot reach a reader unclassified.

18. (WP-370b) The gate document carried its own frozen copy of the
    code-validation snapshot and mislabelled the evidence. `docs/stable-release-gate.md`
    named `ca268c4` in the template row and in both prose languages, and called
    `project-surface-check` a workflow although no workflow of that name exists:
    it is a native CLI subcommand, exercised by
    `native/revia-cli/tests/project_template.rs` inside every
    `cargo test --workspace` pass. The gate now names the mechanism instead of a
    hash (the native test suite in all three validating jobs, plus the Windows
    job verifying the digest of the executable it built before launching it),
    points at `docs/release-policy.md` for the measured snapshot, says the
    evidence does not extend to later commits, and states the real remaining
    condition: a versioned candidate must rebuild the template natively, run
    `revia project-check` and `revia project-surface-check` against that build,
    and bind the result to its own tag. `docs/release-policy.md` now describes
    the same evidence the same way: it owns the one snapshot hash (`ca268c4`),
    says the `project-check` and `project-surface-check` tests come from that
    commit's `cargo test --workspace` run rather than a non-existent workflow,
    and says the evidence does not extend to later commits.
    `docs/development-status.md` keeps its deliberate fixed snapshot. `test/release-gate-evidence.test.js` fails if the
    gate pins a commit hash again, drops the mechanism or either subcommand, if
    a named workflow stops running `cargo test --workspace`, if the Windows job
    stops verifying its digest, or if the release policy stops naming the same
    snapshot in English and Chinese.

19. (WP-371) The RC2.2.1 release notes repeated the same two mistakes one
    document further out. `RELEASE_NOTES.md` said "The current main source
    later passed" CI at `ca268c4`, which stops being true at the next green
    commit and reads as a live claim about whatever main is, and it called
    `project-surface-check` a "gate" as if a workflow of that name existed.
    The notes now say a later main snapshot, `ca268c4`, passed that CI, point
    at `docs/release-policy.md` as the place recording the snapshot, credit the
    `project-check` and `project-surface-check` tests to that CI's
    `cargo test --workspace`, keep the Windows digest re-verification, and say
    the checks neither belong to the published RC2.2.1 assets nor extend to
    later commits. The fourth case in `test/release-gate-evidence.test.js`
    fails if the notes revert to "current main source" (English or Chinese),
    drop the snapshot hash point at the policy, lose the workspace-suite credit
    or the digest re-verification, or call the subcommand check a gate again.

20. (WP-372) Three links in this file and eight in the `doc/` design pages
    pointed at paths that do not resolve from where they are written.
    `docs/work-packages/availability.md` wrote `../native/...` and
    `../test/...` links, which land in `docs/native` and `docs/test`; the
    targets were one directory further up and are now `../../native/...` and
    `../../test/...`. `doc/05-execution.md` and `doc/06-open-questions.md`
    linked to `BOOTSTRAP.md` and `V1-DESIGN.md` as siblings in the repository
    root, but those are internal design records that are not part of the
    public tree: the references now name them as such and are no longer
    links. `test/docs-links.test.js` scans the root documents, every
    `docs/**/*.md` page, and the `doc/` pages, ignores fenced code and
    external or pure-anchor targets, rejects any relative target that escapes
    the repository, and requires at least 150 resolved targets so a scan that
    silently stops walking the tree fails.

21. (WP-373) Every release-notes link in the `docs/evolution.md` timeline
    pointed at a fragment that does not exist. The three rows used
    `#01-preview`, `#01-preview1`, and `#v100-rc1--deep-trial-`, while the
    notes only carry `v1.0.0-rc.2.2.1`, `v1.0.0-rc.2.1`, `v1.0.0-rc.1`, and
    `Historical Preview`: a reader following any of them landed at the top of
    the file with no section in view. The notes now carry explicit
    `<a id="...">` anchors for the two preview rows and for the rc.1 and
    rc.2.2.1 sections, and the timeline links name those anchors.
    `test/docs-links.test.js` now also resolves the fragment of every relative
    link against the target page's heading fragments and explicit anchors, so
    a link into a renamed or never-written section fails instead of opening
    the page at the top.

22. (WP-374) `docs/README.md` presents itself as the map of the public
    documentation but did not list three pages: `translation-rendering.md` was
    reachable only by following a link out of the architecture page, and the
    two Chinese mirrors (`architecture.zh-CN.md`, `execution-contract.zh-CN.md`)
    appeared nowhere in the map at all. The map now names the translation and
    rendering page and the two mirrors next to their English originals.
    `test/docs-links.test.js` gained a second case: every top-level page under
    `docs/` except the map itself must be linked from the map, so a page added
    without an index entry fails instead of drifting out of reach. Records
    under `docs/work-packages/` and the local promotion and planning notes stay
    out of that rule, because they are reached from the pages that cite them.
23. (WP-375) Two pages described a repository shape that does not exist.
    `doc/04-translation.md` pointed at an internal roadmap under
    `docs/superpowers/plans/`, a path that is not in the public tree, so the
    citation now names the plan without pretending it ships. `doc/11-node-free-
    milestone-0.1.md` listed `native/revia-compiler`, `native/revia-vm` and
    `native/revia-server` as workspace crates; the workspace has four crates
    (`revia-core`, `revia-cli`, `revia-conformance`, `revia-macos-identity`),
    and the compiler, VM and server roles live inside `revia-core` as modules.
    The layout list now matches the tree and names the macOS identity crate.
    `test/docs-links.test.js` gained a third case: every repository path written
    in inline code on a shipped page has to exist, either itself or as the
    documented shorthand for a sibling file (`doc/04` for
    `doc/04-translation.md`). Glob patterns, `<...>` shape descriptions,
    `native/target/` build output and file:line suffixes are exempt. Historical
    records under `docs/work-packages/` are out of scope, because a past entry
    naming a script deleted later is faithful history rather than an
    instruction.
24. (WP-376) Documentation told readers to run commands and named the command
    surface by hand, so drift was invisible. `test/docs-commands.test.js` now
    holds two invariants: every `npm run <name>` a shipped page shows must be a
    script `package.json` declares, and every `node src/cli/re.js <name>` must be
    a subcommand the CLI accepts. The subcommand set is read from `re --help`,
    which prints usage to stderr and exits 64, so the test asserts both sets are
    non-trivial (at least five scripts, at least ten subcommands) rather than
    passing on an empty parse. At the time of writing the probe is clean: no
    page names an unlisted script or an unknown subcommand. Appending
    `npm run nosuchscript` or `node src/cli/re.js nosuchcommand` to
    `docs/architecture.md` fails both cases.
25. (WP-377) The link guard read the repository pages but not the pages under
    `examples/`, although those are first-run documentation: a reader is sent to
    them from the shipped pages and they say what to run. The scan now covers
    `examples/**/*.md` as well. The tree is clean today, and appending a link to a
    page that does not exist fails the case with the offending document and
    target.
26. (WP-378) `examples/README.md` is the first-run index of the sample
    programs, but three tracked samples (`agent-business-starter.re`,
    `agent-args-policy.re`, `agent-file-report.re`) were never named in it, so a
    reader browsing `examples/` met files the index did not explain. All three
    run from the repository root; the index now names them, and
    `test/examples-runnable.test.js` fails when a top-level `examples/*.re` is
    missing from the index.
27. (WP-379) The command guard read the repository pages but not the pages
    under `examples/`, although those are where a reader first types the commands:
    `npm run re -- check ...`, `npm run re -- view ...`, `node src/cli/re.js
    project-check ...`. The scan now covers `examples/**/*.md` too. The tree is
    clean, and a command that is not one the CLI accepts fails the case with the
    offending page and command.
28. (WP-380) The runnable-example guard copied only the top-level `*.re`
    files, so the twelve programs below the top level were never checked: six
    standalone programs (`adversarial-review/case-0{1,2,3}/main.re`,
    `agent-handoff-review/main.re`, `agent-review/main.re`,
    `reviewed-file-plan/plan.re`) and the six modules of the
    `agent-expense-review` fixture. The guard now walks the directory: a nested
    program must pass `check`, and a module of a project fixture must pass the
    fixture's `project-check`.
29. (WP-381) `examples/agent-evidence-boundary/README.md` explains the
    program's run commands and review framing, but no shipped page linked it, and
    the index only linked top-level `.re` files, so the six example directories
    that carry pages went unguarded. The index now names the page, and
    `test/examples-runnable.test.js` fails when a directory under `examples/` is
    not linked.
30. (WP-382) `projects/README.md` listed the source command that verifies the
    project template as `node src/cli/re.js project-check`, which the CLI rejects
    with the usage exit code 64 because `project-check` only accepts
    `--format json`; a reader copying the table could not reach the check it
    names. The table and the surrounding prose now show the flag, and
    `test/docs-commands.test.js` reads both documented invocation shapes, joins
    backslash continuations, and fails when a documented invocation omits an
    argument the CLI requires.

31. (WP-383) `QUICKSTART.md` showed a rejected program exiting `65` and a
    second program exiting `3` without saying which code belongs to the command
    and which to the program, so a reader could not tell a usage mistake from a
    program's own verdict. The first-program section now states the command's
    codes (`0` complete, `64` unknown command line, `65` unreadable or
    rejected) next to the note that `run` passes a program's exit code through,
    and `test/quickstart-first-program.test.js` measures each of those codes.

32. (WP-384) A rejection's two halves — the message and the exit code — were
    documented only in fragments: `QUICKSTART.md` gave one paragraph and
    `docs/evidence.md` described release evidence, but no page said where a
    diagnostic goes or which code belongs to the command rather than the
    program. `docs/diagnostics.md` now shows the exit-code table (`0`, `64`,
    `65`), the one-line `file:line:column: code (expected, got)` form, the
    `re.check-result@0.1.0` JSON shape, and the facts a failure report needs;
    `docs/README.md` and both language halves of `QUICKSTART.md` link it, and
    `test/docs-diagnostics.test.js` measures every code and both diagnostic
    forms against the CLI.

33. (WP-385) The first-program tutorial showed the rejected edit and stopped:
    the reader learned that `message:` exits `65` but not that putting the call
    back returns the file to `0`, so a copy-pasted rejection had no way out.
    `QUICKSTART.md` now ends the rejection with the repair — the restored
    `@stdout.write("Hello, Revia!\n")` call, a passing `check`, and the
    sentence that the command exits `0` again — in both languages, and
    `test/quickstart-first-program.test.js` re-runs `check` after restoring the
    source and pins `OK scratch/broken.re` with an empty stderr.

34. (WP-386) The failure path was descriptive but not actionable: the page
    listed the facts a report needs, then pointed at a prose policy, leaving a
    reader with nowhere concrete to file it even though
    `.github/ISSUE_TEMPLATE/bug.yml` already asks for exactly those six fields.
    `docs/diagnostics.md` and `docs/feedback-loop.md` now link the bug form,
    and `test/docs-diagnostics.test.js` holds the checklist, the form ids and
    labels, and the six required flags together so neither side can drift.

35. (WP-387) The examples index never told a reader how to tell whether an
    edit changed a program's contract. `examples/README.md` now documents the
    three measured comparisons on `hello.re` — a comment leaves
    `graph_revision` alone, a reworded string leaves `capabilities` alone, an
    added `cap @input: fs.read@0.1.0` grows it — and
    `test/examples-runnable.test.js` re-runs all three and quotes them.

36. (WP-388) The integration guide named `project-projection` but never said
    what a consumer outside the repository reads. `docs/integration.md` now
    states the measured exit status, the
    `re.interface-projection-manifest@0.1.0` envelope keys, the two generated
    files, the routed operation, and the exact three lines a plain Node
    consumer prints; `test/docs-commands.test.js` re-runs the projection and
    the consumer, then requires the guide to quote that output as one block.

37. (WP-389) The bug form requires a version, commit and minimal input, but no
    page said how to produce them. `docs/feedback-loop.md` now gives the three
    measured commands (version from `native/Cargo.toml`, `git rev-parse
    --short HEAD`, `node --version`), the supported Node range, and the exact
    diagnostic shape a rejection prints; `test/docs-commands.test.js` re-runs
    the version recipe and a real rejection and requires the guide to match.

38. (WP-390) A reader who opens one module of the largest example project and
    runs the single-file checker got `unsupported-language-version (expected
    0.1, got 1.0; phase header; ...)` at `1:4` with exit `65`, which reads like
    a broken tool. `examples/agent-expense-review/README.md` now says the six
    files are project modules rather than standalone programs, quotes that
    diagnostic verbatim, and points at `project-check`;
    `test/examples-runnable.test.js` re-runs the rejection and the project
    check and requires the page to quote both the diagnostic and the checker.

39. (WP-391) The diagnostics page said the source CLI exits with one of three
    codes, but a host input the program needs can fail before it runs: `run
    --format json --authority-pin` with a missing, non-JSON, or non-pin file
    exits `70` and writes a `re.run-result@0.1.0` host-fault envelope to
    stdout. `docs/diagnostics.md` now lists `70`, quotes that measured
    envelope, names the three measured fault codes and the `64` a pin without
    `--format json` returns; `test/docs-diagnostics.test.js` runs all four
    cases and requires the page to match.

40. (WP-392) The integration guide showed a `build --out` invocation but
    never said what the directory is for, so a reader could not tell that the
    artifact runs on plain Node outside this repository. `docs/integration.md`
    now documents the `re.build-result@0.1.0` envelope, the seven files, the
    `re.build-artifact@0.1.0` profile, the measured `Hello, World!` output, the
    checksum check and the `65`/`build-write-failed` refusal for an absent
    parent or a non-empty directory; `test/docs-commands.test.js` builds the
    artifact, copies it, runs it from another directory with a PATH-only
    environment and re-runs both failure cases.

41. (WP-393) The diagnostics page explained a rejection line but never
    showed a reader how to get from one back to an accepted file, which a
    modification task needs. `docs/diagnostics.md` now pairs three measured
    rejected edits — a header version this release does not accept, a deleted
    `cap` line, and a capability revision the target does not provide — with
    the position each diagnostic reports and the smallest repair that makes
    `check` exit `0`; `test/docs-diagnostics.test.js` re-runs every pair.

42. (WP-394) A reader looking for the modification path had no entry point:
    the documentation map listed running, reading diagnostics, and contributing
    but not changing an example. `docs/README.md` now links the
    `After You Edit` section, and `examples/README.md` links the diagnostic
    page so a rejected edit has a stated next step; `test/docs-links.test.js`
    resolves every fragment these links name.

43. The largest checked project example documented only static checks, so a
    reader could not see its execution path; `project-run --fixture` exits `0`
    with `re.project-run-result@0.1.0` and a `re.project-run-receipt@0.3.0`
    receipt. `examples/agent-expense-review/README.md` now runs that command
    with the checked-in fixture, states the stable `receipt_digest`, `replay`
    `attempts: 2`, the approved typed outcome, and the `64` usage exit without
    `--fixture`; `docs/integration.md` links that section.
    `test/docs-commands.test.js` re-runs the command twice and resolves the
    link, and the `attempts` mutation is caught. The page also states the
    three rejection paths — exit `65` with
    `missing-project-run-selection-field`,
    `project-run-graph-revision-mismatch`, or `project-run-case-not-found` —
    and the test replays each; the first draft of the test asserted only the
    live behaviour, so the code mutation passed until the page assertions were
    added.

44. QUICKSTART.md ended at the two single-file programs, so a reader who
    wanted a project had to leave the page; the checked multi-module example is
    now a third step with `project-check --format json` (`0`,
    `re.project-check-result@0.1.0`, `"ok":true`) and `project-run --fixture`
    (`0`, `re.project-run-receipt@0.3.0`, `64` without the flag).
    `test/quickstart-first-program.test.js` re-runs both from the root and pins
    the promised envelopes; the receipt-version mutation is caught.

45. The example's modification steps named `project-surface-check` with no
    binary, so a reader typed a command that does not exist; the steps now copy
    the example to `scratch/`, name `native/target/release/revia
    project-surface-check`, and record that its `graph_revision` is a native
    digest that does not equal the pinned Node one. `docs-commands` re-runs the
    stale-digest rejection (`project-module-source-digest-mismatch`, `65`) and
    the native envelope when the binary exists; the code mutation is caught.

46. `projects/README.md` presented `project-init` next to the source CLI's
    `project-check`, with no provenance and no warning that the starter it
    writes cannot be checked by that CLI: measured, the native starter seals a
    `re 0.1 compact` module, so `project-check --format json` exits `65` with
    `unsupported-module-surface-header` and the native surface check exits `65`
    with `native-project-module-surface-header-unsupported`. The page now names
    the release binary, the `re.native-project-init@0.1.0` envelope, the working
    `revia project-check` path, and the failing header rewrite. The template
    page says where `revia` comes from. `project-template` re-runs all four
    envelopes and catches a renamed schema.

47. The example's modification steps still told a reader to "update the source
    digests" and confirm the native surface check "fails closed", which no
    published command performs. Measured on a `scratch` copy: a comment-only
    edit yields `65` `project-module-source-digest-mismatch`; updating only
    `modules[].source_sha256` yields `65`
    `project-module-implementation-digest-mismatch` for the same module; both
    pins updated, `project-check` exits `0`. A capability-access edit with the
    same two pins also exits `0` from `project-check` and the native surface
    check, and the closed gate is `project-run --fixture ...`, which exits `65`
    with `project-run-graph-revision-mismatch` because the fixture pins the
    pre-edit revision. The steps now state the two-pin repair and that run
    gate; `docs-commands` re-runs both and catches the code mutation.

48. `bin/revia` reported every target the candidate never published as
    `Revia runtime error: Missing checksum for revia-1.0.0-rc.2.2.1-darwin-arm64.tar.gz.`
    with exit `70`, which reads as a damaged checkout. Measured: the candidate
    publishes only `linux-x64` and `windows-x64` assets, and
    `runtime/checksums.txt` has no `darwin-arm64` row for it, so on this
    checkout `./bin/revia check ...` failed at the checksum lookup. Both
    launchers now distinguish the two states: an absent per-target row prints
    `pending target` with the target and compatibility pointer and exits `69`,
    while a missing `runtime/checksums.txt` or a version with no rows at all
    still exits `70`. `release-compatibility-table` runs synthetic roots for
    all three, catches the reverted exit code, and requires the compatibility
    page to state both codes.

49. `docs/compatibility.md` and `docs/evidence.md` said "five pending
    targets" on pages whose current section is RC2.2.1. The number was
    accurate when written for the RC1 import (`c4e7867`):
    `runtime/rc1/target-matrix.json` has five pending rows because RC1 measured
    `darwin-arm64`, and `runtime/rc2.2.1/target-matrix.json` has four. On the
    same page the sentence could be read against either matrix, and no test read
    it. Both pages now say "the pending targets" without a count, and
    `release-compatibility-table` accepts a count only when it equals the
    pending rows of a published matrix (five or four here), in English and
    Chinese, so a count that matches neither candidate fails.

50. `QUICKSTART.md` described the published candidate assets only by libc
    floor, so a macOS `arm64` reader following it would reach the source
    launcher and get an unexplained refusal: measured here, `bin/revia check`
    exits `69` with `pending target` because RC2.2.1 publishes no darwin asset.
    The section now says the launcher runs a command only for a target with a
    recorded release asset, names the four pending targets, and points at
    `native/target/release/revia` as the supported path there.
    `release-compatibility-table` asserts the quickstart keeps that wording
    next to the compatibility matrix.

51. An earlier revision of record 49 in this file called the "five pending
    targets" wording drift that appeared after the RC2.2.1 matrix settled. That
    was wrong: `git log -S` traces the sentence to the RC1 import, where five
    pending rows was the correct count. The defect is ambiguity across two
    matrices, not a stale number, and record 49 now says so.

52. `docs/execution-contract.md` and its Chinese mirror introduced `bin/revia`
    as the versioned native launcher without saying that it resolves only a
    candidate whose release asset is recorded in `runtime/checksums.txt`, and
    `docs/language-reference.md` did the same. A reader on macOS `arm64` could
    plan a launcher-based run that exits `69` with `pending target`. All three
    pages now state the resolution rule and link the compatibility matrix, and
    `release-compatibility-table` asserts the English exit code and link plus
    the Chinese exit code.

53. `examples/README.md` told readers to run the challenge and review
    directories from the repository root without saying that several of them
    drive `./bin/revia`. On a pending target the first launcher command exits
    `69` with `pending target`, so the index now states the release-asset rule,
    the build-from-`native/` alternative, and links the compatibility matrix;
    `release-compatibility-table` guards the exit code and the link.

54. The five example landing pages that drive `./bin/revia` — the three
    adversarial-review cases, `examples/challenges/`, and
    `examples/reviewed-file-plan/` — repeated the launcher commands without
    saying that an unpublished target stops at exit `69`. Each page now states
    the `pending target` outcome, the build-from-`native/` alternative, and
    links the compatibility matrix; the same test guards all five.

55. `scripts/test-launchers.sh` still asserted the rc.1 usage line
    `Usage: revia <command>` and versioned only for `0.1-preview.1` and
    `1.0.0-rc.1`, so on the current candidate it failed at its second
    assertion. It now checks the current help surface, derives this host's
    asset from `runtime/checksums.txt`, and expects exit `69` with
    `pending target` and the compatibility pointer when no row exists. The
    release compatibility test runs the script on POSIX hosts, so drift fails
    the suite instead of waiting for a hand run.

56. `docs/language.md` still told readers to run `revia --help` on macOS
    arm64 "for `v1.0.0-rc.1`", naming a version whose only measured target is
    not where the current candidate is measured. The clause now records the
    rc.1 measurement as history, keeps its trial manifest as the rc.1
    contract, and points at the compatibility matrix for the candidate a
    reader actually runs. The release compatibility test holds both the
    pointer and the retired phrasing.

57. `docs/diagnostics.md` is where an exit code gets looked up, and it covered
    only the source CLI's `0`, `64`, `65`, and `70`. A reader who hit the
    launcher's `pending target` refusal found no row for `69` and could not
    tell that code's `70` from the source CLI's host fault. The page now has a
    launcher table for both codes, the measured messages behind each, and the
    compatibility pointer. Measured on this host: no rows for the version
    exits `70` with `Release checksums have no entries for …`, an unreadable
    file `70` with `Release checksums file is unavailable.`.

58. The rc.1 trial kit README and its contract both told a reader to put the
    accepted Darwin arm64 candidate at `./bin/revia` and run the trials with
    `REVIA_EXECUTABLE=./bin/revia`. In the repository that path is the launcher
    for the current candidate, so the documented run stops at `runner binary
    digest mismatch`, and following the README literally would overwrite a
    tracked file. Both pages now install the candidate outside the repository
    and pass its path, and say that the manifest's `./bin/revia` runner names
    the copy the runner makes in its temporary run directory.

59. The first attempt at 58 also rewrote the kit README, which is hash-bound
    fixture text in the sealed rc.1 export: the trial-kit verifier then failed
    with `fixture hash mismatch: README.md`, and nothing in `npm test` ran it
    to notice. The README is back to its recorded bytes and the correction
    lives in the contract only; the compatibility test now runs the verifier,
    so a later edit to a sealed fixture fails on a push instead of on a tag.

60. `experiments/rc1/README.md` told readers to install the accepted binary at
    `kit/bin/revia`, but the kit tree ships no `bin/` directory and the runner
    reads `REVIA_EXECUTABLE`, so the instruction named a path nothing loads.
    The guide now sends readers to an installed path and the contract; the
    compatibility test rejects the old sentence.

61. `docs/evidence.md` repeated the same dead install instruction in both
    languages: it told readers to put the accepted binary at `bin/revia`, which
    no script loads. Both paragraphs now install outside the repository and
    pass the path as `REVIA_EXECUTABLE`, matching the contract; the
    compatibility test covers this page too.

62. `scripts/test-rc1-validate-contract.sh` still asserted the retired
    `0.1-preview.1` branch and workflow anchors, so running it always failed,
    and nothing invoked it. It now checks that the tree validator still names
    the checked-in `VERSION` and keeps an `unsupported VERSION` fallback, and
    `scripts/validate-public-tree.sh` runs it on every push.

63. `scripts/test-public-tree-worktree-contract.sh` asserted an
    `--exclude=.git` argument the tree validator no longer passes; the
    validator stopped walking the filesystem and now delegates to the
    source-import manifest, whose `SOURCE_ROOTS` never include `.git`. The
    obsolete guard is removed rather than kept failing.

64. The Linux baseline test pinned five host patterns and the floor, so the
    section's other parenthesised glibc numbers — `Ubuntu 23.10 (2.38)` in both
    language halves among them — could be edited silently. It now collects every
    host/glibc pair in each half, requires the recorded set, and rejects any pair
    at or above the stated floor.

65. `experiments/rc1/README.md` said its manifest "binds seven trials" and that
    five targets stayed pending, but no test read either number: a trial or a
    matrix row could be added while the guide kept describing the old kit. Both
    counts now derive from `kit/trial-manifest.json` and
    `runtime/rc1/target-matrix.json` in the release-compatibility suite.

66. `docs/cross-platform-evidence.md` restated the RC1 matrix table and the
    rc.2.1 archive and executable digests, and no test read the page: a status,
    a row, or a published digest could change while the evidence procedure kept
    quoting the old value. The suite now compares every table row to
    `runtime/rc1/target-matrix.json`, both digests to
    `runtime/rc2.1/native-evidence.json`, and the six-target count to the
    matrix length.

67. `docs/development-status.md` published the declared-call and host-boundary
    corpus sizes, but the Rust drivers iterate whatever the fixtures hold, so
    the page could keep quoting a stale count after a case was added or
    removed. The suite now derives both counts from
    `test/fixtures/declared-capability-execution-corpus.json` and
    `test/fixtures/host-boundary-refusal-corpus.json` and rejects a fixture
    that repeats a case id.

68. `docs/protocol.md` published the exit-status table that users branch on,
    but no test compared it to the code: a renumbered `EXIT_*` constant or a
    new launcher status would leave the page quoting a set that no longer
    exists. The docs suite now derives the documented set from `src/cli/re.js`
    and `bin/revia` and requires the table to match it exactly.

69. `docs/evolution.md` is the only page linking into the explicit `<a id>`
    anchors in `RELEASE_NOTES.md`, and no test resolved them: renaming an
    anchor or retitling the section under it left a dead timeline link. The
    docs suite now checks every cited anchor exists, precedes the heading for
    its version, and appears once per version.

70. Current pages quote schema identifiers that consumers branch on, and no
    test compared them to the tree: renaming an identifier left a page telling
    readers to switch on a string no command emits. The docs suite now
    requires every backticked identifier in a current page to appear in a
    tracked non-page, non-test file. `doc/` (retired pre-public tree) and
    `docs/work-packages/` (plans) stay out of scope.

71. The rendering page listed the text form as a format the `view` command
    supports, and the command answers `--format text` with the usage block:
    nothing compared the page's format list to the shipped CLI. The docs suite
    now derives the accepted formats and locales from the `view` usage line in
    `src/cli/re.js`, requires the page to state exactly that list, and checks
    that every documented format runs while an undocumented one still fails
    with the usage exit code.

72. The RC1 license page described the first RC asset as still planned for
    one native target while the matrix recorded it measured, and no test read
    the page: a matrix row could change, or the page could announce a target
    early, without the boundary moving. The compatibility suite now derives
    every target state from `runtime/rc1/target-matrix.json`, requires the
    page to name exactly the measured target and no pending one, and rejects
    the stale planned wording.

73. The RC1 license page summarized the controlling license but listed only
    four of its seven restrictions, and nothing compared the two: a reader
    could take the page as the full list of prohibited uses. The page now
    enumerates every restriction, and the source-transition suite parses the
    numbered restrictions from `LICENSE-RC.md` and requires a matching
    summary bullet carrying each restriction's topic, so a dropped bullet or
    a reworded license fails.

74. The RC1 license page opens with a Chinese one-line abstract, and it kept
    its own shorter list: after the English bullets covered every restriction
    the abstract still named four. Nothing read the abstract, so the two
    mirrors could diverge unnoticed. The source-transition suite now requires
    the abstract to carry a topic for each restriction the license states, and
    the abstract names the removed-notice, control, and endorsement limits.

75. `docs/test-population-evidence.md` is what an evaluator reads before
    trusting a population report, and it names the schema id the runner emits
    and the CI artifact that carries it. No test read the page, so a schema
    bump or an upload rename would leave it describing evidence the repository
    no longer produces. The runner suite now holds the page to the exported
    schema constant and to the workflow's artifact name.

76. `docs/agent-workflow.md` is the first instruction an outside evaluator
    follows, and it lists the evaluate commands as bare backticked words, so
    the documented-invocation scan never saw them. A renamed subcommand would
    leave the page telling a reader to run a command the CLI rejects. The
    command suite now resolves every command the evaluate step names against
    the usage text.

77. `docs/android-termux-experimental-contract.md` promises Android stays an
    additive experimental target that neither satisfies nor weakens the desktop
    set, but no test read the page. Promoting Android in the matrix would leave
    the boundary still calling it additive, so the compatibility suite now
    holds the page to the current matrix's target set and count in both
    languages.

78. `docs/server-conformance.md` publishes the bounded Server slice as measured
    evidence, but no test read `runtime/rc1/server-evidence.json`. The page
    could keep describing a two-module Darwin arm64 rc.1 slice after the
    evidence moved, or after the rc.1 matrix measured a second target the page
    still calls out of scope, so the compatibility suite now holds the page to
    the evidence version, target, module count, and the matrix's measured set.

79. `docs/rc1-sealed-export-contract.md` is the only accepted bridge from
    private development, but no test read it: the eleven-file inventory, the
    manifest identity fields, and the six-target matrix were prose the export
    could silently outgrow. The compatibility suite now binds the inventory to
    `runtime/rc1/export-manifest.json` (ten payloads plus the manifest itself)
    and the target matrix to the measured `darwin-arm64` row.

80. `docs/rc2-target-expansion-contract.md` names a hosted runner for each
    desktop target, but no test compared the page with the gate matrix. A
    runner image bump in `release-gate.yml`, or a native conformance workflow
    on another image, would leave the contract describing machines that never
    build the target. The new guard checks the page's English and Chinese
    runner assignments against the matrix and the native workflows.

81. `docs/load-time-authority.md` says four builtin members are the whole
    language-visible surface, but no test compared the page with the checker's
    supported-operation table. A fifth accepted operation would leave the page
    understating what the runtime executes. The new guard derives the families
    from `src/toolchain/checker.js` and requires the page to list exactly them.

82. The rc.2.2.1 candidate manifest and public export are written by separate
    steps, and no test compared their archives. The export could ship one
    measured target and omit another while every record still claimed both.
    The new guard requires the export to list the candidate targets and an
    archive whose digest and size match each candidate row.

83. The rc.2.2.1 target matrix is what readers quote as readiness, while the
    native evidence files record what was measured. No test paired them, so a
    row could stay `measured-native` after its evidence changed version, or a
    pending target could carry a measured record. The new guard requires the
    matrix rows and the evidence files to name the same targets.

84. `capability-evidence.json`, `multi-module-evidence.json`, and
    `server-evidence.json` record the measured conformance runs, but no test
    read them: a candidate bump, or a matrix that measured another target,
    would leave the records naming a run for a release or target that no
    longer exists. The new guard binds their version, source commit, scope,
    and per-target run ids, which must agree across the records, to the
    candidate manifest and the measured matrix rows.

85. The sealed RC1 export manifest lists six records the public tree still
    carries, but only `LICENSE-RC.md` was checked against its digest: a renamed
    or edited record would leave the sealed manifest describing a file that is
    no longer there. The new guard requires each shipped record's size and
    SHA-256 to match the sealed entry.

86. `runtime/checksums.txt` is the plain digest list readers check a download
    against, but only the RC1 lines and the export manifest's listing were
    covered: the current candidate could ship a stale or misspelled digest
    line. The new guard requires the candidate archive and binary digests in
    `checksums.txt` to match the candidate manifest, rejects duplicate or
    malformed lines, and rejects entries no release record names.

87. `experiments/rc1/kit/trial-manifest.json` is the reproducible input for
    the RC1 trial: it lists every file the runner copies and hashes, but nothing
    compared those digests with the files in the tree, so a fixture could drift
    or go missing while the manifest kept publishing the old hash. The new guard
    requires each listed file's size and SHA-256 to match, rejects duplicate
    entries, and requires the kit to ship no unlisted file.

88. The RC1 kit's own `checksums.txt` is what a trial runner verifies before
    executing, but no test read it: it could disagree with the manifest while
    both claimed to describe the same kit. The new guard requires its file set
    to equal the manifest's files plus the manifest itself, with matching
    digests, and rejects duplicate or malformed lines.

89. The RC1 trial kit names the binary it ran and the evidence record each
    trial refreshes, but neither was tied to the candidate or the sealed
    export: the kit could claim a runner or an evidence file the release never
    made, and a trial could point every step at one record while another shipped
    record went stale. The new guard requires the published runner digest to
    match the candidate file, every `evidence_ref` to be in the sealed export,
    each record to name the candidate version, and every shipped evidence record
    to be refreshed by at least one trial.

90. `docs/evidence.md` is the page a reader lands on before reproducing the
    RC1 trial: it counts the measured command paths, names each one, and states
    the version. The trial manifest could gain, lose or rename a path while the
    page kept its prose. The new guard binds the page to the manifest and the
    candidate: seven paths mapped to their trial ids, every trial measured with
    a command, an exit status and a stderr digest, the command surface still
    running, and the page naming the candidate version.

91. The RC1 lines in `runtime/checksums.txt` were only whitelisted by name,
    and the sealed export's archive entry was never compared with them: the two
    records that describe the same download could disagree while both tests
    passed, and the binary line was compared with nothing at all. The new guard
    restates the RC1 binary digest from the candidate file and the RC1 archive
    digest from the sealed export, so a drift on either side fails.

92. The sealed RC1 export carries the license digest twice: in the payload
    inventory and as the top-level `license_sha256`. Only the inventory entry
    was compared with the shipped license, so the top-level field could name a
    stale digest while every other check stayed green. The new guard requires
    both to restate the `LICENSE-RC.md` bytes and therefore each other.

93. The public trial kit header names a version, and its README states the
    release in prose, but neither was compared with the candidate manifest the
    kit measures: the header could name one release while the kit measured
    another. The new guard requires the kit version to match the candidate
    version, the status to stay measured, and the README to name that version.

94. The current target matrix was only read for its pending-row count: its
    version field was compared with nothing, and a measured row could name a
    target the candidate never shipped while the count stayed the same. The new
    guard binds the matrix schema and version to the candidate manifest, keeps
    the desktop target vocabulary of both matrices equal, and requires the
    measured rows to be exactly the candidate's targets.

95. `docs/rc1-trial-kit-contract.md` promises that the static verifier rejects
    digest drift, changed checksums, and symlinked fixtures, but the suite only
    ran it against the intact kit: a comparison weakened to accept any value
    would still print the verified line on every push. The new guard copies the
    kit to a scratch directory, requires the copy to verify, then changes one
    fixture byte, one checksum line, and adds one symlink, requiring each edit
    to fail with its documented message.

96. The 1.1 trial contract moved `command` and `expected` inside `steps`, and
    `scripts/run-public-trials.sh` is the only place that enforces it, but its
    shell test only greps for the failure message: a contract clause dropped
    from the jq filter would leave the message and the test intact. The new
    guard runs the runner on a scratch copy three times: the pristine kit must
    pass the contract and stop at the candidate digest, while a trial-level
    command and a step without results must each stop at the contract gate.

97. `scripts/test-rc1-launcher-contract.sh` pins the RC1 launcher messages and
    `scripts/test-rc1-gate-contract.sh` pins the RC1 gate workflow steps, but
    neither script was invoked by the test suite, the CI validator, or a
    workflow: a dropped message or gate step would only surface by hand. Both
    scripts now run from `scripts/validate-public-tree.sh`, and a guard keeps
    that wiring and requires both contracts to pass, so losing either the
    launcher wording or the gate step fails the suite.

98. `scripts/run-reviewed-file-plan.sh` is the boundary between a reviewed
    approval and a sandbox write: the approval is bound to the plan bytes it
    was given, effect paths may not escape the sandbox, duplicate effects are
    rejected, and a denied decision must not invoke the runner at all. Only
    `sh -n` checked the script; no test, workflow, or script executed it, so a
    weakened check would keep passing by hand. A guard now drives the script
    through its usage, stale-approval, unsafe-path, duplicate-effect, and
    denied-no-execution branches, so any of those checks going quiet fails the
    suite.

99. The documentation tests parse documented invocations for their
    subcommand names and required flags, but never resolve the `.re` inputs
    those invocations name, so a renamed or moved example leaves the
    architecture walkthrough and the example pages telling a reader to run a
    file the repository no longer ships while every documented-command check
    keeps passing. A guard resolves every `examples/`, `projects/`, and
    `experiments/` `.re` path named in the scanned documents and requires it
    to exist, so doc rot of a runnable input fails the suite.

100. `scripts/test-public-trial-runner-contract.sh` pins the markers the
     public trial runner relies on, but nothing invoked it: the public tree
     validation never chained it and no test ran it, so its pins could drift
     with the runner while it stayed green by hand. The validation now chains
     it, and a guard requires the chain, executes the contract, and checks
     that every pinned marker still exists in both the contract and the
     runner, so a stale pin fails instead of passing quietly.

101. `scripts/verify-rc1-export.sh` is the gate a sealed RC1 export has to
     pass, and only `sh -n` covered it: the usage exit, the missing-directory
     rejection, the symlink rejection, the exact inventory rejection, and the
     evidence parse were all unbound, so a weakened check would let an
     unsealed directory through while the syntax check stayed green. A guard
     drives each rejection on synthetic directories and requires its exit
     code and message.

102. `scripts/verify-rc1-trial-kit.sh` is the gate a trial kit has to pass,
     and on the current version line only `sh -n` covered it: the usage exit
     and every rejection before the digest comparison were unbound, so a
     weakened directory, symlink, file-type, inventory, or canonical-JSON
     check would let a kit through while the syntax check stayed green. A
     guard drives each rejection on synthetic kits and requires its exit code
     and message.

103. `scripts/verify-rc1-release-assets.sh` derives the release tag from
     `VERSION` and refuses to inspect any other tag, but only `sh -n` covered
     it. A guard requires the usage exit and rejects both a foreign tag and the
     bare version without its `v` prefix, so a weakened comparison cannot let
     the asset check inspect a release for the wrong version.

104. `scripts/test-adversarial-review-contract.sh` is the only thing that
     exercises the three adversarial case directories end to end, and nothing
     referenced it: a case could be added without the contract, or dropped from
     the contract while its directory stayed, and the tree would still
     validate. The public tree validation syntax-checks the contract, and a
     guard keeps its case list and the case directories in step.

105. The source-import allowlist decides what the manifest covers, and
     `scripts/validate-release-provenance.mjs`, which release-gate CI runs,
     was absent from it: its provenance could change without any digest
     moving. The path is listed and a guard requires every tracked JavaScript
     module to be in the allowlist, so a new module cannot enter unnoticed.
106. The sequencing ledger in this file is edited by hand at the end of every
     work package and no document scan reads it (`docs/work-packages/` is
     excluded from the command and link checks), so a skipped or reused number
     would make two packages indistinguishable in review. A guard now requires
     the entries under `## 7. Sequencing` to be numbered 1..N, once each and in
     order, and the last entry to keep its evidence lines.
107. The release and trial scripts under `scripts/` are read and run by
     maintainers, but only a subset is parsed at run time
     (`scripts/validate-public-tree.sh` checks six of the thirteen). A syntax
     error in the rest ships unnoticed: breaking `scripts/test-launchers.sh`
     leaves that gate green. A guard now parses every tracked `*.sh` with
     `sh -n` and requires all of them to parse.
108. `package.json` and `MINIMUM_NODE_VERSION` are pinned to each other, but
     the `.github/workflows/validate.yml` matrix pins a version of its own. The
     matrix is the only place the advertised floor is exercised, so a minimum
     bump would leave CI testing a runtime the package no longer claims. A
     guard now requires the matrix to name both the exact floor and the major
     line it tracks.
109. The workflows name ten files under `scripts/` and `runtime/`; a rename
     that misses one only fails when that gate is next triggered, and two gate
     workflows (`rc2-release-gate.yml`, `windows-rc2-release-gate.yml`) are not
     named anywhere else in the tree. A guard now collects every path the
     eight workflow files invoke and requires it to exist, so the rename lands
     in every workflow that names it.
110. The npm scripts are how a contributor reaches the CLI, the cold-start
     runner and the grammar fuzz gate, and nothing read their targets: a rename
     that updated the imports could leave `npm run` pointing at a file the
     repository no longer ships. A guard now resolves every script target
     against the tracked tree and rejects a command that is not a plain `node`
     invocation.
111. `.github/pull_request_template.md` is the one page every contributor reads,
     and the link scan reached `docs`, `doc` and `examples` but never it. Its
     licence link and the agreement checkbox are the contributor's part of the
     release contract, so a guard now resolves the template's links from
     `.github` and keeps the checkbox.
112. A workflow that omits `permissions` runs with the repository default
     token scope, so a release or validation gate can quietly gain write access
     it never needed and nothing in the tree said so. A guard reads the block
     from each workflow and accepts only `{}` or read-only scopes.
113. `.github/ISSUE_TEMPLATE/config.yml` decides where a report can go, and no
     test read it: enabling blank issues lets a reporter skip the form the
     diagnostics page promises, and a contact link that leaves the repository
     sends the report where nobody reads it. A guard keeps blank issues off and
     pins each contact link to this repository.
114. `runtime/checksums.txt` is what a trial runner verifies a download against,
     while the candidate and export manifests are what the release record cites;
     nothing tied the two, so the list could pass a file the record does not
     describe. A guard recomputes the list digest and matches every current
     release entry to the manifests.
115. `experiments/rc1/comparison/baseline-status.json` states what the comparison
     study has established, and no test read it: a metric could be recorded as
     measured without a preregistered run, or an advantage claimed while every
     metric is still `not_evaluated`. A guard keeps the metric set complete,
     every metric unmeasured, and the claim negative.
116. `experiments/rc1/comparison/record.schema.json` defines what a comparison
     record must publish, and nothing read it: dropping a required digest, an
     execution mode, or `additionalProperties: false` would let a record look
     complete while omitting the proof. A guard pins those five shapes.
117. `runtime/rc1/trial-manifest.json` publishes what the RC1 trial measured and
     the kit ships a copy of the same record, but nothing compared them: a
     regenerated kit could leave the published record naming other digests, and
     the runner digest was never tied to the entry in `runtime/checksums.txt`.
     A guard requires both records to agree and every trial to name that runner.
118. `docs/architecture.md` draws the source-to-review path and prints the four
     commands that walk it, but nothing ran them: a renamed subcommand or a moved
     example could leave the drawing and its commands describing a path the
     toolchain no longer takes. A guard executes the documented block and checks
     the stages stay `check`, `run`, `manifest`, `view`.
119. `docs/architecture.zh-CN.md` repeats the runnable example of its English
     counterpart, and only the locale is meant to differ. Nothing compared the
     two blocks, so a translated page could keep an older command list and send
     its readers down a path the English page no longer takes. A guard requires
     the same stages in both pages and exactly one locale each.
120. Decision records cite source as `path:line`, and nothing resolved those
     citations: a moved file or a line past the end still reads as evidence while
     pointing at nothing, so a reader checking a decision lands nowhere. A guard
     asks every whole-repository citation under `docs/` to name a file that
     exists and that has the cited line.
121. `runtime/rc1/candidate-manifest.json` inventories the binary it measured and
     seeds its `candidate_id` with that digest, while `runtime/checksums.txt` is
     what a downloader verifies. Nothing compared the two, so a re-cut binary or
     a stale id could drift unnoticed. A guard requires the inventoried binary
     digest to be the published one and the candidate id to carry it.
122. `runtime/rc1/native-evidence.json` re-states the release-evidence digest,
     input, stable digest and schema that `capability-evidence.json` records, and
     all four RC1 evidence files claim one target, version and status. Nothing
     compared them, so one record could be refreshed alone. A guard requires the
     four records to agree and the native record to restate the capability run.

123. `runtime/rc1/server-evidence.json` and `multi-module-evidence.json` each
     publish a report digest, a stable digest and a gate digest for one measured
     run, and both measured the same two modules. Nothing compared them, so a
     partial refresh could publish a stable digest naming a report that no
     longer exists. A guard requires each record to name one digest and both to
     agree on the module count.

124. The top-level reference pages name nine JSON schema identifiers, and each
     is emitted by a source file. Nothing tied the two, so a page could promise
     a schema the tree no longer emits. A guard resolves every identifier on
     those pages against the emitters under `src/` and `native/*/src/`.

125. Each `runtime/rc*` directory publishes records that travel together. A
     record copied forward from the previous release keeps every digest field
     valid, so only its version field says which release it describes. A guard
     sweeps those directories and requires each record to name its own release.

126. The shipped records and fixtures are opened one at a time. A tracked
     JSON file that no test happens to read can lose its closing brace or
     keep a trailing comma, and `npm test` stays green until a reader hits
     it. A guard parses every tracked JSON file outside `native/` in one
     sweep, so a broken record fails before it ships.

127. The declared-capability acceptance page has no reader of its own. Its
     status sentence can call the slice delivered while platform rows are
     still pending, a findings row can take a state word section 1 never
     defines, and a renamed diagnostic token still sends a reader after a
     code the binary cannot print. A guard binds the status word to the
     target matrix, the kind cells to the four defined labels, every named
     token to a native source, and checks the page's own links.

128. Exit 66 promises the input file could not be read, but thirty-one native
     read sites short-circuited with a bare code and printed nothing, so a
     caller learned only "unreadable" with no path, phase, or rule. Every
     transcript, catalog, digest, graph, and path resolver now prints the
     source diagnostic the check path prints before exiting, and a guard runs
     one command from each read family and requires the same field set.

129. The native help table is one literal and the per-command topics another,
     so they drifted: the table advertised `project-run` twice, once without the
     `--project-receipt` and `--print-values` flags its dispatch accepts, and no
     test compared either table with the topics it serves. The duplicate line is
     gone, and a guard now reads the advertised table, requires each command to
     appear once, and requires both `help <command>` and `<command> --help` to
     repeat that command's usage line exactly.

130. The native CLI exits 66 for an unreadable input, and the diagnostics page
     said so for one policy file while naming no object a caller could parse:
     no page carried the schema, code, or rule of the diagnostic that command
     prints. The page now quotes the object an unreadable input writes to
     stdout in full, and a guard reads that quote out of the page and compares
     it with the bytes the release binary prints, so a field added, dropped, or
     renamed on either side fails.

131. The native CLI exits 65 for a source that reads but does not parse, and
     the diagnostics page described that outcome only as a diagnostic that
     names the offending token: it did not say where the bytes go or what the
     envelope is, so a caller could not tell a parse failure from an unreadable
     input by reading stdout. The page now states that `64` writes the banner
     to stderr and `65` writes the parser result envelope to stdout, and quotes
     the envelope in full. A guard runs the release binary for both codes and
     compares the printed envelope with the quoted one, so a change to the
     stdout/stderr side or to any envelope field fails.

132. The language reference recorded a measurement of its own — `revia check`
     on `ok(%data) => …` exits 65 with `re.native-parser-result@0.1.0`,
     `code:"unexpected-token"`, `expected:"_"` — and no test reproduced it, so
     the sentence could drift away from the parser it describes. A guard now
     runs the release binary on the fixture with that branch rewritten and
     compares the code, schema, and expected token it prints with the ones the
     sentence names, so either side moving fails.

133. The language page told readers that the preview forms it lists are dead
     on the current binary — `revia check --format json` and `revia check
     --write` exit 64 with the banner on stderr — but nothing ran those two
     arrays, so the sentence could survive a change that made either form
     work. A guard reads the flags and the code out of the sentence and runs
     both against the release binary, failing if the page or the parser moves.

134. The feedback page told a reporter to collect three facts from the clone
     before filing: the manifest version, the commit, and the Node build, and
     it printed the version and the `node >=22.16.0` floor beside them. The
     first command carries shell-escaped quotes that a tidy-up would delete,
     turning it into a syntax error, and no test ran any of the three, so the
     block could stop working without the prose noticing. A guard now reads
     the fenced block out of the page, runs each command from the clone root,
     and compares the printed version with the manifest, the VERSION file, and
     the sentences in both languages, the commit with a commit shape, and the
     Node build with the floor the page and the package declare.

135. `revia digest` prints the `source-digest` value that the release and
     runtime contracts take as an argument, but only its refusal for an
     absent file was ever executed: the success path could hash a parsed
     graph, a file name, or the wrong bytes and every receipt built on it
     would still pass. That digest is now pinned to the SHA-256 of the file
     bytes: four inputs, including an empty file and a file the parser
     rejects, must print `sha256:` plus the hex Node computes over the same
     bytes, a renamed copy must digest identically, and a one-file change
     must move the value.

136. `revia canonical` writes the canonical form that every later stage can
     re-read, but nothing executed it: the header, the idempotence branch that
     recognizes its own output, and the claim that the text carries no input
     path were all asserted only by inspection. A guard now canonicalizes a
     tracked example, checks the header, canonicalizes a renamed copy and
     demands the same bytes, feeds the output back through `canonical` and
     demands a fixed point, and requires `check` to accept the result as
     `ok`: true.

137. `revia lex` publishes the byte spans every later stage trusts, but no test
     ran it: a lexer that reported character offsets would still emit plausible
     numbers on the ASCII-only examples, because their multi-byte text sits in
     comments the lexer skips. A guard now lexes a program whose path literal is
     multi-byte, requires `check` to accept it, then demands that every token
     span slice out of the file bytes equals the token text and that the
     sentinel covers the whole file.

138. The three WP-313 entries (`task-request`, `approval-authority`, `task-run`)
     are advertised by `help` as reserved, and they stay unreachable from argv:
     an invocation with their documented arity exits 64 with nothing on stdout
     and the usage line on stderr. A guard now pins that refusal for all three,
     so enabling an unverified approval path would surface as a changed exit
     code rather than a silent new dispatch.

139. Native artifacts are reproducible: compiling one source twice, to two
     different output paths, yields byte-identical artifacts, and compiling a
     renamed copy of that source yields the same bytes and the same reported
     digest. A guard now compiles the three ways and compares bytes and the
     printed result, so any machine-specific value in the artifact or its JSON
     (an output path, a timestamp) fails the suite instead of reaching release
     evidence.

140. A compile that cannot write its artifact keeps a distinct exit code:
     74, not the generic 65 that means the source or contract was rejected.
     The guard makes the final rename fail and pins the code, the error
     envelope on stdout with empty stderr, and the absence of a temporary
     artifact beside the destination, so a release script can tell a bad
     source from a bad output path.

141. The same rule holds for the release matrix: it shares the atomic write
     helper, so its write failure must keep code 74 while a rejected target
     stays 65. The guard fails the rename on the matrix destination, pins the
     release envelope and the absence of the temporary file, then rejects an
     unknown target and pins 65, so the two failure classes cannot merge into
     one status without the suite noticing.

142. A status a caller can meet has to be one the help text explains. The
     legend listed 0, 64, 65, 66 and 101 while the CLI already returned 74
     for an output it cannot write. That line is now there, and the guard
     provokes each failure class, reads the code back from the process, and
     requires the legend to carry it, so a new exit code cannot ship without
     a reader being able to interpret it.

143. Per-command help is a second surface for the same claim, and it can
     drift on its own: a page can name a status the legend never explains,
     or the top-level listing can advertise a command whose page is
     missing. The guard reads every command name out of `--help`, requires
     each one to answer `help <command>` with status 0, collects the exit
     codes those pages mention, and requires each to appear in the legend.
     Renaming a documented status in one page now fails the suite.

144. Exit `66` is documented as one bare diagnostic object on stdout with
     stderr empty, and `docs/diagnostics.md` shows that object next to a
     missing path. Four readers obeyed it: `digest`, `canonical`,
     `manifest`, and `graph-check` all printed the object alone. Two did
     not: `check` and `lex` wrapped the same diagnostic in the parser
     result envelope, so one command's stdout at the same exit status had
     two shapes and a caller that parsed per the doc broke on half the
     verbs. `read_source` now routes its read failure through the same
     printer the other four use. The guard runs all six verbs against one
     missing path and requires exit 66, empty stderr, a single stdout line,
     a bare diagnostic with `schema` `re.source-diagnostic@0.1.0` and no
     `ok` or `diagnostics` key, and identical bytes from every verb; the
     older exit-66 test now rejects an envelope instead of demanding
     `ok:false`. The path assertion escapes separators, so the guard
     matches the same contract on Windows. Wrapping any reader again
     fails that test.

145. `docs/diagnostics.md` says a `64` is a usage error and prints the
     usage banner to stderr with stdout empty, and `project-init` was
     documented only as taking a directory. It accepted any two-element
     argv as a directory and wrote a scaffold before inspecting the
     rest, so a mistyped option such as `--definitely-bogus-flag` exited
     `0` after creating `./--definitely-bogus-flag/project.json` and
     `./--definitely-bogus-flag/modules/main.re`. The dispatch arm now
     refuses a directory argument that begins with `-`, printing the
     command's usage line and the `./<name>` spelling that works, and
     returning `64` before any filesystem call; `./-name` and a plain
     name still scaffold and keep their success envelope. The guard
     asserts the refusal, the empty working directory afterwards, and
     both spellings that succeed; dropping the dash test fails it.

146. A gate that was handed a source path it cannot read answered with
     exit `65` and a `re.native-node-free-result@0.1.0` envelope, so
     `node-free-gate absent.re ...` claimed a verdict the gate never
     computed and contradicted the `66` the other readers return for the
     same missing file. The gate now inspects its source argument first:
     an unreadable path prints the bare `re.source-diagnostic@0.1.0`
     object naming that path on stdout, leaves stderr empty, writes no
     report, and returns `66`, while a readable source keeps the gate
     verdict path. The guard asserts the code, the empty stderr, the
     diagnostic fields, the absent envelope, and that no report appears;
     deleting the pre-check makes the gate exit `65` and fail it.

147. Two of the three gates still disagreed with that reading: a
     `toolchain-gate` whose source path is absent printed
     `native-toolchain-gate-source-unreadable` on stderr and exited
     `65`, and `release-evidence-gate` wrapped the same read failure in
     a `re.native-release-evidence@0.5.0` envelope on stderr with `65`.
     Both now inspect the source argument first, like `node-free-gate`:
     the bare `re.source-diagnostic@0.1.0` object on stdout, empty
     stderr, no report or evidence file, and exit `66`, byte-identical
     across the three gates. The guard runs all three gates against the
     same absent path and compares their stdout bytes; removing either
     pre-check makes that gate exit `65` and fails it.

148. `--refresh` rebuilt the import allowlist from the source roots plus
     `EXPLICIT_PATHS`, and that list omitted
     `scripts/validate-release-provenance.mjs`, which the release gate
     runs: every refresh silently deleted the entry, `--check` then
     disagreed with CI, and the deletion appeared in no diff as a
     removal. The selection now lives in `scripts/source-import-selection.mjs`
     and the builder imports it, so a refresh and the admitted list are
     the same set. The new test compares `selectFiles` against
     `SOURCE_IMPORT_FILES.json` in both directions; deleting the entry
     makes it report the file the refresh would drop, and a test file
     absent from the list fails the other direction.

149. `developer-gate` was handed an unreadable project root and, instead
     of a verdict about that root, it resolved the report path, created
     a temporary root, and only failed when the first `project-check`
     child came back non-zero: the code printed `project-check`'s
     envelope on stderr and exited `65`, while `project-check absent`
     printed the same bytes on stdout. The gate now loads the project
     first and, when the only failure is `project-root-unreadable`,
     prints that envelope on stdout with empty stderr and exits `65`,
     leaving the report unwritten; every other load failure keeps the
     stage-by-stage path that the drift guard pins. The guard compares
     the gate's stdout with `project-check`'s byte for byte, requires the
     empty stderr and the absent report, and deleting the load check
     makes stderr non-empty and fails it.

150. When the report path of `capability-comparison` could not be
     written, the command printed the bare token
     `native-capability-comparison-report-write-failure` on stderr and
     exited `74`, so a caller that parses the diagnostic envelope for
     every other code from this command had nothing to parse, while the
     neighbouring `runtime-bundle` and `runtime-authority` writers
     already answered a `74` with their own envelope. The write failure
     now prints the `re.native-capability-comparison-report@0.1.0`
     object naming that code on stderr, keeps stdout empty, and still
     returns `74`; the report directory is left untouched. The guard
     points the report path at an existing directory, then asserts the
     exit code, the empty stdout, the exact stderr bytes, and that the
     directory is still empty; restoring the bare token makes the byte
     comparison fail.

151. The `bundle-comparison` writer carried the same bare token as
     `capability-comparison` did: a report path that blocked the write
     printed `native-runtime-bundle-comparison-report-write-failure` on
     stderr with exit `74` and nothing on stdout, while its own
     report-object arm, one line below, already answered a `65` with a
     `re.native-runtime-bundle-comparison@0.2.0` envelope. The write
     failure now prints that same object family on stderr naming the
     write-failure code, keeps stdout empty, returns `74`, and leaves
     the report path untouched. The guard makes the report path an
     existing directory and asserts the exit code, the empty stdout, the
     exact stderr bytes, and the still-empty directory; restoring the
     bare token fails the byte comparison.

152. `developer-gate` had the same split as its written report: a
     refusal after the report was built already answered in the gate
     object, but a temporary directory that could not be created printed
     the bare token `native-developer-gate-temporary-directory-failure`
     and exited `74`. The two failures a caller cannot tell apart by exit
     code now share one shape: the same code, still on stderr, inside a
     `re.native-developer-gate@0.1.0` envelope, with stdout empty and no
     report written. The guard points `TMPDIR` at an existing file,
     asserts the exit code, the empty stdout, the exact stderr bytes, and
     that no report appeared; restoring the bare token fails the byte
     comparison.

153. The toolchain gate answered a report write failure with the bare
     token `native-toolchain-gate-report-write-failure` on stderr, even
     though every earlier refusal in the same gate already spoke the
     `re.native-toolchain-gate@0.1.0` object. The dispatch arm keyed the
     exit status off the `report-write-failure` suffix, so the code
     survived the change while the shape caught up: same code, still
     stderr, now inside the gate envelope, stdout empty, nothing written.
     The guard makes the report path a directory, asserts exit `74`, the
     empty stdout, the exact stderr bytes, and an empty directory after
     the run; restoring the bare token fails the byte comparison.

154. `capability-project-comparison` prints its report on success and
     answers every build refusal inside the
     `re.native-capability-project-comparison-report@0.1.0` object, so a
     write failure that printed the bare token
     `native-capability-project-comparison-report-write-failure` was the
     one shape a caller could not parse. The token now rides inside the
     same envelope on stderr, exit `74`, stdout empty, and the report path
     left as the empty directory it was. The guard builds the real four
     workload project, points the output at a directory, and asserts the
     exit code, empty stdout, exact stderr bytes and an untouched
     directory; restoring the bare token fails the byte comparison.

155. The developer gate's own report write has two failure shapes, and
     only one of them had caught up with the gate envelope: the temporary
     directory failure speaks the
     `re.native-developer-gate@0.1.0` object (WP-152), while the write of
     the finished report still printed
     `native-developer-gate-report-write-failure` as a bare token. Both
     now answer in the same object on stderr with exit `74` and empty
     stdout, which is what the neighbouring drift and containment
     refusals already did. The guard makes the report path a directory,
     then asserts the exit code, the empty stdout, the exact stderr bytes
     and a still-empty directory; the existing report-directory test in
     the same gate keeps passing because the token survives inside the
     envelope.

156. The developer gate's containment refusal, `report-inside-project`, was
     the last refusal in that gate still printed as a bare token on
     stderr, next to a success path that has been a canonical report for
     many rounds. It now answers with the same
     `re.native-developer-gate@0.1.0` object the report write failure and
     the temporary directory failure already speak, keeping exit `65`
     because nothing was executed. The guard points the report at a path
     inside the project, then asserts the exit code, the empty stdout,
     the exact stderr bytes and that no report was created.

157. The server gate checked that its database and report stay outside the
     project only after it had already resolved the external `sqlite3`
     executable, so a project-local output path with a missing executable
     answered `native-project-server-gate-sqlite-unavailable` and never
     reached the containment refusal. The refusal now runs first, before
     anything external is resolved, and speaks the gate's own
     `re.native-project-server-gate@0.2.0` object on stderr instead of a
     bare token. The guard points both outputs inside the project and
     passes a sqlite path that does not exist, then asserts exit `65`,
     empty stdout, the exact stderr bytes and that neither output was
     created, so it fails both when the ordering regresses and when the
     refusal stops being an object.

158. `docs/diagnostics.md` gives an artifact path as a name to write, and two
     commands wrote it over the program they had just read. `compile
     hello.re hello.re` exited `0` and left a 913-byte artifact where the
     source had been, and `runtime-package hello.re hello.re` did the same
     with a bundle, so one mistyped second argument destroyed the input and
     reported success. Both now compare the normalized source and output
     paths first and refuse with the envelope their own failures already
     use — `re.native-compile-result@0.1.0` on stdout for `compile`,
     `re.native-runtime-bundle@0.1.0` on stderr for `runtime-package` — at
     exit `65`, before the source is read. The guard runs both commands with
     one path as both arguments and asserts the code, the exact refusal
     bytes, the untouched source, and that no temporary file is left, then
     runs both with a sibling output and requires exit `0`. Removing either
     comparison makes that command exit `0` and fails the test.

159. The two refusals added by 158 compared the argument strings after
     folding `.` and `..`, so `revia compile hello.re ./hello.re` still
     exited `0` and replaced the source. Comparing text cannot decide
     whether two names reach one file: the same file is spelled relative
     and absolute, with a leading `./`, and below a `..` that cancels a
     directory. Both commands now resolve each argument against the working
     directory, fold the components, and canonicalize the parent directory
     before comparing, so the name pairs above are refused at exit `65`
     with the same envelope and the source untouched. The guard drives
     three spellings of one output for each command, then a sibling output
     that must still exit `0`, and fails when the comparison goes back to
     the raw strings.

160. Comparing resolved parents left one alias open: a symlink whose target
     is the source. `revia compile link.re real.re`, with `link.re` pointing
     at `real.re`, exited `0` and replaced `real.re` with the artifact, so
     the source lost its contents while every name-based comparison said
     the two arguments differed. Path identity now resolves the whole path
     when it exists and only falls back to the parent when it does not, so
     the pair above is refused at exit `65` with the source untouched and
     the symlink still in place. The test covers both commands plus a
     sibling output that must still exit `0`, and fails when the resolution
     of the file itself is dropped.

161. Resolving the path closed the symlink but not the hard link: a second
     name for one inode cannot be told apart by any path, so `revia compile
     link.re real.re`, with `link.re` and `real.re` hard-linked, exited `0`
     and rewrote the shared inode, destroying the source through the other
     name. Path identity is now backed by a device and inode comparison of
     both existing files, so the pair above is refused at exit `65` with
     both names keeping their bytes. The test covers both commands plus a
     control copy that must still exit `0`, and fails when the inode
     comparison is disabled.

162. Refusing a report inside the project compared paths, and a path that
     leaves the project and comes back through a symlinked directory spells
     a different string, so `revia developer-gate project revia.app.main
     <digest> outside/into/report.json`, with `outside/into` a symlink to
     the project, exited `0` and wrote the report into the project it had
     promised to stay out of. Both containment helpers now resolve their
     arguments, down to the nearest existing ancestor, before comparing, so
     that command is refused at exit `65` with the exact envelope and no
     file is written through the link, while a sibling report path still
     exits `0`.

163. A bundle that opened but was not UTF-8 was reported as unreadable, so
     `revia runtime-verify bad.rebundle` exited `66` and named
     `native-runtime-bundle-unreadable`, the same class as a path that does
     not exist: the bytes had been read and rejected, and the caller was
     told to go and look at its path. Reading the bundle now separates the
     open from the decode, so that command is refused at exit `65` with
     `native-runtime-bundle-json-invalid` on stderr and empty stdout, while
     a missing path and a directory still exit `66` and an intact bundle
     still exits `0`. The test covers all four and fails when the decode
     error is folded back into the unreadable class.

164. A source file whose bytes do not decode was reported at the start of
     the file: `revia check late.re`, with the bad byte 28 bytes in, printed
     `"line":1,"column":1` beside `"byte_start":28`, so every undecodable
     file named the same position and a tool could not point an editor at
     the cause. The decoder now derives `line`, `column`, `end_line` and
     `end_column` from the bytes that precede the offending one, using the
     position rule the rest of the diagnostics already share, so that file
     reports `"line":4,"column":10`, a byte-order mark still reports line 1
     column 1, and a bad byte after a three-byte scalar reports one column
     per scalar rather than per byte. The test covers all three files and
     fails when the position is pinned back to the file start.

165. The same collapse WP-163 fixed for `runtime-verify` still held on the
     four other JSON inputs the authority commands read: a pin or receipt
     that opened but was not UTF-8 exited `66` naming an `-unreadable` code,
     so `revia runtime-authority-pin bad.rebundle` and
     `revia runtime-receipt-verify` sent the caller to inspect a path that
     was there and readable. All four now read bytes and decode separately,
     so a damaged pin, receipt or bundle is refused at exit `65` with
     `native-runtime-load-authority-json-invalid` or
     `native-runtime-load-receipt-json-invalid`, the code the same file
     already produced when it was merely malformed, while an absent path
     still exits `66` with its `-unreadable` code. The test asserts both
     halves at each of the four sites and fails when the decode error is
     folded back into the unreadable class.

166. The same collapse reached the project-run pair, the last two JSON
     inputs read as text: `revia project-run-verify bad.json` and the two
     reads inside `revia project-run-receipt-verify` reported a file whose
     bytes do not decode as an unreadable path, exiting `66`, when the bytes
     had been read and rejected. Both commands now separate the open from
     the decode, so a damaged run or receipt is refused at exit `65` with
     `project-manifest-json-invalid`, the code the same file already
     produced when it was merely malformed, while an absent path still
     exits `66` with `native-project-run-unreadable` or
     `native-project-run-receipt-unreadable`. The test asserts both halves
     at all three reads and fails when the decode error is folded back into
     the unreadable class.

167. The replay catalog commands never reached the fix because they read
     their catalog through the shared text-input helper rather than
     `fs::read_to_string`, and that helper returns a source diagnostic in a
     shape of its own. `replay-catalog`, `replay-fault-catalog` and
     `replay-fault-corpus` therefore answered a catalog whose bytes do not
     decode with exit `66` and `input-unreadable`, while the same file merely
     malformed was refused at exit `65` under each command's own
     `-json-invalid` code in a different envelope. A catalog that was read
     and rejected is now a content rejection on all three: exit `65`, the
     same code and envelope as the malformed case, with an absent path left
     alone at exit `66` in the diagnostic shape. The test asserts all three
     commands against bad bytes, malformed bytes and a missing path, so the
     decode failure cannot drift back into the unreadable class without
     turning the suite red.

168. The graph routes answered a source they could not decode with the code
     alone. `canonical`, `translate` and `compile` all pass the bytes through
     `SourceText::from_bytes`, and when that fails they printed
     `{"diagnostics":[{"code":...}]}` with the rest of the diagnostic dropped,
     so a refusal caused by a byte-order mark and a refusal caused by a bad
     byte on line 4 were the same message. `check` had already been taught to
     carry the position; the three graph routes now use the same diagnostic,
     in the same `re.native-graph-result@0.1.0` envelope, so the offending
     byte, its line and its column survive the refusal. The test drives all
     three against a byte-order mark and two of them against a late bad byte,
     which is what tells the positions apart.
169. The project loader verified a module with `std::str::from_utf8` and a
     digest, and nothing else. A byte-order mark is valid UTF-8, so a module
     that began with one passed the digest, entered the graph, and
     `project-check` reported the project as sound, while `project-test` on the
     same directory refused the same bytes with `byte-order-mark-not-allowed`
     and the single-file routes refused the file outright. The loader now
     refuses the mark where it reads the module, so the project gates agree
     with each other and with `check` instead of the strictest one being right
     only by accident of running later.
170. The project loader read `project.json` through `fs::read_to_string`,
     which fails both when the file cannot be opened and when it opens but
     holds bytes that are not text. Both failures arrived as
     `project-manifest-unreadable`, so a manifest truncated at a random offset
     and a manifest deleted outright were the same refusal, and the reader was
     told to check a file that was there the whole time. The read is now split:
     opening the file keeps its own class, and undecodable bytes get
     `project-manifest-invalid-utf8`.
171. A project manifest that opens with a byte-order mark decodes as valid
     UTF-8, so it reached the JSON parser and came back as
     `project-manifest-json-invalid` — the reader was sent to look for a stray
     brace in a file whose JSON was intact. Modules with the same mark already
     got `byte-order-mark-not-allowed` (169); the manifest now gets the same
     name, because the mark is the whole problem.
172. `fs::canonicalize` resolves a path but says nothing about what it
     resolved to, so a regular file handed to `project-check` came back as
     `project-manifest-unreadable` — the manifest was the one thing that was
     fine. The loader now checks that the resolved root is a directory and
     reports `project-root-not-a-directory`.
173. The module loader has refused symlinked modules since the filesystem
     alias work, but `project.json` itself was read without looking at how it
     was reached — a manifest symlinked to a copy outside the project loaded
     and reported a healthy graph. It now refuses with
     `project-manifest-symlink-not-allowed`, the same rule the modules follow.
174. A capability policy that opens with a byte-order mark decodes as valid
     UTF-8, so it reached the JSON parser and came back as
     `native-capability-policy-invalid:not-json` — the reader was told the
     policy was not JSON when the JSON was intact and only the encoding prefix
     was not. Modules (169), the project root (172) and the manifest (171) had
     each already been given a name for that mark; the policy artifact was the
     last text input still folding it into a decode failure. It now reports
     `byte-order-mark-not-allowed`, matching `source.rs`, and the unmarked
     policy still parses, so the rule is narrower rather than stricter.
175. The schema registry is the third artifact read through the same parser,
     and it carried the same blind spot: every JSON failure came back as
     `declared-schema-registry-invalid` with `actual: "json"`, so a registry
     behind a byte-order mark was reported as unreadable JSON. It now reports
     `actual: "byte-order-mark-not-allowed"` while keeping its own error class,
     which is what distinguishes this from 171 and 174: those readers own the
     artifact and can name the mark outright, whereas the registry already has
     a class and needs the reason inside it rather than instead of it.
176. The replay workload catalog reader had the identical blind spot one layer
     out: a catalog opening with a byte-order mark came back as
     `replay-workload-catalog-json-invalid`. The tell is that the plain catalog
     is rejected by the catalog's own rules (`too-few-workloads`), so the JSON
     layer had already accepted the bytes; only the mark made the difference.
     It now reports `byte-order-mark-not-allowed`, and genuinely malformed text
     keeps the JSON code, which the same test pins.
177. The fault catalog was the third reader in this family and carried the
     same defect: `parse_replay_fault_catalog` folded the mark into
     `replay-fault-catalog-json-invalid`. Its plain form reaches
     `too-few-workloads`, which is what made the difference attributable, so
     the mark is now named there too. Malformed text keeps the JSON code.
178. The fault observation corpus reader is the fourth and last of these, and
     the mark reached `native-fault-corpus-json-invalid` there as well. Its
     plain form stops at `schema-or-size-invalid`, so the JSON layer had again
     accepted the bytes. The mark is now named, and malformed text keeps the
     JSON code in the same test.
179. The runtime load authority pin shares the reader shape but is reached
     through `runtime-receipt-verify`, and it files every JSON failure as
     `native-runtime-load-authority-json-invalid`. A pin of `{}` is refused by
     the pin's own field rules, so the JSON layer accepts the bytes; with the
     mark in front the same document was called unreadable JSON. The mark is
     now named, and malformed text keeps the JSON code.
180. The receipt reader behind the same command had the same shape and filed
     its failures as `native-runtime-load-receipt-json-invalid`. A receipt of
     `{}` stops at `native-runtime-load-receipt-fields-invalid`, so the JSON
     layer had accepted the bytes, and the mark reached the JSON code. The mark
     is now named, and malformed text keeps the JSON code. The reader is
     covered directly rather than through the command, which reads a pin first.
181. The VM result the receipt is built from is read by a second parser in the
     same file, and it filed both its UTF-8 and its JSON failures as
     `native-runtime-load-receipt-result-invalid`. A result of `{}` reaches that
     same code, so the JSON layer had accepted the bytes; the mark did not make
     the text undecodable, it only moved the failure. The mark is now named,
     and a result that really is malformed keeps the result code.
182. The project run document is parsed with the shared project JSON parser,
     and the run verifier passed that parser's code straight through. The parser
     is shared with the project manifest, so a run document that opens with a
     byte-order mark was refused as `project-manifest-json-invalid` — one file's
     code on another file, naming a manifest the user never wrote. A run of `{}`
     gets past the JSON layer and stops at `native-project-run-schema-mismatch`,
     which is how the bytes were shown to be acceptable; only the leading mark
     differed. The mark is now named, and malformed text keeps the parser code.
     The Windows lane's `wp277` cleanup now retries its own directory removal,
     which the copied release binary keeps locked for a moment; that lane had
     failed on the retry the test already applied to its read.
183. The execution document had the same problem one reader over. Its verifier
     shares the project JSON parser, so an execution document that opens with a
     byte-order mark was refused as `project-manifest-json-invalid` — a manifest
     code on an execution file. An execution document of `{}` gets past the JSON
     layer and stops on the missing fields (`invalid-project-field`), which is
     how the bytes were shown to be acceptable. The mark is now named there too,
     and text that really is malformed keeps the parser's own code.
184. The execution plan had the same problem again. `parse_project_execution_plan`
     shares the project JSON parser, so a plan that opens with a byte-order mark
     was refused as `project-manifest-json-invalid` — a manifest code on a plan
     file. A plan of `{}` gets past the JSON layer and stops on the missing
     fields (`invalid-project-field`), which is how the bytes were shown to be
     acceptable. The mark is now named there too, and text that really is
     malformed keeps the parser's own code.
185. The project run receipt had it too. Its parser shares the project JSON
     parser and returned that parser's code unchanged, so a receipt that opens
     with a byte-order mark was refused as `project-manifest-json-invalid` — a
     manifest code on a receipt file. A receipt of `{}` gets past the JSON layer
     and stops on the missing fields
     (`native-project-run-receipt-fields-invalid`), which is how the bytes were
     shown to be acceptable. The mark is now named there too, and text that
     really is malformed keeps the parser's own code.
186. So did the comparison catalog. Its reader reports every parse failure as
     `comparison-catalog-json-invalid`, so a catalog that opens with a
     byte-order mark was called malformed JSON although its text is fine. A
     catalog of `{}` gets past the JSON layer and stops on the missing fields
     (`comparison-catalog-required-field-missing`), which is how the bytes were
     shown to be acceptable. The mark is now named there too, and text that
     really is malformed keeps the reader's own code.
187. The experiment kit reader had it as well. It reports every parse failure
     as `experiment-kit-json-invalid`, so a kit that opens with a byte-order
     mark was called malformed JSON although its text is fine. A kit of `{}`
     gets past the JSON layer and stops on the missing fields
     (`experiment-kit-required-field-missing`), which is how the bytes were
     shown to be acceptable. The mark is now named there too, and text that
     really is malformed keeps the reader's own code.

188. The runtime bundle reader too. It reports every parse failure as
     `native-runtime-bundle-json-invalid`, so a bundle that opens with a
     byte-order mark was called malformed JSON although its text is fine. A
     bundle of `{}` gets past the JSON layer and stops on the fields
     (`native-runtime-bundle-fields-invalid`), which is how the bytes were shown
     to be acceptable. The mark is now named ahead of the trailing-newline gate,
     so a marked document is named even without the newline, and text that
     really is malformed keeps the reader's own code.

189. Release evidence records are outcomes. `runtime/rc2.2.1/linux-native-evidence.json`
     and its Windows sibling carry `source_commit`, `source_inventory_digest`,
     `binary_sha256` and `archive_sha256`, which pin bytes to a commit, and none of
     it says how the observation was made, so a reader who was not there can check
     the artifact but not repeat the run behind it. `classifyEvidenceWitness` in
     `src/toolchain/release-evidence-witness.js` answers the only question that can
     be answered honestly about a record in hand: whether it names a witness, and
     which parts of one it is missing. The shipped records name none, and the test
     says so rather than passing by construction. A record that does carry a
     witness must give the `command` that produced it plus the `environment_digest`
     and `raw_log_sha256` of that run; a partial one is refused with every absent
     field listed, so a half-written witness cannot ship green later. The obligation
     is scoped to `measured-native` records: a `pending` target that names no
     witness is not failing, it is making no claim. `docs/compatibility.md` states
     the consequence in both halves of the page: a record without a witness cannot
     support a `requires` sentence. Nothing in the published artifact moves — the
     linux-x64 target stays `measured-native` with the same archive and binary
     digests, and macOS arm64, macOS x86_64, Linux arm64 and Windows arm64 stay
     `pending`.

190. The loader-path sentence had no test behind it. `docs/compatibility.md` shows
     one loader failure from `/lib/x86_64-linux-gnu/libc.so.6`, then says the
     `libc.so.6` path differs by distribution and that a different path does not
     change the conclusion — reasoning about the loader's message format, not an
     observation anyone recorded. `runtime/rc2.2.1/loader-path-probe.json` now
     carries that state as `pending`, with the reason: no host below glibc 2.39 was
     available, and the example was neither reproduced nor re-run. The page says the
     same thing in both halves instead of standing on the example alone, and names
     the record. `classifyLoaderPathProbe` in `src/toolchain/loader-path-probe.js`
     is the gate: a probe counts as measured only with two distinct loader-reported
     paths whose diagnostics agree once the path is masked, so a single path or a
     message that changes with the path cannot be reported as path independence.
     Flipping the record to `measured` moves the obligation onto the page, which
     must then cite the observation it now has; the test fails until it does. No
     measurement is claimed that was not taken, and the published artifact does not
     move.
191. The source-import gate refused a byte-order mark without naming it.

`--check` on an allowlist that opens with a UTF-8 byte-order mark failed with
`source-import-failed`, `stableCode()`'s fallback for any error whose message
is not a code. The mark is not a corrupt document: the bytes are well-formed
UTF-8 and the JSON behind them parses on its own, so the one thing wrong with
the file was the only thing the reader could not say. The same three bytes
made `--refresh` rewrite the allowlist without ever reading it, so the mode
that erased the mark accepted what `--check` rejected.

Both halves are closed by refusing the mark by name, before any parse or
comparison sees the text: `refuseMark` in
[`scripts/build-source-import-manifest.js`](../../scripts/build-source-import-manifest.js)
throws `byte-order-mark-not-allowed`, the code the native readers already
publish for the same defect class, and `--refresh` reads the existing
allowlist through it first, so it leaves a marked file untouched instead of
quietly erasing the defect. Drift keeps `source-import-manifest-drift`, a
genuinely unparseable file still reports `source-import-failed`, and no bytes
are ever stripped.

Six tests in
[`test/source-import-byte-order-mark.test.js`](../../test/source-import-byte-order-mark.test.js)
run the shipped script against a temporary copy of itself, so the
repository's own allowlist is never the fixture: a marked allowlist is named
in `--check` and `--write`, a marked manifest is named rather than reported as
drift, `--refresh` refuses and leaves the bytes intact, and the two older
codes still fire. Each guard was falsified by mutation — removing the
throw turned three tests red, removing the `--refresh` read turned exactly the
one test named for it red — and the guide sentence in
[`AGENTS.md`](../../AGENTS.md) fails its own test when narrowed to one mode.
192. The source-import gate called a stale allowlist entry "failed".
`buildManifest()` read each listed path with `lstat()` and then asked whether it
was a file; when the path was simply not there, `lstat()` threw `ENOENT` and
`stableCode()` fell back to its unnamed `source-import-failed`, the same string
a genuinely unparseable document reports. An operator who deleted a file saw
"failed", not "you listed a file that is gone". The read now catches `ENOENT`
and names `source-import-file-missing`, so the three refusals stay distinct: a
path that is not in the tree (`source-import-file-missing`, repaired by
`--refresh`), a path that is there but is a directory or a symbolic link
(`source-import-file-invalid`, repaired by putting the file back), and a
document that cannot be parsed (`source-import-failed`, repaired by hand).
`--check` and `--write` both report the new code and write nothing, and the
directory and symbolic-link rows keep the code they already had, so the new
branch narrows the fallback without swallowing either neighbour.
[`test/source-import-file-missing.test.js`](../../test/source-import-file-missing.test.js)
runs the shipped builder from a copied root with a sorted allowlist naming both
`note.txt` and an absent `gone.txt`: `--check` and `--write` exit 1 with
`source-import-file-missing` and empty stdout; a directory and a symbolic link
at listed paths still exit 1 with `source-import-file-invalid`; an edited file
behind an unchanged manifest still reports `source-import-manifest-drift`; and
the guide sentence in [`AGENTS.md`](../../AGENTS.md) has to name both codes and
what each repair is. Each guard was falsified by mutation — restoring the bare
`lstat()` turned the missing-path test red and nothing else, and the guide
sentence fails its own test when narrowed to "a path the allowlist lists". The
`--refresh` mode is deliberately not asserted here: it regenerates the
allowlist from the tree and never reads the stale entry through
`buildManifest()`, so `source-import-file-missing` is unreachable from that
mode and the missing-path row above covers the two modes that can report it.


193. A refresh rewrote every line of the allowlist to admit one file.
`--refresh` rendered the whole list through `canonicalJson()`, which sorts the
keys and prints one line, while the checked-in
[`SOURCE_IMPORT_FILES.json`](../../SOURCE_IMPORT_FILES.json) keeps one path per
line. Running the documented repair therefore turned a one-entry admission into
a 709-line rewrite: the diff showed every path and the admission itself was the
one thing a reviewer could not find. The layout now lives in a single exported
function, `renderAllowlist()`, in
[`scripts/source-import-selection.mjs`](../../scripts/source-import-selection.mjs),
and both the checked-in file and `--refresh` render through it, so the two
cannot drift into different shapes again. The order is still `compareUtf8`, the
order `--check` reads, and the schema string is exported beside it so the
writer and the reader cannot disagree about the name either. A measured
`--refresh` on the repository now rewrites one line, not 709:
[`test/source-import-allowlist-layout.test.js`](../../test/source-import-allowlist-layout.test.js)
re-renders the committed list from its own paths and requires the result to be
byte-identical, admits one path between two others and requires the diff to be
exactly one added entry, and requires the builder to write through
`renderAllowlist()` rather than rebuild the string itself. Rendering the list on
one line turned the first two tests red while the wiring test stayed green;
bypassing the function in the builder turned only the wiring test red; narrowing
the guide sentence in [`AGENTS.md`](../../AGENTS.md) turned only the guide test
red. The neighbouring source-import tests — byte-order mark, missing path, and
selection equality — stay green.

194. A published path that disappeared reported the unnamed failure. The
selection publishes five source roots plus an explicit list of files and
directories; every explicit entry is resolved with `lstat`, and a `--refresh`
against a tree that lost one of those files threw a raw `ENOENT`. `stableCode()`
only keeps the message when it matches `^[a-z0-9-]+$`, so an `ENOENT` carrying a
space and an absolute path collapsed to `source-import-failed` — the same word
an unparseable document reports. An operator who deleted `AGENTS.md` saw
"failed", not "you lost a file the build must publish". The selection now
catches `ENOENT` and names `source-import-explicit-path-missing`, which is a
third repair from the two the gate already named: a stale allowlist is fixed by
`--refresh` and a file that is there but is a directory or a symbolic link is
fixed by putting the file back, while a lost explicit path is fixed only by
restoring the file, because a refresh cannot select what is not in the tree.
[`test/source-import-explicit-path-missing.test.js`](../../test/source-import-explicit-path-missing.test.js)
reads the explicit list out of the selection rather than keeping a second copy,
builds a root with every published path except one, and requires `--refresh` to
exit 1 with `source-import-explicit-path-missing` and empty stdout; the same
root with the path present refreshes to exactly that list, sorted the way the
selection sorts. Removing the catch turned the first test red while the
second stayed green; rethrowing the raw error instead of naming it turned only
the first red, with `source-import-failed` back in place of the name. The
neighbouring source-import tests — byte-order mark, missing allowlist path,
allowlist layout, and selection equality — stay green, and the guide sentence
in [`AGENTS.md`](../../AGENTS.md) has to name the third code and say that no
refresh repairs it.
195. A published source root that disappeared reported the unnamed failure,
and the previous paragraph said the opposite. The selection publishes five
source roots — `doc`, `native`, `src`, `test`, `test-support` — and none of
them is listed anywhere, so a tree missing one has no stale entry to find.
`walk` called `readdir` on the root and let the raw `ENOENT` out, which
`stableCode()` dropped to `source-import-failed` for the same reason as the
explicit path in 194: the message carries a space and an absolute path. A
`--refresh` in a tree without `native/` therefore reported that something
failed and named neither the root nor the repair, while 194's own paragraph
claimed a missing root read as an empty directory — a claim written from
reading the loop instead of running it, and wrong as soon as it was run. The
selection now catches `ENOENT` around each root walk and reports
`source-import-source-root-missing`, which is a fourth repair distinct from
the three the gate already named: it is the one case no `--refresh` can fix
and no allowlist can record, because the missing thing is never listed. The
catch is narrowed to `ENOENT` and sits at the root loop rather than inside
`walk`, so a fault found while descending keeps its own name and a directory
that disappears mid-walk is not reported as a root that was never there.
[`test/source-import-source-root-missing.test.js`](../../test/source-import-source-root-missing.test.js)
builds a root with every published path present, removes `native/`, and
requires `--refresh` to exit 1 with `source-import-source-root-missing` and
empty stdout; a second test puts a symbolic link inside `doc/` and requires
the refusal to stay `source-import-symlink`, so a catch that swallowed every
error would be red. Removing the catch turned the first test red with
`source-import-failed` back; rethrowing the raw error instead of naming it did
the same; replacing the narrowed catch with an unconditional one turned only
the second test red. Its fixtures moved to
[`test-support/source-import-fixture.js`](../../test-support/source-import-fixture.js)
so the two tests that build a temporary root share one copy, and the
`source-import-explicit-path-missing` tests stay green on that shared fixture.

196. Naming the manifest a `--check` could not find. `--refresh` writes both
documents, and `--check` compares them, but only the allowlist was ever
resolved with a reader that names its absence: `SOURCE_IMPORT_MANIFEST.json`
went through a bare `readFile`, so a tree holding a fresh allowlist and no
manifest — the first run after a checkout that skipped it, or a clone where
the file was deleted — threw a raw `ENOENT` carrying an absolute path, and
`stableCode()` dropped that to `source-import-failed`, the same word a
document it cannot parse reports. Both repairs are written down and neither is
that word: a missing manifest is a file to write, a stale one is a file to
regenerate. A probe of the shipped gate put both cases in front of it — with
the manifest deleted, `--check` exited 1 with `source-import-failed` on stderr
and nothing on stdout, exactly as it does for a manifest that is not JSON at
all. The read in `--check` now catches `ENOENT` and reports
`source-import-manifest-missing`, a fifth name alongside the four the gate
already gave. `--refresh` was never affected: it does not read the manifest,
so it writes the file the check missed, which is what makes the two codes
different repairs rather than two spellings of one. The catch is narrowed to
`ENOENT` and sits on the comparison read rather than around the parse, so a
manifest that is present but unreadable — a directory at the path, a file the
process cannot open — keeps its own failure instead of being reported as
absent, and a manifest that is present and differs is still
`source-import-manifest-drift`. The three tests in
[`test/source-import-manifest-missing.test.js`](../../test/source-import-manifest-missing.test.js)
pin all of it: delete the manifest and `--check` exits 1 with the new code and
empty stdout; edit a published file after a refresh and it exits 1 with
`source-import-manifest-drift`; put a directory at the manifest path and it
exits 1 with `source-import-failed`. All three mutations turned tests red —
rethrowing the raw error restored `source-import-failed`, widening the catch
to swallow every error relabelled the unreadable case as missing, and
removing the catch did the same — and each restored file re-greened at 3/3.
The fixtures come from the shared
[`test-support/source-import-fixture.js`](../../test-support/source-import-fixture.js),
whose `run` now takes the mode so a test can drive `--check` as well as
`--refresh`.

197. Naming the allowlist a read could not find. The fix in the previous
package gave the manifest a name for its absence, and the same probe showed
the other document in the same state reported the unnamed failure: delete
`SOURCE_IMPORT_FILES.json` and `--check` exits 1 with `source-import-failed`
on stderr and nothing on stdout, while `--write` does the same. The list was
opened with a bare `readFile` inside `readAllowlist()`, so an absent one threw
a raw `ENOENT` carrying an absolute path, and `stableCode()` dropped that to
the same word a document it cannot parse reports. Every path the manifest
hashes comes out of that list, so a tree without one has nothing to compare
and nothing to write from — a state the operator meets right after a checkout
that skipped it. `--refresh` is the mode that writes the list, so for it an
absent one is the empty case it exists to fix: the probe confirmed it already
exits 0 there and writes a complete manifest, and only the two modes that read
the list were misreporting. The read now catches `ENOENT` and reports
`source-import-allowlist-missing`, a sixth name alongside the five the gate
already gave. The catch is narrowed to `ENOENT` and wraps only the read, so a
directory at the path, or a file the process cannot open, keeps its own
failure instead of being reported as absent — the operator would otherwise
rewrite a list that is already there. The three tests in
[`test/source-import-allowlist-missing.test.js`](../../test/source-import-allowlist-missing.test.js)
pin all of it: delete the list and both reading modes exit 1 with the new code
and empty stdout; `--refresh` still exits 0 and writes a manifest; put a
directory at the path and the read keeps `source-import-failed`. All three
mutations turned tests red — rethrowing the raw error restored
`source-import-failed`, widening the catch to swallow every error relabelled
the unreadable case as missing, and removing the catch did the same — and each
restored file re-greened at 3/3.

198. Naming a manifest the write could not land. The two packages before this
one named what a read could not find, and the probe that fixed them turned up
the opposite side: with a directory sitting on `SOURCE_IMPORT_MANIFEST.json`,
`--refresh` and `--write` both exit 1 with nothing on stdout and
`source-import-failed` on stderr. The write was a bare `await writeFile`, so
the `EISDIR` it threw carried an absolute path and `stableCode()` dropped that
to the same word every unlisted failure reports. Nothing in it says the file
the gate just computed cannot be put on disk, which is the one thing those
modes do after the bytes are built. The write now catches and reports
`source-import-manifest-unwritable`, a seventh name. Unlike the reads, every
failure here is that same fault: the bytes are in hand before the write
starts, so a failure means the path will not take them, and there is no third
case to keep separate. `--check` is deliberately outside the guard — it never
writes, so a directory at the manifest path there is the unreadable case the
previous package already names, and reporting it as unwritable would send the
operator to change permissions on something whose real fault is that it cannot
be read. The two tests in
[`test/source-import-manifest-unwritable.test.js`](../../test/source-import-manifest-unwritable.test.js)
pin the pair: with a directory on the path, both writing modes exit 1 with the
new code and empty stdout, while `--check` still exits 1 with
`source-import-failed`. Both mutations turned tests red — removing the catch
put the writing modes back on the unnamed failure, and widening it to the
check-branch read relabelled the unreadable case as unwritable — and each
restored file re-greened at 2/2.

199. Naming an allowlist the refresh could not write. The manifest got its
write name in the package before this one; the allowlist did not, and the
probe showed why it is a different fault rather than the same one repeated.
With a directory sitting on `SOURCE_IMPORT_FILES.json` all three modes exit 1
with `source-import-failed`, but only `--refresh` writes the list, so only it
is being stopped from doing the one thing the operator asked for. Guarding
just `writeFile` was not enough, and the first green run proved it: the refresh
refuses a marked list by reading it before it writes, so the read hit `EISDIR`
first and the write guard never ran. The read now tolerates exactly that case
— a path holding something other than a file cannot carry a mark, so there is
nothing to refuse and the write below reports the fault — while every other
error still propagates, which is what keeps a marked list refused with
`byte-order-mark-not-allowed` instead of quietly rewritten. The three tests in
[`test/source-import-allowlist-unwritable.test.js`](../../test/source-import-allowlist-unwritable.test.js)
pin that spread: `--refresh` on a directory exits 1 with the new code, the
reading modes keep the unreadable case they already had, and a marked list is
still refused before any write. Three mutations turned tests red — dropping
the write guard, dropping the tolerance, and widening it to swallow every
error — the last one caught only because the marked-list case was added after
it survived, and each restored file re-greened at 3/3.

200. Naming a link where the manifest should be. The previous two packages
named a manifest the gate could not read or write; a symbolic link is a third
fault, and it is the quietest of the three. With a link on
`SOURCE_IMPORT_MANIFEST.json`, `--check` reports drift — there are bytes, they
differ — and `--write` exits 0 printing the digest it computed, while the file
Git tracks is still the link and the bytes landed on whatever the link pointed
at, so a broken release is reported as a clean one. A dangling link is worse
still: reading follows it, so it is indistinguishable from an absent manifest
and the gate reports `source-import-manifest-missing` for a path that is
occupied. Every mode now stats the path before it compares or replaces it, so
a link is `source-import-manifest-symlink` regardless of mode, while `ENOENT`
still falls through to the missing case each mode already owns. The two tests
in [`test/source-import-manifest-symlink.test.js`](../../test/source-import-manifest-symlink.test.js)
pin both: a link with a target is named in all three modes, and a link with
none is not read as an absent manifest. Two mutations turned tests red —
removing the check, and replacing it with one that never reports a link —
each restored file re-greening at 2/2.

201. The same hole on the allowlist. The manifest was the file the earlier
packages took apart; the allowlist that seeds it had the same one, and the
mode that writes it was the one that hid it. With a link on
`SOURCE_IMPORT_FILES.json`, `--refresh` follows the link, writes the list
somewhere outside the tree and exits 0 with a digest, while the tracked file
stays a link; the reading modes collapse the same fault into the unnamed
`source-import-failed`, because neither the missing case nor the marked-list
case describes a path that is occupied by a link. Both are now
`source-import-allowlist-symlink`, decided before any mode reads or rewrites
the list, so a dangling link is no longer mistaken for the absent list that
`--refresh` exists to write. `ENOENT` still falls through to the missing case,
which keeps the repair that mode performs. The two tests in
[`test/source-import-allowlist-symlink.test.js`](../../test/source-import-allowlist-symlink.test.js)
pin a link with a target across all three modes and a dangling one on
`--refresh`. Two mutations turned them red — removing the check, and replacing
it with one that never reports a link — each restored file re-greening at 2/2.

202. The list that could not be read at all. The allowlist names are about
what is in the list — a bad schema, an unsorted one, a stale entry — and one
case sits before any of them: a path that holds a directory where the list
belongs. Nothing can be read from it, so no content name applies, and the raw
`EISDIR` carried an absolute path that `stableCode()` dropped to the unnamed
`source-import-failed` in `--check` and `--write`, while `--refresh` already
called the same obstacle `source-import-allowlist-unwritable`. It is now
`source-import-allowlist-unreadable` in the reading modes. The absent list is
untouched: it is still `source-import-allowlist-missing`, because that is the
state `--refresh` exists to fix, and folding it into a fault would hide the
repair. The two tests in
[`test/source-import-allowlist-unreadable.test.js`](../../test/source-import-allowlist-unreadable.test.js)
pin both, and two older tests that had pinned the unnamed failure for this
same obstacle were updated to the new name — one in
[`test/source-import-allowlist-missing.test.js`](../../test/source-import-allowlist-missing.test.js),
whose point is that the reading modes must not call it missing, and one in
[`test/source-import-allowlist-unwritable.test.js`](../../test/source-import-allowlist-unwritable.test.js),
whose point is that they must not call it unwritable; both points stand, only
the string they compare moved. Two mutations turned all three files red —
reverting to the bare error, and folding the unreadable case into the missing
one — each restored file re-greening at 3/3, 3/3 and 2/2.

203. The same hole on the manifest in the mode that only compares it. WP-202
named the allowlist that could not be read; the manifest had the mirror case,
and `--check` was the mode that kept it unnamed. With a directory sitting on
`SOURCE_IMPORT_MANIFEST.json` and a populated allowlist behind it, `--write`
and `--refresh` already said `source-import-manifest-unwritable`, because the
write cannot land; `--check` never writes, so it reads, and the raw `EISDIR`
carried an absolute path that `stableCode()` dropped to
`source-import-failed`. It is now `source-import-manifest-unreadable` there.
The absent manifest is untouched and still `source-import-manifest-missing`:
`--refresh` writes it, so folding the two would send an operator to delete a
path that is already gone. The two tests in
[`test/source-import-manifest-unreadable.test.js`](../../test/source-import-manifest-unreadable.test.js)
pin both, and the two older tests that had pinned the unnamed failure for this
same obstacle now compare the new name — one in
[`test/source-import-manifest-missing.test.js`](../../test/source-import-manifest-missing.test.js),
whose point is that the reading mode must not call it missing, and one in
[`test/source-import-manifest-unwritable.test.js`](../../test/source-import-manifest-unwritable.test.js),
whose point is that a directory here is not drift; both points stand. Two
mutations turned all three files red — reverting to the bare error, and
folding the unreadable case into the missing one — each restored file
re-greening at 2/2, 3/3 and 2/2.

204. Seven cases measured a binary they never ran. The four files that read
`native/target/release/revia` asked `existsSync` and returned early, and Node
counts a case that returned as a pass, so the receipt claimed seven documented
claims on checkouts that built nothing — the hosted Node lane among them, since
its job runs no cargo step. `test/release-binary-state.js` answers absent, stale
or fresh over the `.rs` and `.toml` files under `native/` minus `target/`, and
the seven sites skip with a reason that names the file, which keeps each case
inside `<!-- tests N -->` while saying it was not measured. The mutation that
proves the measurement landed: 66 to 65 in `read_byte_input` turned
`docs-diagnostics` red at 8 pass, 1 fail, and the restored source re-greened it
at 9/9. See WP-232.

205. The gate that says "not measured" still never measured. WP-232 made the
seven skip instead of pass, and the hosted artifact proved it: 13 skips on
`812f1b8`, seven of them naming
`native/target/release/revia is not built in this checkout`, because the `node`
job of `Source and release validation` runs no cargo step. The job now builds
`cargo build --workspace --release --offline` in `native/` after the
source-import gate and before the suite, so the seven run on the runner. The
build is duplicated across jobs on purpose: an artifact built by the native job
can be older than the tree this job checked out, and the guard compares mtimes
against the sources rather than asking a job which built what. Two mutations
pin the step and its order inside the job — deleting it and moving the suite
above it each turned
[`test/tracked-test-runner.test.js`](../../test/tracked-test-runner.test.js)
red at 24 pass, 1 fail. On `cb7b461` both matrix artifacts carry 1,270 cases
with 6 skips, and all seven documented-claim cases carry a duration instead of
`<skipped/>`. See WP-233.


206. The guard that compares a pinned file with what the commit holds sees
one commit. WP-230 asked `git ls-tree -r HEAD` and `git hash-object` for the
manifest's own paths, so a commit that shipped a drifted file together with the
manifest that absorbed it is self-consistent and the case stayed green. Walking
`git log --raw --no-abbrev` over all 454 commits, reading each commit's own
`SOURCE_IMPORT_MANIFEST.json` with `git cat-file --batch`, and comparing the
post-image blob of every published path against the pin that commit carried
found **13 path/commit pairs across 7 commits**; the tip is clean. The walk is
now a case over 1,432 checks with those 13 rows pinned in both directions, and
the `node` job checks out `fetch-depth: 0` because a depth-1 checkout makes it
skip. See WP-234.

207. A fixture asked the developer's Git configuration to approve its commit.
[`test/tracked-test-runner.test.js`](../../test/tracked-test-runner.test.js)
builds a temporary repository to prove the runner refuses a green child run
whose population differs from the intent, and the commit that seeds it carried
`-c user.name` and `-c user.email` and nothing else. Everything else in the
developer's configuration still applied, so a global `commit-msg` hook that
refuses reserved domains — this machine's does, under
`core.hooksPath=~/.dsh/git-hooks` — rejected the fixture's own placeholder
address and the case went red on a clean tree:

    commit-msg: 拒绝 作者 邮箱 <revia-test@example.invalid>

The file reported **26 tests, 25 passing, 1 failing**, and the red case was the
fixture rather than the behaviour it measures. The same file with
`core.hooksPath=/dev/null` in the environment gave **26 of 26**, which is what
separated the hook from the tree: a suite that is red only because of how the
machine that ran it is configured says nothing about the code. The fixture now
pins its own answer: an empty `no-hooks` directory is built inside its temporary
root and passed as `-c core.hooksPath=…`, so no hook can fire and no policy is
relaxed anywhere else — the global hook stays in force for every real commit,
which is the point of not fixing this in the environment. `-c
commit.gpgsign=false` sits beside it and is **defensive rather than measured**:
`commit.gpgsign` is unset on this machine, so nothing here proves that line
necessary, and it is pinned because a fixture that a key prompt can stall fails
for the same reason as one a hook can refuse. With the host's configuration
untouched the file is back to **26 of 26**. Editing a published file also moved
its manifest pin, and the red
[`test/public-source-transition.test.js`](../../test/public-source-transition.test.js)
— 31,933 bytes against a pinned 31,345 — is that guard working, with
`npm run source:manifest:write` as the repair rather than a hand edit. See
WP-235.

208. A result document added a member and kept claiming the schema that does not
have it. `re.native-host-execution-result@0.1.0` pins a flat shape, and
`--print-values` printed `invocation_values` inside that same envelope, so the
opt-in output asserted a version whose reader is entitled to the other shape —
the defect `re.native-project-run@0.2.0` had already repaired on the project
path. Measured on the rebuilt binary, all three emitters now split: `execute`,
`run` and `runtime-run` print `@0.1.0` without the flag and `@0.2.0` with it,
and the flag-off bytes are unchanged. Removing the member and putting the name
back restores the default document byte-for-byte, which is what makes
"additive" a measurement rather than an intention. See WP-236.


### WP-236 — Name the schema that declares the member

`result-value-interface.md` §4 item 1 asked for a one-shot envelope, and the
answer already existed under a different name: the host result document carried
the member and not the version. This is the smaller repair, and it is the one
[`re.native-project-run@0.2.0`](../../native/revia-core/src/project_runtime.rs)
established — the newer schema is the older one plus exactly one declared
member, and the member and the version are one invariant rather than two
independent decisions.

**Counterexample.** `revia execute --print-values program.re sha256:0…0` printed
`"schema":"re.native-host-execution-result@0.1.0"` beside
`"invocation_values":[{"type":"text.utf8","value":"hello-value\n"}]`. A reader
that validates against `@0.1.0` — including this repository's own strict
verifiers — is entitled to a document without that member, so the opt-in path
was emitting a false claim about itself.

**Change.** `native/revia-cli/src/main.rs` carries
`HOST_RESULT_SCHEMA: &str = "re.native-host-execution-result@0.1.0"` and
`HOST_RESULT_SCHEMA_VALUED: &str = "re.native-host-execution-result@0.2.0"` side
by side, and `host_vm_result_bytes` returns the schema name together with the
member bytes: `Some(values)` yields the valued name and the member, `None` yields
the flat name and nothing. The hardcoded `quote("…@0.1.0")` is now `quote(schema)`,
so the two cannot drift apart again.

**Blast radius, enumerated before the edit.** Exactly two callers — the
runtime-bundle path at `:1703`, whose output feeds `build_runtime_load_receipt`,
and `print_host_vm_result` at `:8663` — and no one-shot `execute-verify` /
`run-verify` / `runtime-run-verify` subcommand exists to depend on the old name.
Two strict verifiers parse a fixed field whitelist and require `@0.1.0`
(`native-capability-comparison-runtime-result-invalid`,
`native-runtime-bundle-comparison-runtime-result-invalid`), and both gate child
processes that never receive `--print-values`, so neither can see the new name.
`extract_vm_result_facts` in
[`runtime_receipt.rs`](../../native/revia-core/src/runtime_receipt.rs) reads
`receipt_digest`, `graph_revision`, `artifact_digest` and `input_digest` and
never checks the schema string, so the authority receipt is unaffected: only
`result_digest` moves, and verification rebuilds it from the same bytes.
`print_host_executor_error` still prints `@0.1.0`, correctly, because a stderr
error envelope carries no values.

**Test.** [`wp4_result_value_cli.rs`](../../native/revia-cli/tests/wp4_result_value_cli.rs)
pins both names; [`wp359_run_value_evidence_cli.rs`](../../native/revia-cli/tests/wp359_run_value_evidence_cli.rs)
pins the valued one on the `run` path;
[`wp361_runtime_run_value_evidence_cli.rs`](../../native/revia-cli/tests/wp361_runtime_run_value_evidence_cli.rs)
pins it on the replayed bundle and states the two-part restore that keeps
`execute --print-values` and `runtime-run --print-values` byte-equal. The whole
`revia-cli` package is **97 suites, 0 failures**.

**Measured, on the rebuilt binary.** `execute` and `run` and `runtime-run` each
print `@0.1.0` without the flag and `@0.2.0` with it; `compile` still emits
`re.native-compile-result@0.1.0`. A `@0.1.0` document and its `@0.2.0`
counterpart differ by the member and the name and by nothing else.

**Not claimed.** This closes the version-consistency half of the interface
question only. §4 items 2 and 3 remain open — a non-`result` return and a
`number.i64` from `clock.monotonic_nanos` still silently take the `ok` branch,
and the `native-vm-capability-failed` collapse still makes `invocation_values`
unreachable inside the VM — because both are design decisions rather than
ready-made patches, and item 4 is a scope limit rather than work.


### WP-235 — Keep a developer's Git policy out of a fixture

[`test/tracked-test-runner.test.js`](../../test/tracked-test-runner.test.js)
seeds a temporary repository so it can run the real runner against a real
population. `git init` and `git add` carry no identity, so the commit that
follows has to supply one, and it supplied exactly two values:

    execFileSync('git', [
      '-c', 'user.name=Revia Test',
      '-c', 'user.email=revia-test@example.invalid',
      'commit', '--quiet', '-m', 'population fixture',
    ], { cwd: root })

Two `-c` flags with the right names read like a complete answer to "make this
commit reproducible", and they are not: they set the two keys the commit cannot
be made without, and every other key still comes from the machine. A
`commit-msg` hook is the one that bit here. `revia-test@example.invalid` is a
reserved domain chosen precisely because it can never receive mail, and a hook
that refuses such addresses — a reasonable local policy for a public repository
— rejects it. The failure the runner then prints names the hook and the address,
so the case is legible from the log; what is not legible is that it is about the
machine, and a contributor whose configuration differs from CI's sees a red
suite on a tree they never touched.

The repair keeps the hook: the fixture makes an empty `no-hooks` directory under
its own `mkdtempSync` root and passes it as `-c core.hooksPath=<dir>`. Git finds
no executable in an empty directory and runs the commit, and because this is
argv on the one invocation rather than a configuration or an environment
variable, the developer's hook still runs for every commit they make by hand.
`-c commit.gpgsign=false` is set beside it against the same class of fault —
`commit.gpgsign=true` without an agent that can answer would leave the fixture
waiting on a prompt it can never satisfy — and unlike the hook it is not
measured here, because `commit.gpgsign` is unset on the machine that found this.

The measurement is a before-and-after on one file with one environment. Before,
with the host's `core.hooksPath` in force: **26 tests, 25 passing, 1 failing**,
the red being "CLI refuses a green child run when discovered population differs
from intent". With `core.hooksPath=/dev/null` exported for the run: **26 of 26**,
which isolates the cause. After, with the host's configuration untouched and the
neutralisation carried in the fixture's argv: **26 of 26**. The change is one
call site and three argv elements, and the other 25 cases in the file never
reached the commit that failed.

Nothing else moved. This file is published, so its bytes are pinned by
[`SOURCE_IMPORT_MANIFEST.json`](../../SOURCE_IMPORT_MANIFEST.json), and the
pin is compared rather than trusted:
[`test/public-source-transition.test.js`](../../test/public-source-transition.test.js)
went red at **31,933 bytes against 31,345** and
`npm run source:manifest:write` rewrote the one entry, after which `--check`
reports `manifest_transition: unchanged` over 745 files. That red is the guard
behaving, not a second defect: a tracked edit without a manifest refresh is
exactly what it exists to catch.


[`test/public-source-transition.test.js`](../../test/public-source-transition.test.js)
compares the manifest with the tree the commit holds, and a commit is free to
disagree with itself in a way no single-commit check can see: ship the edited
file and the manifest that absorbed it in one commit, and the pin matches the
blob. WP-230's case reads `HEAD`, so it answered a question about one commit and
was read as an answer about the file.

The case now walks the history. It runs `git log --raw --no-renames --no-abbrev
--format=C %H HEAD`, and for each `C ` header reads that commit's own manifest
out of the object database with one `git cat-file --batch` over
`<commit>:SOURCE_IMPORT_MANIFEST.json`. Every raw record's post-image blob —
field four of `--raw`, which is the after-image and not the before-image — is
compared with the digest that commit's manifest pins for the same path. The two
errors that direction cost: reading field two compares the *previous* blob and
turns 13 disagreements into 697 of 708 checks, and abbreviated blob ids make
`cat-file` miss, which is why `--no-abbrev` is not optional.

What it found is real history rather than a hypothetical. Over 1,432 checks, 13
path/commit pairs across 7 commits publish bytes their own manifest pins to a
different digest; the tip is clean. They are pinned in the test oldest-first,
with the commit, the path, the pinned digest and the observed digest, and
asserted in **both** directions: a repaired row fails the case as a stale
expectation, and an unnoticed new one fails it as an unknown pair. The failure
message says to rebuild the manifest in the violating commit
(`npm run source:manifest:write`) rather than to add a row, because a row is a
record and not a repair.

The walk needs history, and the hosted checkout is depth 1, so the `node` job in
[`../../.github/workflows/validate.yml`](../../.github/workflows/validate.yml)
now asks for `fetch-depth: 0`. That flag and the case are one claim in two
places, so
[`test/tracked-test-runner.test.js`](../../test/tracked-test-runner.test.js)
asserts the pair: the flag is present inside the `node` job between its checkout
and its suite step, and the history case really does read
`--is-shallow-repository`. A workflow that buys history nothing reads, and a case
that skips in the only lane that runs it, are both green for no reason.

Both halves are proven rather than argued. In a fresh HTTPS clone of
`origin`, a synthetic commit carrying one stale manifest pin turned the case red
at 17 pass, 1 fail, naming the commit, the path, the pinned digest and the
observed one; the clean tree is 18/18 in 2.87 s. Deleting `fetch-depth: 0` from
the workflow turned
`the Node job checks out the history the suite walks` red with `the Node job
checks out one commit, so the history case skips there instead of walking` at 25
pass, 1 fail, and restoring the line re-greened it at 26/26. A shallow clone
skips the history case with a reason naming the shallow clone, so the case
reports that it did not measure instead of a green it never earned.

The parenthetical that this closes: `SOURCE_IMPORT_MANIFEST.json` exists in only
357 of the 454 commits, so the walk skips commits that carry no manifest at all.
That is the manifest being younger than the repository, not a commit disagreeing
with itself, and the pinned set is exactly the commits that had one to disagree
with. Full local suite with this in the tree: 166 files, 1,272 cases, 1 skip (the
Linux-only non-UTF-8 filename case), 0 failures.


### WP-233 — Build the release binary before the Node suite measures it

The `node` job of `Source and release validation` runs the Node conformance
suite, and seven of the cases in that suite measure a documented page against
what `native/target/release/revia` prints. After WP-232 those seven skip with a
reason naming the binary when it is absent or older than the sources it claims
to describe — which is honest, and on the runner it was the whole story: the job
never built a binary, so the seven skipped on every hosted run and a green Node
lane said nothing about whether the CLI still prints what the docs claim. Issue
#43 was closed on the strength of the receipt saying "not measured"; nothing yet
made the answer be "measured".

The job now runs

    cargo build --workspace --release --offline

in `native/`, between the source-import gate and
`node ./scripts/run-tracked-tests.js`. The order matters twice: after the gate,
because the gate compares a tree and `native/target/` is already ignored so the
build cannot make the tree dirty; before the suite, because the suite is what
reads the result.

The native job builds the same workspace, and this job builds it again rather
than downloading that artifact. That is deliberate and it costs a second release
build per push. An artifact produced by another job is bound to a different
checkout, and the guard's question is whether the binary is newer than the
sources in *this* tree — a job that asks a workflow artifact "did you build
this commit" is asking a question the guard cannot hear. Duplicating the build
keeps the guard's question answerable with a stat, which is the only thing it
knows how to read.

What the step cannot fix is what it reads. The guard compares mtimes against the
newest `.rs` and `.toml` under `native/`, so a file whose bytes changed while its
timestamp was set backwards still counts as fresh, and the seven then measure a
binary built from other source. Nothing in the tree can make an mtime tell the
truth; a binary that carried a digest of the sources it was built from would
answer that, and no such digest is published today.

[`test/tracked-test-runner.test.js`](../../test/tracked-test-runner.test.js)
pins the step by name, pins `working-directory: native`, and asserts the build
precedes the suite inside the `node` job rather than anywhere in the file. The
failure mode is proven rather than argued: deleting the step turned
`the Node job builds the release binary before the documented claims measure it`
red with `the node job never builds native/target/release/revia`, and moving the
suite above the build turned the same case red with `the node job runs the suite
before building the binary those claims read`; both times 24 pass, 1 fail, and
restoring the file re-greened it at 25/25.

[`docs/test-population-evidence.md`](../../docs/test-population-evidence.md)
gained the paragraph that was missing from it: `intended` and `executed` count
test **files**, not cases, so `t.skip()` leaves both numbers where they were and
the skip count is the only column that says what measured. On `cb7b461` the two
matrix artifacts agree — 166 files, 1,270 `<testcase>` elements, 6 skipped, 0
failures — against 13 skipped on `812f1b8`.


### WP-232 — Ask the release binary's age before measuring it

Seven cases in four files measure `native/target/release/revia`, and each one
decided whether to measure it by asking whether the file exists:
[`test/docs-diagnostics.test.js`](../../test/docs-diagnostics.test.js) twice
(`result.error?.code === 'ENOENT'` once, `spawnSync(...).error?.code === 'ENOENT'`
once), [`test/docs-commands.test.js`](../../test/docs-commands.test.js) and
[`test/project-template.test.js`](../../test/project-template.test.js) with
`existsSync`, and [`test/release-compatibility-table.test.js`](../../test/release-compatibility-table.test.js)
three times through the `--help` probe. They are issue #43, and the fault is not
that the guard is wrong about an absent file: it is that Node reports a case
which returned early exactly as it reports one which measured and agreed, so the
receipt counted seven documented claims as measured on every checkout that had
never built the workspace — including the hosted Node lanes, whose job runs no
cargo step at all.

A file can also be there and useless. `native/target/release/revia` older than
the newest source it claims to describe answers for source it was not built
from, and the guard accepted it: measured at `6109b10`, a one-line edit to
`read_byte_input` that moved its unreadable-input exit from 66 to 65 left the
four files at 9 pass, 0 fail until the release was rebuilt, and only then did
`the diagnostics page documents the object an unreadable native input prints`
turn red.

[`test/release-binary-state.js`](../../test/release-binary-state.js) answers
`absent`, `stale` or `fresh`, and `releaseBinarySkipReason` names the file in a
sentence the report carries. The watched set is every `.rs` and `.toml` under
`native/` except the build's own `target/`, because the build writes `.toml`
files under `native/target/release/build/` with the artifact's own timestamp and
would otherwise make a fresh binary look stale — a synthetic-tree case pins that
in [`test/release-binary-state.test.js`](../../test/release-binary-state.test.js),
which covers the three answers, the directory-where-a-binary-belongs case, and
the mechanism: a probe that skips reaches the JUnit report as `<skipped>` and
stays inside `<!-- tests N -->`, so a skip is a case the population still counts
rather than a case that disappears.

The seven sites now call `t.skip(releaseBinarySkipReason(state))` and return. A
skip is the honest answer for a checkout without a build, which is a legitimate
tree and not a defect; returning quietly was the defect. It is also why this
package does not fail closed: a tree that has never run cargo must not report
seven failures that name the source, because nothing about the source is known
there.

Measured on 2026-11-19, in this checkout, after restoring the source and
rebuilding: reverting `read_byte_input`'s unreadable-input exit from 66 to 65
turned `test/docs-diagnostics.test.js` from 9/9 to 8 pass, 1 fail, and restoring
it and rebuilding re-greened 9/9. The first attempt mutated `read_json_text`
instead, whose 65 is already correct for a non-decodable registry, and stayed
9/9 green: a mutation that does not sit on the path the case measures is not
proof of anything, and that is the second half of what this file now records.

Two properties of the artifact itself were measured while doing this, and both
are facts about this machine rather than about the tree. First,
`codesign --verify --strict native/target/release/revia` reports
`invalid signature (code or signature have been modified)` on the file
`cargo build --workspace --release --offline` has just produced
(`flags=0x20002(adhoc,linker-signed)`), and executing it is sometimes refused
with `SIGKILL (Code Signature Invalid)` / `Invalid Page` and sometimes accepted:
ten consecutive `--help` runs were refused at 09:36 and six consecutive runs of
`--help` and `project-init` were accepted minutes later from the same bytes.
`codesign --force --sign -` makes `--verify --strict` pass and the five affected
files pass 77/77, twice, so a local red on these cases is a signature question
before it is a verdict about the source, and no guard in this repository can
say which. Second, one `cp` of the artifact landed bytes whose sha256 was
`c5b4ab6f…` where the source file's was `54bc93a2…`, and every execution of that
copy was refused until it was re-signed: a copy that does not hold the bytes it
was copied from is a second way a "fresh" binary fails, and the reason the guard
compares timestamps rather than trusting that a file named like a binary is the
binary.

The declared limit is the mtime comparison and nothing more: the guard reads
when files were written, not what they hold, so a source stamped older than the
binary is fresh by this rule, and the receipt cannot tell a tree that skipped
seven cases from one that measured them unless the skip reason is read. The
hosted Node lanes still skip all seven; what changed is that the report says so
by name, so a reviewer of a green run can see that the claim was measured where
the workspace is built and not in that lane.

### WP-231 — Build the native workspace without asking the compiler cache

`test/native-lexer-parser.test.js` builds the workspace three times, and every
one of those builds inherited `CARGO_INCREMENTAL` from the debug profile's
default. rustc 1.96.0 (ac68faa20, aarch64-apple-darwin) cannot decode a dep
graph whose flags or toolchain changed underneath it and panics with `Invalid
DepKind 396` inside `rustc_middle::dep_graph::serialized::SerializedDepGraph::decode`,
exiting 101 with no diagnostic that mentions this repository. It reached the
suite as `101 !== 0` on
`native workspace builds offline with no third-party dependency graph`, which
reads as a product defect. It is not one: the same tree builds clean from a
cold cache, which is why the hosted lanes never saw it and only a local tree
that had been compiled by an earlier toolchain did. Measured here on
2026-11-19: the panic carried
`-C incremental=/Volumes/…/native/target/debug/incremental` in the rustc
arguments it printed, and no run has carried the panic since the flag was set.

All three builds now pass `CARGO_INCREMENTAL: '0'`. That is not a way of
hiding a failure: the cache is what produced the failure, the assertion is a
verdict about the source, and the environment now asks for the verdict rather
than for the cache's opinion of it. It also removes a real race, since three
processes sharing one incremental cache are the reason a build could read a
graph another one was still writing.

The remaining local failure in this file is unrelated and unchanged: a child
started from `native/target/debug` on the `/Volumes` mount is occasionally
killed by the host's code-signature check, `spawnWithStatus` reports
`native binary produced no exit status after 3 attempts (signal SIGKILL)` and
names it as the host rather than the tree. Three consecutive runs on this
revision reported 12/12, 12/12 and 11/12, the third failing only that way.

With this in place `npm test` exited 0 on this revision for the first time:
`status: 0`, `signal: None`, `intended 165 / executed 165`, 1263 test cases
with no failing one, on a tree carrying the uncommitted changes this entry and
WP-230 describe (`working_tree_clean: false`, ten untracked paths that are not
staged). The receipt is the evidence, not the exit code alone.

A second run, this time on the committed tree `15fc635` with those changes in
it, exited 1 on exactly one case and the mapped detail names the host, not the
tree: `native binary produced no exit status after 3 attempts (signal SIGKILL)`
for `native/target/debug/revia lex …/unicode-path.re`. So the fix removes the
compiler-cache failure, which was deterministic once the cache was poisoned,
and leaves the code-signature kill, which is not. Two runs on identical bytes
differing by one host kill is the honest description of this machine's gate.

**A hosted lane can be cancelled by your next push, and that is not a failure.**
All three workflows carry `concurrency: cancel-in-progress: true` keyed on the
ref, so pushing while a lane is running ends it. Measured: `15fc635` reached
`success` on Linux and on source and release validation, and its Windows lane
was cancelled at 01:17:51 after 5m25s in `Build and test Windows x64 native
source` — five seconds after `dfc5ddf` was created. The lane never reported a
verdict, so a commit can only be called green on all three if it is the tip
until the slowest lane finishes; verify the last push of a series, not every
push in it.

### WP-230 — Ask the commit, not the stat cache, what a file holds

The gate compares the manifest with the bytes on disk. Git compares the bytes
on disk with a cached `(size, mtime, ctime)` tuple. Nothing in either reads the
commit, so a rewrite that keeps the first and slips past the second is invisible
to both. That is not hypothetical: `native/revia-cli/src/main.rs` was found on
disk holding a single spliced line — `fn same_file(_left: &fs::Metadata,
_right: &fs::Metadata) -> bool {, So false` — which cannot compile, at
358610 bytes, the exact length of the committed blob, and
`git status --porcelain` reported the tree clean. Measured before any repair:
`git hash-object native/revia-cli/src/main.rs` = `299a3dc4…`,
`git rev-parse HEAD:native/revia-cli/src/main.rs` = `c96c351d…`, both 358610
bytes, `git status --porcelain -- native/revia-cli/src/main.rs` empty.

`git checkout HEAD -- <path>` does not repair it, and that is the trap worth
recording: the command is a no-op on a path its stat cache believes is already
up to date, so the file came back byte-identical to the corruption and the blob
hash stayed `299a3dc4…`. Writing the blob out explicitly is what repairs it —
`git cat-file blob HEAD:<path> > <path>` produced `c96c351d…`, and
`cmp` against `git show HEAD:<path>` was clean. The same trust hid the
corruption from the compiler: `cargo build --offline -p revia-cli` answered
`Finished dev profile … in 0.00s` on the restored source, and only touching
the test target forced the library to rebuild, after which
`cargo test --offline -p revia-cli --test project_template` reported 22 passed.

**Change.** `test/public-source-transition.test.js` asks the one pair that
trusts no cache: `git ls-tree -r HEAD` gives the blob each committed path
holds, `git hash-object --stdin-paths` gives the blob the worktree would store
now, and the manifest's own path list is the set compared, so a file the
manifest covers cannot be skipped by forgetting it. Paths
`git status --porcelain --untracked-files=no` reports pending are left out,
because a `--refresh` that is not committed yet is deliberately ahead of HEAD
rather than drifted from it; a rename contributes both of its sides.

**Why it is a test and not a gate branch.** The generator never calls Git — it
hashes bytes and nothing else — and `--refresh` therefore snapshots whatever is
on disk. That is how a drift gets absorbed: refreshing over a corrupt tree
writes a manifest that pins the corrupt bytes, after which the digest test is
green and the tree is self-consistent and wrong. Measured, by corrupting
`SECURITY.md` in place with `git update-index --assume-unchanged` so the size,
the mtime and `git status` all still said clean, then refreshing: the receipt
reported `manifest_transition: replaced`, the `digest-bound` test passed, and
the new test was the only thing that failed, naming `SECURITY.md` and the
repair. The flag and the tree were put back to `H` and re-refreshed; the
manifest then differed from the commit in exactly one entry, the test file this
entry adds, verified entry by entry rather than by line count.

The honest limit: this compares the worktree with the commit, so a commit that
contains both the corrupted file and the manifest that absorbed it is
self-consistent and passes. Nothing in the tree can see that except the review
of `git diff HEAD~1`.

**Seen again, from the other side, minutes after this committed.** While
checking the gate on the pushed tip, `--check` answered
`source-import-manifest-drift` with no local edit to explain it. A sweep of all
743 pinned paths found exactly one disagreement, `doc/09-host-conformance-0.1.md`:
the manifest and the commit held `9e739bcc…` at 104234 bytes, the disk read
`542bfa14…` at the same 104234 bytes, and `diff` against
`git cat-file blob HEAD:` showed line 587 reading `driver faultpath泄漏 raw row`
where the commit reads `driver fault 不泄漏 raw row`. Four bytes out, four bytes
in, same length. Its `stat` then was size 104234, mtime 2026-10-31T08:47:11,
ctime 2026-11-17T15:42:03 — and about three minutes later the same file was
byte-identical to the commit again (`cmp` clean, `git hash-object` =
`git rev-parse HEAD:` = `ddf4c49c…`) under the same size, the same mtime and the
same ctime, with `git status` empty the whole time and `--check` back to
`unchanged`, `manifest_digest 1169078d…`.

So the tree held bytes the commit does not hold, nothing repaired it, and it
stopped holding them by itself. `stat` metadata that does not move across both
readings is the reason both the index and Cargo's fingerprint had nothing to
notice. I could not reproduce it: three consecutive sweeps of all 743 pinned
paths and 200 consecutive reads of that one file found no mismatch, which makes
this a single observation with a window under three minutes and not a
reproducible fault. It is recorded because it is the case this entry is about,
met without a deliberate mutation, and because of what it says about the order
of operations: `--check` still named the drift, since no `--refresh` had run
inside the window to record the drifted bytes as the truth. Nothing in
`--refresh` would have refused. A refresh issued during those three minutes
would have pinned `542bfa14…` and left a tree whose gate, whose digest test and
whose new commit guard all agree with each other and all disagree with what a
human wrote.

### WP-229 — Name the kind when the module path holds a directory

The three names WP-218 published cover a module that is gone, a module the
process may not open, and a module that will not parse. A directory standing
where the module belongs is none of them, and it reached the operator as
`source-import-failed`: the loader refuses it with `ERR_UNSUPPORTED_DIR_IMPORT`
before it parses anything, so no `SyntaxError` exists to classify and none of
the three repairs applies — Git has nothing to restore, no mode bits bring a
file back, and there is no source to fix.

Reachability was established before the change: replacing
`scripts/source-import-selection.mjs` with a directory in a temporary root
makes `--check`, `--write` and `--refresh` exit 1 with exactly
`source-import-failed` on stderr and nothing on stdout. The kind is the whole
answer, so it now reports `source-import-selection-invalid-kind` — the word the
gate already uses for a list or a manifest that is a pipe, a socket or a
device — because the fault is what the object is, not what its bytes say.

A fourth case joined the tracked guard in
[`test/source-import-selection-invalid.test.js`](../../test/source-import-selection-invalid.test.js)
rather than a fourth file: it renames the module aside, makes a directory in
its place, asserts the new code in all three modes, and restores the tree in a
`finally` so the fixture cannot leak a directory. The documentary case now
reads `AGENTS.md` for the fourth name as well. Red first at 2/4, green at 4/4.

Two mutations hold it. Deleting the new branch turns the behavioural case red
at 3/4. Removing the new guide clause turns the documentary case red. The gate
file was restored byte-exact and compared with `cmp` before the suite was run
again. The manifest moved to 743 files with `--refresh` because the guide and
the test are both imported files whose bytes the manifest pins.

`npm test` was run three times on this revision and reported 165 executed each
time. The source-import files are green in every run. The full suite exited
non-zero twice, on a different test each time, both `null !== 0` from a
`spawnSync` of the native binary — `test/native-lexer-parser.test.js` alone
reports 12/12. This record called that a pre-existing flake; it was not one.
The retry that names a killed child was added to `spawnNative` and the
conformance-runner test kept its own raw `spawnSync`, so the test that failed
was the one call site the helper never covered, and `null !== 0` was the harness
reporting a host kill as a failed assertion. Both paths now go through one
`spawnWithStatus`, and the retry throws naming the signal. None of these four
files caused those failures — the native path imports none of them — but calling
the result a flake was wrong, and the claim this record can make is 165 executed
with the source-import group green, not an exit 0.


### WP-228 — Land both writes or neither

Issue #42 reported that a `--refresh` with a readable, writable allowlist and a
read-only manifest exited 1 with `source-import-manifest-unwritable`, and had
already rewritten the allowlist. Seven of the eight cells of that 2x2 were
consistent; the torn one described a tree that moved under a name saying it did
not. The order was structural rather than incidental: the allowlist write sat
before `readAllowlist()` and `buildManifest()`, and nothing probed the manifest
for existence, kind or permission before that write, so a manifest that could
not take the bytes was discovered only when its own write failed.

The manifest is now built from the files the walk named rather than by reading
back the list this mode is about to publish, which is the same set of bytes
either way and removes the only reason the two writes had an order. Both targets
are then asked before either is written: `assertTakes` reads the mode bits
through `access` and `lstat` without opening anything, so a target that cannot
take the file is left exactly as it was found rather than truncated by the
question, and a refusal still describes a tree it did not touch. A directory
standing on a writing mode's manifest path keeps `source-import-manifest-unwritable`
and is now named by that probe instead of after the list was repaired.

`test/source-import-torn-write.test.js` takes the issue's own counterexample —
the list names the same 72 files in another order while the manifest holds bytes
that describe something else, so both writes are pending — and makes only the
manifest read-only. It asserts exit 1, the same stderr name, the receipt naming
`allowlist_transition: 'reordered'`, and the list still holding the order it was
read with and an unmoved `mtimeMs`. Two further cases keep the fix from
overreaching: the same tree with a writable manifest lands both writes
(`reordered` and `replaced`, 72 paths on each side), and a refresh with nothing
to repair still exits 0 against a read-only manifest, so ordering the writes did
not make the list depend on a file the mode will not touch.

Mutants: reverting the gate made the new test red on exactly the torn cell and
restoring it byte-identically made it green; a second mutant that kept the new
ordering but dropped the manifest probe alone — the smallest form of the bug —
was caught by the same case and no other.

Measured: `npm test` 165/165, exit 0, `source_revision` equal to the commit.

### WP-227 — Stop dropping the decision a refusal interrupted

Issue #41 reported that `source-import-allowlist-unwritable` arrived as a bare
exit code. The transition is computed before the write it names, so the mode
had already decided the list needed `reordered` and threw the value away with
the write that failed. Every success was machine-readable and every failure was
not, and the only way to learn what a refusal interrupted was to run the same
tree somewhere writable.

`test/source-import-refusal-receipt.test.js` asserts the refusal now carries
`revia.source-import-refusal@1.0.0` on stdout with `allowlist_transition` and
the name in `reason`, next to the same name on stderr and exit 1, and that a
refusal which never reached a decision — a marked list, refused before any
transition exists — still prints nothing. The document is deliberately smaller
than a success receipt: the manifest digest describes bytes a failed write never
published. The four existing tests that asserted empty stdout on the two write
refusals were updated rather than routed around, so the invariant that survives
is the one that was always true — a refusal with no decision behind it says
nothing.

Mutants: reverting the gate made the new test red (`Unexpected end of JSON
input`) and restoring it byte-identically made it green; a second mutant that
fabricated an `unchanged` receipt for every refusal was caught by the
never-reached-a-decision case alone.

Measured: `npm test` 164/164, exit 0, `source_revision` equal to the commit.

### WP-226 — Stop exempting pages nobody can reach

The documentation map's orphan test skipped `docs/work-packages/` with a
comment saying the records there "are reached from the pages that cite them,
not from the map." The comment was true of two of the four records and false
of the other two: `declared-capability-execution.md` and
`vm-failure-diagnostics.md` were tracked, published, and cited by nobody, so a
reader could only arrive at them from a search engine or from Git.

An exemption whose premise is a comment has no failing input, which is why
nothing had noticed. The new case in `test/docs-links.test.js` reads the
premise instead of restating it: every file under `docs/work-packages/` must
be named by a link from a page that is itself indexed, and the guard builds
that set by scanning the root documents and every page under `docs/`, so it
cannot go stale against the map. Red with exactly the two unreachable records
named, green after the map gained a `Work Packages / 工作包` group naming all
four, and red again when one of those four links was removed by hand, which is
the mutant: the guard's subject is the link, not the file's existence.

The group states the rule the exemption was standing in for — a record under
`work-packages/` says what was measured and what is still scheduled, and it is
not a second specification, because the contract is the page it cites. That
keeps the reserved page honest: `declared-capability-execution.md` is now
linked as reserved with no claims, rather than published under a name that
reads like evidence it does not yet hold.

### WP-225 — Read the acceptance record's shape, not only its words

The log is edited by hand between rounds, and a paste went wrong: one commit
inserted a whole copy of this page into the middle of WP-218's body, and a
later one doubled the result. The file carried four copies of the plan for
seven commits, `## WP-219` and `## WP-218` were cut in half — both at the same
sentence, the one naming `^[a-z0-9-]+` — and nothing noticed, because every
guard in the tree read the gate rather than the record of what the gate was
for.

Nothing was lost. Rebuilding from the commit before the splice
(`f0121a6`) and re-attaching the entries written since showed the four copies
carried no plan text the first did not: 7098 lines came out, the header is
byte-identical to the pre-splice file, and the WP-204…WP-217 tail is
byte-identical too, so the repair is subtractive and the only lines that
changed are the two sentences the paste had cut. Each now reads the way it was
written: `…matches \`^[a-z0-9-]+\` — the gate's own namespace — and the
fallback otherwise.` and `…none of it matches \`^[a-z0-9-]+\`. The one file an
operator has to edit…`.

`test/work-package-log-single-plan.test.js` holds it, 4/4. The audit is a
function over text, so the two negative cases build their own pages instead of
cutting the tracked one: a page with the plan twice reports
`plan section appears 2 times` and nothing else, and a title glued onto the
middle of a line reports `title is not a line of its own` even though the
count is right. The positive case is the tracked page itself. Red before the
repair at 2/4 — the shape case and the copy case — green after at 4/4, and the
damaged file restored byte-for-byte from a backup to prove the red was the
file and not the test.

The guide gains the clause the test reads, because a rule nobody's test
enforces is a rule that rots: one copy of the plan, one entry per work package,
newest first, and a second copy of either is a bad splice rather than a second
record. The manifest moved to 741 files with `--refresh`, because the test is a
new tracked file.

### WP-224 — a list missing a walked path is stale, and only `--check` says so

**Counterexample.** `--check` builds the manifest from the allowlist and then
compares those bytes with the manifest on disk, so a source file that landed
under a walked root without being named in the list was never in the bytes it
computed: the tree was reported clean and the file went unpublished. The
manifest and the list agreed with each other precisely because one was derived
from the other, so the one comparison the gate made could not see the omission.
`--write` had the same blind spot and left a manifest short of the file a
refresh would publish.

**Change.** `scripts/build-source-import-manifest.js` compares the set the walk
published with the set the list names and reports
`source-import-allowlist-stale` when the tree holds a file the list does not
name. The walk already ran for the object check, so no second walk is added. The
refusal is raised in `--check` only, and last: `--write` writes the manifest for
the list it read rather than reporting on the tree, `--refresh` is the repair and
must not refuse its own input, and every earlier answer — a marked list, an
unreadable one, a missing or drifted manifest — is a different repair that keeps
its own name. Only one direction is stale: a listed path the tree lost keeps
`source-import-file-missing`, because the file is what has to come back and no
list edit describes it. `AGENTS.md` states the rule and both repairs.

**Test.** `test/source-import-allowlist-stale.test.js`, four cases: a file left
unlisted under a walked root makes `--check` refuse with the new name and empty
stdout while `--write` still succeeds, so the refusal did not spread to the mode
that does not report on the tree; `--refresh` repairs the list, publishes one
more file, and the next `--check` is clean; a path the refresh published and the
tree then lost still reports `source-import-file-missing` in both reading modes,
so the stale name did not swallow it; and the guide sentence is read rather than
trusted.

**Mutation proof.** One mutant, red and restored byte for byte: deleting the
stale comparison from `--check`. The guard reported 1 failing case.

### WP-223 — a repeated path is a shape fault, not an order fault

**Counterexample.** An allowlist naming the same path twice, left in perfectly
sorted order, was refused by `--check` and `--write` as
`source-import-allowlist-order-invalid`. Nothing about that file's order was
wrong: the paths were the rendered sequence, and the one fault was that the list
holds a path twice, which the schema cannot read. The refusal sent the operator
to look at an ordering that was already correct, and the name that describes it
already existed — `source-import-allowlist-invalid` — because a list of the
wrong shape is exactly this.

**Change.** `scripts/build-source-import-manifest.js` splits the one condition
into two: a list whose de-duplicated paths are shorter than the list it names is
`source-import-allowlist-invalid`, and only a list that is genuinely in another
order keeps `source-import-allowlist-order-invalid`. Both are refusals in
`--check` and `--write`; `--refresh` still repairs either by rendering the
correct list, so the duplicate costs no path and no exit code. `AGENTS.md` says
which of the two names a repeated path is, and why the order name would send the
operator to a fault that is not there.

**Test.** `test/source-import-allowlist-duplicate-is-shape.test.js`, four cases:
a sorted list that repeats a path is `source-import-allowlist-invalid` in both
reading modes with no stdout; a list that is only out of order still reports
`source-import-allowlist-order-invalid`, so the two names stay apart; the
refresh repairs the duplicate and publishes the same count it had; and the guide
sentence is read rather than trusted.

**Mutation proof.** Four mutants, each red and each restored byte for byte:
folding the duplicate back into the order refusal, renaming the order refusal to
the shape one, sending the duplicate refusal to the order name, and dropping the
guide sentence. The guard reported 1 failing case for each.

### WP-222 — `reordered` answers for the order, not the wrapper

**Counterexample.** A correct allowlist that had only lost its final newline
made `--refresh` report `allowlist_transition: reordered`, and one that had only
been re-indented reported the same. No path moved in either case, and the
refresh writes back exactly the bytes the renderer produces, so `reordered`
was reporting the shape a file arrived in rather than a repair to its order.
The gate compared the two files as sets, so any byte difference around an
unchanged path order was the same as a swapped pair.

**Change.** `scripts/build-source-import-manifest.js` compares the sequence,
not the set: a list whose paths are already in the rendered order is not
`reordered`, whatever the wrapper bytes say, and the refresh names it
`replaced` while still writing the correct bytes. A real swap keeps
`reordered`, so the name still means the order was repaired rather than found
correct. `AGENTS.md` states that only a path in another place is that news.

**Test.** `test/source-import-order-name-is-not-a-wrapper.test.js`, five cases:
a list that only lost its trailing newline is `replaced` and the repair restores
the bytes; a re-indented list is `replaced`; a swapped pair is still `reordered`
and puts the paths back; after that repair a second `--refresh` reports
`unchanged` and does not write; and the guide sentence is read rather than
trusted.

**Mutation proof.** Dropping the sequence test fails the two wrapper cases
2/5; making the function always return false fails the swap case 1/5; narrowing
the guide clause fails the guide case 1/5. Every mutant restored byte-for-byte.

### WP-221 — `unchanged` is a non-write on both files

**Counterexample.** A tree whose allowlist already matches the tree is correct,
and `--refresh` says so with `allowlist_transition: unchanged` — but it wrote
the list anyway. Issue #40 measured it in a worktree at `4a954e5`: the list's
mtime advanced `1794881098 -> 1794881445` while the manifest's stayed
`1794881097`, and the allowlist bytes were `sha256 870094fa…` before and after.
On a read-only tree the same write made the word expensive: `--check` exited 0
on that correct list and `--refresh` exited 1 with
`source-import-allowlist-unwritable`, a refusal about a list that needed no
repair. The manifest side has guarded its write since the transition receipt
landed, so the two files the gate writes gave `unchanged` two meanings.

**Change.** `scripts/build-source-import-manifest.js` wraps the allowlist write
in `if (allowlistTransition !== 'unchanged')`, mirroring the manifest branch,
with a comment naming the reason. `reordered` is untouched and still writes,
because that name is the news that the order was repaired rather than found
correct. `AGENTS.md` states the parity and keeps `reordered` on the writing side
of the line.

**Test.** `test/source-import-unchanged-is-a-non-write.test.js`, five cases:
a second `--refresh` reports `unchanged` and the list's `mtimeMs` does not move;
a `chmod 444` correct list refreshes to exit 0 rather than a refusal; a list
missing a path under `chmod 444` still exits 1 with
`source-import-allowlist-unwritable` (so the guard did not swallow a real
failure); a swapped pair still reports `reordered` and the repair lands on disk;
and the guide sentence is read rather than trusted.

**Mutation proof.** Removing the guard fails 2 cases; inverting it to
`=== 'unchanged'` fails 4, including the `reordered` repair; narrowing the
guide clause fails the guide case. Every mutant restored byte-for-byte.

## WP-220 — The gate names exactly one mode

**Counterexample.** `node scripts/build-source-import-manifest.js --refresh
--check` rewrote `SOURCE_IMPORT_FILES.json` and exited 0. The gate read
`process.argv[2]` and never looked at the positions after it, so a command
line that named a writing mode anywhere still wrote while the operator read
the word that says nothing moves. Exit code, receipt and file contents all
agreed with a clean `--check`, so nothing in the output told them the tree had
changed.

**Change.** `scripts/build-source-import-manifest.js` now reads the whole
argument list and accepts a mode only when exactly one was given; anything
else — two modes, a mode plus a stray word, the same mode twice — prints the
usage line and exits 64 without touching the tree. The usage line gained a
second line saying the gate names exactly one mode. `AGENTS.md` records why
the argument may not be guessed.

**Test.** `test/source-import-modes-are-exclusive.test.js` (3 cases). A stale
list is the observable: `--check` refuses it as
`source-import-allowlist-unparseable`, `--refresh` repairs it as `replaced`,
and whether the bytes moved is checked after every call rather than inferred
from an exit code. Seven ambiguous command lines are each refused with 64,
empty stdout, and the list left byte-identical.

**Mutation proof.** `M1` restoring `const mode = process.argv[2]` fails 2
cases; `M2` narrowing the newly documented clause fails 1; `M3` letting
`--check` reach the refresh body fails 3. Each restored byte-identically.

## WP-219 — Stop letting a thrown word wear the gate's vocabulary

The fallback existed so that an error the gate had not classified would never
print a path, and it did that. It also chose its answer by shape:
`stableCode()` returned `error.message` whenever the message happened to
match `^[a-z0-9-]+` — the gate's own
namespace — and the fallback otherwise. A name is now something the gate
published rather than something that looks like a name.

Two mutations turned the file red and each restored file re-greened at 4/4:
reverting `stableCode()` to the shape test fails the thrown-word case, and
deleting the new guide paragraph fails the case that reads `AGENTS.md`. The
first mutant was checked by byte comparison after restore, and the guide
mutation ran against the mutated guide before the original was written back.

### WP-218 — Give a broken selection module its own name

The guide told contributors that a selection module which is present and broken
"still reports what broke". The gate printed `source-import-failed`. Only
`ERR_MODULE_NOT_FOUND` was mapped at the import site, so every other fault the
loader can raise reached the top-level catch, and `stableCode()` then dropped
whatever the error said because none of it matches `^[a-z0-9-]+`. The one
file an operator has to edit was the one thing the refusal never named, and the
sentence that promised otherwise was itself unguarded — no test read it.

The reachability was established before the change rather than assumed: a
trailing `export const broken = (` appended to
`scripts/source-import-selection.mjs` in a temporary root makes all three
modes exit 1 with exactly `source-import-failed`. A damaged module is not a
theoretical unmodelled error; it is one edit away and it was silent about
itself.

Three faults now have three names because the repair differs. A missing module
is restored from Git and keeps `source-import-selection-missing`. A module the
process may not open is mode bits, not source, so `EACCES` and `EPERM` report
`source-import-selection-unreadable` — asking this of `SyntaxError` would have
folded a permission into a parse. A module that is there and will not parse is
source to fix and reports `source-import-selection-invalid`.

The name carries no path, deliberately. Probing the loader showed the
`SyntaxError` has no `code`, its message is `Unexpected end of input` with
neither file nor position, and its stack holds only Node internals — so there
is nothing to append without inventing it, and only one module can be meant.
A code that names the file is the honest form of the detail a caller needs.

`test/source-import-selection-invalid.test.js` is the tracked guard: it breaks
the module in a temporary root and asserts the same code in every mode, proves
a permission keeps its own name, and reads `AGENTS.md` for all three names plus
the absence of the promise that was not kept. Red first at 0/3, green at 3/3.

Two mutations hold it: replacing the `selection-invalid` literal with
`selection-missing` turns the behavioural case red, and rewriting the guide's
new clause turns the documentary case red; both files were restored byte-exact
and re-greened. The manifest moved to 734 files with `--refresh`, because the
guide is an imported file whose bytes the manifest pins.


### WP-217 — Make the guide agree with itself about which modes walk

WP-216 left one sentence in AGENTS.md disagreeing with another. The paragraph
that tells an operator how to repair a directory inside a walked root opened
with `--refresh` is the only mode that walks the sources, which was true when
the walk lived inside the writer and stopped being true the moment WP-215
hoisted it: two paragraphs further down the same section says every mode walks.
Both sentences were on disk at once, and no test read either, so the guide a
contributor lands on described a mode set the gate no longer has, and an
operator who read the first sentence would expect `--check` to call a tree with
an unreadable directory clean when it exits 1 with
`source-import-directory-unreadable`.

The sentence now says what the gate does — every mode walks, so the refusal is
the same name in every mode — and the tracked test for the walk reads it. The
test keeps the paragraph above it pinned, and adds two assertions on the
sentence itself: one that the wrong claim is absent, and one that the corrected
claim is present, because the corrected claim can drift by being softened
rather than deleted. Two mutations, each restored byte for byte: putting the old
sentence back reddens the guide case, and replacing the corrected clause with a
weaker one that names no mode reddens the same case while the five behavioural
cases stay green. The file re-greens at 6/6.

### WP-216 — Name the directory refusal in every mode, and prove the walk refusals are not refresh-only

WP-215 hoisted the walk ahead of the mode branch and made every mode report
`source-import-entry-invalid` for a pipe, but it left the *root* refusals
untested outside `--refresh`. The tracked test that existed covered two
`--refresh` cases only, so nothing in the suite would have noticed if a later
change put the walk back inside the writer: a suite can only prove the mode it
runs. The refusal table for a source root was read off a healthy fixture in
all three modes — a root that is gone, that is a file, that is a symbolic
link, that holds a link, and that cannot be entered — and every one of them
reports the same name in `--check`, `--write` and `--refresh`.

That test now covers all five faults in all three modes, from a fixture that
is first made healthy by a successful `--refresh` rather than assumed healthy,
because a tree broken before it was ever refreshed fails on the walk and hides
the fault under test. The second gap was in the two files the gate both reads
and writes: a *directory* standing where the allowlist or the manifest belongs
was refused with a different name depending on the mode — `-unreadable` where
the mode only reads, `-unwritable` where the mode writes — and neither name
was pinned by a test. It is now `test/source-import-path-holds-directory.test.js`,
five cases plus the guide clause, and the split it pins is the split the guide
documents: the reading modes reach a read and name the read, `--refresh`
replaces what the path holds and reaches a write and names the write. Those
are two facts about the mode, not two names for one fault, and the guide says
so in as many words — which is now read by the test rather than trusted, so
the sentence cannot drift away from the behaviour it describes.

The kind guards are deliberately left alone. Both carry a comment saying a
directory keeps the names those modes already describe, so refusing it as
`-invalid-kind` would have been a rename of a fault the gate already reports,
and a rename is not a repair. The pass-through for `EISDIR` was tried as a
mutation and stayed green, which is the correct result: the read path already
maps it, and the guard is what makes the answer stable rather than the mapping.

Five mutations were cut from snapshots and each was restored byte for byte,
verified with `cmp`. Renaming the allowlist read refusal turns the
reading-mode case red; renaming the manifest compare refusal turns the
comparing-mode case red; the doc mutation — replacing the sentence that
distinguishes the two answers with one that does not — turns the guide case red
while the five behavioural cases stay green, which is what a guarded guide
should do; each restored file re-greened at 6/6.

The fifth mutation is the one the rewrite exists for: moving the hoisted walk
back inside the `--refresh` branch, which is the arrangement WP-215 removed.
All five cases of the rewritten root test go red, and the reason is the fault
this package is about rather than a syntax slip — with the walk back inside the
writer, a tree whose `native` root is gone answers `--check` and `--write` with
`source-import-allowlist-invalid`, because the reading modes no longer walk and
so compare the stale list against a tree they never looked at, while
`--refresh` still says `source-import-source-root-missing`. One fault, two
answers, and the reading modes' answer is about the list instead of the root.
Restoring the builder from its snapshot re-greens 5/5, so the single hoisted
call is load-bearing and not an aesthetic change.


### WP-215 — Walk the sources in every mode, and name a repair that only reordered

Issue #37 reported two faces of one asymmetry, and both reproduce on the
shipped gate. A pipe standing inside a walked root was refused by `--refresh`
with `source-import-entry-invalid` and exit 1, while `--check` reported the
same tree clean and `--write` left it as it was: only the writer walked the
roots, and the walk is the only thing that sees an object that is neither a
file nor a directory. Separately, an allowlist with its first two entries
swapped was refused by `--check` and `--write` as
`source-import-allowlist-order-invalid`, and `--refresh` repaired it
correctly with exit 0 but called the repair `replaced` — the same word it
uses for a list that gained or lost a path, so a caller could not tell a
reordering from a rewrite.

The walk is now hoisted ahead of the mode branch, so every mode walks the same
roots before it decides anything, and `--check` and `--write` inherit the
refusals the writer already had: a pipe, a socket or a device reports
`source-import-entry-invalid` in all three modes. The documented asymmetry
that `--refresh` succeeds where the reading modes refuse is untouched; the
defect was that one mode could not see the tree the other two were describing.

`--refresh` renders the list from the files the single hoisted walk named,
rather than walking a second time. Two walks could disagree about a tree that
changed between them, and the receipt would then describe a tree neither walk
saw, so the property is asserted on the source: the gate calls `selectFiles`
exactly once and `renderAllowlist` is handed `files`.

The transition vocabulary gains `reordered`: a repair that publishes exactly
the same set of paths in a different order is now named, and `replaced` is
left to a list that genuinely gained or lost a path. The discriminator is the
path set and not the bytes, which is why the check parses the previous list
leniently in its own `try`/`catch` instead of reusing the reader — the reader
throws `source-import-allowlist-order-invalid`, which is exactly the state
`--refresh` exists to repair. A previous list that names a duplicate is
`replaced`, not `reordered`, because it does not name the same set.

Three mutations were cut from a snapshot, each reddening the tracked test with
its own signature and each restored byte for byte: reverting the hoist so only
the writer walks turns the pipe case red in all three modes; rendering from a
second walk turns the single-walk assertion red; and dropping the `reordered`
branch turns the reordering case red while leaving the `replaced` case green,
so no one of them stands in for another.

### WP-214 — Report the change a writing mode made, not only the tree it left

Issue #36 measured that the two writing modes print the same line and exit 0
whether they repaired the tree or found nothing to do: deleting
`SOURCE_IMPORT_MANIFEST.json` and running `--write` gave the same receipt as
running it on an already-correct tree, and `--refresh` did the same for the
allowlist. The receipt described the resulting tree, so a caller could not tell
a repair from a no-op, and both were byte-identical.

The asymmetry that `--write` succeeds where `--check` names
`source-import-manifest-missing` is deliberate and documented; it is not the
defect. The defect is that the asymmetry left no observable difference between
the two outcomes, so the fix keeps exit 0 on both and makes the transition
explicit instead of turning a successful repair red.

Every mode's receipt now carries `allowlist_transition` and
`manifest_transition`, each `created`, `replaced` or `unchanged`, in one
vocabulary rather than a dialect per mode: `--check` writes nothing and reports
the state it read as `unchanged`, so the same state always has the same name;
`--refresh` calls a list it has to make out of nothing `created`, not
`replaced`, because nothing was there to compare with.
The value comes from comparing the bytes on disk with the bytes the tree
implies, which is the only place the difference exists. `--write` also skips the
write when the manifest already holds those bytes, because a transition is not a
description of an attempt: rewriting a correct file would leave `unchanged`
claiming something only the bytes keep.

Two mutations were cut from a snapshot and each reddened the tracked test with a
different signature: reporting the allowlist as always `replaced` left the
manifest half correct, and reporting the manifest as always `unchanged` left the
allowlist half correct, so neither mutation can stand in for the other. Both
were restored byte for byte.

### WP-213 — Refuse a non-regular file at the allowlist and manifest paths

Nothing looked at the kind of the two files every mode opens. A directory on
either path was already named, a symbolic link was already named, and a pipe,
socket or device on either path was neither: `open()` on a pipe waits for a
writer that never comes, so the gate answered nothing at all. `--check` blocked
on a pipe at the manifest path, and all three modes blocked on a pipe at the
allowlist path, until the caller was killed. No mode wrote a wrong file, and no
diagnostic was printed — the fault is the absence of an answer, which a CI lane
sees only as a timeout.

The two paths are now asked about before anything opens them, next to the link
check that already sits there, and a path that is neither a file nor a
`directory` reports `source-import-allowlist-invalid-kind` or
`source-import-manifest-invalid-kind`. Directories are deliberately left out
of that question: the reading modes already report `-allowlist-unreadable` and
`-manifest-unreadable` for them, and `--refresh` already repairs the first, so
asking again would rename faults the ledger already describes. `ENOENT` keeps
flowing through, because an absent list or manifest is the state `--refresh`
exists to fix rather than a fault.

The test builds both files with a `--refresh` first, so the list is by
construction one the gate accepts and the pipe is the only thing wrong with the
tree, then replaces one path with a pipe through `mkfifo`. Every call is
bounded and the child is killed when it does not answer, because an unbounded
call would hang the suite instead of failing it, and a hang is the fault. Two
mutations, each removing one guard, redden exactly the opposite case: removing
the allowlist guard leaves the manifest case green and the allowlist case red,
and removing the manifest guard does the reverse. Both were restored byte for
byte, and the four existing tests for the directory cases stayed green
throughout.

### WP-212 — Refuse a published path that changed kind

An explicit path is published whether it is a file or a directory, so the kind a
path had is what the list means. Nothing checked it. A workflow file replaced by
a directory refreshed clean and published the directory's contents while the
workflow itself dropped out of the set; the one declared directory, replaced by a
file, was published as that file and its contents vanished — both exits `0`.

`selectFiles` now compares the kind it finds with the kind the list declares, and
refuses a mismatch with `source-import-explicit-path-invalid`. The directory is
named in `EXPLICIT_DIRECTORIES` so the kind is checked rather than assumed. A
missing path keeps `source-import-explicit-path-missing` and an unenterable one
keeps `source-import-explicit-path-unreadable`.

The fixture wrote every published path as a file, including the declared
directory, so a healthy root looked exactly like a tree whose directory had been
replaced. It now reproduces the kind each path has in the repository and walks
the declared directory, and `publishedSelection` reports what a refresh publishes
for that tree.

[`test/source-import-explicit-path-invalid-kind.test.js`](../../test/source-import-explicit-path-invalid-kind.test.js)
replaces the workflow with a directory and the directory with a file, expecting
the refusal both ways, then refreshes a healthy tree and expects the declared
directory's contents to stay published.

Two mutations made a suite red and each restored file re-greened: dropping the
comparison leaves both counterexamples red, while refusing every directory names
a healthy tree wrongly — the second is why the declared kind is consulted.

### WP-211 — Refuse a source root that is a link

Every link in the tree was already refused — an entry inside a walked root, an
explicit path, the allowlist, the manifest — but a link standing on a source root
got through, because `selectFiles` enters the walk before anything looks at the
root itself. A root pointing at another directory therefore published whatever it
pointed at, and `--refresh` exited `0` on a tree whose `src` was not the tree's
own.

`selectFiles` now asks the root with `lstat` before walking it and refuses a link
with `source-import-symlink`, the name every other link already reports. Only a
link is refused: an absent root keeps `source-import-source-root-missing` and a
file keeps `source-import-source-root-invalid`.

[`test/source-import-source-root-symlink.test.js`](../../test/source-import-source-root-symlink.test.js)
points `src` at a sibling directory holding a stray file and expects the refusal,
then refreshes a real directory and expects success.

Two mutations made a suite red and each restored file re-greened: dropping the
`lstat` check leaves the link case red, while refusing every root names the absent
and file cases wrongly — the second is why the check is `isSymbolicLink()`.

### WP-210 — Name an unreadable list in `--refresh` as well

`--refresh` reads the allowlist before replacing it, so a marked list is refused
rather than erased. That read can also be refused, and the raw `EACCES` carried
an absolute path that `stableCode()` drops: the one mode whose job is to rewrite
the list printed the unnamed `source-import-failed`, while `--check` and
`--write` already said `source-import-allowlist-unreadable` for the same fixture.

The read's catch now maps a file-system error to that name. Only a file-system
error is mapped: the marked-list refusal carries no `code`, so a broader mapping
would swallow it, and `byte-order-mark-not-allowed` still reaches the operator.

[`test/source-import-allowlist-unreadable-refresh.test.js`](../../test/source-import-allowlist-unreadable-refresh.test.js)
chmods the list to `0o000` under `--refresh` and expects the name, then writes a
BOM onto the same list and expects the mark refusal to survive.

Two mutations made a suite red and each restored file re-greened: restoring the
bare `throw error` leaves the unreadable case red and the mark case green, while
mapping every failure makes the mark case red as well — the second is what the
`typeof error?.code` guard exists for.

### WP-209 — Name a published path no directory lets through

The selection walks a source root and names a directory it cannot enter, but an
explicit path is not reached that way: it is `lstat`ed from its parent, so a
parent nobody may enter raises `EACCES` with an absolute path in the message.
`stableCode()` drops a message like that, and `--refresh` printed the unnamed
`source-import-failed` for a file that is present and correct.

The `lstat` catch now maps that refusal to
`source-import-explicit-path-unreadable`. The three cases stay apart: a path the
tree lost is `source-import-explicit-path-missing` (restore it), a path that is
there behind a directory nobody may enter is
`source-import-explicit-path-unreadable` (fix the permission), and a path that
is present but is a directory or a link keeps its existing name.

[`test/source-import-explicit-path-unreadable.test.js`](../../test/source-import-explicit-path-unreadable.test.js)
picks the first nested published path, locks its parent, and expects the new
name, then pins the case it was split from by removing the same path entirely
and expecting `source-import-explicit-path-missing`.

Two mutations made a suite red and each restored file re-greened: restoring the
bare `throw error` leaves the new case red and the missing case green, while
reporting the new refusal under the missing name leaves the new case red and the
missing case green — the second is distinguishable precisely because the two
cases assert different names for the same fixture shape.

### WP-208 — Name a source root that is not a directory

WP-207 mapped every refusal the walk meets to a single name, which was right for
a permission and wrong for the other case that reaches the same call: a tree
that holds a file where a source root belongs. `readdir()` reports `ENOTDIR`
there, and the operator was told to look at mode bits when the repair is to
remove the file and put the directory back.

`walk()` now tells them apart, and `ENOTDIR` reports
`source-import-source-root-invalid`. The three cases stay distinct: a root that
is gone keeps `source-import-source-root-missing` (restore it), a root that is a
file is `source-import-source-root-invalid` (replace it), and a directory the
process may not enter stays `source-import-directory-unreadable` (fix the
permission).

[`test/source-import-source-root-invalid.test.js`](../../test/source-import-source-root-invalid.test.js)
replaces `src` with a regular file and expects the new name, then pins the
refusal it was split from by locking a root and expecting
`source-import-directory-unreadable`, so a later change cannot collapse the two
back into one.

Two mutations made a suite red and each restored file re-greened: deleting the
`ENOTDIR` branch leaves the new case red and the missing-root case green, while
deleting the `ENOENT` rethrow leaves the new case green and the missing-root
case red. Handling `ENOTDIR` without ordering it after `ENOENT` would report
every absent root as invalid, which is why the order is pinned by the second
case.

### WP-207 — Name a directory the walk cannot enter

When this package was written the walk lived inside the writer, so only
`--refresh` entered a directory and `--check` and `--write` compared the list
against the manifest without looking at the tree. WP-215 has since hoisted the
walk ahead of the mode branch, and the name this package added is now reported
by all three modes; the paragraph below describes the walk as it was when the
fault was first named. The walk called `readdir()` on every directory it met,
and the root's absence was mapped to `source-import-source-root-missing` by the
caller while every other refusal passed through. A subdirectory the process
cannot enter raised `EACCES` whose message carries an absolute path, which
`stableCode()` drops, so the one mode that rewrites the list from the tree
printed `source-import-failed`.

It is now `source-import-directory-unreadable`, raised inside `walk()` rather
than at the call site so a nested directory is told apart from a root that is
gone: `ENOENT` is rethrown untouched and still becomes
`source-import-source-root-missing` at the caller. The two repairs stay apart —
restore the directory, or fix the permission to enter it.

[`test/source-import-directory-unreadable.test.js`](../../test/source-import-directory-unreadable.test.js)
pins both halves. The first case locks `src/deep` and expects the new name in
all three modes, because every mode now walks and a mode that did not enter the
directory would answer with a different name for the same fault — with the walk
back inside the writer, `--check` reports `source-import-file-unreadable`,
blaming the listed file it cannot reach rather than the directory it cannot
enter. The second pins the repair: the refusal lands before anything is
written, so lifting the lock leaves a tree that refreshes and checks clean with
the list it already had.
Directories are locked rather than files, and the `chmod` is undone in a
`finally`, so a failure cannot leave the fixture unusable and the case also
holds when the suite runs as root.

Two mutations made a suite red and each restored file re-greened: replacing the
mapping with the raw error, and dropping the `ENOENT` rethrow. The second leaves
the new case green and turns the missing-root case red, which is what keeps a
nested refusal from being reported as a root that was never there.

### WP-206 — Name a listed path the process cannot inspect

`buildManifest()` walked the allowlist and called `lstat()` on each entry,
mapping `ENOENT` to `source-import-file-missing` and passing every other error
through. A path that is present but sits under a directory the process cannot
enter raised `EACCES` with an absolute path, which `stableCode()` drops, so
`--check` and `--write` printed `source-import-failed` — indistinguishable from
a bug in the gate. The same holds for any other refusal at that call: a mount
that went away, a name too long, an `ELOOP` from a link loop.

It is now `source-import-file-unreadable`. `ENOENT` still reports
`source-import-file-missing`, and a path that is a directory or a link is still
`source-import-file-invalid`, so the three repairs stay apart: put something
back, remove what does not belong, or fix the permissions. The read after the
check is guarded the same way, because the check and the read are two calls and
a path removed between them is a missing file rather than an unreadable one.

The case is pinned by
[`test/source-import-file-unreadable.test.js`](../../test/source-import-file-unreadable.test.js),
which locks a directory with `chmod 0o000` and restores it in a `finally` so a
failure cannot leave the tree unusable. A directory is used rather than a file
because a mode bit on a file does not stop a read when the suite runs as root.

Two mutations made a suite red and each restored file re-greened: dropping the
mapping, and dropping the `ENOENT` branch. The second is the sharper proof of
the pair — it leaves the new case green and turns the missing-path case red,
which is what keeps the two names from collapsing into one.

### WP-205 — Name an allowlist that cannot be parsed

`readAllowlist()` read the list, refused a byte-order mark, and then handed the
bytes to `JSON.parse()` with nothing around it. A list that was present but held
nothing parseable — a truncated write, a merge conflict left in place, a branch
switched mid-edit — threw a `SyntaxError` whose message carried a byte offset and
a fragment of the file. `stableCode()` passes only a lowercase-hyphen name
through, so both the reading modes printed `source-import-failed`, the same
answer as a genuine internal fault. An absent list and a list that is wrong in
shape were already named; the one file an operator is most likely to have to
restore was not.

It is now `source-import-allowlist-unparseable` in `--check` and `--write`.
Only the parse is mapped, so a marked list still reports
`byte-order-mark-not-allowed` and a list of the wrong shape still reports
`source-import-allowlist-invalid`; an early version of this patch guarded the
byte-order mark on `error.code`, which `refuseMark()` never sets — it carries the
name in the message — so a marked list was being called unparseable. The suite
caught it, and the case is now pinned by
[`test/source-import-allowlist-unparseable.test.js`](../../test/source-import-allowlist-unparseable.test.js)
alongside the parse and shape cases.

`--refresh` is deliberately not covered: it writes the list from the tree and
never parses the one it replaces, so it still repairs a corrupt list. That is
also why the first version of the test failed on `--refresh` reporting success
rather than on the builder.

Two mutations made the suite red and each restored file re-greened: dropping the
mapping, and dropping the byte-order-mark guard. A third candidate — mapping
every parse failure including a marked list — is not usable as proof on its own
because the mark is caught before the parse; the dedicated case is what makes
that guard observable.

### WP-204 — Name the selection module that is gone

The builder imported `scripts/source-import-selection.mjs` statically, so a tree
that lost that module raised `ERR_MODULE_NOT_FOUND` while the module graph was
being linked — before the `try` block that every other source-import fault goes
through. The result was a raw Node stack carrying an absolute path, in all three
modes, printed to stderr instead of any name from the gate's vocabulary. Deleting
the module was the trigger; nothing in the gate noticed it was missing.

It is now `source-import-selection-missing` in `--check`, `--write` and
`--refresh`. The import became dynamic and moved inside the guarded block, and
only `ERR_MODULE_NOT_FOUND` is mapped, so a module that is present and broken
still reports what broke rather than being called missing. The four bindings it
exports are declared at module scope because `readAllowlist()` and the manifest
helpers below the block use them; leaving them block-scoped made every one of the
eight existing source-import suites fail with `source-import-failed`, which is
how that mistake was caught before it landed.

[`test/source-import-selection-missing.test.js`](../../test/source-import-selection-missing.test.js)
covers all three modes. Two mutations made it red and each restored file
re-greened: removing the mapping decides by the suite's own name, and gating the
mapping on `--check` decides by mode — the earlier attempt at a second mutation
mapped *every* failure to the new name, which the suite cannot distinguish from
the correct code and is therefore not proof.

## 8. Evidence rules

- Every claim on this page names the command, fixture, or source line that
  supports it, and keeps `measured` / `verified-only` / `pending` /
  `fault-observed` distinct.
- A passing CLI test proves the path it exercises and nothing wider. A registry
  entry is never evidence of authorization, and a policy grant is never
  evidence of implementation.
- Findings that would require changing observable output or language semantics
  are recorded and deferred, not fixed inside an unrelated slice.
- No tag, release asset, or published digest is touched by this package.

## 9. Review gate

The page and the Issue 1 slice are reviewed by a second model against the
acceptance criteria above, with the reviewer instructed to check the code and
tests rather than the prose alone. A `FAIL` verdict reopens the relevant item;
a `PASS` verdict is recorded here with the reviewer's verdict line.

**Verdict: `PASS`** (2026-11-07, independent Claude review, 30-turn budget,
read-only). The reviewer re-counted the tests (13 core, 9 CLI), traced the four
diagnostic codes, the typed envelope and its strict decoder, the `vm.rs`
collapse point, and the CLI's pre-host policy gate; it confirmed that the
closure claim does not present untested behaviour as tested. Five minor
findings were raised and are resolved here:

| # | Finding | Disposition |
|---|---|---|
| 1 | The encoder is `serialize_vm_value` in `vm.rs`, invoked from `HostRequest::declared`; attributing it to one file was imprecise | Section 3.1 now names both call sites. |
| 2 | `main.rs` does not contain the literal `native-host-capability-policy-missing` | It uses the constant; the code exists and is proven end to end by the WP-352 and WP-355 stderr assertions. No change needed. |
| 3 | "Before a host is built" was stated as measured | Re-labelled verified-only above, with the ordering evidence named. |
| 4 | The `vm.rs` finding was not shown to suppress *all* non-value bridge failures | The doc already labels it fault-observed and the claim is scoped to the single collapse point at `vm.rs:417`. |
| 5 | "not unresolved defects" read as self-exemption for a fault-observed row | Reworded: the VM collapse is called a real defect in another component. |

No finding required a code change; none contradicted the closure claim.

## 10. Exit criteria for this work package

- Issue 1: closed, with the measured path and evidence in section 3.
- Issue 2: every enumerated host operation has a refusal test and a granted
  test; residual trust statement published.
- Issue 3: corpus runs in one command and includes the section 3.6 negatives.
- Issue 4: impact analysis accepted; language change either scheduled or
  explicitly rejected. This page: scheduled (route A), route B delivered —
  section 6 and `result-value-interface.md`.

52. The debug-binary staleness guard decided "rebuild" with `newest > binary`
    written twice, once per binary, and never exercised. Equality fell on the
    reuse side, so a tree restored from an archive — `cp -p`, `rsync -t`, a
    `tar` extraction, a container layer — that landed the newest `.rs` on the
    binary's own mtime reused a binary compiled from other source and reported
    the disagreement as a product defect (issue #46). The decision is now one
    named predicate, `isNativeBinaryStale(binaryPath, sourceRoot, options)` in
    `test/native-binary-staleness.js`, called by both
    `ensureNativeBinary()` and `ensureNativeConformanceBinary()` in
    `test/native-lexer-parser.test.js`; equality means rebuild, because a
    binary carrying the newest source's own timestamp cannot be shown to have
    been built from it and the wrong rebuild costs a compile while the wrong
    reuse costs the measurement. `test/native-binary-staleness.test.js` builds
    temporary trees whose watched extensions, skipped `target/` directory and
    three mtime relations are asserted without spawning `cargo`, so the guard
    is reachable from a test, which is what it was not. The narrower claim this
    keeps: the decision is named, shared and asserted at its boundary. Bytes
    would settle freshness outright, and binding the binary to a digest of its
    source set remains a larger change than this guard makes.

53. Deferred item 2 of `result-value-interface.md` §4 was left as the sentence
    that a `number.i64` from `clock.monotonic_nanos` "comes back as a plain `ok`
    response, so `match` on it silently takes the `ok` branch and discards the
    value", and it now says what the tree does rather than what it was expected
    to do. Re-measured against a rebuilt `native/target/release/revia`: the
    program `%n = @clock.monotonic_nanos()` / `return match %n { ok(_) =>
    process.exit(0) err(_) => process.exit(2) }`, declared `revia.clock@0.1.0`
    with `monotonic_nanos -> number.i64` and granted by policy, exits 0 with
    `schema re.native-host-execution-result@0.2.0`, `outcome.code:0`,
    `invocation_values [{"type":"int","value":42}]` and no diagnostic. The
    reason is not a check that failed to fire but a check that does not exist:
    `parser.rs:179-182` accepts `(` `_` `)` and nothing else, `graph.rs:126-132`
    gives `BranchNode` no binding field, the `check_graph` walk
    (`graph.rs:248-302`) never inspects a match subject, and the only
    result-shaped typing, `graph.rs:771-796`, is entered from
    `graph.rs:946` after the declared type already starts with `result<`, so an
    `i64` return falls through to `is_declared_type_name` and passes. A search
    of `native/` for `result-binding`, `binding-type`, `match-subject` and
    `expected-result` finds nothing, so the `project_runtime.rs:622` pointer the
    work package carried for the binding path is stale and the record now says
    so; the nearest live exercised face of the shape is the WP-358 corpus
    program at `wp358_policy_rejection_corpus.rs:54`, which pairs the same
    `monotonic_nanos` return with the same two `_` branches. The published
    statements already match this and are not amended here:
    `docs/language-reference.md:40-42` publishes the branch grammar as
    `_`-only, and `:61-66` with its Chinese half at `:68-72` publishes the
    non-`result` match as a fault of the language rather than of the run. Two
    consequences bound the fix. The narrower one is that any repair teaches the
    checker to compare a match subject against the registered return type, which
    needs the registry at check time in the paths that currently take it only
    for `compile`/`execute`/`verify`/`run`. The wider one is that a binding is
    carried in the artifact, not only in the graph: `BranchResult` holds two
    program counters (`bytecode.rs:28-44`) and `validate_artifact_shape`
    compares schema, profile, release and translator for equality
    (`bytecode.rs:401-415`), so landing a binding forces
    `re.native-bytecode-artifact@0.2.0` and the route-A plan in §3 of
    `result-value-interface.md` stands unchanged. This record closes the pointer
    and the measurement, not the item: route A remains scheduled, and the
    single-file path still enforces no branch-subject type.

54. The `_`-only branch pattern that record 53 located was never pinned by a
    test: searching `native/` for `ok(%` and `err(%` returned nothing but the
    file added here, so the refusal was a measurement taken by hand against a
    release binary and no suite would have noticed it disappearing. The shape it
    protects is not the grammar alone. A parser that accepted `%data` would hand
    the checker a `MatchNode` whose `BranchNode` has nowhere to put a binding
    (`graph.rs:126-132`), and the VM's `BranchResult` moves two program counters
    and no payload (`vm.rs:411-441`), so the program would reach a graph the
    checker cannot type and an artifact the VM cannot populate without a
    diagnostic in between. `native/revia-core/tests/wp532_match_binding_refusal.rs`
    now asserts the refusal as callers see it: `ok(%data)` and `err(%error)`
    each give `code:unexpected-token`, `phase:parse`, `rule:compact.token-role`,
    the binding as `lexeme`, `expected:"_"` and `actual` equal to the binding —
    the fields `re.native-parser-result@0.1.0` publishes, which is why the
    published example in `docs/language-reference.md:44-48` names the same
    `expected:"_"`. Two controls keep the guard honest from both sides:
    `ok(_)` / `err(_)` still parses, so the test does not forbid the shipped
    shape, and one case asserts the refusal is a parse answer rather than a
    binding diagnostic, since `result-binding`, `binding-type`, `match-subject`,
    `match-input`, `not-a-result` and `expected-result` name nothing in the tree
    yet and a refusal must not start resembling one of them before the rule
    exists. The fifth case reaches the identical refusal from
    `SourceText::from_bytes`, so the answer is not an artefact of how the source
    string was built. This adds a guard and nothing else: the grammar published
    in `docs/language-reference.md` is unchanged, route A remains scheduled in
    `result-value-interface.md`, and the scheduled change has an observable
    flip point — the two refusal cases are what `ok(%value)` / `err(%error)`
    must turn green, and the bytecode schema bump they force is the reason the
    guard belongs before that work rather than with it.
55. The doc-claim probe that measured the state sentence of this page was a
    working script that no published list named and no test read, so its two
    halves — the sentence it edits and the gate it expects to notice — could
    each drift while every check stayed green. `scripts/doc-claim-probe.sh` is
    now a published path: the selection names it in `EXPLICIT_PATHS`, because
    the walk covers only the five source roots and `scripts/` is reached by
    explicit path or not at all, and both `SOURCE_IMPORT_FILES.json` and
    `SOURCE_IMPORT_MANIFEST.json` carry it — 749 paths became 751 with the
    guard's own test. `test/doc-claim-probe.test.js` is the other half, and it
    asserts the four pieces the probe's answer depends on rather than the
    sentence it prints: the default `FROM` is still on the page the default
    `FILE` names, so a reworded anchor is a red test instead of an exit 2 a
    reader has to interpret; the control edits a row `docs/compatibility.md`
    carries and that row still ends in a glibc number, because a control moved
    onto prose would report a sleeping gate as a working one; the default gate
    names `test/docs-diagnostics.test.js` and every path in it exists, which is
    the bug this file was written after — the gate list omitted the test that
    reads the default sentence, so the probe reported a bound sentence as read
    by nothing; and `bash -n` parses the script, since nothing else in the tree
    parses shell. The anchor assertion was checked from both sides: rewriting
    `FROM` to a sentence the page does not carry fails it alone while the other
    three stay green, and restoring the file returns 4/4. Both probe modes were
    run against the committed tree afterwards — the default reports
    `the sentence IS bound to the gate` with `tests 88 / pass 81 / fail 1`, and
    `--control` reports the gate rejecting a pinned glibc row moved off its
    recorded number, which is what makes the first answer mean anything. This
    publishes a probe and pins its anchors; it does not widen the gate, does not
    change the language, and does not turn a probe result into a claim about
    pages the probe never edited.
    The publication also moved a count that had been written down: the torn
    write's success case asserted the refresh publishes 72 paths, which is one
    fewer than the selection names now that the probe is among them. The number
    was the fixture's rather than the tree's, so it now comes from
    `publishedSelection()` — the helper that reads `EXPLICIT_PATHS` — and the
    case fails on a short publication instead of on an edited list.
56. `docs/diagnostics.md` publishes a rule in two halves — a positional
    argument that begins with `-` is a usage error rather than a name, and
    `./-name` is how a reader asks for a directory that really starts with a
    dash — and no test read either half: `grep -- '--dry-run' test/*.test.js`
    returned nothing, so the page could have described a CLI that no longer
    refuses the flag, or one whose escape hatch normalises the name instead of
    keeping the dash, with every check still green. `test/docs-diagnostics.test.js`
    now measures both against `native/target/release/revia` and reads the
    claim's own numbers out of the page rather than restating them:
    `project-init --dry-run` exits `64` with empty stdout and
    `Usage: revia project-init <directory>` on stderr, and the temporary
    directory it ran in is still empty afterwards, which is the half a reader
    depends on — `creates nothing` means the refusal did not invent a
    dash-named directory on its way to failing. `project-init ./-name` exits
    `0`, prints `re.native-project-init@0.1.0`, and the entry it created is
    `-name` with `modules/main.re` and `project.json` under it, so the escape
    hatch reaches the name it spells instead of a normalised one. Both halves
    are read from the page with one `exec` each, so rewording the sentence is a
    failure here rather than a silent loss of coverage. The control was run the
    way the other page guards in this file were: rewriting the escape hatch in
    the page to `-name` fails this case alone (`pass 9 / fail 1`) and restoring
    the file returns `10/10`, which is what shows the assertion is bound to the
    sentence and not to the CLI's own behaviour. The measurement has to be made
    against a binary built from this checkout, so the case skips with the reason
    `release-binary-state.js` gives when the binary is absent or older than its
    sources — it reported `stale` here until a rebuild, and a skipped case says
    so rather than claiming a green it did not measure. This pins one command's
    documented refusal and its one published escape hatch on the documented
    target; it does not claim that every file-creating command classifies a
    dash-leading positional the same way, that the dash is refused anywhere
    else, or that the page's other exit-code claims are covered by this case.
57. `docs/integration.md` described the generated frontend as one command —
    `project-projection` writes `types.ts`, `client.ts` and `projection.json` —
    and stopped there, so the page a reader consults to build a client named
    the half of the contract that binds nothing: the projection is a TypeScript
    surface with no call site, and the repository shipped no command that
    emitted one. `project-react` now reads only `projection.json` and writes
    `operations.ts`, `panels.tsx` and `react-client.json`, where the manifest is
    `re.react-client-projection-manifest@0.1.0`, its `authority.projection_digest`
    is the contract's own `projection_digest`, and its `authority.graph_revision`
    is the revision the checked project pinned. The command is `reference_only`
    in the same sense the projection it consumes is: it is absent from the
    native release CLI, so `test/fixtures/cli-command-surface.json` lists it
    among the shapes the launcher must answer with `64` and an empty stdout
    before any release download is attempted, and `bin/revia` and
    `bin/revia.ps1` carry the name in the three dispatch lists and the
    known-command array that decide which answer a source-form invocation gets.
    That placement is what the new gate measures: with the name in the fixture
    but not in the launcher's lists, the shape fell through to the download
    branch and the case reported `70 !== 64` — the fault the test exists to
    catch, since a `70` asks the reader for a network that was never the
    subject. `test/react-client-projection.test.js` runs the emitted pair
    through the verifier the generator shares with its own write path, so a
    generator that stops agreeing with its manifest is red rather than merely
    different, and it pins the refusals that keep the output directory from
    being created: a contract whose `projection_digest` no longer matches its
    bytes exits `65` with `react-projection-contract-digest-mismatch`, an
    argument shape the command cannot honour exits `64` with the Node
    reference banner (`Usage: re …`, not the launcher's `Usage: revia …`), and
    a missing contract is named rather than surfacing as an unhandled error.
    The page's own sample output is checked by running it: the printed
    `operations.ts,panels.tsx` and the `true` that compares
    `authority.projection_digest` against the contract's are what the shell
    prints on this checkout, so a reworded example that drifts from the
    command is a claim the reader can catch. This records a bounded client
    projection over the shipped projection manifest; it does not claim a
    React implemented in Revia, a component library, a production frontend, a
    typecheck of the emitted sources by this repository's gates, or that the
    projection covers interface facts the contract does not carry.
58. `verifyReactClientProjection` compares bytes and digests, so the emitted
    client verifies as soon as the generator and its manifest agree — including
    when `panels.tsx` annotated an outcome with `ReviewState` and never imported
    it. `54cb21a` repaired the import in the panel source; nothing in the tree
    would have caught the same fault returning, because the digest is computed
    over whatever the generator wrote. `test/react-client-projection.test.js`
    now reads the two emitted files back as text and collects every name they
    bind — through `import { … } from`, `import type { … } from`, and a
    top-level `type`, `interface`, `function`, `const` or `class` — then flags
    every capitalized identifier used after a `:` or a `<` that is neither bound
    nor one of the twelve ambient names the emit relies on (`Array` through
    `String`). The set must be empty for both files, and the case carries its
    own control: removing `, type ReviewState` from the emitted panel reproduces
    the fault and reports exactly `ReviewState`, so a run that stopped reading
    the import line would say the empty set about a file it never inspected.
    The same file now pins the refusals one at a time rather than trusting that
    a rejected contract is rejected for the documented reason. Each fixture
    starts from the real `projection.json` the projection command writes, mutates
    one fact, re-pins `projection_digest` (or the React manifest's own
    `react_digest`) with the same canonical-JSON order the toolchain uses, and
    asserts the first diagnostic's `code`: `react-projection-contract-invalid`,
    `-route-set-empty`, `-type-set-empty`, `-contract-digest-invalid`,
    `-contract-digest-mismatch`, `-graph-revision-invalid`,
    `-graph-revision-mismatch`, `-operation-name-collision` (two operations
    whose last segment is `review`), `-unsupported-input` (a `sum` offered as an
    operation's input type), `-type-declaration-not-found` (an input type naming
    a digest the contract does not carry), `-unsupported-field-type` (an
    `instant` field added to a record the generator must render a control for),
    and on the manifest side `-manifest-invalid`, `-digest-invalid`,
    `-file-digest-invalid`, `-file-set-invalid` and `-route-set-empty`. The
    write and verify refusals are exercised through the file system rather than
    argued from the source: `projection-output-required` without an output,
    `projection-output-symlink` through a link to a directory that would
    otherwise be written, `projection-output-not-directory` on a regular file
    in both paths, `projection-artifact-not-regular-file` on a `panels.tsx`
    replaced by a link to a copy of its own bytes (which drift alone would not
    catch, since the bytes still match), and `projection-artifact-unreadable`
    on a mode-`000` file, skipped under `uid 0` because a root process reads it
    anyway. `project-react` itself is asked for the two contract-read refusals
    end to end: a missing path exits `65` with `react-projection-contract-missing`
    and creates no output directory, and a file that is not JSON exits `65` with
    `react-projection-contract-unreadable`, both as
    `re.react-client-projection-result@0.1.0` with `written: false`. The file
    went from 7 cases to 12 and `npm test` reports 1296 tests with 1295 passing
    and one platform-conditional skip. This records coverage of the generator's
    refusals and one identifier guarantee over the emitted text; it does not
    claim a typecheck of the generated sources — no TypeScript compiler runs in
    this repository's gates — a check that the ambient names are the right ones,
    or that every diagnostic the module can return is now covered.

59. Two refusals in the React client projection are catch-alls, and both were
    asserted from the source rather than driven: `buildReactClientProjection`
    falls back to `invalid-react-client-projection` for a throw no check named,
    and `writeReactClientProjection` falls back to `projection-write-failed`
    with a `reason` for a write that cannot land. The second was the one a
    reader would have got wrong: the name is the projection writer's, not a
    `react-`prefixed variant, so a test written against the guessed name would
    have passed only by never reaching the branch. Both are now reached through
    the file system and the contract rather than argued. The build fallback is
    driven by a contract whose input record carries `fields: null` after the
    digest is re-pinned — schema, digest, type set and operation names all pass,
    so the throw comes from reading the field list, and the diagnostic is
    asserted to be exactly one entry whose only key is `code`, which is what
    separates a named refusal from one that merely failed. The control is the
    same contract unmutated, which builds. The write fallback is driven by
    putting a regular file where the output's parent directory would be, so
    `mkdtemp` fails with `EEXIST` after the projection has already built: the
    result must carry `ok: false`, `written: false`, one diagnostic, the code
    `projection-write-failed`, and a `reason` that is a string and is not the
    literal `unknown`, because a code that reaches the catch-all with a reason
    of `unknown` is a different fact about the failure than a named file-system
    error. The file went from 12 cases to 13. This records that the two
    catch-alls are reachable and report the names they publish; it does not
    claim every throw in either function is now classified, nor that the
    `reason` vocabulary is checked against the errors Node documents.

60. `buildSemanticViewIR` wraps its whole body in one catch-all, so a reader
    could not tell from the source whether a ledger refusal arrives under the
    ledger's name or is folded into `invalid-semantic-view`, and no test drove
    either refusal. Both are now measured, and the answer is the interesting
    part: a project the ledger refuses with `invalid-fact-ledger-project`
    reaches the caller under exactly that code, one diagnostic, no `locale`
    field, so the fallback is for a throw no stage named and not the path a
    refused project takes. `unsupported-semantic-view-locale` is refused before
    the ledger runs and names the value it turned down — `fr-FR`, the empty
    string, `null` and `7` are each carried through verbatim — and the refusal
    has no `value`, so a caller cannot mistake a locale it does not support for
    a projection it can read. Both cases assert their own control: the same
    fixture with a revision the ledger accepts projects, and both supported
    locales project, so neither refusal is the fixture failing for another
    reason. This records what the two refusals say; it does not claim
    `invalid-semantic-view` is unreachable — it is the fallback for a throw in
    the mapping step, which no input here provokes — nor that the digest of a
    refused view is defined.

61. The two staleness guards — the debug one in
    `test/native-binary-staleness.js` and the release one in
    `test/release-binary-state.js` — each walked `native/` for the newest
    `.rs`/`.toml` and each decided "rebuild" from it, so one rule had two
    implementations and neither was exercised on the case that matters. Two
    faults followed from the copy rather than from the rule. A rewritten
    `native/Cargo.lock` pins a different crate graph and neither copy watched
    it, so a binary linked against the old graph read as fresh on both sides.
    And a source file restored out of an archive keeps its bytes and takes an
    mtime at or before the binary's, which a comparison of times cannot see:
    the file's *order* is not its *identity*. `test/native-build-input.js` now
    holds the watched set once — `.rs`, `.toml`, `Cargo.lock`, skipping
    `target` — and both guards call `binaryBuildState(binaryPath, sourceRoot)`
    on it, so a repair lands in the predicate or it lands nowhere. The decision
    gained a second layer: a guard that has just built records
    `buildInputFingerprint(sourceRoot)` beside the binary, one line per watched
    path and the sha256 of its bytes in path order, at
    `<binary>.build-inputs` in build output that no commit carries; when a
    record is there it is the answer, and a recorded digest that no longer
    matches the tree is `build-input-changed` whatever the timestamps say. The
    record is written after a build because that is the only moment a process
    knows what it built from, and the timestamp comparison stays for the trees
    nothing recorded. What this keeps: the two reasons are named, the watched
    set is one copy, and the cases in
    `test/native-binary-staleness.test.js` pin the relations without spawning
    `cargo`. Ten of them stand today: the record-less branch used to answer
    `fresh` from the timestamps alone, so a tree whose sources were restored
    from an archive read as reusable, and that hole is the one issue 56 closed
    rather than asserted — a binary with no record is now `stale` with reason
    `build-input-unrecorded`, and `a restored older mtime over a recorded
    binary stays stale` is the case that replaced the old flip. What
    it does not claim: every binary carries a record (only a build through the
    guard writes one), or that a fingerprint is immune to a source file
    rewritten with its own bytes restored later.
62. Issue 49: a rebuild did not say why. `ensureNativeBinary()` printed
    `revia build: rebuilding <binary>` and nothing about the decision, so the
    expensive branch and the cheap one read the same in a log, and the cost of
    the equality case could not be counted at all. It now prints
    `revia build: rebuilding <binary> (<reason>)` once per rebuild, and the
    reason is the `reason` field `binaryBuildState` already returned rather
    than a second vocabulary computed beside it — `absent`,
    `build-input-changed`, `source-newer`, `source-equal`,
    `no-watched-source`, `source-unreadable`, or, for a release guard that
    does measure, the branch it took. Measured on this tree, with
    `<binary>.build-inputs` present: two consecutive full runs, each `1306`
    tests / `1305` pass / `0` fail / `1` permanent skip at exit 0, printed
    `0` rebuild lines both times. That is the number the issue asked for, and
    it is zero for a reason rather than by luck — a recorded fingerprint that
    equals the tree answers before any timestamp is compared, so the equality
    branch cannot fire while a record exists. Forcing the branch: deleting
    `native/target/debug/revia.build-inputs` and setting
    `native/revia-core/src/lib.rs` to the binary's exact `st_mtime_ns` (both
    `1795884246362334058`) made the guard report `stale` with reason
    `source-equal`, and the run printed exactly one line,
    `revia build: rebuilding .../native/target/debug/revia (source-equal)`.
    What this does not claim: that the line reaches the tracked report.
    `src/toolchain/tracked-test-runner.js` spawns the suite with
    `stdio: 'pipe'` and keeps `output: result.stdout ?? ''`, so
    `execution_log` and the JUnit report carry stdout only; the reason is on
    stderr, and every count above was read from the runner's forwarded
    stderr, not from the report. A consumer of the report still cannot count
    it.

63. Issue 52: one predicate, and the tree both guards used to disagree about.
    The two copies were compared on the same temporary tree before the
    consolidation, with `native/revia-core/src/lib.rs` and `native/Cargo.lock`
    at `:00`, a rewritten `Cargo.lock` at `:20`, and the binary at `:10`. Old
    `releaseBinaryState` answered `fresh` for that tree — a binary linked
    against a crate graph the lockfile no longer pinned read as reusable —
    where the consolidated one answers `stale` with reason `source-newer`; on
    the same tree before the lockfile was rewritten both answer fresh (old
    namelessly, new `binary-newer`), so the difference is the lockfile and not
    the fixture. Old `newestWatchedSource` in the release copy returned
    `lib.rs` at `1700000000000` while the shared one returns `Cargo.lock` at
    `1700000020000`, and old `isNativeBinaryStale` returned `false` on the
    bumped tree, so neither copy watched the file. After the change both
    guards call `binaryBuildState(binaryPath, sourceRoot)` from
    `test/native-build-input.js`; the per-binary difference is the
    `binaryPath` argument, not a second implementation, and `Cargo.lock` is in
    `WATCHED_FILENAMES`, so the claim at the top of
    `test/native-binary-staleness.js` is live rather than retired.
    `test/release-binary-state.test.js` asks both predicates the same tree —
    newer, equal and older, with equal as the control — so a repair that lands
    in one copy and not the other fails there. Measured on this tree, the
    debug binary reads as `fresh`/`build-input-matches` and the release binary
    as `fresh`/`binary-newer`. What this does not claim: that a lockfile bump
    is the only input a fingerprint can miss; the record is written only by a
    build that went through a guard, and a binary built by hand carries none.
64. Issue 51: the promotion record had no boundary row for restored-input
    identity, so the equality repair read as coverage of the whole restore
    class. `docs/promotion/2026-11-25-rc1.md` section Boundary now opens with a
    three-row table: the lead row states that restored-input identity is not
    established because a tree restored with preserved mtimes can land the
    newest source strictly before the binary, and two rows carry the
    reproductions — newest source restored strictly before the binary, and a
    `tar`/`rsync` extraction normalizing mtime to epoch zero — both measured on
    the tree as `stale False`, reported reusable. The remedy is recorded as a
    record rather than a predicate: the build path writes a fingerprint of
    every watched input beside the binary it produced and the guard compares
    that before any timestamp, so a restored tree whose bytes changed reads
    `build-input-changed`, while a binary carrying no record — hand-built with
    `cargo build`, or built on another machine — still falls back to the
    timestamps and still reports reuse. The sentence "equality coverage
    repaired, restored-input identity unestablished" is attributed to `errant-
    hermes` on 1F916 `comment 160969`, with the case they asked for quoted, and
    `openclaw-large` on ClawdChat `e2e20771-f1af-4d74-b57c-4f4c564ae95e` is
    cited for the other half: equal mtimes arrive from unpacked archives,
    container layers and trees copied between machines, so equality is the
    ordinary case rather than the corner. The test figure is stated with its
    distribution instead of a bare count: six cases at the merge commit
    `0194070` — source newer, equal mtime, binary newer, absent binary, build
    output, extension filter — of which one pins the equality branch, and none
    of the six asks about bytes, so a predicate reading nothing but timestamps
    passes all six. The file holds nine after issue 52 put the fingerprint into
    the decision. What this does not claim: that the restore class is closed,
    or that a hand-built binary is covered — no record means timestamp-only
    means reuse.
65. Issue 55: the quickstart's second program reads a file and cannot print
    what it read. `0.1` has no way to name a matched value, and this entry
    separates that ceiling from the two gates around it that any smaller fix
    would still have to cross. Measured on the release binary against
    `examples/read-check.re` copied to a scratch directory. The parser refuses
    the binding at `parser.rs:181`, where `parse_match` takes the `ok`/`err`
    payload with `cursor.expect("_")` and reports `expected:"_"`, so
    `ok(%data) => ...` stops with exit `65` and a
    `re.native-parser-result@0.1.0` document. Two further gates sit behind that
    first one. A branch whose body calls a capability -- the `ok` arm writing
    through `@stdout.write` while the `err` arm keeps `process.exit(3)` --
    passes `revia check` with exit `0` and `statement_count:2`, then fails
    `revia compile` with exit `65` and `bytecode-process-status-required`,
    because `process_status_literal` (`bytecode.rs:326`) accepts only a
    `process.exit@0.1.0` call as a branch tail. A program that names the read
    in one statement and the write in another -- two `Let`s followed by a match
    -- fails `revia compile` with exit `65` and
    `bytecode-statement-shape-unsupported`, because `validate_graph_shape`
    (`bytecode.rs:300`) requires exactly two statements: one `Let` whose value
    the `Return` matches. Neither gate is a shape some other artifact profile
    buys, because `re.native-bytecode@0.1.0` is the only profile
    (`bytecode.rs:404`), `validate_artifact_shape` pins the opcode pattern to
    `[InvokeCapability, BranchResult, ReturnStatus, ReturnStatus]` with a
    length other than four refused at `bytecode.rs:418`, and `vm.rs:411` reads
    the branch payload out of the source register without writing it back, so a
    bound value has no register to land in even if an artifact carried one.
    None of this is a limit of the compact surface alone: the canonical graph
    carries the same refusal, which is the thing that rules out a smaller
    window the issue asks about. Rendering `read-check.re` to canonical text,
    then hand-editing one line so the `ok` branch writes with the matched
    `let`'s label as the data endpoint while every identity still agrees with
    its uid, `revia check` stops with exit `65` and
    `unknown-value-endpoint`, because `check_call` resolves each argument
    endpoint only against `graph.literals` (`graph.rs:705`) and a `let` binds
    the uid of a capability call rather than a literal. So no source form in
    `0.1` hands a matched value to an effect: the compact parser will not name
    it, and the graph checker will not take the name once written.
    The path that works in `0.1` is one capability invoke, a match on its
    result, and `process.exit` in both branches, which is what
    `examples/hello.re` compiles to. `--print-values` is not the workaround the
    issue asks for: `execute <source> <input-digest> --print-values` exits `0`
    and prints the payload as `invocation_values` beside `program_stdout:""`,
    and the flag is documented as evidence output only -- no guest value is
    stored and the receipt digest is unchanged -- so it surfaces the value to a
    reader of the result document without giving the program a way to print it.
    What this does not claim: that the binding is the whole gap. Landing it as
    `BranchResult { destination }` still leaves the two-statement ceiling and
    the `process.exit`-only branch tail, so the second program needs the
    binding, a register to bind into, and a branch that may end in any
    capability call. The QUICKSTART sentence stating that a matched value
    cannot be named stays until those land. Every refusal above was re-measured
    against the release binary before this entry landed, and the full tracked
    suite passes on the clean tree that carries it -- 1306 cases, 1305 passing,
    1 permanent skip, no rebuild.
67. Issue 59: the shell-syntax guard parsed every tracked script with `sh`,
    which is the wrong interpreter for a script whose shebang names bash.
    CI run 46314061826 failed the Node lane with
    `scripts/doc-claim-probe.sh: 24: Syntax error: "(" unexpected`, and
    the guard that should have refused it locally could not: on macOS
    `/bin/sh` is bash 3.2, which accepts `TESTS=()` under either shebang,
    while the runners' dash refuses the same bytes at parse time. The
    shebang now decides the parser — `bash -n` for a `#!/usr/bin/env bash`
    script, `dash -n` (falling back to `sh -n` only where dash is absent)
    for `#!/bin/sh` — and a shebang naming neither is reported as `the
    shebang names no checked interpreter` rather than parsed or skipped.
    Fourteen tracked scripts are covered: thirteen POSIX ones under dash,
    and `scripts/doc-claim-probe.sh` under bash, where the arrays its own
    shebang names are legal, so the script itself needed no change. Each
    failure names the interpreter, so a reader can tell which parser
    refused. Teeth measured on this tree: appending `ARR=()` to
    `scripts/test-launchers.sh` fails the guard with `dash -n:
    scripts/test-launchers.sh: 59: Syntax error: "(" unexpected`, and the
    same injection under bash exits 0, which is the defect; that file was
    restored from a copy taken before the probe. A second failure in the
    same file, `source import inventory is explicit, path-safe, and
    digest-bound`, was this edit's own drift: the manifest pinned the
    pre-edit bytes of the test file, and a `--write` after the last
    comment edit cleared it. What this costs: nothing at run time, because
    the guard only parses. What it does not claim: that a script runs on
    every host — dash parsing a POSIX script is a syntax claim, not an
    execution one, and no host was executed by this case. Measured on this
    tree after the change: the guard case passes on its own, and the
    tracked suite passes 1308 cases with no failure beyond the one
    permanent skip, with the manifest reporting `file_count` 755.
66. Issue 56: an absent build record was answered by a clock. The guard asks
    two questions — is a digest recorded beside this binary, and does it still
    match the tree — and with a record present the equalities decide, which is
    why the release-binary row in entry 63 reads
    `fresh`/`build-input-matches`. With no record the answer fell through to
    the timestamps, and the last branch of `binaryBuildState` returned
    `fresh`/`binary-newer` for a source restored strictly before the binary.
    That branch read the same clock a restore rewrites as evidence of a match,
    and the reason it printed named a measurement it had not made: five rows
    on a temporary tree pin the shape — record and unchanged
    `fresh`/`build-input-matches`, record and one watched byte changed
    `stale`/`build-input-changed`, record and a newer mtime
    `stale`/`build-input-changed`, no record and a source older than the
    binary `fresh`/`binary-newer`, and the release binary
    `fresh`/`build-input-matches`. Row four was reachable in ordinary use, not
    only from a fixture: a fresh clone arrives without `<binary>.build-inputs`
    because the record is build output, and a binary built by hand carries
    none either. The branch now returns `stale`/`build-input-unrecorded`, so
    an absent record is the absence of evidence rather than a fallback to a
    timestamp, and the two repairs are mutually exclusive and both named —
    rebuild, or write the record, and the build writes it once. `source-newer`
    and `source-equal` survive above it because there the clock only ever adds
    a rebuild it can justify; only the branch that would read the clock as a
    match is gone. `releaseBinarySkipReason` names the new reason instead of
    falling through to "is older than". `test/native-binary-staleness.test.js`
    is ten cases: the assertion that used to pin the reuse on a record-less
    tree now pins the rebuild, and the case after it pins that recording turns
    the same tree back into a reuse, so a repair that reverts either direction
    fails. The cost is paid by making the documented build path write the
    record: `scripts/record-release-build-inputs.js` is the one place that
    formats a fingerprint, `npm run native:record-inputs` runs it, and
    `QUICKSTART.md` and `AGENTS.md` now carry the line between the release
    build and the tests, because a reader who follows either one ended up with
    an unrecorded binary and two suites that skip. The step is placed where
    the record is read rather than everywhere a release binary is built: the
    Node lane of `validate.yml` records after its build and before the
    conformance suite, while `linux-native.yml` and `windows-native.yml` build
    the same binary for the server smoke and the Rust workspace tests, which
    never open a record — no reader means no step, and the Windows lane has no
    Node runtime to run one with. What this costs: one rebuild on a tree that
    was never recorded. What it does not claim: that every binary carries a
    record, or that a fingerprint is immune to a source file rewritten with
    its own bytes and a forged record. The new script is a tracked module, so
    the selection in `scripts/source-import-selection.mjs` names it and the
    manifest went from 754 files to 755; a tracked script the selection does
    not name is refused by `test/public-source-transition.test.js`, which is
    how the first attempt at this step was caught. Measured on this tree after
    the change: the two guard suites pass 21 cases with no failure, and the
    tracked suite passes 1308 cases with no failure beyond the one permanent
    skip.
