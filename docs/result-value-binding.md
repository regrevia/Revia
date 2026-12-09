# Result Value Binding in re 0.2

The native toolchain and Node reference toolchain have a bounded `re 0.2
compact` result-binding slice. They keep the `0.1` grammar and execution
behavior unchanged while allowing a matched result payload to be used in its
branch's effect call.

## Example

```re
re 0.2 compact
unit @echo

cap @input: fs.read@0.1.0
cap @stdout: process.stdout@0.1.0

fn @main() -> process.status {
  %contents = @input.read_file("in.txt")
  return match %contents {
    ok(%text) => @stdout.write(%text)
    err(_) => process.exit(1)
  }
}
```

With `in.txt` containing `hello-value\n`, native execution emits that text and
returns status zero. The successful stdout effect's result is mapped to zero;
its error result maps to one. The initial input error branch explicitly exits
one. This is a bounded process-status lowering, not a general exception or
result-to-status conversion.

## Grammar and type rules

- `re 0.2 compact` accepts `ok(%value)` and `err(%error)` as well as `ok(_)`
  and `err(_)`. The alias is local to its branch body.
- A binding must be consumed by an argument in that branch. A wrong-branch or
  out-of-scope reference is `unknown-edge-endpoint`; an unused binding is
  `result-binding-unused`.
- The subject must have a declared `result<Ok, Error>` type. The branch
  binding receives the corresponding half, not a stringified result or an
  untyped host object. A non-result subject is
  `result-match-subject-not-result` in `0.2`.
- A binding used where its projected type does not match the argument is
  `result-binding-type-mismatch`. The checker does not silently turn an error
  object or integer into text.
- `re 0.1 compact` retains `ok(_)` and `err(_)` only. A binding under that
  header remains `unexpected-token` with `expected:"_"`; legacy non-result
  behavior is not silently changed.

The Node reference toolchain implements the same bounded compact and canonical
execution shape, including `ok(%text) => @stdout.write(%text)`. Its canonical
artifact identifies `re.canonical@0.2.0`; the portable bytecode/AOT parity
surface is not implied by this interpreter and build-stub evidence. The edition
registry and pinned `0.1` fixtures remain in force.

## Artifact boundary

`re.native-bytecode-artifact@0.2.0`, `re.native-bytecode@0.2.0`,
`re.native-bytecode-release@0.2.0`, and
`re.native-bytecode-translator@0.2.0` use `re 0.2 bytecode`. A binding argument
is serialized as `data=result:ok:%text` (or the corresponding `err` form).
`BranchResult` stores the payload under that branch's declared binding, and
the VM resolves only the matching variant and alias.

`ReturnCapabilityStatus` is the bounded instruction for the example's stdout
result-to-status lowering. Existing four-instruction `0.1` artifacts keep
`re.native-bytecode-artifact@0.1.0` and the old `re 0.1 bytecode` header. Old
binaries reject new artifact schemas and new verification rejects cross-version
artifacts; there is no untagged bytecode skew.

`re 0.2 canonical` round-trips the branch binding and its UID endpoints in both
toolchains. The canonical reader accepts both `re 0.1 canonical` and
`re 0.2 canonical` rather than feeding canonical text to the compact parser.
Node's `test/result-value-binding-node.test.js` additionally executes its
self-contained build stub and checks the release-lock schema. The shared
`test/fixtures/result-binding-echo.re` and
`test/fixtures/result-binding-echo-canonical.re` fixtures are consumed by both
WP69 and the Node test, so both toolchains must produce the same canonical
bytes, not merely equivalent behavior. `result-binding-refusals.json` further
pins wrong-type, wrong-scope, and non-result diagnostics on both sides;
`checkSource` accepts an optional checker registry for these declared-type
cases without changing the built-in default.

## Runtime bundles

The bounded 0.2 artifact can also be packaged, verified offline, and replayed
in an explicit filesystem sandbox:

```sh
mkdir -p scratch/binding-bundle/sandbox
cp test/fixtures/result-binding-echo.re scratch/binding-bundle/echo.re
printf 'hello-bundle\n' > scratch/binding-bundle/sandbox/in.txt
native/target/release/revia runtime-package \
  scratch/binding-bundle/echo.re scratch/binding-bundle/echo.rebundle
native/target/release/revia runtime-verify scratch/binding-bundle/echo.rebundle
native/target/release/revia runtime-run \
  scratch/binding-bundle/echo.rebundle \
  sha256:0000000000000000000000000000000000000000000000000000000000000000\
  scratch/binding-bundle/sandbox
```

The envelope remains `re.native-runtime-bundle@0.1.0`. Its explicit embedded
`re 0.2 canonical` text and `re 0.2 bytecode` carry their own editions; the
envelope's fields and digest construction are edition-neutral. Its
`profile`, `release`, and `translator` must form either the complete 0.1 or
complete 0.2 tuple, not an independently selectable mixture of the two.

Source admission alone is not artifact authority. Verification reloads and
checks the canonical graph, regenerates the expected artifact, and requires the
parsed artifact and the bundle's toolchain fields to match that verified result.
The graph revision, source and artifact digests, and bundle digest remain bound
to those bytes. Substituting a complete legacy metadata tuple and recomputing
the outer bundle digest consequently does not make a 0.2 artifact valid.

Existing 0.1 bundle contents and execution stay unchanged. Older readers may
reject the newly supported embedded edition; this is explicit forward
incompatibility, not an untagged bytecode downgrade. This compatibility covers
the bounded binding artifact, not arbitrary result syntax, unspecified future
editions, or Node portable-bytecode/AOT execution.

## Verification and limits

`native/revia-cli/tests/wp69_result_binding.rs` covers native execute,
`re 0.2 bytecode` compile/verify/run, canonical round-trip, binding type and
scope errors, non-result subjects, and the `0.1` binding refusal. The existing
`wp62_language_edition` test keeps the `0.1` greeting and its graph revision.

This is not a general pattern system, arbitrary nested result elimination,
multi-call control-flow language, full Node implementation, production
scheduler, or Stable V1.0 claim. The bounded native status mapping currently
supports the measured stdout effect shape; it does not infer status from an
arbitrary capability result. Host capability declarations and runtime fences
are unchanged.
