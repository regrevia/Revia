# Function and Module Effect Contracts

A capability declaration, project allowlist, and runtime host policy are not a
function's effect contract. Revia now has a bounded explicit contract for
function declarations: the interface says which schema members and effect
footprints a body may use, and the checker rejects a body that exceeds them
before execution.

## Function declaration

Opt in with `re.function-declaration@0.2.0` in the existing `re 1.0 compact`
function-declaration form. Add `requires` beside the existing signature and
body:

```json
{
  "requires": {
    "capabilities": [
      {"member": "write", "reference": "process.stdout@0.1.0"}
    ],
    "effects": [
      {
        "access": "write",
        "resource": {"domain_digest": "sha256:2222222222222222222222222222222222222222222222222222222222222222"}
      }
    ]
  },
  "schema": "re.function-declaration@0.2.0"
}
```

The declaration still carries its `body`, `module`, `name`, `input_type`,
`output_type`, and `error_type`. `requires` is mandatory in `@0.2.0`; its two
members are required. Empty `capabilities` and `effects` mean pure. The older
`re.function-declaration@0.1.0` remains valid and has no inferred ceiling:
absence of `requires` does not mean pure.

A capability is the exact `(reference, member)` pair, not a local `@alias` or
review-fact name. A missing schema revision or member is rejected rather than
silently treated as an unknown-but-allowed effect. Duplicates and unknown
fields are rejected before set normalization.

An effect is a `read` or `write` access to a resource `domain_digest`. The
checker derives actual access modes and domains from the schema registry; it
does not infer them from a member's spelling or a caller-provided alias. A
resource without `segments`, or with `segments:null`, covers its whole domain.
An exact segment list restricts the ceiling to those typed canonical segments.
Unknown actual segments cannot be proven to fit a narrower segment ceiling.

The built-in catalog covers `process.stdout.write`, `process.args.read`,
`fs.read.read_file`, and `fs.write.write_file`. Both validators also accept an
explicit host-schema registry: Node takes its `SchemaRegistry`, while native
uses `parse_effect_registry` plus `validate_declaration_with_registry` and
`parse_interface_with_registry`. The declared `access`, `resource_catalog`,
alias, and parent lineage determine the actual domain and mode; a placeholder
argument makes a segmented footprint unknown rather than exact. The shared
`function-effect-declared-registry.json` fixture pins a declared-member success,
parent-lineage binding, digest, and ceiling refusal across both toolchains.
Native `project-surface-check --schema-registry <registry> <project>` uses the
same projection while loading exported interfaces and checking module bodies;
omitting the flag retains the built-in-only behavior. For declared schemas, the
validator APIs also accept per-call `resourceArguments`: Node takes
`{ callId: { parameter: "text" } }`, and native takes the corresponding
`validate_declaration_with_registry_and_arguments` map. `fs.path` and
`text.utf8` values are encoded as UTF-8 bytes in catalog order, so an exact
segment ceiling can be checked and its interface digest pinned. Missing values
remain unknown; built-in schemas, unknown calls/parameters, and other value
kinds are rejected for this explicit-argument path. Project declarations still
carry types rather than concrete runtime arguments, so the project CLI keeps
its placeholder behavior.

## Public interface and digest

`re.function-effect-interface@0.1.0` carries the function identity, normalized
signature types, and `requires`. It deliberately excludes the implementation
body and local aliases. Its digest therefore stays unchanged when only local
names or presentation order changes, but changes when the signature or ceiling
changes.

`re.module-interface@0.2.0` permits a function export to carry this interface
as `effect_contract`. A function export must carry it in that schema version.
Type and value exports must not carry it. The export's `contract_digest` must
equal the effect-interface digest, and its module/name must agree with the
export. The old `re.module-interface@0.1.0` does not accept the new field.

`src/toolchain/function-effect-contract.js` validates a declaration, returns
its public interface, and computes its digest. `module-contract.js` verifies
public exports. `lowerValidatedModuleSurface` then checks the actual body and
its review capability `(uid, member, reference)` bindings. For a new `@0.2.0`
declaration, the body's local alias must also be `@` plus the last segment of
the review capability instance. This gives aliases a deterministic binding
without turning them into portable schema identities. `project-check`
also requires each contract reference to occur in the project
`allowed_capabilities`: the effective authority is the intersection of the
function ceiling and project allowlist. This applies to source-owned
contracts and to contracts reached through a call; an unused external
interface does not expand a local project's authority. Runtime host policy
remains a separate fence.

Direct calls in `body.calls` are checked too: every callee must have an
explicit contract, and its required capabilities/effects must be a subset of
the caller's. A wider helper cannot be hidden behind a narrower export.
Function-call cycles are rejected, including cycles across modules. Package
and external interface exports use the same contract identity and subset
rules. External resolution follows the dependency's `(package_digest, module)`
identity, never the first matching module name; internal imports must remain
package-scoped. Call-level input/output/error types use the same closed type
reference grammar as the signature. A legacy declaration without a public
ceiling cannot be silently used as a known-pure callee.

`native/revia-core/src/function_effect.rs` implements the same public
interface schema and digest. Native project-surface validation checks the new
declaration's body, export binding, project allowlist, and direct-call
closure. `project-surface-check --schema-registry` applies that registry during
both manifest loading and body validation; WP68's registry-surface integration
test executes the CLI with and without the registry and checks a changed-effect
refusal. Shared fixtures in `test/fixtures/function-effect-contract-corpus.json`
pin the interface digest across Node and native. The declared-registry fixture
separately pins the same digest for an out-of-tree schema member. Legacy
declarations and interfaces retain their previous behavior. Effect-contract diagnostics carry
the export, call ID or node UID, member/reference, and actual effect where the
bounded static representation provides them. Native places these fields in an
optional diagnostic `details` object; existing diagnostics without details
remain unchanged.

## Compact source checking

The current `re 0.1 compact fn` grammar is unchanged. For callers that already
have a ceiling, the Node API
`checkSourceWithEffectContracts(source, { contract: { name, requires } })`
checks the function against that explicit contract and returns the same public
interface and digest. It does not infer a contract from observed calls, add
effect syntax to the source, or execute the program. Native compact-source
parity for this Node convenience API is not claimed.

This is a bounded checkable interface slice, not a complete effect-polymorphic
type system, a production definition store, or Stable V1.0.
