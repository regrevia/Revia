# Definition Identity

The Node reference toolchain exposes a bounded, function-level content identity
for checked source. It lets an agent recognize the same implementation after a
module or capability alias changes, and resolve the original checked function
by that identity. This is an inspection and reference slice, not a production
definition store or a claim that the native executable already resolves imports
by content hash. Native also has a bounded core implementation in
`native/revia-core/src/definition_identity.rs`: it computes the same digest for
checked `re 0.1` functions and the bounded `re 0.2` result-binding form, and
resolves matching function references. Its built-in schema artifact is
synchronized with `demoSchemaDefinitions`, and the shared native corpus pins
hello, fs.read, duplicate-call, statement-order, and result-binding cases.
Native `revia definition` and `revia definition-resolve --digest` expose the
same catalog/resolution schemas; `--schema-registry` admits declared references
and includes their definition content in dependency digests. Resolution returns
the native checked function nodes rather than executing or persisting them.
The bounded intrinsic slice also covers `std.bytes.decode_utf8(value: bytes)`:
the native contract artifact is synchronized with Node's
`minimalStdOperationContract`, and compact/canonical forms have the same digest.
Invalid bytes and unknown operations remain checker failures. This is a
check/identity contract, not a claim that either executable VM runs this
intrinsic, that `re build` lowers it, or that arbitrary minimal-standard
operations are supported. Minimal-standard operations beyond `process.exit`
and this named intrinsic remain outside the definition slice.

## Digest

`src/toolchain/definition-identity.js` canonicalizes a checked function into
`re.definition-syntax@0.1.0`, then applies SHA-256 to that canonical JSON. The
`re.definition-identity@0.1.0` schema names this identity model.

The normalized form preserves return types, literal types and values, statement
and branch structure, typed argument names and value edges, member names, and
resource/effect contracts. Statements and branches use semantic ordering rather
than source insertion order. Positional and named argument spellings normalize
through the checked argument bindings.

The following are metadata and are excluded:

- allocated `uid` and `label`;
- function names, module names, and capability instance aliases;
- source locations, statement binding aliases, and presentation order;
- schema `identity` and `revision` labels.

A literal endpoint is identified by the digest of its type and value. A `re 0.2`
result-binding endpoint is identified by a role digest of its `ok`/`err` variant
and the projected result-payload type, not by its source alias or branch UID.
This preserves identity when a binding is renamed or all graph UIDs change while
keeping different payload types distinct. Re-encoding the same checked function
as canonical source preserves its digest, including these result bindings. A
capability dependency is identified
by `schemaDefinitionDigest`, the digest of
its members, parameters, returns, errors, effects, and resource declarations.
Thus a dependency is content-addressed rather than resolved through a local
instance alias. Intrinsic operations such as `process.exit` and the minimal
standard operations use their declared operation contracts in the same way;
raw revision labels are not included. Producer edges use the normalized call's
content digest, never a source-order index. All collection ordering uses UTF-8
byte order rather than the host locale. Changing an implementation or
dependency's content changes the corresponding digest.

This does not replace UID allocation, graph revision, canonical reversibility,
structured patch identity, or execution. A graph revision and a definition
identity answer different questions.

## Inspect and resolve

From the repository root:

```text
npm run re -- definition examples/hello.re
npm run re -- definition-resolve --digest sha256:HEX examples/hello.re
```

`definition` returns `re.definition-catalog-result@0.1.0` with each function's
name and digest. `definition-resolve` returns
`re.definition-resolution-result@0.1.0` and every matching checked function,
including its original name and graph nodes. A digest can match multiple copies
of the same implementation; the resolver returns all of them rather than
choosing an arbitrary name.

`definition-not-found` reports that no checked function matches, and
`invalid-definition-digest` rejects a malformed digest. Both exit `65`. A source
check failure keeps its existing diagnostic envelope. An unreadable file or
invalid UTF-8 returns `ok:false` with `input-file-unreadable` or the decoder's
diagnostic in the corresponding catalog/resolution result schema, rather than
falling back to unstructured text.

The slice is deterministic across independently written copies with different
module names, function names, capability aliases, result-binding aliases, or
UIDs. It does not execute a resolved definition, import a package, persist a
codebase, support every `re 0.2` construct, or claim Stable V1.0. A persistent
native definition store and execution-by-digest are not claimed.
