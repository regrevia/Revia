# Documentation Map / 文档索引

Use this directory for public integration, compatibility, release, evidence,
and development-status material. The language and semantic specifications live
under [`doc/`](../doc/).

本目录承载公开集成、兼容性、发行、证据与开发状态文档。语言和语义规范位于
[`doc/`](../doc/)。

## Start Here / 从这里开始

| Goal | Entry |
|---|---|
| Install and run the source toolchain / 安装并运行源码工具链 | [`../QUICKSTART.md`](../QUICKSTART.md) |
| Understand the language / 了解语言 | [`../doc/README.md`](../doc/README.md) |
| Read a diagnostic and its exit code / 阅读诊断与退出码 | [`diagnostics.md`](diagnostics.md) |
| Check current claims and limits / 查看当前能力边界 | [`development-status.md`](development-status.md) |
| Compare target support / 查看目标兼容性 | [`compatibility.md`](compatibility.md) |
| Read the execution and CLI contracts / 阅读执行与 CLI 契约 | [`execution-contract.md`](execution-contract.md), [`protocol.md`](protocol.md) |
| Bind a project check to its checker and registry / 绑定项目检查的工具链与 registry | [`project-toolchain-lock.md`](project-toolchain-lock.md) |
| Interpret Node test population evidence / 解读 Node 测试人口证据 | [`test-population-evidence.md`](test-population-evidence.md) |
| Load-time authority / 加载时权威链 | [`load-time-authority.md`](load-time-authority.md) |
| Inspect historical RC1 evidence / 查看历史 RC1 证据 | [`evidence.md`](evidence.md), [`../experiments/rc1/`](../experiments/rc1/) |
| Understand release requirements / 了解发行要求 | [`release-policy.md`](release-policy.md), [`stable-release-gate.md`](stable-release-gate.md) |
| Install the unsigned macOS prerelease, with explicit limits / 安装未签名的 macOS 预发布版本及其明确限制 | [`macos-unsigned-install.md`](macos-unsigned-install.md) |
| Integrate a host or protocol / 集成宿主或协议 | [`integration.md`](integration.md), [`server-conformance.md`](server-conformance.md) |
| Change an example and verify the change / 修改示例并验证 | [`../examples/README.md#after-you-edit--修改之后`](../examples/README.md#after-you-edit--修改之后) |
| Try the checked project projection / 试用项目接口 projection | [`examples/agent-expense-review/`](../examples/agent-expense-review/) |
| Contribute a project or report / 提交项目或报告 | [`../projects/README.md`](../projects/README.md), [`feedback-loop.md`](feedback-loop.md) |

## Document Groups / 文档分组

### Language And Execution / 语言与执行

- [`language.md`](language.md) and [`language-reference.md`](language-reference.md)
- [`definition-identity.md`](definition-identity.md) — name-free function identity
  and resolution on the Node checked-source surface
- [`function-effect-contract.md`](function-effect-contract.md) — explicit function
  and module capability/effect ceilings
- [`supervision-contract.md`](supervision-contract.md) — bounded child failure
  isolation and declared one-for-one restarts
- [`language-editions.md`](language-editions.md) — pinned source editions and
  the separate project module-surface version
- [`resource-handles.md`](resource-handles.md) — checked child ownership,
  borrowing, and escape diagnostics
- [`local-native-candidate.md`](local-native-candidate.md) — reproducible
  macOS candidate packaging, explicitly before publication
- [`build-input-binding.md`](build-input-binding.md) — pre-build snapshots
  bound to exact native executable bytes
- [`result-value-binding.md`](result-value-binding.md) — bounded native `0.2`
  result payload binding and artifact semantics
- [`execution-contract.md`](execution-contract.md) and its
  [Chinese mirror](execution-contract.zh-CN.md)
- [`protocol.md`](protocol.md)
- [`architecture.md`](architecture.md) and its
  [Chinese mirror](architecture.zh-CN.md)
- [`diagnostics.md`](diagnostics.md)
- [`translation-rendering.md`](translation-rendering.md)
- [`cli-surface-boundary-design.md`](cli-surface-boundary-design.md) — why the
  native launcher and the Node reference CLI stay two surfaces
- [`evolution.md`](evolution.md)

### Integration And Hosts / 集成与宿主

- [`integration.md`](integration.md)
- [`host-observations.md`](host-observations.md) — bounded native host observations with request/payload digests, not plaintext
- [`project-host-observations.md`](project-host-observations.md) — selected-module project observations with project, graph, artifact, and receipt identities
- [`project-sandbox-replay.md`](project-sandbox-replay.md) — replaying selected-module filesystem reads/effects against a caller-provisioned sandbox with optional typed value evidence and digest-only host observations, not widening input inventory
- [`server-conformance.md`](server-conformance.md)
- [`agent-workflow.md`](agent-workflow.md)
- [`cross-platform-evidence.md`](cross-platform-evidence.md)
- [`android-termux-experimental-contract.md`](android-termux-experimental-contract.md)

### Release And Evidence / 发行与证据

- [`development-status.md`](development-status.md)
- [`compatibility.md`](compatibility.md)
- [`evidence.md`](evidence.md)
- [`release-policy.md`](release-policy.md)
- [`stable-release-gate.md`](stable-release-gate.md)
- [`macos-unsigned-install.md`](macos-unsigned-install.md) — explicitly scoped
  unsigned RC2.2.2 installation, with signing and isolation boundaries measured
- [`rc1-license-and-limitations.md`](rc1-license-and-limitations.md)
- [`rc1-sealed-export-contract.md`](rc1-sealed-export-contract.md)
- [`rc1-trial-kit-contract.md`](rc1-trial-kit-contract.md)
- [`rc2-target-expansion-contract.md`](rc2-target-expansion-contract.md)
- [`promotion/2026-09-08-rc1.md`](promotion/2026-09-08-rc1.md) — the RC1
  promotion record, annotated where its wording no longer holds
- [`promotion/2026-12-07-main.md`](promotion/2026-12-07-main.md) — local
  integration candidate and unmet publication gates, explicitly uncommitted

### Work Packages / 工作包

- [`availability.md`](work-packages/availability.md) — the acceptance record and
  the limits it states
- [`result-value-interface.md`](work-packages/result-value-interface.md) — the
  scheduled `ok(%value)` binding
- [`vm-failure-diagnostics.md`](work-packages/vm-failure-diagnostics.md) — the
  `native-vm-capability-failed` compatibility decision
- [`declared-capability-execution.md`](work-packages/declared-capability-execution.md)
  — the bounded native CLI execution observation, its byte provenance, and its
  distinct value-level and distribution limits

A record under `work-packages/` states what was measured and what is still
scheduled. It is not a second specification: the contract is the page it
cites.

工作包记录只陈述已测量的范围与仍待完成的部分，不是第二份规范；契约以其引用的页面为准。

Historical release documents describe the historical evaluation line. They do
not promote the current source tree to Stable V1.0 or production status.

历史发行文档描述历史评估线，不会把当前源码树自动提升为 Stable V1.0 或生产状态。
