# Checked Resource Handle Ownership

The canonical concurrency graph has a measured ownership slice. It is not a
new `re 0.1 compact` syntax, a complete borrow checker, or a claim that the
current compact executable can write `par` or handle-close expressions.

`lowerConcurrency` accepts `re.concurrency-contract@0.1.0`. A region's
`handles` entries declare:

- `id`: stable handle identity;
- `owner`: the child branch that owns the handle, or `parent` for an explicit
  parent borrow;
- `used_by`: the exact branches allowed to reference it in effect footprints;
- `closed_by`: the owning child that closes it, or `null` for a parent borrow;
- `escapes`: must be `false` for a child-owned handle; a parent-owned handle
  may be `true` because it can outlive the borrowing child region.

A child-owned handle is used only by its owner (or not used at all) and is
closed by that same owner. An unused child handle can therefore be closed
legally without inventing an access. A parent-owned handle may be borrowed by
declared branches but cannot be closed by a child. Effect footprints must
exactly realize the declared handle users. Existing resource-footprint conflict checks remain separate:
read/read may coexist, while potentially overlapping writes are refused.

## Diagnostics

The checked-in `test/fixtures/resource-handle-corpus.json` exercises valid
owner close and parent borrowing, plus these stable refusals:

| Code | Meaning | Location evidence |
|---|---|---|
| `child-resource-escape` | A child handle is declared to escape | `handle`, `owner`, `owner_region`, and region-exit `illegal_use` |
| `child-resource-lifetime-violation` | A child handle has another user or lacks its owner's close | Handle/owner/region plus non-owner branches and `closed_by` |
| `undeclared-resource-handle-use` | An effect uses a handle outside its declared users | Handle/owner/region plus exact `branch` and `effect` |
| `parent-resource-closed-by-child` | A child closes a parent-owned handle | Handle/owner/region and closing `branch` |
| `resource-handle-use-mismatch` | Declared and actual effect users differ | Handle/owner/region plus declared and actual users |

`revia check` also recognizes the explicit
`revia.resource-handle-corpus@0.1.0` wrapper. This is a canonical-graph
inspection input, not a new source-syntax prefix or an executable `par` claim:

```bash
revia check test/fixtures/resource-handle-corpus.json
```

The command returns `re.resource-handle-check-result@0.1.0` with the number of
checked / accepted / rejected cases and the actual refusal details. A graph
whose expectation is `ok:true` must be accepted and exits `0`. A graph with
`ok:false` must be refused, and exits `65` when tested alone. Every expectation
in a checked corpus must carry an explicit boolean outcome. The mixed
refusal corpus reports `accepted:3` and `rejected:6`, returns `ok:false`, and
exits `65`; this identifies its six intentional invalid graphs rather than
silently accepting them as planned test failures. An actual outcome different
from its expectation is also a check failure, not a pass.
`native/revia-cli/tests/wp61_handle_check_corpus_cli.rs` invokes the
real CLI on the entire corpus and then on each individual graph, including raw
UTF-8 output and status. Other source files retain their existing native parser
receipts and discarded-value guidance.

`test/resource-handle-contract.test.js` runs the complete graph corpus rather
than only constructing a diagnostic string. Accepted graphs close a used or
unused child handle in the owner branch, borrow the parent handle in a
sibling, and allow the parent handle to outlive the borrowing region. Invalid
child escapes, cross-scope uses, and declaration mismatches fail before
execution.

The existing project-task `mutable-resource-alias-conflict` check is a related,
separate boundary: mutable aliases cannot cross task scopes, even for reads.
`test/project-concurrency.test.js` and its corpus cover that rule. Neither
check infers ownership from a local alias or waits for a runtime race.

The bounded implementation is in
`src/toolchain/concurrency-contract.js` (`normalizeHandles` and
`validateHandleUses`). Native exposes the same ownership projection in
`native/revia-core/src/resource_handles.rs` and runs the identical nine-case
corpus, including inline branch/effect and illegal-use details. Its malformed
input boundary also covers unknown/cross-branch and cyclic effect ordering,
duplicate effect/dependency IDs, and unprojected control paths, using the same
stable diagnostic codes as Node. It is an ownership validator, not a second
native concurrency-plan lowerer. Neither
side implements Rust lifetimes, `Send`/`Sync`, traits, arbitrary host-object
canonical values, or production process ownership.
