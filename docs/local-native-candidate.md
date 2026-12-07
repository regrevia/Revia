# Local Native Candidate Packaging

`scripts/package-native-release.sh` packages the current checkout's macOS
arm64 native executable into a verified local archive. It does not call a
release API, edit `runtime/checksums.txt`, or change the published support
matrix.

```sh
sh scripts/package-native-release.sh --build --output scratch/macos-candidate
```

The output directory must be new. The command:

1. checks the public source manifest;
2. begins a pre-build input transaction, builds `native/` offline in release
   mode, and finalizes the watched-input and exact-binary digests;
3. uses the native `release-package`, `release-verify`, and `release-install`
   commands with the source-manifest byte digest and build-input digest;
4. archives the executable, licence, notice, release lock, manifest, and
   checksums, and writes a top-level `checksums.txt` with the exact archive
   and native executable digests in launcher/release format;
5. unpacks the archive and executes `examples/hello.re` with the unpacked
   executable, then runs the real `bin/revia` against an isolated local
   checksum fixture and cache to verify download, integrity, and launch;
6. writes `evidence.json` and prints the same JSON receipt, including
   `launcher_verified:true`.

The receipt has `status:"local-unreleased"` and `published:false`, identifies
`darwin-arm64`, and records the candidate, source inventory, build inputs,
archive digest, and measured greeting/exit status. `source_tree_state` is
`clean` or `uncommitted`; neither state is presented as a commit-backed
release.

For an existing release binary whose fingerprint already answers for the
current sources, `--build` can be omitted:

```sh
sh scripts/package-native-release.sh \
  --binary native/target/release/revia \
  --output scratch/macos-candidate
```

`--binary` is an explicit selection of the same measured path, not a way to
label an arbitrary executable as a Revia release. The script refuses a
missing binary, a stale input record, an existing output directory, and a
non-macOS-arm64 host.

The unpacked archive needs neither Node.js nor a repository checkout to run
its native executable. Both smoke commands use the unpack directory as their
working directory; it intentionally has no `VERSION` file that could resolve
back to the checkout. The test also invokes the packager and replay commands
from an external temporary working directory rather than the repository.
The package test independently repeats that execution and a cached launcher
invocation on macOS arm64. The local launcher fixture
uses `REVIA_RELEASE_BASE_URL` and `XDG_CACHE_HOME` inside the new output
directory; it never edits the official release matrix or the user's normal
cache. The `macos-native` CI job builds and tests this path and
uploads the archive and evidence as a **CI candidate artifact**. A CI artifact
is not the versioned public GitHub release asset or published npm/Homebrew CLI
requested by the first-run distribution issues. Those publication steps and
their immutable release evidence remain separate.

## Npm tarball candidate

`package.json` now has the same version as `VERSION`, a closed package-file
allowlist, and both public launchers (`re` and `revia`). A local package can be
produced without changing the `private:true` publication gate:

```sh
npm pack --pack-destination scratch/package
mkdir scratch/package-install && cd scratch/package-install
npm install --offline --ignore-scripts ../package/revia-language-1.0.0-rc.2.2.1.tgz
./node_modules/.bin/re check ./node_modules/revia-language/examples/hello.re
```

`test/package-first-run.test.js` packs and installs the tarball into an
isolated directory, checks the required launcher/license/runtime files and the
absence of `scratch`/`native/target` and documentation-only `docs/assets`,
then runs the Node reference CLI outside the checkout. On macOS arm64 it additionally substitutes the separately
measured local candidate checksum fixture and verifies the `revia` download,
cache, integrity, and native greeting path. This is package-content and
first-run evidence only: it does not publish npm, provide `npx revia-language`,
publish a Homebrew formula, or change the official release matrix.

## Homebrew formula candidate

`render-homebrew-formula.js` binds a formula to the measured archive digest and
`VERSION`. Its test block writes the canonical greeting source, invokes the
installed native executable, and checks both output and status:

```sh
node scripts/render-homebrew-formula.js \
  --archive scratch/macos-candidate/revia-1.0.0-rc.2.2.1-darwin-arm64.tar.gz \
  --output scratch/homebrew-tap/Formula/revia.rb \
  --url "file://$PWD/scratch/macos-candidate/revia-1.0.0-rc.2.2.1-darwin-arm64.tar.gz"
brew style scratch/homebrew-tap/Formula/revia.rb
```

`test/homebrew-candidate.test.js` also runs the complete local-tap install and
`brew test` flow on macOS arm64. It refuses to replace an existing keg or
launcher, skips linking during install, temporarily links only for `brew test`,
then unlinks and removes the measured keg and test tap. This is a tracked
installation fixture, not a published tap or an isolated Homebrew prefix.
Homebrew's curl and API metadata are implementation details of the test; no
network-fetched compiler or runtime is substituted for the measured archive.
