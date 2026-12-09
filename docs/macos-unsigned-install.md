# Unsigned macOS prerelease installation

The published `v1.0.0-rc.2.2.2` macOS arm64 archive is **not Developer ID
signed or notarized**. Its Mach-O executable has an ad-hoc signature and no
Team ID. By default, macOS Gatekeeper rejects it. The original RC release is
unchanged; this document and the corresponding installation observation are
subsequent installation guidance, not a newly authenticated binary.

Do not read a successful isolated curl/native execution as an accepted browser
first-launch or stabilized OS trust result. A browser can attach
`com.apple.quarantine`; curl and an isolated CI command normally exercise a
different path. The tested reproduction marks only this downloaded archive and
executable synthetically. It did not certify a fresh user profile, a VM image,
a real browser download, cleanup of a real LS session, or successful system
acceptance.

## Optional unsigned-prerelease procedure

Choose this route only for this prerelease and only after independently checking
the expected version, origin, and archive digest. This is not a blanket invite
to remove gatekeeper protections from arbitrary files.

Download the actual **tar.gz** archive (the release does not ship a signed macOS
installer package), from a directory where you intend to try it. Keep the exact
release tag and digest for comparison instead of guessing which development
branch or binary to use.

```sh
curl -fLO https://github.com/regrevia/Revia/releases/download/v1.0.0-rc.2.2.2/revia-1.0.0-rc.2.2.2-darwin-arm64.tar.gz
printf '%s  %s\n' \
  e5cabffb0d6fa0376103632d3e0bd91efb71ce18ea636941aaffa0958af11d5b \
  revia-1.0.0-rc.2.2.2-darwin-arm64.tar.gz | shasum -a 256 -c -

tar -xzf revia-1.0.0-rc.2.2.2-darwin-arm64.tar.gz
codesign -dv --verbose=2 ./revia
spctl -a -vv -t execute ./revia
```

The signature summary in this release should include `Signature=adhoc` and
`TeamIdentifier=not set`; the latter Gatekeeper check currently reports
`rejected`. Do not present `codesign --verify` success by itself as notarization
or a Team ID.

The scoped removal below applies only to the unpacked executable whose ancestor
archive digest was just verified. It does not use `sudo`, is not recursive, and
must not be applied to the user's whole Downloads directory or to arbitrary
packages. Removing quarantine means **accepting this unsigned binary after that
verification**, rather than claiming the operating system has authenticated it.
The following commands are the complete extra user-side procedure, not a silent
build/CI step:

```sh
xattr -d com.apple.quarantine ./revia
./revia --version
curl -fLO https://raw.githubusercontent.com/regrevia/Revia/v1.0.0-rc.2.2.2/examples/hello.re
./revia check ./hello.re
```

The expected native version is `revia native 1.0.0-rc.2.2.2` and the checked
hello program returns a native parser receipt with `ok:true`. Moving/quarantining
the archive later can require re-evaluating trust; this locally scoped procedure does
not establish ongoing notarization or a future release path. The machine-readable
observation is [runtime/rc2.2.2/macos-unsigned-install-evidence.json](../runtime/rc2.2.2/macos-unsigned-install-evidence.json).
The corresponding
[Darwin target evidence](../runtime/rc2.2.2/darwin-arm64-native-evidence.json)
also records the archive format, executable name, installer compatibility,
signature type, Team ID status, notarization status, and remaining isolation
limits directly.

## Measured observation and remaining boundary

On 2026-12-09, this exact public artifact was downloaded on **macOS 27.3 /
darwin-arm64**, its archive SHA-256 was verified, and the unpacked binary digest
was `8619a600d70ff62792aa8b4ba3c1dbf84cbcfa4eff378349b21e50a7a31e7521`.
`codesign --verify --deep --strict` succeeded structurally, while
`spctl -a -vv -t execute` rejected the ad-hoc-signed executable. Synthetic
`com.apple.quarantine` metadata was set to `0081;69400000` and read back, then
removed only from this independently downloaded unpacked executable. Version
returned exit `0` and `check` returned `ok:true` after removal. The immediate
`--version` invocation before that removal also returned `0` in this existing
profile; this is explicitly **not evidence of a clean-user Gatekeeper rejection
trial** or of a blocker dialog being bypassed automatically.

The local existing-profile probe alone could not establish a disposable VM.
A separate, explicitly dispatched **GitHub-hosted disposable VM** running macOS
**15.8.2 arm64** then ran the same public archive and documented procedure:
[the disposable-VM job](https://github.com/regrevia/Revia/actions/runs/48229006058/job/148047802793),
[complete observation](../runtime/rc2.2.2/macos-first-launch-evidence.json).
The helper checked `RUNNER_ENVIRONMENT=github-hosted`, `RUNNER_ARCH=ARM64`, and
its macOS runner before the observation. The provider classifies ordinary
GitHub-hosted runners as new VMs; this isolated-job observation is kept
separate from the earlier local probe and from a newly logged-in user claim.

In this real hosted VM, archive and binary digests matched, direct
`spctl -a -vv -t execute` still rejected the ad-hoc executable, and synthetic
archive/binary quarantine metadata was read back. Executing
`./revia --version` after that marking returned `revia native 1.0.0-rc.2.2.2`
with exit `0`. The scoped `xattr -d com.apple.quarantine ./revia` then removed
the attribute on exactly the unpacked executable, verified its absence, and
returned that version plus `check hello.re` with `ok:true`, both with exits
zero. Thus, on this VM, the first direct process start was allowed despite the
metadata; there was **no observed Gatekeeper block to bypass**. The
`spctl --status` check was enabled, not switched off, and no UI approval was
simulated. This observation is neither a real browser download nor a claim
about a different user account, every macOS release, a Developer ID signed
package, or notarization.

The relevant mechanical check is `scripts/verify-macos-first-launch.py`; its
ordinary PR push does not perform this procedure. The new job is derived by
explicit manual dispatch only; `first_launch_only=true` permits a bounded replay
without presenting that replay as the ordinary full-source matrix. The default
input remains false and ordinary push/PR checks retain every source job. Initial field capture and output records are
preserved before failures; timeouts and failed direct starts are recorded
without automatically assigning them a Gatekeeper UI cause. The machine check
and artifact are observational, not a new public package. A separate macOS
27.3 existing-profile probe saw direct-start timeouts rather than a successful
execution; that divergent observation is a remaining boundary, not renamed
as a universally matching installation result.

`darwin-arm64` remains measured-native only in the combination of the named RC
archive, digest, execution path, and now the explicitly unsigned install route
above. `darwin-x64` remains pending. Nothing here adds a verified named Homebrew
tap, an npm registry publication, a notarized artifact, or Stable V1.0 readiness.
