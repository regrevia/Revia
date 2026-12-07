# Project Toolchain Lock

The native CLI can bind a project check to the exact running checker and to an
optional schema-registry byte string. This supplements the module, interface,
and implementation pins in `project.json`; it does not replace them or create a
second semantic graph.

## Write and check

From a source-built native CLI:

```bash
revia project-lock projects/example
revia project-check --require-lock projects/example

revia project-lock --schema-registry registry.json projects/example
revia project-check --schema-registry registry.json projects/example
```

`project-lock` first validates the project, then writes `project.lock.json`.
`--schema-registry` also validates the registry and hashes its exact bytes.
The lock records the running executable's `revia.native-cli` implementation,
Cargo package version, and executable SHA-256. It is deliberately not a constant
that stays identical across different source-built binaries.

The artifact has schema `re.project-toolchain-lock@0.1.0` and three members:

```json
{
  "schema": "re.project-toolchain-lock@0.1.0",
  "schema_registry_sha256": null,
  "toolchain": {
    "executable_sha256": "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    "implementation": "revia.native-cli",
    "version": "PACKAGE_VERSION"
  }
}
```

The registry member is a SHA-256 string when a registry is locked, otherwise
`null`. Paths and host names are not serialized. The lock is project metadata,
not a module or an input to `graph_revision`: checking the same project twice
with a matching lock returns the same graph as the unlocked check.

## Compatibility and refusal

A project without a lock retains the existing `project-check <project>`
behavior. A lock that is present is checked even without an extra flag.
`--require-lock` makes an absent lock an error. Supplying `--schema-registry`
also requires a lock, because otherwise the supplied bytes would have no pinned
identity to compare with.

| Code | Meaning |
|---|---|
| `project-toolchain-lock-missing` | A required lock is absent |
| `project-toolchain-lock-toolchain-mismatch` | The lock names a different executable identity |
| `project-toolchain-lock-registry-mismatch` | The current registry bytes, or their absence, differ from the lock |
| `project-toolchain-lock-invalid` | The lock schema, fields, types, or digests are invalid |
| `project-toolchain-lock-invalid-utf8` | The lock is not UTF-8 |
| `project-toolchain-lock-unreadable` | The lock cannot be read as a regular file |
| `project-toolchain-lock-symlink-not-allowed` | The lock is a symbolic link |

A lock write failure reports `project-toolchain-lock-write-failure` and exits
`74`. A missing registry keeps the input-read exit `66`. A source or package
failure is reported before any new lock is written.

`project-reseal` updates only source-owned manifest pins and leaves this lock
unchanged. Run `project-lock` deliberately when the checker or registry changes.
`project-reseal --receipt <project>` additionally emits
`re.project-reseal-receipt@0.1.0`, while the default command still returns the
project graph. The receipt names `lifecycle:"authoring"`, the candidate-loader
validation, `sanctioned_next:"project-check"`, and `transition` as `replaced` or
`unchanged`. Each affected module records previous/new `source_sha256` and
`implementation_digest`; unchanged reseals have an empty `writes` array and do
not write `project.json`. Previous/current manifest digests make the write
inspectable. `producer_attestation:false` is explicit: the current reviewed
module bytes are the authoring baseline, not proof of who edited or built them.
The registry option binds the supplied artifact; it does not silently change
project-module admission or claim complete schema-registry execution support.

This is a local, content-bound checker identity, not a reproducible-build or
cross-platform equivalence claim. Different native binaries need a deliberate
lock refresh. No Stable V1.0 or supply-chain attestation is implied.
