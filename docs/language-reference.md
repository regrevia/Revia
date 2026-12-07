# Re Language Reference / Re 语言参考

This reference describes the public `re 0.1 compact` surface implemented by
the current native and Node reference toolchains. The source is a text
projection of an executable semantic graph; each CLI's evidence boundary is
identified separately below.

本参考描述当前发行二进制实现的公开 `re 0.1 compact` 表面。源码是可执行语义图
的文本投影；下文会分别说明各 CLI 的证据边界。

The header is an edition selection, not an opt-in to the latest grammar. A
future toolchain accepting `re 0.2 compact` must retain the `0.1` parser and
execution meaning; unknown versions remain `unsupported-language-version`.
The `re 1.0 compact` project module surface is a different format, not the
next executable-source edition. See [language editions](language-editions.md).

## Minimal Grammar / 最小语法

```text
program    ::= header unit capability* function
header     ::= "re 0.1 compact"
unit       ::= "unit" identifier
capability ::= "cap" identifier ":" reference
function   ::= "fn" identifier "(" ")" "->" type "{" statement return "}"
statement  ::= binding "=" effect-call
return     ::= "return" "match" binding "{" branch+ "}"
branch     ::= "ok" "(" wildcard ")" "=>" effect-call
           | "err" "(" wildcard ")" "=>" effect-call
```

公开语法使用 `@name` 作为 unit、能力和函数标识，使用 `%name` 作为局部值标识。
当前示例使用字符串字面量，并显式处理 `ok`/`err` 结果分支。

### Grammar Note: Result Value Binding / 文法说明：结果值绑定

Version gate: the productions above are `re 0.1 compact`, the surface every
current native and Node toolchain accepts. Both also have a bounded
`re 0.2 compact` value-binding implementation, with an explicit `0.3` gate for
versions not currently registered.

版本门限：上面的产生式是 `re 0.1 compact`，当前 native 与 Node 工具链都接受
这一表面。两者另有有界的 `re 0.2 compact` 值绑定实现；未注册的版本（如 `0.3`）
仍以 `unsupported-language-version` 拒绝。

```text
# bounded native re 0.2 compact / native 有界 re 0.2 compact
branch ::= "ok" "(" wildcard ")" "=>" effect-call
         | "err" "(" wildcard ")" "=>" effect-call
         | "ok" "(" binding ")" "=>" effect-call
         | "err" "(" binding ")" "=>" effect-call
```

In `0.1` the wildcard has no binding position, so a matched value cannot be
named or rendered; a branch body must also be an effect call, and every
`process.status`-returning body is what makes the shape executable today.
Measured: `revia check` on `ok(%data) => …` under `re 0.1 compact` exits 65
with `re.native-parser-result@0.1.0`, `code:"unexpected-token"`, `expected:"_"`.
Native `0.2` moves the payload through `BranchResult` into a register and uses
`re.native-bytecode-artifact@0.2.0`; `ok(_)` / `err(_)` retain their meaning.
See [result value binding](result-value-binding.md) for the measured example,
type/scope rules, and the bounded stdout status lowering. A `0.2` match on a
non-result subject is `result-match-subject-not-result`. Node's compact, canonical, and build-stub
paths implement the same bounded shape; portable AOT parity is not claimed.

`0.1` 中通配符没有绑定位置，匹配到的值无法命名或渲染；分支体也必须是效果调用，
返回 `process.status` 的效果调用正是当前可执行形状的前提。native `0.2` 将
payload 经 `BranchResult` 送入寄存器，使用 `re.native-bytecode-artifact@0.2.0`；
`ok(_)` / `err(_)` 的语义不变。示例、类型/作用域规则和有界 stdout 状态 lowering 见
[结果值绑定](result-value-binding.md)。`0.2` 对非 result 的 match subject 返回
`result-match-subject-not-result`。Node 的 compact、canonical 与构建 stub
路径实现同一有界形状；不声称 portable AOT 对齐。

A non-`result` return (for example `number.i64` from `clock.monotonic_nanos`)
has no value position either, and `0.1` cannot type it: the response is a plain
`ok`, so `match` on it silently takes the `ok` branch and the value is dropped
(measured: compile and execute exit 0, `outcome.code:0`). The `0.2` work covers
the binding-type rule as well. Impact analysis and schedule:
[`work-packages/result-value-interface.md`](work-packages/result-value-interface.md).

非 `result` 返回（例如 `clock.monotonic_nanos` 的 `number.i64`）同样没有值位置，
`0.1` 也不给它类型：响应是普通 `ok`，因此对它 `match` 会静默走进 `ok` 分支，
值被丢弃（实测：compile 与 execute 均退出 0，`outcome.code:0`）。`0.2` 的非 result subject 必须显式拒绝；影响分析与排期见
[`work-packages/result-value-interface.md`](work-packages/result-value-interface.md)。

## Capability Contracts / 能力契约

| Capability | Signature | Result / 结果 |
|---|---|---|
| `process.stdout@0.1.0` | `write(data: text.utf8)` | `result<unit, io.write_error>` |
| `process.args@0.1.0` | `read()` | `result<list<text.utf8>, process.args_error>` |
| `fs.read@0.1.0` | `read_file(path, encoding)` | `result<text.utf8, fs.read_error>` |

Capabilities must be declared before use. An undeclared capability or
unsupported argument is rejected by `check`.

能力必须先声明后使用。未声明能力或不支持的参数会被 `check` 拒绝。

## Result And Exit Status / 结果与退出状态

Effects return typed results. `match` makes both branches visible in the
semantic contract:

效果返回带类型的结果。`match` 使两个分支都出现在语义契约中：

```re
%printed = @stdout.write("ready\n")
return match %printed {
  ok(_) => process.exit(0)
  err(_) => process.exit(1)
}
```

| Status | Meaning / 含义 |
|---:|---|
| `0` | Program completed successfully / 程序成功完成 |
| `1` | Example-level effect failure / 示例效果失败 |
| `2` | Example-level input failure / 示例输入失败 |
| `3` | Example-level argument failure / 示例参数失败 |
| `65` | Source or project check failed / 源码或项目检查失败 |
| `69` | No executable for the platform / 当前平台无可执行文件 |
| `70` | Runtime or integrity failure / 运行或完整性失败 |

## Machine Output / 机器输出

`check --format json` and `audit --format json` have independent, versioned
contracts. They do not share a required envelope: `audit` deliberately has no
`ok` field. For RC1, the kit fixtures are exercised by the release smoke
workflow, and
[`wp253_checker_canonical.rs`](../native/revia-core/tests/wp253_checker_canonical.rs)
pins the native `manifest` schema. The release contract
[`scripts/release-contract-smoke.mjs`](../scripts/release-contract-smoke.mjs)
asserts the parsed `check` result alongside the compiled and executed shapes of
the native release executable. None of them treats static JSON files as
execution evidence or claims that the broader Node-preview envelope is an RC1
interface.

`check --format json` 返回稳定、独立的命令契约；`audit --format json` 也有自己的
版本化契约，并不共享一个强制封装，`audit` 输出刻意不包含 `ok` 字段。对于 RC1，kit 夹具
由 release smoke 工作流执行，原生 `manifest` 的 schema 由
[`wp253_checker_canonical.rs`](../native/revia-core/tests/wp253_checker_canonical.rs) 固定；
发行契约 [`scripts/release-contract-smoke.mjs`](../scripts/release-contract-smoke.mjs)
验证原生发行可执行文件的解析 `check` 结果与编译、执行三段形状。它们都不会只读取静态 JSON
后返回成功，更宽的 Node preview JSON surface 不会被倒灌成 RC1 承诺。

### `check` result / `check` 结果

`check --format json` 返回稳定的结果封装：

```json
{
  "schema": "re.check-result@0.1.0",
  "ok": true,
  "file": "examples/agent-review/main.re",
  "diagnostics": []
}
```

For rejected source, `ok` is `false` and each diagnostic contains `code`,
`file`, `line`, `column`, `expected`, `actual`, `member`, and `reference` when
applicable. Agents should branch on `schema`, `ok`, and stable `code` values.

源码被拒绝时，`ok` 为 `false`；每条诊断在适用时包含 `code`、`file`、`line`、
`column`、`expected`、`actual`、`member` 和 `reference`。Agent 应按 `schema`、
`ok` 与稳定 `code` 分支。

The `check` object has these required fields: `diagnostics` (array), `file`
(string), `ok` (boolean), and `schema` (the literal
`re.check-result@0.1.0`). Diagnostic members are extensible; consumers should
branch only on the documented stable members.

`check` 对象要求 `diagnostics`（数组）、`file`（字符串）、`ok`（布尔值）和
`schema`（固定为 `re.check-result@0.1.0`）字段。诊断成员允许扩展；调用方只应依赖
文档列出的稳定成员。

### Native discarded-value receipt / 原生丢弃值回执

A successful native `revia check` emits `re.native-parser-result@0.2.0` with a
`discarded_values` array. It records each wildcard branch that cannot carry its
value: `binding`, `branch`, `carried:false`, `line`, `statement` (one-based
statement ordinal), and `value_type`. The existing `ok:true`, unit, capability,
statement, and token counts remain. An empty match surface is explicit as
`"discarded_values":[]`.

For `result<T,E>`, `ok` names `T` and `err` names `E`. A plain return such as
`number.i64` names only the `ok` payload; no error value is invented. Unknown
schema/member return types are `unresolved` rather than guessed. Compact source
uses its token positions; canonical source uses its canonical `return` lines.
`check --schema-registry <registry> <file>` validates a registry and supplies
its declared return types for this evidence without changing source acceptance.

Failed parsing keeps the existing `re.native-parser-result@0.1.0` envelope.
This observation does not implement `ok(%value)`, alter graph identity, or change
compile/execute behavior. The Node `re.check-result@0.1.0` envelope described
above is a separate contract and does not gain this native member by default.
For opt-in Node evidence, `re check --format json --discarded-values <file.re>`
emits `re.check-result@0.2.0` on success with the same projection. Explicit
`re 0.2` payload-bindings are omitted as carried values, while wildcard
branches remain explicit. Without the flag, the existing Node API and
`re.check-result@0.1.0` remain unchanged; parse failures keep that envelope.
`checkSource(source, {includeDiscardedValues:true})` exposes the same
observation to API callers without affecting execution.

成功 native `revia check` 返回 `re.native-parser-result@0.2.0`，其中
`discarded_values` 逐项记录 `_` 无法携带的值：binding、分支、行号、语句序号和类型；
`ok:true` 与原有计数保留。普通 `number.i64` 只记录 `ok` payload，不虚构错误值。
解析失败仍使用 `@0.1.0`。该回执不实现 `ok(%value)`，不改变图身份或执行行为，
默认也不把此 native 字段加入上述 Node `re.check-result@0.1.0`。显式使用
`re check --format json --discarded-values` 时，成功的 Node 检查返回
`re.check-result@0.2.0`，采用同一类型投影；`re 0.2` 已绑定 payload 的分支标记为已携带，
不计为丢弃。API 可传 `includeDiscardedValues:true`；未启用时仍保持原返回形状。

### `audit` result / `audit` 结果

For a successful audit, the object contains the required fields
`capabilities` (array), `effects` (array), `error_paths` (array), `schema`
(`re.audit-result@0.1.0`), and `status_codes` (integer array):

```json
{
  "capabilities": [
    { "binding_kind": "memory", "instance": "@args", "reference": "process.args@0.1.0" }
  ],
  "effects": [
    {
      "access": ["read process.argv"],
      "capability_instance": "@args",
      "member": "read",
      "node_uid": "…",
      "result_consumers": ["…"],
      "returns": "result<list<text.utf8>, process.args_error>"
    }
  ],
  "error_paths": [
    {
      "consumer_uid": "…",
      "error_type": "process.args_error",
      "producer_uid": "…",
      "status_codes": [3]
    }
  ],
  "schema": "re.audit-result@0.1.0",
  "status_codes": [0, 3]
}
```

`node_uid`, consumer identifiers, and list ordering are data-dependent. The
published contract intentionally does not require an `ok` member for `audit`;
the process exit code reports command success or failure. The remaining
project/build command schemas are not generalized here until their runtime
output is captured and tested in the same way.

`node_uid`、consumer 标识和列表顺序取决于输入数据。已发布契约不会为 `audit` 要求
`ok` 字段；命令成功或失败由进程退出码表示。其余 project/build 命令在完成同等的
运行时采样与测试前，不在这里泛化描述。

## Function effect contracts / 函数效果契约

`re.function-declaration@0.2.0` adds an explicit `requires` ceiling to the
existing re 1.0 function-declaration form. `re.module-interface@0.2.0` binds a
function export to its `effect_contract` and its digest. The checker refuses a
body or helper whose schema member or resource footprint exceeds the declared
ceiling, before execution. Empty required sets mean pure; an old declaration
without them does not. See [function and module effect contracts](function-effect-contract.md).

`re.function-declaration@0.2.0` 在现有 re 1.0 函数声明上增加显式 `requires`
效果上限，`re.module-interface@0.2.0` 将导出绑定到 `effect_contract` 与摘要。
检查器在执行前拒绝超出该上限的 body 或 helper。空集合表示 pure；旧声明没有此上限，
不表示 pure。详见[函数与模块效果契约](function-effect-contract.md)。

## Definition identity / 定义身份

The Node reference CLI also exposes `definition <file.re>` and
`definition-resolve --digest <sha256> <file.re>`. Their function-level content
identity ignores names, aliases, and allocated UIDs while retaining normalized
structure and content-addressed dependencies. See
[definition identity](definition-identity.md) for the exact syntax projection,
resolution result, and the boundary between this inspection slice and a
persistent definition store.

Node 参考 CLI 还提供 `definition` 与 `definition-resolve`，用内容摘要识别并解析
同构函数；摘要忽略名称、alias 与分配的 UID，但保留规范化结构和依赖内容。详见
[定义身份](definition-identity.md)。

## One Source, Four Projections / 一份源码，四种投影

The source-oriented examples below use the Node reference CLI (`npm run re --`).
The versioned `bin/revia` launcher exposes the native release command surface;
its `run` signature is `run <graph> <artifact> <input-digest>`. The launcher
runs only on a target whose release asset is recorded for the candidate in
`runtime/checksums.txt`; otherwise it reports `pending target` and exits `69`,
so read the [compatibility matrix](compatibility.md) first.

```bash
npm run re -- check examples/agent-workflow-brief.re
npm run re -- run examples/agent-workflow-brief.re
npm run --silent re -- manifest examples/agent-workflow-brief.re > manifest.json
npm run --silent re -- view --locale en-US --format html examples/agent-workflow-brief.re > review.html
```

`check` validates, `run` observes execution, `manifest` exposes machine facts,
and `view` renders the same facts for human review.

`check` 负责校验，`run` 观察执行，`manifest` 暴露机器事实，`view` 将同一事实
渲染为人类审阅界面。

The [`examples`](../examples/README.md) directory also includes verified
argument and source-directory file-read paths.
[`examples`](../examples/README.md) 目录还包含已验证的参数读取和源目录文件读取路径。
