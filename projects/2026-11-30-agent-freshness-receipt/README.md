# Sealed Starter, Unresealable / 封存好的起点，改不动

## Goal / 目标

One falsifiable question / 一个可证伪的问题：

> Can you start from this checked seed, change one line, and still get a
> project that checks clean?
> 你能从这个已检查通过的起点出发，改一行，还让项目检查通过吗？

The seed here was produced by `revia project-init` and it answers
`project-check` with exit `0`. Change any byte of `modules/main.re` and the
same command answers exit `65`. Two names were measured, and no third was
found / 这里的起点由 `revia project-init` 写出，`project-check` 以 `0` 退出。
改动 `modules/main.re` 的任意字节后，同一条命令以 `65` 退出。实测到两个判词，
没有找到第三个：

| what was changed / 改了什么 | answer / 判词 |
| --- | --- |
| one line of the module, manifest untouched / 改模块一行，清单不动 | `project-module-source-digest-mismatch` |
| the same edit, `source_sha256` recomputed to the new bytes / 同样改动，并把 `source_sha256` 重算成新字节 | `project-module-implementation-digest-mismatch` |

The second row is the interesting one / 第二行才是重点：把源码摘要补上并不够，
实现摘要是另一处独立给定，而写出它的命令没有发布。`projects/README.md` 说了不要
手工改它的模块头，因为“固定的模块摘要随后会对不上，而当前不提供重新封存的命令”。

## Success Condition / 成功条件

Either a command that reseals this seed after an edit, or a measured statement
that none exists and why. Both are accepted; a guess is not.
「改完之后能重新封存」的命令，或者「不存在」的实测结论与原因。两者都算通过，猜测不算。

## Check And Run / 检查与运行

```bash
cd native && cargo build --workspace --release --offline && cd ..
native/target/release/revia project-check projects/2026-11-30-agent-freshness-receipt
# exit 0, re.native-project-graph@0.1.0
```

```bash
cp -R projects/2026-11-30-agent-freshness-receipt /tmp/seed
printf '\n// one byte more\n' >> /tmp/seed/modules/main.re
native/target/release/revia project-check /tmp/seed
# exit 65, {"code":"project-module-source-digest-mismatch"}
```

## Boundary / 边界

The seed is a `re 0.1 compact` module that prints one line through the declared
`process.stdout@0.1.0` capability. Nothing here claims a module authoring
workflow, a reseal mode, or a Stable surface / 起点是一个 `re 0.1 compact`
模块，通过声明的 `process.stdout@0.1.0` 能力输出一行。这里不声称存在模块编写
流程、重新封存模式或 Stable 表面。
