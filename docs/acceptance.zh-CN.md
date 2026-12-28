# 把需求写成能执行的验收用例

[English](acceptance.md) · [文档导航](README.zh-CN.md) · [本地接入](local.zh-CN.md)

“输入错误时要正确处理”还差一个关键细节。如果程序导出到一半才发现输入有误，原来的文件怎么办？

本仓库的[十进制导出程序](../tests/metrics/src/bin/decimal_export.rs)需要满足三项要求。退出码为 1，标准输出为空，原文件一字不改。即使你不熟悉 Rust 或数学证明，也能直接判断这个行为是否符合预期。

## 写一条用例

下面这条用例取自仓库根目录的 [`reins-acceptance.toml`](../reins-acceptance.toml)。用于自己的项目时，换成你的可执行程序名和真实参数。

```toml
[[case]]
id = "decimal-preserve"
requirement = "An invalid value must leave the existing output unchanged"
bin = "decimal_export"
args = ["--output", "output.txt", "42", "invalid"]
stdout = ""
exit = 1
file_before = "保留旧文件\r\n"
file_after = "保留旧文件\r\n"
```

Reins 会在一个新目录里预先写好 `output.txt`，再运行 Release 程序。参数里特意把合法数字 `42` 放在无效输入之前，这样就能发现“先写了一半才报错”的实现。程序退出后，Reins 逐字节核对文件，连原有的 CRLF 换行都不能改变。即使退出码正确，清空了文件也会失败。

- 只有明确写了 `stdout` 或 `stderr` 才会核对相应输出。写空字符串表示一个字节也不能输出。省略 `exit` 表示期望成功退出。
- `file_before` 用于准备原文件，`file_after` 用于检查最终内容。示例通过 `args` 传入相对路径。
- `max_ms` 限制单次运行耗时，包括进程启动和轮询。要判断性能有没有提升，请做[多轮配对测试](performance.zh-CN.md)。

## 试试这条用例能否发现错误

把完整验收文件复制为 `candidate.toml`，在**副本**末尾加上下面这段反例，模拟原文件被清空的情况。

```toml
[[counterexample]]
id = "file-truncated"
case = "decimal-preserve"
file_after = ""
```

```sh
cargo reins spec --lang zh
cargo reins spec --proposal candidate.toml --lang zh
cargo reins spec --proposal candidate.toml --json
```

预览不会替换当前的验收文件。在最后一条命令的输出中找到 `file-truncated`，应当看到 `"rejected": true`。这表示现有用例能发现文件被清空。反例检查会把预设的错误结果代入比较规则，并不会启动一个故意写错的程序。如果错误恰好发生在未检查的输出上，反例会漏检，审查也会失败。

## 看懂每条需求背后的证据

用 `[[requirement]]` 描述需求，通过 `cases` 关联用例，或通过 `proof` 和 `proof_scope` 指定证明及其适用范围。仓库里有三个可以对照阅读的例子。

| 需求编号 | 依据 | 可以得出什么结论 |
|---|---|---|
| `DEC-02` | `decimal-preserve` | 这次调用结束后原文件没有变化 |
| `LZ-01` | [Kani 验证入口](../crates/reins-demo/tests/kani_proofs.rs) | 在循环展开上限为 4 时，编码长度满足约定。这里验证的输入长度只有 0 和 2 |
| `LZ-02` | [Verus 编码器](../crates/reins-verus-kernel/src/encode_kernel.rs) | 对模型中的字节切片，编码后按指定的解码规格可以还原输入 |

没有关联证据的需求会阻止验收。关联证明时，从 `cargo reins spec --json` 查到完整编号，写清输入范围、前提和展开上限。在验收报告中查看 `requirements[].evidence` 和 `gaps`。数学上证明的命题是否就是你想要的行为，仍需人工判断。

`inputs`、`errors`、`tolerance`、`resources` 和 `performance` 用于解释需求。需要强制执行的条件，请落实到用例、证明条款或测速计划里。只在 `tolerance` 里写“允许误差”不会自动启用近似比较。`oracle` 用来注明参考依据，不会执行命令。`[requirement.zh]` 可以补充中文说明。

## 检查模块和调用方

不必先把整个工作区接入 Reins。把下面的目录、测试名称和包名换成自己的即可。

```sh
cargo reins init --module src/export --dry-run
cargo reins inspect --module src/export --test-filter exports --caller ui
```

第一条命令列出模块所属的包、相关文件、可能用到公开名称的地方，以及无法读取的文件。宏、别名和动态分派可能让工具漏掉调用方，同名函数也可能造成误判。

`inspect` 会审查指定源码并运行所属包的测试。指定过滤条件后至少要匹配一个测试。没有指定过滤条件时，也要看报告中实际运行了多少个。可重复传入 `--caller 包名`，让多个调用方分别运行完整测试。两条命令都不会改动验收策略和锁文件。

如果决定把热点函数抽成 L3 内核，先保留公开接口。通过原来的调用方，用同一批输入对比两条执行路径的结果和错误行为。初始化成本和重复调用的耗时分开测。

## 可以直接交给 AI 的任务

> 只优化导出模块，保持公开接口、输出字节和报错行为不变。确认输入错误时原文件仍然完好，跑一遍调用方的测试。拿我给的样本和另一组独立样本对比 Release 程序，峰值内存增长超过 10% 的方案淘汰。不要改我的验收基线。交付时给出验收报告、程序路径和每轮测速数据，列出淘汰了哪些方案及原因。

如果提案删了用例、缩小了输入范围或放宽了报错要求，请先复核原因。认可后按[基线确认和验收流程](local.zh-CN.md#首次确认基线)执行。
