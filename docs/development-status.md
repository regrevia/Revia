# Development Status / 开发进展

Updated 2026-12-09. This page separates the published candidate from the
later development-source snapshot and its tests. It does not continuously
relabel builds or release assets.

本页区分已经发布的候选与之后 main 的源码验证记录，不会在后续提交时自动改写已有制品的口径。

## Published Candidate / 已发布候选

The latest public prerelease is
[`v1.0.0-rc.2.2.2`](https://github.com/regrevia/Revia/releases/tag/v1.0.0-rc.2.2.2).
Its tag points to `4b869385`; its measured native-artifact source revision is
`96ca3671ca9eea0d93cd11dc79ff16376a2eacaa`. The tag/source distinction,
artifact hashes, and actual release gate are recorded in
[release-policy.md](release-policy.md).

The measured candidate targets are **macOS arm64, Linux x64, and Windows x64**.
`darwin-x64`, `linux-arm64`, and `windows-arm64` remain pending. A published
unversioned formula file does not establish a named Homebrew tap, and a
published HTTPS npm tarball is not npm-registry publication.

最新公开预发布候选为 `v1.0.0-rc.2.2.2`。tag 指向 `4b869385`；其 native 制品
对应的构建源 revision 是 `96ca3671ca9eea0d93cd11dc79ff16376a2eacaa`。
真实测量目标为 **macOS arm64、Linux x64、Windows x64**；`darwin-x64`、
`linux-arm64`、`windows-arm64` 仍为 pending。公式文件、源码支持的 launcher
平台名称及 HTTPS tarball 都不能自动扩展这些发布边界。

## Source And Runtime / 源码与运行时

The public repository contains the reviewed RE source under MPL-2.0: the Node
reference toolchain, Rust native translator/VM slice, checked project and module
workflows, bounded Server/profile facilities, interface projections, and
conformance tests. These are measured slices, not blanket production-readiness
or complete A2A/MCP support claims.

公开仓库包含 MPL-2.0 下的 RE 源码、Node 参考工具链、Rust native 翻译器/VM 切片、
项目与模块检查、有界 Server/profile、接口投影和一致性测试。每个结论只覆盖其实际
实现与测量范围，不概括成生产可用或完整互操作。

| Area | Current evidence |
|---|---|
| Native declared capability execution | The 14-case CLI conformance corpus is replayed by the native CLI, including registry, policy, program, exit, both channels, and typed result-document checks. The [measurement record](evidence/declared-capability-execution-22508e9.json) preserves source revision `22508e9…`, executable/corpus digests, and the two expected-success and twelve expected-refusal cases |
| Native host execution boundary | The declared registry, implementation, and policy are distinct requirements. Known refusals and bounded members are covered by the 22-case CLI corpus; this is not general filesystem/process authority or a complete host ecosystem |
| Result payload binding | A bounded `re 0.2 compact` slice carries `ok(%value)`/`err(%error)` in both the native and Node reference toolchains, with typed branch projection, scope/use validation, and checked legacy behavior. See [result-value-binding.md](result-value-binding.md); it is not general pattern matching or complete AOT/bytecode parity |
| Native result value evidence | Native `--print-values` uses the versioned `re.native-host-execution-result@0.2.0` envelope for opt-in value evidence. Existing default `@0.1.0` output and digest behavior are not silently widened |
| Project diagrams | Checked project state/dependency projections are available through `project-diagram`; the CLI format and unsupported/unchecked cases are covered by regression tests, not inferred from a visual illustration |
| Native target installation | The RC2.2.2 candidate remains the measured artifact. The explicit unsigned macOS prerelease procedure has an [independent disposable-VM observation](../runtime/rc2.2.2/macos-first-launch-evidence.json). This is not Developer ID signing, notarization, a real-browser download, or proof for every macOS profile |
| Stable V1.0 | Blocked by [stable-release-gate.md](stable-release-gate.md); the development snapshots do not close its signing, target, release and distribution requirements |

## Main-Branch Evidence / Main 分支证据

The recorded development-source validation snapshot here is public main commit
[`fbcbe37deeffcfc24446f4bc9d2047340acac0d4`](https://github.com/regrevia/Revia/commit/fbcbe37deeffcfc24446f4bc9d2047340acac0d4):

- [Source and release validation](https://github.com/regrevia/Revia/actions/runs/48236735758) — both declared Node lanes (22 and 22.16.0), Rust native conformance and macOS arm64 candidate replay passed.
- [Linux x64 native conformance](https://github.com/regrevia/Revia/actions/runs/48236735688) — native build and workspace tests passed.
- [Windows x64 native conformance](https://github.com/regrevia/Revia/actions/runs/48236735725) — the hosted native build/tests and bound executable execution both passed.

These are tests of that source snapshot and its generated CI artifacts. They do
not retroactively update the published candidate or prove that every later main
commit, every platform, or a newly signed release is ready. Ordinary main CI does
not automatically exercise the manually dispatched macOS quarantine probe.

以上记录的是 main 的 `fbcbe37` 源码验证快照及其 CI 生成的临时制品，不是既有
候选的版本或资产更新。它既不追认之后所有提交，也不推导所有平台、签名发行或
Stable V1.0 已完成。普通 main CI 不会自动执行显式 dispatch 的 macOS quarantine
探针。

## Release And Trust Boundary / 发行与信任边界

Current RC2.2.2 artifacts use MPL-2.0, matching the source license. Historical
preview and RC1 artifacts retain their original license and checksum records;
their licenses are not rewritten when a later source snapshot changes.

The macOS archive is ad-hoc-signed with no Team ID and no notarization record.
The documented single-executable unsigned installation route is measured for
the exact public archive, with the isolated VM and other remaining environment
limits retained in [macos-unsigned-install.md](macos-unsigned-install.md).

Signed tags/checksums, immutable releases, SBOM, and artifact attestation remain
pending for Stable V1.0. Nothing here claims a new release, a named Homebrew
tap, a verified npm-registry publication, or completed notarized distribution.

当前 RC2.2.2 制品使用 MPL-2.0；旧 preview/RC1 的许可与校验摘要保持原记录。
macOS 归档仍为 ad-hoc、无 Team ID、没有已公证记录。签名校验、不可变发行、
SBOM 和 artifact attestation 仍待 Stable 门禁完成，不把已测的有限安装路线扩展为
新的签名分发或全平台就绪结论。

## Earlier Investigation / 早期调查记录

The previous source-validation snapshot was `e3e3f8d`, whose linked legacy
Linux and Windows checks included a bound-runner digest investigation. Its
unreproduced host-side mismatch was kept separate from verified build assets;
the later verified execution used `6b72767`. Those are historical observations
about older revisions, not substitutes for the current snapshot above.
