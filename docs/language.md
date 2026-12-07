# Re Language / Re 语言

Re is a compact textual form of an executable semantic graph. Agents write the
text; Revia checks, runs, identifies, and renders the graph.
Re 是可执行语义图的紧凑文本形式。Agent 编写文本，Revia 检查、运行、标识并生成人类审阅图。

## Program / 程序

```re
re 0.1 compact

unit @agent_review

cap @stdout: process.stdout@0.1.0

fn @main() -> process.status {
  %handoff = @stdout.write("agent=ready\n")
  return match %handoff {
    ok(_) => process.exit(0)
    err(_) => process.exit(1)
  }
}
```

## Rules / 规则

1. `re 0.1 compact` is the first physical line. / `re 0.1 compact` 位于首个物理行。
2. `unit` names the program. / `unit` 命名程序。
3. External capabilities use revision-pinned declarations. / 外部能力使用固定版本声明。
4. Effects return typed values; success and failure are explicit. / 效果返回类型化值，成功与失败均显式表达。
5. The semantic graph is authoritative; `.re` is its text form. / 语义图是权威表示，`.re` 是其文本形式。

## Capabilities / 能力

- `process.stdout@0.1.0`
- `process.args@0.1.0`
- sandboxed source-directory file read and write / 源码目录沙箱内的文件读写

The public capability catalog and historical result shapes are defined in the
[language reference](language-reference.md). The RC1 trial surface adds bounded
project and multi-module fixtures; use its pinned command arrays rather than
inferring a general command contract from the preview examples.
公开能力目录和历史结果结构见[语言参考](language-reference.md)。RC1 试用面加入有界项目和
多模块 fixtures；请使用其固定命令数组，不要从预览示例推断通用命令契约。

## Historical Preview Commands / 历史预览命令

```text
revia check [--format json | --write] <file.re>
revia audit --format json <file.re>
revia build --out <dir> <file.re>
re definition <file.re>
re definition-resolve --digest <sha256> <file.re>
revia manifest <file.re>
revia run [--format json] <file.re> [-- <args>...]
revia translate --format json <file.re>
revia view [--locale zh-CN|en-US] [--format html|svg] <file.re>
```

The table above describes the historical preview surface. On the current
binary the surface is the one `revia --help` prints: `check` accepts a bare file
and an optional schema registry for return-type evidence. The preview forms
`revia check --format json <file.re>` and `revia check --write <file.re>` exit
`64` with `Usage: revia` on stderr, and `revia check` answers with
`re.native-parser-result@0.2.0` (it parses; argument-name diagnostics come from
`revia translate` or `revia compile`). The `v1.0.0-rc.1` surface was measured
only on macOS arm64, and
[`experiments/rc1/kit/trial-manifest.json`](../experiments/rc1/kit/trial-manifest.json)
remains the rc.1 deep-trial command contract. For the candidate you run, follow
the [compatibility matrix](compatibility.md).
上表描述历史预览命令面。当前二进制的命令面以 `revia --help` 为准：`check` 接受单个文件，
也可用可选 registry 提供返回类型证据；`revia check --format json <file.re>` 和 `revia check --write <file.re>`
会在 stderr 输出 `Usage: revia` 并以 `64` 退出；`revia check` 返回
`re.native-parser-result@0.2.0`（只做解析，参数名诊断来自 `revia translate` 或
`revia compile`）。`v1.0.0-rc.1` 的命令面只在 macOS arm64 实测过，
[`experiments/rc1/kit/trial-manifest.json`](../experiments/rc1/kit/trial-manifest.json)
仍是 rc.1 的深度试用命令契约。你实际运行的候选版本，请以
[兼容性矩阵](compatibility.md)为准。

Use schema identifiers, structured fields, and stable codes as the machine
interface.
机器接口以 schema 标识、结构化字段和稳定代码为准。

For the compact syntax and public result shapes, see the
[language reference](language-reference.md).
compact 语法和公开结果结构见[语言参考](language-reference.md)。
