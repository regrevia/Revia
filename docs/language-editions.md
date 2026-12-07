# Language Editions

The source header selects the language edition; it is not a request to use the
newest grammar the toolchain happens to know.

## Contract

A toolchain that accepts `re 0.2 compact` must still accept a pinned
`re 0.1 compact` program with its `0.1` parse and execution meaning. A later
edition may add syntax, but it cannot give that syntax meaning under a `0.1`
header, drop the `0.1` parser, or make the old program take a different
execution path. Unknown versions still exit 65 with
`unsupported-language-version`; they are not parsed as the nearest supported
version.

The baseline executable edition is `re 0.1 compact`, registered as
`compact-result-wildcard@0.1`. Its result patterns are `ok(_)` and `err(_)`;
there is no result-value binding position. `ok(%data)` and `err(%error)` are
not accepted in this edition. Native and the Node reference registry also
accept a bounded `re 0.2 compact` result-binding slice, registered as
`compact-result-binding@0.2`. See [result value binding](result-value-binding.md)
for the implemented boundary and remaining artifact limits.

`src/toolchain/edition-contract.js` records the edition registry. The parser
chooses that registered edition explicitly instead of inferring it from the
header's shape or treating the latest profile as the meaning of every header.
Adding a future profile alone therefore cannot silently reinterpret a `0.1`
program: the new parser must have its own registration and dispatch while the
`0.1` registration remains present.

This is an edition compatibility rule, not a multi-year cadence, a released
`0.2` asset, general `0.2` control flow or AOT parity, or a Stable V1.0 claim.

## Measured fixture

`examples/hello.re` is the shared `0.1` fixture.
`test/fixtures/language-edition-hello.json` pins its source digest, exact Node
parse-result digest, `Hello, World!\n` stdout, and zero exit status. The Node
tests also require a `0.1` binding-shaped program to retain its
`unexpected-token` / `expected:"_"` refusal and unknown versions to retain the
header diagnostic.

`native/revia-cli/tests/wp62_language_edition.rs` parses and executes that
same source and pins its native graph revision, stdout, and zero
`process.status`. It also checks `0.2`, `1.0`, and `9.9` header refusals.
These tests are intended to remain when a later edition is added: changing a
pinned `0.1` meaning requires an explicit new counterexample, not a snapshot
refresh.

## The project surface is separate

`re 1.0 compact` is the header of the project module-surface format used by
`module-surface` and project checks. It is not a later edition of
`re 0.1 compact`: its declarations describe modules, contracts, and review
facts, not the executable source grammar above. `project-init` seals the
executable module as `re 0.1 compact`; a module-surface authority check is a
separate `re 1.0` operation. Neither parser should accept the other's header
by guessing that the greater number means a newer edition of the same syntax.

The current `0.1` executable syntax, the scheduled `0.2` syntax, and the
`1.0` project module surface therefore have separate dispatch and evidence.
The edition contract does not merge their schemas or promise that their
respective artifacts are interchangeable.
