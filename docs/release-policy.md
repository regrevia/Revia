# Release Policy / 发行政策

## Version Binding / 版本绑定

Each runtime release binds one version across `VERSION`, tag, asset names,
checksums, build metadata, and release notes. The tag is `v` plus `VERSION`.

每个运行时发行在 `VERSION`、tag、资产名称、校验摘要、构建元数据和发行说明中绑定同一版本。
tag 为 `v` 加 `VERSION`。

Documentation, examples, and launcher changes on `main` do not by themselves
create a new runtime release.
`main` 上的文档、示例和启动器变更本身不构成新的运行时发行。

## Historical 0.1 Preview Gate / 历史 0.1 预览版门禁

The `0.1-preview.1` workflow uploaded assets to a prerelease draft. Its six-target gate
verifies the tag/version binding, archive SHA-256, executable SHA-256, `check`,
`run`, `manifest`, compact-source determinism, and a structured diagnostic
before publication. That historical package did not include the current
`projects/_template/project.json` or the native project workflow.

`0.1-preview.1` 历史工作流先将资产上传到预发行草稿。其六目标门禁在发布前验证 tag/版本绑定、归档 SHA-256、
可执行文件 SHA-256、`check`、`run`、`manifest`、compact 源确定性与结构化诊断。
该历史资产不包含当前的 `projects/_template/project.json` 或 native 项目流程。

The gate passes each downloaded draft executable to the shared release
contract, `node scripts/release-contract-smoke.mjs`, on every target and both
operating systems. The contract asserts the executable's version banner, the
parsed, compiled, and executed shapes, byte-identical compiles across fresh
processes, exit `64` with a `Usage: revia` diagnostic for a rejected argument,
and exit `66` for unreadable input. It does not fall back to a previously
published runtime. A candidate whose compact source produces different checked
artifacts across fresh processes cannot pass.

门禁在每个目标、两种操作系统上都将下载的草稿可执行文件传给共享发行契约
`node scripts/release-contract-smoke.mjs`。契约验证可执行文件的版本横幅，解析、编译、
执行三段输出的形状，全新进程重复编译逐字节一致，被拒绝的参数返回退出码 `64` 并给出
`Usage: revia` 诊断，不可读输入返回 `66`；不会回退到已发布运行时。同一 compact 源码在
全新进程生成不同已检查产物的候选不能通过该门禁。
历史 `0.1-preview.1` 没有验证项目模式的 `project-check` / `project-run`。

The same gate publishes the draft only after every target passes. The
published-release smoke workflow is a separate availability check; it does not
replace the candidate gate.
同一门禁只有在所有目标通过后才会发布草稿。已发布发行的 smoke 工作流是独立的可用性检查，
不替代候选门禁。

Publication order is: build candidate -> upload prerelease draft assets -> review
the candidate metadata -> dispatch the six-target gate. The gate runs every
target smoke and publishes the draft only after all checks pass. The
post-publication public-download smoke in the same workflow is an additional
availability check; the separate `release-smoke.yml` workflow remains useful
for manually published releases and does not serve as the publication trigger.

发行顺序为：构建候选 -> 上传预发行草稿资产 -> 审阅候选元数据 -> 手动触发六目标门禁。
门禁完成全部目标 smoke 后才会发布草稿；同一门禁随后通过公开下载路径执行
post-publication smoke。独立的 `release-smoke.yml` 仍可用于手动发布的发行版，
但不再被视为发布事件触发的唯一证据。

## Current RC2.2.2 And Main / 当前 RC2.2.2 与 main

The latest published candidate is
[`v1.0.0-rc.2.2.2`](https://github.com/regrevia/Revia/releases/tag/v1.0.0-rc.2.2.2).
Its `runtime/rc2.2.2/target-matrix.json` records native macOS arm64, Linux
x64, and Windows x64 evidence. `darwin-x64`, `linux-arm64`, and `windows-arm64`
remain pending; no additional target is implied by launcher source support.
The tag points to `4b869385ee6677ced2de5e8db1436e64d525558b`; its candidate
records bind the native artifacts to source revision
`96ca3671ca9eea0d93cd11dc79ff16376a2eacaa`, whose hosted source and native
validations passed in runs `47993246097`, `47993245914`, and `47993246027`.
The code-validation snapshot for the released native artifacts is
public main commit `96ca3671ca9eea0d93cd11dc79ff16376a2eacaa`. That evidence
does not extend to later commits merely because they describe it.

The [candidate gate](https://github.com/regrevia/Revia/actions/runs/48018203812)
verified provenance and re-downloaded the actual draft macOS arm64, Linux x64,
and Windows x64 archives before native execution. It then published the
prerelease and ran a separate no-token public-download smoke. Jobs for the
three pending targets do not download, execute, or provide native evidence;
they report the target's explicit `pending` state from the same target matrix.
This release does not change any Stable V1.0 gate.

The no-clone first-install path was measured by installing the released
`revia-language-1.0.0-rc.2.2.2.tgz` from its HTTPS release URL, then running the
installed native launcher and reference checker outside the checkout. This is
a published tarball and native archives, **not** npm-registry publication,
suggested `npx` availability, or a named Homebrew tap. The package remains
private-to-registry. Direct archive installation does not claim a lower glibc
baseline. The former Linux x64 glibc 2.39 requirement is unchanged.

## Unsigned macOS Prerelease Trust / macOS 预发布信任边界

Archive-identity verification and isolated native execution on a build runner do
not establish Gatekeeper acceptance of a browser-downloaded executable. The
published `v1.0.0-rc.2.2.2` Darwin arm64 archive is **ad-hoc signed**, has no
Team ID, and has no notarization approval record. It is not described as a
notarized installer. Its `darwin-x64` counterpart remains pending.

As an explicitly **unsigned prerelease** option, the documented user-consented,
single-executable quarantine-removal procedure in
[`macos-unsigned-install.md`](macos-unsigned-install.md) was performed against
the exact public archive on macOS 27.3. Its archive and executable digests
matched the release records, and the subsequently executed version/check
commands succeeded. `runtime/rc2.2.2/macos-unsigned-install-evidence.json`
records this local measurement. A separately preserved observation in
`runtime/rc2.2.2/macos-first-launch-evidence.json` measures the same public
archive and documented route on a **GitHub-hosted disposable macOS 15.8.2 arm64
VM**. It records explicit quarantine read-back, the first direct process exit,
the scoped removal, the resulting version and native Hello check, and its source
revisions. The first direct start returned zero rather than a GUI refusal. This
is still neither a real browser download nor a claim about a separate logged-in
user account, universal Gatekeeper acceptance, Developer ID signing, or
notarization. The procedure is restricted to the explicit manual-dispatch job,
not silently inserted into ordinary CI. An additional macOS 27.3 existing-profile
run exhibited direct-start timeouts, so no universal installation equivalence
is asserted.

发布物的 SHA-256 与 runner 上的独立 native 执行，并没有证明浏览器下载的
可执行文件会被 Gatekeeper 接受。当前 macOS arm64 归档为 ad-hoc 签名、无 Team
ID、没有已公证结果；不是已签名的 installer，`darwin-x64` 继续 pending。
版本和摘要已测的未签名预发布安装流程见
[`macos-unsigned-install.md`](macos-unsigned-install.md) 和对应的
`runtime/rc2.2.2/macos-unsigned-install-evidence.json`。它明确记录只对已验证的单个二
进制执行用户同意的 quarantine 解除，不将现有 profile 的 xattr 模拟当作
隔离用户或 VM 的 Gatekeeper 首次启动认可，也不暗示 Developer ID、可信命名
tap 或 Stable V1.0。

Current RC2.2.2 native artifacts use MPL-2.0, matching the source's LICENSE.
Signed tags/checksums, immutable releases, SBOM, and artifact attestation
remain pending for Stable V1.0. The release-candidate workflow validates its
candidate source revision, source inventory digest, build metadata, native
evidence, and downloaded archive bytes before publication. Historical releases
and their cumulative checksum entries remain intact; RC1's dedicated license
does not govern the current MPL-2.0 artifacts.

最新已发布候选为 `v1.0.0-rc.2.2.2`。`runtime/rc2.2.2/target-matrix.json`
记录 macOS arm64、Linux x64 与 Windows x64 的原生证据；`darwin-x64`、`linux-arm64`
与 `windows-arm64` 保持 pending，不能以 launcher 支持的平台名称推导真实产物就绪。
tag 指向 `4b869385`；其候选记录将实际 native 产物绑定到已通过托管源码和 native
验证的 `96ca367`。本策略记录已发布 native 制品的代码验证快照为公开 main commit
`96ca3671ca9eea0d93cd11dc79ff16376a2eacaa`。该证据不因后续提交描述了它而外推；
这三条 native 构建记录不可被后来的 metadata 提交解释为重新实测。

发行门禁验证了 provenance，并在发布前实际下载、校验和执行上述三个 native
归档，随后以无凭据流程完成公开 Linux 下载 smoke。三个 pending 目标读取统一
target matrix 并报告跳过，不下载、不执行、不产生 native 证据；任何 measured
目标的失败仍然阻断发布。RC2.2.2 不改变 Stable V1.0 的任何门禁。

首次安装的公开 URL tarball、安装后的 native launcher 与 reference checker
已在 checkout 外实测。此处交付的是公开发行 tarball 与 native 归档，不代表
npm registry 已公开发布、存在可用的 `npx` 入口或命名 Homebrew tap。
Linux x64 原有 glibc 2.39 基线仍未降低。当前制品使用 MPL-2.0，Stable 的签名校验、
immutable release、SBOM 和 artifact attestation 继续 pending。历史发行与累计
checksum 行保留；RC1 专用许可不适用于当前 MPL-2.0 制品。

## V1 RC1 Gate / V1 RC1 门禁

The historical `v1.0.0-rc.1` binary remains a non-production evaluation
candidate under its dedicated license. Its initial declared target is native
Darwin arm64 only. The other five target records remain `pending`; the RC does
not publish placeholder assets or reuse preview evidence as if it measured the
new runtime. This binary boundary is separate from the MPL-2.0 source tree.

历史版本 `v1.0.0-rc.1` 二进制仍是受专用许可约束的非生产评估候选，初始只声明原生
Darwin arm64。其余五个目标记录保持 `pending`；RC 不发布占位资产，也不会把旧预览版证据
冒充为新运行时实测。二进制边界与按 MPL-2.0 发布的源码树相互独立。

The RC release uses the [sealed export](rc1-sealed-export-contract.md). The
public verifier checks the exact file set, hashes, canonical JSON,
version/target/license binding, archive contents, and source/private-data
leakage. The native `macos-15` job executes the binary with repository
credentials removed. A separate no-token job downloads the public asset after
publication.

RC 发行使用[密封导出](rc1-sealed-export-contract.md)。公开验证器检查精确文件集、摘要、
canonical JSON、版本/目标/许可绑定、归档内容及源码/私有数据泄漏；随后原生 `macos-15` job
在移除仓库凭据后执行二进制，并在发布后由独立无凭据 job 通过公开地址重新下载验证。

Adding another RC target requires a native build and smoke on that exact OS and
architecture, a new sealed evidence record, and an updated public gate. It does
not require owning physical hardware if an official native hosted runner is
available. Emulation is diagnostic evidence only.

新增 RC 目标必须在该操作系统与架构上完成原生构建和 smoke，生成新的密封证据记录，并更新
公开门禁。若有官方原生托管 runner，无需持有对应实体设备；模拟结果只能作为诊断证据。

Stable V1.0 has a separate hard-gate checklist in
[`docs/stable-release-gate.md`](stable-release-gate.md). The public status
cannot change while any required release, license, security, platform, or
artifact-evidence row remains pending.

Stable V1.0 另有[硬门禁清单](stable-release-gate.md)。任何发行、许可证、安全、平台或
产物证据仍为 pending 时，公开状态不能切换。
