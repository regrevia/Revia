# Bounded comparison controls

Run from this directory using Python 3.11+, Rust with edition 2024 support,
Go and a native release build of the repository CLI. The release build steps
are in [the contributor guide](../../AGENTS.md). Each command should exit 0.

```sh
python3 -B -m unittest
cargo test --offline --locked --test service
python3 -B context.py ../../examples/agent-expense-review expense.api
python3 -B compare.py --mode native --power 'pmset powermode 1' --cpu 'Apple M5 Pro'
```

Supply the actual execution mode, CPU and power policy for your machine.
Keep raw results outside the source tree. The comparison builds in a temporary
directory. The two Rust executables share one Cargo release build. The Go
baseline uses the standard optimizer and trimpath. Neither uses PGO.

## Scalar count (#87)

The input comes from the digest-pinned minimal standard library corpus.
All three binaries read the same UTF-8 bytes for `hé🙂` on stdin and must print
`3` plus a newline. The Revia driver invokes the native standard-library
operation with request validation. It does not execute a whole project.
Each run includes one discarded warmup and ten sequential subprocesses.
A wrong result aborts measurement. Each nested record follows the public
[comparison schema](../rc1/comparison/record.schema.json). The declared
effect tree is empty. Each binary is trusted and its effects are not traced.

Cold wall time includes process launch, pipes and scheduling. The median
comparison only exercises the slowdown control. Sample size, serial order,
different validation costs, and missing steady-state and resource observations
preclude a parity verdict. Service comparison and full receipts remain pending.

## Cancellation and resource controls (#88)

The loopback test holds an active handler, requests cancellation, completes a
sibling request, lets the handler return and requires cancellation without a
success response. It checks a fresh request before and after an injected
handler error. All workers join in each of five rounds. This tests cancellation
at a handler boundary. It does not promise interruption of a blocked read.
The separate Python control detects strictly increasing synthetic counters
and refuses gaps or stale ticks. Live resource sampling, slow clients,
compatibility replay and long-duration comparison remain pending.

## Checked context and trial accounting (#89)

The read-only Python adapter runs the native checker on every request. The
module-name filter is a literal case-sensitive substring. Pass `--revision`
to reject stale graph revisions. An invalid project or stale revision exits 2.
A miss has no cards. Output covers module paths, source and interface
digests, and direct dependency names within three cards and 1,200 UTF-8 bytes,
including the trailing newline. A large first card can leave a truncated
response with zero cards. This adapter does not infer effects or parse prose.
The trial control counts stale revisions and incorrect effects as failures
and leaves incomplete cost data unknown. Detailed definitions, effect
contracts, and independent counterbalanced trials remain pending.

To inspect a definition or capability declaration, take the graph revision
from a summary and request an exact module name. Example from this directory:

```sh
project=../../examples/agent-expense-review
revision=$(python3 -B context.py "$project" intake | python3 -c 'import json,sys; print(json.load(sys.stdin)["graph_revision"])')
python3 -B context.py "$project" agent.expense.intake --revision "$revision" --source-offset 0
```

Each source page includes its zero-based Unicode character offset and the
one-based line containing the first character. While truncated, advance by
the character count of the decoded text, retaining the same revision.
The checker validates the graph each time. The adapter verifies the selected
file against its checked digest before returning any source. Pages stay
within 1,200 bytes even when one declaration exceeds the whole budget.
