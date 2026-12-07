# Declared Supervision

Revia has a bounded supervision contract and actor runner. It addresses the
smallest process-model gap: a graph names the unit that failed, the supervisor
that owns it, and the bounded `one_for_one` restart policy that ran. It does
not turn an ordinary `result<T, E>` into a task retry, catch a native process
panic, or provide an OTP scheduler.

## Contract

`re.supervision-contract@0.1.0` is validated against an existing
`re.project-concurrency@0.1.0` graph. Its children exactly cover that graph's
validated task identities; an omitted sibling, an extra unit, a stale
`graph_revision`, a different `scope_path`, or a forged `task_id` is rejected
before any performer starts.

```json
{
  "children": [
    {
      "branch": "worker",
      "entry": "run",
      "graph_revision": "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
      "module": "agent.worker",
      "restart": "transient",
      "scope_path": ["runtime"],
      "task_id": "sha256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
    },
    {
      "branch": "sibling",
      "entry": "run",
      "graph_revision": "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
      "module": "agent.sibling",
      "restart": "temporary",
      "scope_path": ["runtime"],
      "task_id": "sha256:cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc"
    }
  ],
  "graph_revision": "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
  "restart": {"max_restarts": 1, "window_ms": 100},
  "schema": "re.supervision-contract@0.1.0",
  "strategy": "one_for_one",
  "supervisor": "agent.runtime.supervisor"
}
```

The task ID remains the existing digest of `{branch, graph_revision,
scope_path}`. `module` and `entry` are the declared unit's dispatch metadata;
the callback receives them with the unit identity and attempt. The bounded
slice does not infer a child implementation from an alias or silently resolve
another graph revision.

`permanent` and `transient` restart a failed child; `temporary` leaves it
failed. Completion does not restart a permanent child in this bounded actor
run. `max_restarts` is a nonnegative safe integer and `window_ms` is a positive
safe integer. They are a shared budget for the supervisor across all its
children, not a fresh allowance for each child. The first failure anchors the
shared window; elapsed time is measured by a caller-provided monotonic
millisecond clock, defaulting to a constant zero for a deterministic
single-window test. There is no wall-clock read, random backoff, implicit
durable-task retry, detached child, or unbounded loop.

## Execution and receipt

`src/toolchain/supervision-contract.js` exports
`validateSupervisionContract`, `supervisionContractDigest`, and
`executeSupervisedProject(project, contract, options)`. `options.perform`
receives `{attempt, child, scope_path, supervisor, task_id, unit}` and returns
an explicit value:

```js
{ outcome: 'completed', value: { accepted: true } }
// or
{ outcome: 'err', error: { code: 'worker-failed' } }
```

A typed `err` is a contained child failure. Its own child is restarted only
under the declared policy. Every sibling is allowed to finish; a restart
limit/window excess returns `ok:false` with the failed unit, supervisor,
strategy, and the sibling's completed outcome. A thrown callback error or
malformed performer outcome remains `supervision-host-fault`, not a business
`err` and not an implicit successful restart. Siblings are still settled
before the receipt is returned.

`re.supervision-receipt@0.1.0` contains the contract and graph digests,
supervisor, strategy, and canonical unit records. `supervision.restarts` and
`supervision.restart_window_ms` record the shared budget actually consumed.
Each unit record includes its task identity, dispatch metadata, attempts,
restart count, shared-window reading, typed failures, outcome, and completed
JSON value. Units are ordered by
scope/branch identity rather than Promise completion order. No claim is made
about a parallel scheduler's wall-clock ordering.

Passing `null` as the contract retains visible unsupervised behavior: all
units are attempted once, but a typed failure produces
`unsupervised-unit-failure` and `supervision.declared:false`; it cannot become
a successful whole-program result.

The native core exposes the same contract model and bounded callback runner
in `native/revia-core/src/supervision.rs`. It accepts a graph revision and
validated task identities, and checks complete child coverage against them;
it does not add a second native `re.project-concurrency` plan parser. Its
checked tests cover the same small contract corpus and use an explicit
monotonic clock. A Rust unwind from a performer or clock is contained as
`supervision-host-fault` with `supervision-performer-panic` or
`supervision-clock-panic`; the failed child is not restarted and siblings still
finish. The ordinary panic hook may still log the unwind, and `panic=abort`,
FFI faults, and panics outside those callbacks retain their existing behavior.
This is callback containment, not process isolation.

## Verification

`test/supervision-contract.test.js` measures two siblings where the worker
fails once, restarts, and completes while the sibling completes once. Further
cases cover repeated failure beyond the bound, elapsed windows, all three
restart declarations, host faults, absent supervision, detached children,
stale identity, incomplete coverage, and malformed bounds. The native WP67
suite covers the corresponding bounded contract and runner cases.
